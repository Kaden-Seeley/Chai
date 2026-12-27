use candle_core::{D, DType, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::whisper::{self as w, Config, audio, model::Whisper};
use std::path::Path;

const VOCAB: &str = include_str!("../../assets/whisper-vocab.tiktoken");

const EOT: u32 = 50256;
const SOT: u32 = 50257;
const NO_SPEECH: u32 = 50361;
const NO_TIMESTAMPS: u32 = 50362;
const SPACE: u32 = 220;
const ENGLISH_VOCAB_SIZE: usize = 51864;
const MAX_TOKENS: usize = 224;

pub struct Engine {
    model: Whisper,
    config: Config,
    filters: Vec<f32>,
    pieces: Vec<Vec<u8>>,
    suppress: Tensor,
    suppress_first: Tensor,
    device: Device,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Engine {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let config: Config = serde_json::from_slice(&std::fs::read(dir.join("config.json")).map_err(err)?)
            .map_err(|e| format!("The voice model's settings are unreadable ({e})."))?;
        if config.vocab_size != ENGLISH_VOCAB_SIZE {
            return Err("This voice model isn't one of Chai's English models.".into());
        }
        let device = Device::Cpu;
        let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[dir.join("model.safetensors")], w::DTYPE, &device) }
            .map_err(|e| {
                format!("The voice model file is damaged ({e}). Delete it in Settings and download it again.")
            })?;
        let model = Whisper::load(&vb, config.clone()).map_err(|e| format!("Couldn't load the voice model ({e})."))?;
        Self::build(model, config, device)
    }

    fn build(model: Whisper, config: Config, device: Device) -> Result<Self, String> {
        let mut mask = vec![0f32; config.vocab_size];
        for &t in &config.suppress_tokens {
            if let Some(m) = mask.get_mut(t as usize) {
                *m = f32::NEG_INFINITY;
            }
        }
        for m in mask.iter_mut().skip(SOT as usize) {
            *m = f32::NEG_INFINITY;
        }
        let suppress = Tensor::new(mask.as_slice(), &device).map_err(err)?;
        mask[SPACE as usize] = f32::NEG_INFINITY;
        mask[EOT as usize] = f32::NEG_INFINITY;
        let suppress_first = Tensor::new(mask.as_slice(), &device).map_err(err)?;

        Ok(Self {
            filters: mel_filters(config.num_mel_bins),
            pieces: vocab(),
            model,
            config,
            suppress,
            suppress_first,
            device,
        })
    }

    pub fn transcribe(&mut self, pcm: &[f32]) -> Result<String, String> {
        let mut text = String::new();
        for chunk in pcm.chunks(w::N_SAMPLES) {
            if rms(chunk) < 0.004 || chunk.len() < w::SAMPLE_RATE / 4 {
                continue;
            }
            let part = self.transcribe_window(chunk).map_err(|e| format!("Speech recognition failed ({e})."))?;
            if !part.trim().is_empty() {
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(part.trim());
            }
        }
        Ok(text)
    }

    fn transcribe_window(&mut self, chunk: &[f32]) -> candle_core::Result<String> {
        let mut padded = chunk.to_vec();
        padded.resize(w::N_SAMPLES, 0.0);
        let mel = audio::pcm_to_mel(&self.config, &padded, &self.filters);
        let bins = self.config.num_mel_bins;
        let frames = mel.len() / bins;
        let mel = Tensor::from_vec(mel, (1, bins, frames), &self.device)?.narrow(2, 0, frames.min(w::N_FRAMES))?;
        let features = self.model.encoder.forward(&mel, true)?;

        let mut tokens = vec![SOT, NO_TIMESTAMPS];
        let mut sum_logprob = 0f64;
        let mut no_speech_prob = 0f64;
        for i in 0..MAX_TOKENS {
            let input = Tensor::new(tokens.as_slice(), &self.device)?.unsqueeze(0)?;
            let ys = self.model.decoder.forward(&input, &features, i == 0)?;
            let (_, seq, _) = ys.dims3()?;
            if i == 0 {
                let first = self.model.decoder.final_linear(&ys.i((..1, ..1))?)?.i(0)?.i(0)?;
                let probs = candle_nn::ops::softmax(&first, D::Minus1)?;
                no_speech_prob = probs.i(NO_SPEECH as usize)?.to_scalar::<f32>()? as f64;
            }
            let logits = self.model.decoder.final_linear(&ys.i((..1, seq - 1..))?)?.i(0)?.i(0)?;
            let logits = logits.broadcast_add(if i == 0 { &self.suppress_first } else { &self.suppress })?;
            let logprobs = candle_nn::ops::log_softmax(&logits, D::Minus1)?;
            let next = logits.argmax(D::Minus1)?.to_scalar::<u32>()?;
            sum_logprob += logprobs.i(next as usize)?.to_dtype(DType::F64)?.to_scalar::<f64>()?;
            if next == EOT {
                break;
            }
            tokens.push(next);
            if repeating(&tokens[2..]) {
                break;
            }
        }
        let n = (tokens.len() - 1).max(1) as f64;
        if no_speech_prob > w::NO_SPEECH_THRESHOLD && sum_logprob / n < w::LOGPROB_THRESHOLD {
            return Ok(String::new());
        }
        Ok(self.decode(&tokens[2..]))
    }

    fn decode(&self, tokens: &[u32]) -> String {
        let mut bytes = Vec::new();
        for &t in tokens {
            if let Some(p) = self.pieces.get(t as usize) {
                bytes.extend_from_slice(p);
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

fn repeating(t: &[u32]) -> bool {
    let k = 6;
    t.len() >= 4 * k
        && t[t.len() - k..] == t[t.len() - 2 * k..t.len() - k]
        && t[t.len() - 2 * k..] == t[t.len() - 4 * k..t.len() - 2 * k]
}

pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

fn vocab() -> Vec<Vec<u8>> {
    use base64::Engine as _;
    let mut pieces = vec![Vec::new(); EOT as usize];
    for line in VOCAB.lines() {
        let Some((b64, id)) = line.split_once(' ') else { continue };
        let (Ok(id), Ok(bytes)) = (id.trim().parse::<usize>(), base64::engine::general_purpose::STANDARD.decode(b64))
        else {
            continue;
        };
        if let Some(slot) = pieces.get_mut(id) {
            *slot = bytes;
        }
    }
    pieces
}

pub fn mel_filters(n_mels: usize) -> Vec<f32> {
    const SR: f64 = 16000.0;
    const N_FFT: usize = 400;
    let bins = N_FFT / 2 + 1;
    let f_sp = 200.0 / 3.0;
    let min_log_hz = 1000.0;
    let min_log_mel = min_log_hz / f_sp;
    let log_step = 6.4f64.ln() / 27.0;
    let hz_to_mel = |f: f64| if f >= min_log_hz { min_log_mel + (f / min_log_hz).ln() / log_step } else { f / f_sp };
    let mel_to_hz =
        |m: f64| if m >= min_log_mel { min_log_hz * (log_step * (m - min_log_mel)).exp() } else { f_sp * m };
    let top = hz_to_mel(SR / 2.0);
    let points: Vec<f64> = (0..n_mels + 2).map(|i| mel_to_hz(top * i as f64 / (n_mels + 1) as f64)).collect();
    let mut out = vec![0f32; n_mels * bins];
    for m in 0..n_mels {
        let (lo, c, hi) = (points[m], points[m + 1], points[m + 2]);
        let norm = 2.0 / (hi - lo);
        for k in 0..bins {
            let f = k as f64 * SR / N_FFT as f64;
            let v = ((f - lo) / (c - lo)).min((hi - f) / (hi - c)).max(0.0);
            out[m * bins + k] = (v * norm) as f32;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mel_filters_match_librosa() {
        let f = mel_filters(80);
        let row = |m: usize| &f[m * 201..(m + 1) * 201];
        let sum = |m: usize| row(m).iter().map(|&v| v as f64).sum::<f64>();
        assert!((sum(0) - 0.024862594902).abs() < 1e-6);
        assert!((sum(40) - 0.026664861012).abs() < 1e-6);
        assert!((sum(79) - 0.024925339792).abs() < 1e-6);
        assert!((f[1] as f64 - 0.024862594902).abs() < 1e-6);
        let (arg, max) = row(40).iter().enumerate().fold((0, 0f32), |a, (i, &v)| if v > a.1 { (i, v) } else { a });
        assert_eq!(arg, 43);
        assert!((max as f64 - 0.014735566452).abs() < 1e-6);
        assert!((f.iter().map(|&v| v as f64).sum::<f64>() - 1.999024092387).abs() < 1e-5);
    }

    #[test]
    fn vocabulary_decodes_text() {
        let p = vocab();
        assert_eq!(p.len(), EOT as usize);
        let find = |s: &str| p.iter().position(|b| b == s.as_bytes()).unwrap() as u32;
        let ids = [find(" Hello"), find(","), find(" world"), find(".")];
        let text =
            String::from_utf8_lossy(&ids.iter().flat_map(|&i| p[i as usize].clone()).collect::<Vec<u8>>()).into_owned();
        assert_eq!(text, " Hello, world.");
    }

    #[test]
    fn pipeline_runs_end_to_end() {
        let config: Config = serde_json::from_value(serde_json::json!({
            "num_mel_bins": 80, "max_source_positions": 1500, "d_model": 64,
            "encoder_attention_heads": 2, "encoder_layers": 1, "vocab_size": 51864,
            "max_target_positions": 448, "decoder_attention_heads": 2, "decoder_layers": 1,
            "suppress_tokens": [1, 2, 7]
        }))
        .unwrap();
        let device = Device::Cpu;
        let vb = VarBuilder::zeros(w::DTYPE, &device);
        let model = Whisper::load(&vb, config.clone()).unwrap();
        let mut engine = Engine::build(model, config, device).unwrap();
        let mut pcm: Vec<f32> = (0..24_000).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        pcm.extend(std::iter::repeat_n(0.0, w::N_SAMPLES));
        let text = engine.transcribe(&pcm).unwrap();
        assert!(text.chars().count() <= MAX_TOKENS * 4);
        assert!(engine.transcribe(&vec![0.0; 16_000]).unwrap().is_empty());
    }

    #[test]
    fn detects_loops() {
        let a: Vec<u32> = (0..6).cycle().take(24).collect();
        assert!(repeating(&a));
        assert!(!repeating(&(0..40).collect::<Vec<u32>>()));
    }
}
