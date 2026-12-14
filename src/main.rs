#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod application;
mod domain;
mod infrastructure;
mod presentation;

use application::viewing::{ViewerCommand, ViewerService};
use gpui::{prelude::*, *};
use infrastructure::{
    background::WorkerBackend,
    persistence::{FileSettingsStore, data_dir},
};
use std::sync::Arc;

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let data = data_dir();
        let file = data.join("window.ron");
        let initial = std::fs::read_to_string(&file)
            .ok()
            .and_then(|s| ron::from_str::<([f32; 4], bool)>(&s).ok())
            .and_then(|([x, y, w, h], max)| {
                if ![x, y, w, h].iter().all(|n| n.is_finite())
                    || !(360.0..=32768.).contains(&w)
                    || !(240.0..=32768.).contains(&h)
                {
                    return None;
                }
                let b = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
                if !cx
                    .displays()
                    .iter()
                    .any(|d| d.bounds().contains(&point(px(x + w / 2.), px(y + 14.))))
                {
                    return None;
                }
                Some(if max {
                    WindowBounds::Maximized(b)
                } else {
                    WindowBounds::Windowed(b)
                })
            })
            .unwrap_or_else(|| WindowBounds::centered(None, size(px(1100.), px(720.)), cx));
        let saved = std::rc::Rc::new(std::cell::Cell::new(initial));
        let observed = saved.clone();
        let (sender, receiver) = async_channel::bounded(1);
        let backend = WorkerBackend::new(Arc::new(move || {
            let _ = sender.try_send(());
        }));
        let mut service =
            ViewerService::new(Box::new(backend), Box::new(FileSettingsStore::new(data)));
        if let Some(path) = std::env::args_os().nth(1) {
            service.execute(ViewerCommand::ExternalFolder(path.into()));
        }
        let options = WindowOptions {
            window_bounds: Some(initial),
            window_min_size: Some(size(px(360.), px(240.))),
            titlebar: Some(TitlebarOptions {
                title: Some("PixHive".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        cx.open_window(options, |window, cx| {
            cx.new(|cx| {
                cx.observe_window_bounds(window, move |_, window, cx| {
                    if window.is_fullscreen() {
                        return;
                    }
                    let b = window.window_bounds();
                    if b.get_bounds().size.width >= px(360.)
                        && b.get_bounds().size.height >= px(240.)
                    {
                        observed.set(b);
                    }
                    cx.notify();
                })
                .detach();
                presentation::Viewer::new(service, receiver, window, cx)
            })
        })
        .detach_and_log_err(cx);
        cx.on_window_closed(move |cx, _| {
            let state = saved.get();
            let b = state.get_bounds();
            let coords = [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from);
            if let Ok(s) = ron::to_string(&(coords, matches!(state, WindowBounds::Maximized(_)))) {
                let _ = std::fs::create_dir_all(file.parent().unwrap());
                let _ = std::fs::write(&file, s);
            }
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
