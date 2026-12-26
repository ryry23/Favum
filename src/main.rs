#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use favum_application as application;
use favum_infrastructure as infrastructure;
use favum_presentation as presentation;

use application::viewing::ViewerService;
use gpui::{prelude::*, *};
use infrastructure::{
    background::WorkerBackend,
    persistence::{FileSettingsStore, data_dir},
    window_state::{SavedWindow, WindowStateStore},
};
use std::sync::Arc;

fn restore_window_bounds(store: &WindowStateStore, cx: &App) -> WindowBounds {
    store
        .load()
        .and_then(|state| {
            let b = Bounds::new(
                point(px(state.x), px(state.y)),
                size(px(state.width), px(state.height)),
            );
            if !cx.displays().iter().any(|d| {
                d.visible_bounds()
                    .contains(&point(px(state.x + state.width / 2.), px(state.y + 18.)))
            }) {
                return None;
            }
            Some(if state.maximized {
                WindowBounds::Maximized(b)
            } else {
                WindowBounds::Windowed(b)
            })
        })
        .unwrap_or_else(|| WindowBounds::centered(None, size(px(1100.), px(720.)), cx))
}

fn save_window_bounds(store: &WindowStateStore, state: WindowBounds) {
    let b = state.get_bounds();
    let [x, y, width, height] =
        [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from);
    store.save(SavedWindow {
        x,
        y,
        width,
        height,
        maximized: matches!(state, WindowBounds::Maximized(_)),
    });
}

fn main() {
    #[cfg(debug_assertions)]
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        infrastructure::persistence::abort_settings_saves();
        #[cfg(not(debug_assertions))]
        {
            let dir = data_dir();
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("crash.log"), format!("{info}\n"));
        }
        #[cfg(debug_assertions)]
        default_hook(info);
    }));
    if infrastructure::perf::enabled() {
        presentation::install_perf_sink(Arc::new(|fields| {
            infrastructure::perf::write_line(|ts_ms| format!(r#"{{"ts_ms":{ts_ms:.3},{fields}}}"#));
        }));
    }
    gpui_platform::application().run(|cx: &mut App| {
        cx.bind_keys(presentation::key_bindings());
        let data = data_dir();
        if let Ok(raw) = std::fs::read_to_string(data.join("theme.cfg")) {
            presentation::install_theme(&raw);
        }
        let window_store = std::rc::Rc::new(WindowStateStore::new(data.join("window.ron")));
        let initial = restore_window_bounds(&window_store, cx);
        let saved = std::rc::Rc::new(std::cell::Cell::new(initial));
        let observed = saved.clone();
        let (sender, receiver) = async_channel::bounded(1);
        let backend = WorkerBackend::new(Arc::new(move || {
            let _ = sender.try_send(());
        }));
        let store = FileSettingsStore::new(data);
        let runner =
            favum_infrastructure::runtime::Runtime::new(Box::new(backend), Box::new(store.clone()));
        let service = ViewerService::new(Box::new(runner), Box::new(store));
        let options = WindowOptions {
            window_bounds: Some(initial),
            window_min_size: Some(size(px(360.), px(240.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Favum".into()),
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
            save_window_bounds(&window_store, saved.get());
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
