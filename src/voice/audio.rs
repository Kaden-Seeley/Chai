use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        mpsc::{self, Sender},
    },
    thread::JoinHandle,
    time::Duration,
};

pub const RATE: u32 = 16_000;
const LEVELS: usize = 48;
pub const MAX_SECONDS: u64 = 120;

struct Shared {
    samples: Vec<f32>,
    levels: VecDeque<f32>,
    peak: f32,
}

pub struct Recorder {
    shared: Arc<Mutex<Shared>>,
    stop: Sender<()>,
    thread: Option<JoinHandle<()>>,
    rate: u32,
}

impl Recorder {
    pub fn start() -> Result<Self, String> {
        let shared = Arc::new(Mutex::new(Shared { samples: Vec::new(), levels: VecDeque::new(), peak: 0.0 }));
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let s = shared.clone();
        let thread = std::thread::spawn(move || {
            let stream = match open_stream(s) {
                Ok((stream, rate)) => {
                    let _ = ready_tx.send(Ok(rate));
                    stream
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            let _ = stop_rx.recv_timeout(Duration::from_secs(MAX_SECONDS + 5));
            drop(stream);
        });
        let rate = ready_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "The microphone didn't respond.".to_string())??;
        Ok(Self { shared, stop: stop_tx, thread: Some(thread), rate })
    }

    pub fn levels(&self) -> Vec<f32> {
        let s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let mut v: Vec<f32> = s.levels.iter().copied().collect();
        if v.len() < LEVELS {
            let mut padded = vec![0.0; LEVELS - v.len()];
            padded.append(&mut v);
            v = padded;
        }
        v
    }

    pub fn seconds(&self) -> f32 {
        let s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        s.samples.len() as f32 / self.rate as f32
    }

    pub fn finish(mut self) -> (Vec<f32>, f32) {
        self.halt();
        let s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        (resample(&s.samples, self.rate, RATE), s.peak)
    }

    fn halt(&mut self) {
        let _ = self.stop.send(());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.halt();
    }
}

fn open_stream(shared: Arc<Mutex<Shared>>) -> Result<(cpal::Stream, u32), String> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or("No microphone was found. Plug one in or turn it on in Windows Settings → System → Sound.")?;
    let supported = device.default_input_config().map_err(|e| format!("Couldn't open the microphone ({e})."))?;
    let config = supported.config();
    let channels = config.channels.max(1) as usize;
    let rate = config.sample_rate;
    let max = (rate as u64 * MAX_SECONDS) as usize;

    let push = move |mono: &mut dyn Iterator<Item = f32>| {
        let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
        let mut sum = 0f32;
        let mut n = 0usize;
        for v in mono {
            if s.samples.len() < max {
                s.samples.push(v);
            }
            s.peak = s.peak.max(v.abs());
            sum += v * v;
            n += 1;
        }
        if n > 0 {
            let level = ((sum / n as f32).sqrt() * 9.0).sqrt().min(1.0);
            s.levels.push_back(level);
            while s.levels.len() > LEVELS {
                s.levels.pop_front();
            }
        }
    };
    let err = |e| eprintln!("chai: microphone error: {e}");
    macro_rules! build {
        ($t:ty, $conv:expr) => {{
            device.build_input_stream::<$t, _, _>(
                config.clone(),
                move |data: &[$t], _| {
                    let mut mono = data
                        .chunks(channels)
                        .map(|frame| frame.iter().map(|&x| $conv(x)).sum::<f32>() / channels as f32);
                    push(&mut mono);
                },
                err,
                None,
            )
        }};
    }
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => build!(f32, |x: f32| x),
        cpal::SampleFormat::I16 => build!(i16, |x: i16| x as f32 / 32768.0),
        cpal::SampleFormat::U16 => build!(u16, |x: u16| (x as f32 - 32768.0) / 32768.0),
        cpal::SampleFormat::I32 => build!(i32, |x: i32| x as f32 / 2147483648.0),
        other => return Err(format!("This microphone uses an audio format Chai can't read yet ({other:?}).")),
    }
    .map_err(|e| format!("Couldn't start the microphone ({e}). Check that Windows lets apps use it: Settings → Privacy & security → Microphone."))?;
    stream.play().map_err(|e| format!("Couldn't start the microphone ({e})."))?;
    Ok((stream, rate))
}

pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let ratio = from as f64 / to as f64;
    let out_len = (input.len() as f64 / ratio).floor() as usize;
    let half = (ratio / 2.0).max(0.5);
    (0..out_len)
        .map(|i| {
            let center = i as f64 * ratio;
            let lo = (center - half).floor().max(0.0) as usize;
            let hi = ((center + half).ceil() as usize).min(input.len() - 1);
            let span = &input[lo..=hi];
            span.iter().sum::<f32>() / span.len() as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::resample;

    #[test]
    fn resamples_to_16k() {
        let one_second: Vec<f32> = (0..48_000).map(|i| ((i as f32) * 0.01).sin()).collect();
        let out = resample(&one_second, 48_000, 16_000);
        assert_eq!(out.len(), 16_000);
        assert!((out[1000] - one_second[3000]).abs() < 0.05);
        assert_eq!(resample(&[0.5; 10], 16_000, 16_000), vec![0.5; 10]);
    }
}
