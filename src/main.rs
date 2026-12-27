#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adblock;
mod analytics;
mod api;
mod app;
mod bookmarks;
mod commands;
mod default_browser;
mod downloads;
mod events;
mod extensions;
mod history;
mod import;
mod instance;
mod net;
mod omnibox;
mod passwords;
mod platform;
mod popup;
mod protocol;
mod release_core;
mod search;
mod secure;
mod session;
mod settings;
mod signin;
mod storage;
mod tabs;
mod updater;
mod urls;
mod voice;
mod window;

use app::App;
use events::UserEvent;
use tao::{
    event::Event,
    event_loop::{ControlFlow, EventLoopBuilder},
};

fn main() {
    let flag = |f: &str| std::env::args().any(|a| a == f);
    if flag("--register-browser") {
        std::process::exit(if default_browser::register().is_ok() { 0 } else { 1 });
    }
    let request = instance::Request::from_command_line();
    if !flag("--wait-pid") && instance::forward(&request) {
        return;
    }
    let launch = updater::on_launch();
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let mut app = App::new(proxy.clone(), launch);
    app.launch_urls = request.urls();
    instance::listen(move |req| {
        let _ = proxy.send_event(UserEvent::OpenFromOs { urls: req.urls() });
    });
    if !app.start(&event_loop) {
        std::process::exit(1);
    }

    event_loop.run(move |event, target, control_flow| {
        match event {
            Event::UserEvent(UserEvent::Ipc { source, url, body }) => {
                commands::handle_ipc(&mut app, target, source, &url, &body)
            }
            Event::UserEvent(ev) => app.on_engine_event(ev, target),
            Event::WindowEvent { window_id, event, .. } => app.on_window_event(window_id, event, target),
            _ => {}
        }
        app.tick();
        if app.windows.is_empty() {
            app.shutdown();
            *control_flow = ControlFlow::Exit;
        } else {
            *control_flow = ControlFlow::WaitUntil(app.next_wake());
        }
    });
}
