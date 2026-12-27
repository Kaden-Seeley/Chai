pub mod audio;
pub mod text;
pub mod whisper;

use crate::net;
use std::{
    fs,
    path::PathBuf,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    time::Duration,
};

pub struct Model {
    pub id: &'static str,
    pub label: &'static str,
    pub size_mb: u32,
    repo: &'static str,
    revisions: &'static [&'static str],
}

pub const MODELS: [Model; 2] = [
    Model {
        id: "base.en",
        label: "Accurate (recommended)",
        size_mb: 290,
        repo: "openai/whisper-base.en",
        revisions: &["main", "refs%2Fpr%2F13"],
    },
    Model {
        id: "tiny.en",
        label: "Fast",
        size_mb: 151,
        repo: "openai/whisper-tiny.en",
        revisions: &["main", "refs%2Fpr%2F15"],
    },
];

pub const DEFAULT_MODEL: &str = "base.en";
const IDLE_UNLOAD: Duration = Duration::from_secs(10 * 60);
const FILES: [&str; 2] = ["config.json", "model.safetensors"];
const DONE_MARKER: &str = ".complete";

pub fn model(id: &str) -> &'static Model {
    MODELS.iter().find(|m| m.id == id).unwrap_or(&MODELS[0])
}

fn models_dir() -> PathBuf {
    crate::storage::web_data_dir()
        .parent()
        .map(|p| p.join("Models"))
        .unwrap_or_else(|| crate::storage::data_dir().join("Models"))
}

pub fn model_dir(id: &str) -> PathBuf {
    models_dir().join(format!("whisper-{}", model(id).id))
}

pub fn is_downloaded(id: &str) -> bool {
    let dir = model_dir(id);
    dir.join(DONE_MARKER).is_file() && FILES.iter().all(|f| dir.join(f).is_file())
}

pub fn delete(id: &str) {
    let _ = fs::remove_dir_all(model_dir(id));
}

pub fn download(id: &str, progress: &dyn Fn(u64, Option<u64>)) -> Result<(), String> {
    let m = model(id);
    let dir = model_dir(id);
    fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {} ({e}).", dir.display()))?;
    let _ = fs::remove_file(dir.join(DONE_MARKER));
    let ua = format!("Chai/{}", crate::updater::VERSION);
    let total_guess = m.size_mb as u64 * 1024 * 1024;
    let mut last_err = String::new();
    for rev in m.revisions {
        let url = |file: &str| format!("https://huggingface.co/{}/resolve/{rev}/{file}", m.repo);
        let config = match net::get(&url("config.json"), &ua, 1024 * 1024) {
            Ok(c) => c,
            Err(e) => {
                last_err = e.to_string();
                continue;
            }
        };
        let weights = match net::get_with_progress(&url("model.safetensors"), &ua, 1024 * 1024 * 1024, &|got, total| {
            progress(got, total.or(Some(total_guess)))
        }) {
            Ok(w) => w,
            Err(net::NetError::NotFound) => {
                last_err = "not found".into();
                continue;
            }
            Err(e) => return Err(format!("The voice model download failed: {e}")),
        };
        let write = |name: &str, data: &[u8]| {
            let part = dir.join(format!("{name}.part"));
            fs::write(&part, data).and_then(|_| fs::rename(&part, dir.join(name)))
        };
        write("config.json", &config)
            .and_then(|_| write("model.safetensors", &weights))
            .and_then(|_| fs::write(dir.join(DONE_MARKER), rev.as_bytes()))
            .map_err(|e| format!("Couldn't save the voice model ({e}). Is the disk full?"))?;
        return Ok(());
    }
    Err(format!("Couldn't download the voice model ({last_err}). Check your internet connection and try again."))
}

enum Job {
    Quit,
    Preload(String),
    Transcribe { model: String, pcm: Vec<f32>, done: Box<dyn FnOnce(Result<String, String>) + Send> },
}

pub struct Worker {
    tx: Sender<Job>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Worker {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new().name("chai-voice".into()).spawn(move || run(rx)).ok();
        Self { tx, thread }
    }

    pub fn preload(&self, model: &str) {
        let _ = self.tx.send(Job::Preload(model.to_string()));
    }

    pub fn transcribe(&self, model: &str, pcm: Vec<f32>, done: impl FnOnce(Result<String, String>) + Send + 'static) {
        let _ = self.tx.send(Job::Transcribe { model: model.to_string(), pcm, done: Box::new(done) });
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.tx.send(Job::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(rx: Receiver<Job>) {
    let mut loaded: Option<(String, whisper::Engine)> = None;
    let ensure = |loaded: &mut Option<(String, whisper::Engine)>, id: &str| -> Result<(), String> {
        if loaded.as_ref().is_none_or(|(m, _)| m != id) {
            *loaded = None;
            let engine = whisper::Engine::load(&model_dir(id))?;
            *loaded = Some((id.to_string(), engine));
        }
        Ok(())
    };
    loop {
        let job = match rx.recv_timeout(IDLE_UNLOAD) {
            Ok(j) => j,
            Err(RecvTimeoutError::Timeout) => {
                loaded = None;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        match job {
            Job::Quit => return,
            Job::Preload(id) => {
                let _ = ensure(&mut loaded, &id);
            }
            Job::Transcribe { model, pcm, done } => {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    ensure(&mut loaded, &model)?;
                    let engine = &mut loaded.as_mut().expect("loaded above").1;
                    engine.transcribe(&pcm).map(|t| text::clean(&t))
                }))
                .unwrap_or_else(|_| {
                    loaded = None;
                    Err("Speech recognition stopped unexpectedly.".into())
                });
                done(result);
            }
        }
    }
}
