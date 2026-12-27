use std::path::PathBuf;

#[derive(Debug, Clone, Copy)]
pub enum Source {
    Chrome(u64),
    Popup(u64),
    Tab(u64),
}

#[derive(Debug, Clone)]
pub enum ExtOp {
    Add(crate::extensions::Installed),
    Remove(String),
    Enable(String, bool),
}

#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub enum UserEvent {
    Ipc {
        source: Source,
        url: String,
        body: String,
    },
    TabTitle {
        tab: u64,
        title: String,
    },
    TabLoad {
        tab: u64,
        finished: bool,
        url: String,
    },
    TabNavigating {
        tab: u64,
        url: String,
    },
    TabNewWindow {
        tab: u64,
        url: String,
    },
    TabFullscreen {
        tab: u64,
        on: bool,
    },
    AdBlocked {
        tab: u64,
    },
    DownloadStarted {
        url: String,
        path: PathBuf,
        tab: u64,
    },
    DownloadFinished {
        url: String,
        path: Option<PathBuf>,
        ok: bool,
    },
    ExtensionDownloaded {
        tab: u64,
        call: u64,
        result: Result<crate::extensions::Installed, String>,
    },
    ExtensionDone {
        tab: u64,
        call: u64,
        op: ExtOp,
        result: Result<String, String>,
    },
    ImportDone {
        tab: u64,
        call: u64,
        result: Result<crate::import::Imported, String>,
    },
    Update {
        status: crate::updater::Status,
        done: bool,
    },
    OpenFromOs {
        urls: Vec<String>,
    },
    Voice(VoiceEvent),
}

#[derive(Debug)]
pub enum VoiceEvent {
    Progress {
        model: String,
        received: u64,
        total: Option<u64>,
    },
    Downloaded {
        result: Result<(), String>,
    },
    Transcribed {
        session: u64,
        result: Result<String, String>,
    },
    Finish,
    Typed {
        session: u64,
        outcome: String,
        text: String,
    },
}
