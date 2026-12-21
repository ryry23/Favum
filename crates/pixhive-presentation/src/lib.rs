// ルート Entity（Viewer）のイベント購読・poll・描画の組み立てを一か所で見通すため1ファイルにまとめている。
// 各パネル・計算・色定数はサブモジュールへ分離済み。
mod sidebar;
mod tab_strip;
mod theme;
mod title_bar;
mod window;
use pixhive_domain::navigation::Step;
mod breadcrumb;
mod browser;
mod command_reset;
mod home;
mod icons;
mod image_cache;
mod image_pane;
mod keymap;
mod layout;
mod menus;
mod nav_item;
mod nav_tree;
mod perf;
mod seek_bar;
mod text;
mod volume;

use gpui::{prelude::*, *};
use image_cache::ImageCache;
pub use keymap::key_bindings;
pub use perf::install_sink as install_perf_sink;
use pixhive_application::{
    settings::{step_thumbnail_edge, thumbnail_pitch},
    viewing::{ViewerCommand, ViewerService},
};
use pixhive_domain::viewing::{Direction, DisplayMode};
use std::{sync::Arc, time::Instant};

type MediaFrame = ((u64, u64), Arc<gpui::RenderImage>);
pub struct Viewer {
    service: ViewerService,
    image_cache: Entity<ImageCache>,
    focus: FocusHandle,
    menu: Option<menus::Popup>,
    title_bar: Entity<title_bar::TitleBar>,
    sidebar: Entity<sidebar::Sidebar>,
    image_pane: Entity<image_pane::ImagePane>,
    submenu_open: bool,
    browser: Entity<browser::Browser>,
    home: Entity<home::HomeState>,
    seek: Entity<seek_bar::SeekBar>,
    volume: Entity<volume::VolumePopup>,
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
                v.image_pane.update(cx, |p, _| p.clear_animations(window));
            })
            .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let wake = cx.spawn(async move |view, cx| {
            while receiver.recv().await.is_ok() {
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
            browser,
            home: cx.new(|_| home::HomeState::default()),
            seek,
            volume,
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
        if self.cancel_seek(cx) {
            return;
        }
        if self.menu.take().is_some() {
            self.submenu_open = false;
            cx.notify();
        } else if window.is_fullscreen() {
            self.toggle_fullscreen(window, cx);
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
        let old = self.service.view_model().thumbnail_edge();
        if edge == old {
            return;
        }
        self.browser.update(cx, |b, _| {
            b.anchor_offset(thumbnail_pitch(old), thumbnail_pitch(edge))
        });
        self.command(ViewerCommand::SetThumbnailEdge(edge), cx);
    }
    fn step_thumbnails(&mut self, delta: i32, cx: &mut Context<Self>) {
        self.apply_thumbnail_edge(
            step_thumbnail_edge(self.service.view_model().thumbnail_edge(), delta),
            cx,
        );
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
            ViewerCommand::Next | ViewerCommand::OpenItem(_) => {
                self.image_pane
                    .update(cx, |p, _| p.set_direction(Direction::Next));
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
        if reset.tab_hover {
            self.title_bar.update(cx, |t, _| t.clear_tab_hover());
        }
        self.title_bar.update(cx, |t, _| t.clear_nav_hover());
        self.image_pane.update(cx, |p, _| p.reset_clicks());
        self.service.execute(command);
        self.menu = None;
        self.submenu_open = false;
        cx.notify();
    }
    fn media_image(
        &mut self,
        window: &mut Window,
        media: &pixhive_application::ports::MediaSnapshot,
        cx: &mut Context<Self>,
    ) -> Option<Arc<gpui::RenderImage>> {
        let frame = media.bgra.as_ref()?;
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
        let buffer = image::RgbaImage::from_raw(media.width, media.height, frame.as_ref().clone())?;
        let image = Arc::new(gpui::RenderImage::new(vec![image::Frame::new(buffer)]));
        if let Some(old) = self.image_pane.update(cx, |p, _| {
            p.replace_media_frame((media.generation.get(), media.frame_id), image.clone())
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
        self.release_view_for_list(cx);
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
        let sidebar_split = title_bar::split_width(width, self.sidebar.read(cx).width());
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

    fn bind_root_events(
        &self,
        root: Stateful<Div>,
        width: f32,
        height: f32,
        fullscreen: bool,
        frame: layout::Frame,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let layout::Frame { footer, shown, .. } = frame;
        let inside = move |p: Point<Pixels>| frame.contains_content(f32::from(p.x), f32::from(p.y));
        root.on_mouse_down(
            MouseButton::Navigate(NavigationDirection::Back),
            cx.listener(move |v, _, _, cx| {
                if !fullscreen && v.menu.is_none() {
                    v.command(ViewerCommand::Navigate(Step::Back), cx)
                }
            }),
        )
        .on_mouse_down(
            MouseButton::Navigate(NavigationDirection::Forward),
            cx.listener(move |v, _, _, cx| {
                if !fullscreen && v.menu.is_none() {
                    v.command(ViewerCommand::Navigate(Step::Forward), cx)
                }
            }),
        )
        .capture_any_mouse_down(
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                if event.button == MouseButton::Right && this.menu.is_some() {
                    this.menu = None;
                    this.submenu_open = false;
                    cx.notify();
                }
                if event.button == MouseButton::Middle
                    && inside(event.position)
                    && this.service.view_model().state().viewing
                    && !this.service.view_model().is_picking()
                {
                    cx.stop_propagation();
                    this.escape(window, cx);
                }
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                if inside(event.position)
                    && this.service.view_model().state().viewing
                    && !this.service.view_model().is_picking()
                {
                    this.hide_volume(cx);
                    this.clear_seek(cx);
                    this.menu = Some(menus::Popup::new(event.position));
                    this.submenu_open = false;
                    cx.notify();
                }
            }),
        )
        .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, window, cx| {
            this.handle_mouse_move(e, window, footer, shown, height, cx);
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseUpEvent, window, cx| {
                this.handle_mouse_up(e, window, footer, cx);
            }),
        )
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            this.handle_key_down(event, window, cx);
        }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                this.handle_left_down(event, window, frame, width, fullscreen, cx);
            }),
        )
        .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
            this.handle_scroll(event, frame, cx);
        }))
    }

    fn handle_mouse_move(
        &mut self,
        e: &MouseMoveEvent,
        window: &Window,
        footer: layout::FooterRect,
        shown: bool,
        height: f32,
        cx: &mut Context<Self>,
    ) {
        if self.title_bar.read(cx).is_dragging() {
            if e.pressed_button == Some(MouseButton::Left) {
                self.track_tab(e.position, window, false, cx);
            } else {
                self.title_bar.update(cx, |t, _| {
                    t.cancel_drag();
                });
                cx.notify();
            }
        }
        if self.sidebar.read(cx).is_resizing() {
            let still_resizing = e.pressed_button == Some(MouseButton::Left);
            let x = f32::from(e.position.x);
            if self
                .sidebar
                .update(cx, |s, _| s.drag_width(x, still_resizing))
            {
                cx.notify();
            }
        }
        if self
            .home
            .update(cx, |h, _| h.handle_mouse_move(f32::from(e.position.x)))
        {
            cx.notify();
        }
        if !self.media_pointer(e.position, footer, shown, cx) {
            self.track_seek_pointer(e.position, footer, height, cx);
        }
    }

    fn handle_mouse_up(
        &mut self,
        e: &MouseUpEvent,
        window: &Window,
        footer: layout::FooterRect,
        cx: &mut Context<Self>,
    ) {
        if self.volume.read(cx).is_dragging() {
            let m = self.controls(footer);
            let y = f32::from(e.position.y);
            let hover = m.in_popup(f32::from(e.position.x), y);
            self.volume.update(cx, |v, _| v.finish_drag(hover));
            self.command(ViewerCommand::SetVolume(m.volume_at(y)), cx);
            return;
        }
        self.sidebar.update(cx, |s, _| s.stop_resizing());
        if let Some(group) = self.home.update(cx, |h, _| h.handle_mouse_up()) {
            self.spawn_home_inertia(group, cx);
        }
        self.track_tab(e.position, window, true, cx);
        self.seek.update(cx, |s, _| {
            s.set_pointer(f32::from(e.position.x), f32::from(e.position.y))
        });
        self.finish_seek(footer, cx);
        let was_media_click = self.image_pane.update(cx, |p, _| p.take_media_click());
        if was_media_click {
            self.command(ViewerCommand::TogglePlayback, cx);
        }
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        if self.title_bar.update(cx, |t, _| t.cancel_drag()) {
            cx.notify();
            return;
        }
        let mods = event.keystroke.modifiers;
        let action = keymap::resolve_key(
            event.keystroke.key.as_str(),
            keymap::KeyMods {
                control: mods.control,
                alt: mods.alt,
                shift: mods.shift,
                platform: mods.platform,
                function: mods.function,
            },
            event.is_held,
            keymap::KeyContext {
                viewing: self.service.view_model().state().viewing,
                viewing_media: self.service.view_model().viewing_media(),
                fullscreen: window.is_fullscreen(),
                menu_open: self.menu.is_some(),
                picking: self.service.view_model().is_picking(),
                display_mode: self.service.view_model().display_mode(),
                tab_count: self.service.view_model().tab_count(),
                active_index: self.service.view_model().active_index(),
                list_selection: self.service.view_model().list_selection(),
                list_columns: self.browser.read(cx).columns(),
            },
        );
        match action {
            Some(keymap::KeyAction::Escape) => self.escape(window, cx),
            Some(keymap::KeyAction::ToggleFullscreen) => self.toggle_fullscreen(window, cx),
            Some(keymap::KeyAction::StepThumbnails(delta)) => self.step_thumbnails(delta, cx),
            Some(keymap::KeyAction::ApplyThumbnailEdge(edge)) => {
                self.apply_thumbnail_edge(edge, cx)
            }
            Some(keymap::KeyAction::Command {
                command,
                reveal_list,
            }) => {
                if reveal_list {
                    self.browser.update(cx, |b, _| b.set_reveal(true));
                }
                self.command(command, cx);
            }
            Some(keymap::KeyAction::RevealListOnly) => {
                self.browser.update(cx, |b, _| b.set_reveal(true));
            }
            None => {}
        }
    }

    fn handle_left_down(
        &mut self,
        event: &MouseDownEvent,
        window: &Window,
        frame: layout::Frame,
        width: f32,
        fullscreen: bool,
        cx: &mut Context<Self>,
    ) {
        if frame.shown && self.media_down(event.position, frame.footer, cx) {
            return;
        }
        if frame.shown && self.begin_seek(event.position, frame.footer, cx) {
            return;
        }
        let in_image = self.menu.is_none()
            && self.service.view_model().state().viewing
            && !self.service.view_model().is_picking()
            && frame.contains_content(f32::from(event.position.x), f32::from(event.position.y));
        let in_band = in_image
            && image_pane::in_maximize_band(
                f32::from(event.position.x) - frame.left,
                width - frame.left,
            );
        if self.service.view_model().viewing_media() && in_image && event.click_count == 1 {
            self.image_pane.update(cx, |p, _| p.set_media_click(true));
        }
        if self.service.view_model().viewing_media() && in_image && event.click_count == 2 {
            self.image_pane.update(cx, |p, _| p.set_media_click(false));
        }
        if !fullscreen
            && self.image_pane.update(cx, |p, _| {
                p.should_toggle_maximize(in_band, event.click_count)
            })
        {
            window::toggle_maximized(window);
        }
    }

    fn handle_scroll(&mut self, event: &ScrollEvent, frame: layout::Frame, cx: &mut Context<Self>) {
        if !frame.contains_content(f32::from(event.position.x), f32::from(event.position.y))
            || self.menu.is_some()
            || !self.service.view_model().state().viewing
            || self.service.view_model().is_picking()
            || event.modifiers != Modifiers::default()
        {
            return;
        }
        let (x, y, precise) = match event.delta {
            ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y), true),
            ScrollDelta::Lines(p) => (p.x, p.y, false),
        };
        if y == 0. || x.abs() > y.abs() {
            return;
        }
        if self.service.view_model().viewing_media() {
            let steps = self.volume.update(cx, |v, _| v.wheel_steps(y, precise));
            if steps == 0 {
                return;
            }
            let next =
                self.service.view_model().media().volume + steps as f32 * layout::VOLUME_STEP;
            self.reveal_volume(cx);
            self.command(ViewerCommand::SetVolume(next), cx);
            return;
        }
        let now = Instant::now();
        let should_step = self
            .image_pane
            .update(cx, |p, _| p.step_wheel(now, y, precise));
        if !should_step {
            return;
        }
        self.command(
            if y < 0. {
                ViewerCommand::Next
            } else {
                ViewerCommand::Previous
            },
            cx,
        );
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
            .bg(rgb(theme::BG_BLACK))
            .text_color(rgb(theme::TEXT_WHITE))
            .font_family("Meiryo")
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
            root = root.child(self.title_bar(window, cx));
        }
        if let Some(pos) = &self.menu {
            root = root.child(self.popup(pos, width, height, fullscreen, cx));
        }
        root
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height);
        let fullscreen = window.is_fullscreen();
        self.poll_and_sync(window, fullscreen, cx);
        let frame = self.frame_for(width, height, fullscreen, cx);
        self.assemble_root(window, width, height, fullscreen, frame, cx)
    }
}
