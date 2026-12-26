// ルート Entity（Viewer）のイベント購読・poll・描画の組み立てを一か所で見通すため1ファイルにまとめている。
// 各パネル・計算・色定数はサブモジュールへ分離済み。
#[cfg(test)]
mod alloc_counter;
mod sidebar;
mod tab_strip;
mod theme;
mod title_bar;
mod window;
use favum_domain::navigation::Step;
mod breadcrumb;
mod browser;
mod command_reset;
mod folder_card;
mod home;
mod icons;
mod image_cache;
mod image_pane;
mod input;
mod keymap;
mod layout;
mod licenses;
mod menus;
mod nav_item;
mod nav_tree;
mod perf;
mod seek_bar;
mod text;
mod ui;
mod volume;

use favum_application::{
    settings::{step_thumbnail_edge, thumbnail_pitch},
    viewing::{ViewerCommand, ViewerService},
};
use favum_domain::viewing::{Direction, DisplayMode};
use gpui::{prelude::*, *};
use image_cache::ImageCache;
pub use keymap::key_bindings;
pub use perf::install_sink as install_perf_sink;
use std::{sync::Arc, time::Instant};
pub use theme::install_theme;

type MediaFrame = ((u64, u64), Arc<gpui::RenderImage>);
const LIST_WAKE_COOLDOWN: std::time::Duration = std::time::Duration::from_millis(32);

fn list_wake_delay(
    viewing: bool,
    last_notify: Option<Instant>,
    now: Instant,
) -> Option<std::time::Duration> {
    if viewing {
        return None;
    }
    let elapsed = now.saturating_duration_since(last_notify?);
    LIST_WAKE_COOLDOWN
        .checked_sub(elapsed)
        .filter(|d| !d.is_zero())
}
pub struct Viewer {
    service: ViewerService,
    image_cache: Entity<ImageCache>,
    focus: FocusHandle,
    menu: Option<menus::Popup>,
    title_bar: Entity<title_bar::TitleBar>,
    sidebar: Entity<sidebar::Sidebar>,
    image_pane: Entity<image_pane::ImagePane>,
    submenu_open: bool,
    licenses_open: bool,
    browser: Entity<browser::Browser>,
    home: Entity<home::HomeState>,
    seek: Entity<seek_bar::SeekBar>,
    volume: Entity<volume::VolumePopup>,
    window_move_from: Option<(f32, f32)>,
    last_render_at: Option<Instant>,
    pending_open: Option<(std::path::PathBuf, Instant)>,
    _wake: Task<()>,
}

fn forward<E: EventEmitter<ViewerCommand> + 'static>(entity: &Entity<E>, cx: &mut Context<Viewer>) {
    cx.subscribe(entity, |viewer, _, command: &ViewerCommand, cx| {
        viewer.command(command.clone(), cx);
    })
    .detach();
}

impl Viewer {
    pub fn new(
        service: ViewerService,
        receiver: async_channel::Receiver<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        window
            .observe_release(&cx.entity(), cx, |v, window, cx| {
                v.title_bar.update(cx, |t, _| t.clear_preview(window));
                v.image_pane.update(cx, |p, _| {
                    p.clear_animations(window);
                    p.clear_media_frame(window);
                });
            })
            .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let wake = cx.spawn(async move |view, cx| {
            let mut last_notify: Option<Instant> = None;
            while receiver.recv().await.is_ok() {
                let viewing = view
                    .read_with(cx, |v, _| v.service.view_model().state().viewing)
                    .unwrap_or(true);
                if let Some(delay) = list_wake_delay(viewing, last_notify, Instant::now()) {
                    cx.background_executor().timer(delay).await;
                    while receiver.try_recv().is_ok() {}
                }
                last_notify = Some(Instant::now());
                if view.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        let title_bar = cx.new(|_| title_bar::TitleBar::default());
        forward(&title_bar, cx);
        let sidebar = cx.new(|_| sidebar::Sidebar::default());
        forward(&sidebar, cx);
        let image_pane = cx.new(|_| image_pane::ImagePane::default());
        forward(&image_pane, cx);
        let browser = cx.new(|_| browser::Browser::default());
        forward(&browser, cx);
        let seek = cx.new(|_| seek_bar::SeekBar::default());
        forward(&seek, cx);
        let volume = cx.new(|_| volume::VolumePopup::default());
        forward(&volume, cx);
        Self {
            service,
            image_cache: cx.new(|_| ImageCache::default()),
            focus,
            menu: None,
            title_bar,
            sidebar,
            image_pane,
            submenu_open: false,
            licenses_open: false,
            browser,
            home: cx.new(|_| home::HomeState::default()),
            seek,
            volume,
            window_move_from: None,
            last_render_at: None,
            pending_open: None,
            _wake: wake,
        }
    }

    fn toggle_fullscreen(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.title_bar.update(cx, |t, _| t.clear_hover());
        self.sidebar.update(cx, |s, _| s.stop_resizing());
        self.image_pane.update(cx, |p, _| p.reset_clicks());
        self.hide_volume(cx);
        self.clear_seek(cx);
        window.toggle_fullscreen();
        cx.notify();
    }
    fn escape(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.licenses_open {
            self.licenses_open = false;
            cx.notify();
            return;
        }
        if self.cancel_seek(cx) {
            return;
        }
        if self.menu.take().is_some() {
            self.submenu_open = false;
            cx.notify();
        } else if window.is_fullscreen() {
            self.toggle_fullscreen(window, cx);
        } else if self.service.view_model().error().is_some() {
            self.command(ViewerCommand::DismissError, cx);
        } else if self.service.view_model().state().viewing {
            self.command(ViewerCommand::ShowList, cx);
        }
    }

    fn control_only(mods: Modifiers) -> bool {
        mods.control && !mods.alt && !mods.shift && !mods.platform && !mods.function
    }
    fn apply_thumbnail_edge(&mut self, edge: u32, cx: &mut Context<Self>) {
        if self.service.view_model().state().viewing
            || self.service.view_model().is_picking()
            || self.menu.is_some()
        {
            return;
        }
        let is_list = self.service.view_model().list_view_style()
            == favum_domain::viewing::ListViewStyle::List;
        if is_list {
            let old = self.service.view_model().list_row_edge();
            if edge == old {
                return;
            }
            let (_, _, old_pitch) = browser::list_row::row_metrics(old);
            let (_, _, new_pitch) = browser::list_row::row_metrics(edge);
            self.browser
                .update(cx, |b, _| b.anchor_offset(old_pitch, new_pitch));
            self.command(ViewerCommand::SetListRowEdge(edge), cx);
        } else {
            let old = self.service.view_model().thumbnail_edge();
            if edge == old {
                return;
            }
            self.browser.update(cx, |b, _| {
                b.anchor_offset(thumbnail_pitch(old), thumbnail_pitch(edge))
            });
            self.command(ViewerCommand::SetThumbnailEdge(edge), cx);
        }
    }
    fn step_thumbnails(&mut self, delta: i32, cx: &mut Context<Self>) {
        let current = if self.service.view_model().list_view_style()
            == favum_domain::viewing::ListViewStyle::List
        {
            self.service.view_model().list_row_edge()
        } else {
            self.service.view_model().thumbnail_edge()
        };
        self.apply_thumbnail_edge(step_thumbnail_edge(current, delta), cx);
    }
    /// `Some` consumes the scroll so the list does not move. `None` leaves it alone.
    fn thumbnail_wheel_steps(
        &mut self,
        event: &ScrollEvent,
        cx: &mut Context<Self>,
    ) -> Option<i32> {
        if !Self::control_only(event.modifiers) || self.service.view_model().state().viewing {
            return None;
        }
        let (x, y, precise) = match event.delta {
            ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y), true),
            ScrollDelta::Lines(p) => (p.x, p.y, false),
        };
        if y == 0. || x.abs() > y.abs() {
            return Some(0);
        }
        Some(
            self.browser
                .update(cx, |b, _| b.thumbnail_wheel_steps(y, precise)),
        )
    }
    fn command(&mut self, command: ViewerCommand, cx: &mut Context<Self>) {
        if !self.service.allows(&command) {
            return;
        }
        self.title_bar.update(cx, |t, _| {
            t.cancel_drag();
        });
        match command {
            ViewerCommand::Previous => {
                self.image_pane
                    .update(cx, |p, _| p.set_direction(Direction::Previous));
            }
            ViewerCommand::Next => {
                self.image_pane
                    .update(cx, |p, _| p.set_direction(Direction::Next));
            }
            ViewerCommand::OpenItem(index) => {
                self.image_pane
                    .update(cx, |p, _| p.set_direction(Direction::Next));
                if perf::enabled()
                    && let Some(path) = self
                        .service
                        .view_model()
                        .current_contents()
                        .and_then(|c| c.path_at(index).map(std::path::Path::to_path_buf))
                {
                    let escaped = perf::json_escape(&path.to_string_lossy());
                    perf::write_fields(|| {
                        format!(r#""kind":"open_item","index":{index},"path":"{escaped}""#)
                    });
                    self.pending_open = Some((path, Instant::now()));
                }
            }
            ViewerCommand::Seek(index) => {
                let current = self.service.view_model().state().selected.unwrap_or(0);
                let dir = if index >= current {
                    Direction::Next
                } else {
                    Direction::Previous
                };
                self.image_pane.update(cx, |p, _| p.set_direction(dir));
            }
            _ => {}
        }
        let reset = command_reset::reset_for(&command);
        if reset.seek {
            self.clear_seek(cx);
        }
        if reset.volume {
            self.hide_volume(cx);
        }
        if reset.tab_hover && self.title_bar.read(cx).hover_tab.is_some() {
            self.title_bar.update(cx, |t, _| t.clear_tab_hover());
        }
        if self.title_bar.read(cx).hover_nav.is_some() {
            self.title_bar.update(cx, |t, _| t.clear_nav_hover());
        }
        if reset.clicks {
            self.image_pane.update(cx, |p, _| p.reset_clicks());
        }
        let before_count = self.service.view_model().tab_count();
        let before_active = self.service.view_model().active_index();
        let moved = match &command {
            ViewerCommand::MoveTab(from, to) => Some((*from, *to)),
            _ => None,
        };
        let closed = match &command {
            ViewerCommand::CloseTab(index) => Some(*index),
            _ => None,
        };
        self.service.execute(command);
        if let Some((from, to)) = moved {
            self.title_bar.update(cx, |t, _| t.on_tab_moved(from, to));
        }
        if let Some(index) = closed {
            self.title_bar.update(cx, |t, _| t.on_tab_closed(index));
        }
        if let Some(index) = tab_strip::added_tab_index(
            before_count,
            before_active,
            self.service.view_model().tab_count(),
            self.service.view_model().active_index(),
            self.service.view_model().last_opened_tab(),
        ) {
            let seq = self.title_bar.update(cx, |t, _| t.start_highlight(index));
            cx.spawn(async move |view, cx| {
                cx.background_executor()
                    .timer(tab_strip::TAB_HIGHLIGHT)
                    .await;
                view.update(cx, |v, cx| {
                    v.title_bar.update(cx, |t, _| t.clear_highlight_if_seq(seq));
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        self.menu = None;
        self.submenu_open = false;
        cx.notify();
    }
    fn media_image(
        &mut self,
        window: &mut Window,
        media: &favum_application::ports::MediaSnapshot,
        cx: &mut Context<Self>,
    ) -> Option<Arc<gpui::RenderImage>> {
        if media.width == 0 || media.height == 0 {
            return None;
        }
        if let Some(image) = self
            .image_pane
            .read(cx)
            .cached_media_frame(media.generation.get(), media.frame_id)
        {
            return Some(image);
        }
        let frame = self.service.take_media_frame()?;
        let bytes = Arc::try_unwrap(frame).unwrap_or_else(|arc| (*arc).clone());
        let image = ui::render_image(media.width as usize, media.height as usize, bytes)?;
        let ratio = if media.height > 0 {
            media.width as f32 / media.height as f32
        } else {
            1.
        };
        if let Some(old) = self.image_pane.update(cx, |p, _| {
            p.replace_media_frame(
                (media.generation.get(), media.frame_id),
                ratio,
                image.clone(),
            )
        }) {
            let _ = window.drop_image(old);
        }
        Some(image)
    }
}

impl Viewer {
    fn poll_and_sync(&mut self, window: &mut Window, fullscreen: bool, cx: &mut Context<Self>) {
        let start = perf::enabled().then(Instant::now);
        let results = self.service.poll();
        let after_poll = start.map(|_| Instant::now());
        let results_len = results.len();
        self.image_cache
            .update(cx, |cache, _| cache.accept(results));
        let after_accept = start.map(|_| Instant::now());
        self.sync_tab_preview(window, fullscreen, cx);
        let tab_count = self.service.view_model().tab_count();
        self.title_bar
            .update(cx, |t, _| t.sync_highlight(tab_count));
        self.release_view_for_list(window, cx);
        if let (Some(start), Some(after_poll), Some(after_accept)) =
            (start, after_poll, after_accept)
        {
            let total_ms = perf::ms(start.elapsed());
            if total_ms >= 4.0 {
                let poll_ms = perf::ms(after_poll.duration_since(start));
                let accept_ms = perf::ms(after_accept.duration_since(after_poll));
                let sync_ms = perf::ms(
                    start
                        .elapsed()
                        .saturating_sub(after_accept.duration_since(start)),
                );
                let spike = total_ms >= 16.6;
                perf::write_fields(|| {
                    format!(
                        r#""kind":"ui_poll_sync","total_ms":{total_ms:.3},"poll_ms":{poll_ms:.3},"accept_ms":{accept_ms:.3},"sync_ms":{sync_ms:.3},"images":{results_len},"spike":{spike}"#
                    )
                });
            }
        }
    }

    fn frame_for(
        &self,
        width: f32,
        height: f32,
        fullscreen: bool,
        cx: &Context<Self>,
    ) -> layout::Frame {
        let sidebar_split = self.sidebar_split(width, cx);
        let footer_shown = self.footer_available()
            && (!fullscreen
                || self.seek.read(cx).is_revealed()
                || self.seek.read(cx).is_dragging()
                || self.volume_visible(cx));
        layout::compute_frame(
            width,
            height,
            title_bar::HEIGHT,
            sidebar_split,
            fullscreen,
            footer_shown,
        )
    }

    fn assemble_root(
        &mut self,
        window: &mut Window,
        width: f32,
        height: f32,
        fullscreen: bool,
        frame: layout::Frame,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let list = (!fullscreen).then(|| self.browse(width, height, window, cx));
        let root = div()
            .id("viewer")
            .track_focus(&self.focus)
            .size_full()
            .bg(rgb(theme::bg_black()))
            .text_color(rgb(theme::text_white()))
            .font_family(theme::FONT_UI)
            .relative();
        let mut root = self.bind_root_events(root, width, height, fullscreen, frame, cx);
        let placement = image_pane::Placement {
            left: frame.left,
            top: frame.top,
            width,
            height: frame.bottom,
        };
        root = self.attach_images(root, window, placement, cx);
        if frame.shown {
            root = self.attach_seek_bar(root, frame.footer, window.scale_factor(), cx);
        }
        if frame.shown && self.service.view_model().viewing_media() {
            root = self.attach_controls(root, frame.footer, cx);
        }
        if let Some(list) = list {
            root = root.child(list);
        }
        if !fullscreen {
            root = root.child(title_bar::title_bar(self, window, cx));
        }
        if let Some(pos) = &self.menu {
            root = root.child(menus::popup(
                &self.service,
                self.submenu_open,
                pos,
                width,
                height,
                fullscreen,
                cx,
            ));
        }
        if self.licenses_open {
            root = root.child(licenses::modal(width, height, cx));
        }
        root
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let render_start = perf::enabled().then(Instant::now);
        let frame_gap_ms = render_start.and_then(|now| {
            let gap = self
                .last_render_at
                .map(|prev| perf::ms(now.saturating_duration_since(prev)));
            self.last_render_at = Some(now);
            gap
        });
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height);
        let fullscreen = window.is_fullscreen();
        self.poll_and_sync(window, fullscreen, cx);
        let frame = self.frame_for(width, height, fullscreen, cx);
        let root = self.assemble_root(window, width, height, fullscreen, frame, cx);
        if let Some(start) = render_start {
            let render_ms = perf::ms(start.elapsed());
            let gap = frame_gap_ms.unwrap_or(0.0);
            let viewing = self.service.view_model().state().viewing;
            let scrolling = self.browser.read(cx).scroll_active();
            if render_ms >= 4.0 || ((viewing || scrolling) && (20.0..=500.0).contains(&gap)) {
                let spike = render_ms >= 16.6 || gap >= 25.0;
                perf::write_fields(|| {
                    format!(
                        r#""kind":"ui_frame","render_ms":{render_ms:.3},"frame_gap_ms":{gap:.3},"viewing":{viewing},"scrolling":{scrolling},"spike":{spike}"#
                    )
                });
            }
        }
        root
    }
}

#[cfg(test)]
mod wake_tests {
    use super::{LIST_WAKE_COOLDOWN, list_wake_delay};
    use std::time::{Duration, Instant};

    #[test]
    fn list_wake_throttles_bursts_without_delaying_first_or_viewing() {
        let t0 = Instant::now();
        assert_eq!(list_wake_delay(false, None, t0), None);
        assert_eq!(
            list_wake_delay(false, Some(t0), t0 + Duration::from_millis(10)),
            Some(LIST_WAKE_COOLDOWN - Duration::from_millis(10))
        );
        assert_eq!(
            list_wake_delay(false, Some(t0), t0 + LIST_WAKE_COOLDOWN),
            None
        );
        assert_eq!(
            list_wake_delay(true, Some(t0), t0 + Duration::from_millis(1)),
            None
        );
    }
}
