mod sidebar;
mod theme;
mod title_bar;
mod window;
use pixhive_domain::navigation::Step;
mod browser;
mod home;
mod image_cache;
mod image_pane;
mod keymap;
mod layout;
mod menus;
mod seek_bar;
mod text;
mod volume;

use gpui::{prelude::*, *};
use image_cache::ImageCache;
pub use keymap::key_bindings;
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

impl Viewer {
    pub fn new(
        service: ViewerService,
        receiver: async_channel::Receiver<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        window
            .observe_release(&cx.entity(), cx, |v, window, cx| {
                v.title_bar.update(cx, |t, _| t.preview.clear(window));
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
        cx.subscribe(&title_bar, |viewer, _, command: &ViewerCommand, cx| {
            viewer.command(command.clone(), cx);
        })
        .detach();
        let sidebar = cx.new(|_| sidebar::Sidebar::default());
        cx.subscribe(&sidebar, |viewer, _, command: &ViewerCommand, cx| {
            viewer.command(command.clone(), cx);
        })
        .detach();
        let image_pane = cx.new(|_| image_pane::ImagePane::default());
        cx.subscribe(&image_pane, |viewer, _, command: &ViewerCommand, cx| {
            viewer.command(command.clone(), cx);
        })
        .detach();
        let browser = cx.new(|_| browser::Browser::default());
        cx.subscribe(&browser, |viewer, _, command: &ViewerCommand, cx| {
            viewer.command(command.clone(), cx);
        })
        .detach();
        let seek = cx.new(|_| seek_bar::SeekBar::default());
        cx.subscribe(&seek, |viewer, _, command: &ViewerCommand, cx| {
            viewer.command(command.clone(), cx);
        })
        .detach();
        let volume = cx.new(|_| volume::VolumePopup::default());
        cx.subscribe(&volume, |viewer, _, command: &ViewerCommand, cx| {
            viewer.command(command.clone(), cx);
        })
        .detach();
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
        self.title_bar.update(cx, |t, _| {
            t.hover_nav = None;
            t.hover_tab = None;
            t.tip_at = None;
        });
        self.sidebar.update(cx, |s, _| s.resizing = false);
        self.image_pane
            .update(cx, |p, _| p.clicks = Default::default());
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
            b.offset = layout::anchored_offset(
                b.offset,
                b.columns,
                thumbnail_pitch(old),
                thumbnail_pitch(edge),
                b.list_width,
            );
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
        Some(self.browser.update(cx, |b, _| {
            layout::thumbnail_scroll_steps(&mut b.thumbnail_wheel, y, precise)
        }))
    }
    fn command(&mut self, command: ViewerCommand, cx: &mut Context<Self>) {
        if self.service.view_model().is_picking() {
            return;
        }
        self.title_bar.update(cx, |t, _| t.drag = None);
        match command {
            ViewerCommand::Previous => {
                self.image_pane
                    .update(cx, |p, _| p.direction = Direction::Previous);
            }
            ViewerCommand::Next | ViewerCommand::OpenItem(_) => {
                self.image_pane
                    .update(cx, |p, _| p.direction = Direction::Next);
            }
            ViewerCommand::Seek(index) => {
                let current = self.service.view_model().state().selected.unwrap_or(0);
                let dir = if index >= current {
                    Direction::Next
                } else {
                    Direction::Previous
                };
                self.image_pane.update(cx, |p, _| p.direction = dir);
            }
            _ => {}
        }
        if !matches!(
            command,
            ViewerCommand::Seek(_)
                | ViewerCommand::SeekMedia(_)
                | ViewerCommand::SetVolume(_)
                | ViewerCommand::ToggleMute
                | ViewerCommand::TogglePlayback
        ) {
            self.clear_seek(cx);
        }
        if !matches!(
            command,
            ViewerCommand::SetVolume(_) | ViewerCommand::ToggleMute | ViewerCommand::TogglePlayback
        ) {
            self.hide_volume(cx);
        }
        if matches!(
            command,
            ViewerCommand::MoveTab(..)
                | ViewerCommand::SelectTab(_)
                | ViewerCommand::BackgroundItem(_)
                | ViewerCommand::BackgroundFolder(_)
                | ViewerCommand::BackgroundFavorite(_)
                | ViewerCommand::BackgroundOpened(_)
                | ViewerCommand::OpenRoot(_)
                | ViewerCommand::OpenRecent(_)
                | ViewerCommand::OpenFavoritesIndex
                | ViewerCommand::OpenOpenedIndex
                | ViewerCommand::NewHomeTab
                | ViewerCommand::CloseTab(_)
                | ViewerCommand::ShowList
                | ViewerCommand::OpenItem(_)
        ) {
            self.title_bar.update(cx, |t, _| {
                t.hover_tab = None;
                t.tip_at = None;
            });
        }
        self.title_bar.update(cx, |t, _| t.hover_nav = None);
        self.image_pane
            .update(cx, |p, _| p.clicks = Default::default());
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
        if self
            .image_pane
            .read(cx)
            .media_frame
            .as_ref()
            .is_some_and(|(id, _)| *id == (media.generation.get(), media.frame_id))
        {
            return self
                .image_pane
                .read(cx)
                .media_frame
                .as_ref()
                .map(|(_, image)| image.clone());
        }
        if let Some((_, old)) = self.image_pane.update(cx, |p, _| p.media_frame.take()) {
            let _ = window.drop_image(old);
        }
        let buffer = image::RgbaImage::from_raw(media.width, media.height, frame.as_ref().clone())?;
        let image = Arc::new(gpui::RenderImage::new(vec![image::Frame::new(buffer)]));
        self.image_pane.update(cx, |p, _| {
            p.media_frame = Some(((media.generation.get(), media.frame_id), image.clone()));
        });
        Some(image)
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let results = self.service.poll();
        self.image_cache
            .update(cx, |cache, _| cache.accept(results));
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height);
        let fullscreen = window.is_fullscreen();
        self.sync_tab_preview(window, fullscreen, cx);
        let top = if fullscreen { 0. } else { title_bar::HEIGHT };
        let left = if !fullscreen {
            title_bar::split_width(width, self.sidebar.read(cx).width) + 5.
        } else {
            0.
        };
        let footer = layout::footer_rect(left, width, height, fullscreen);
        let shown = self.footer_available()
            && (!fullscreen
                || self.seek.read(cx).revealed
                || self.seek.read(cx).drag
                || self.volume_visible(cx));
        let bottom = layout::content_bottom(height, fullscreen, shown).max(top);
        let inside = move |p: Point<Pixels>| p.y >= px(top) && p.x >= px(left);
        self.release_view_for_list(cx);
        let list = if !fullscreen {
            Some(self.browse(width, height, window, cx))
        } else {
            None
        };
        let mut root = div()
            .id("viewer")
            .track_focus(&self.focus)
            .size_full()
            .bg(rgb(0x000000))
            .text_color(rgb(0xffffff))
            .font_family("Meiryo")
            .relative()
            .on_mouse_down(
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
                if this.title_bar.read(cx).drag.is_some() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.track_tab(e.position, window, false, cx);
                    } else {
                        this.title_bar.update(cx, |t, _| t.drag = None);
                        cx.notify();
                    }
                }
                if this.sidebar.read(cx).resizing {
                    let still_resizing = e.pressed_button == Some(MouseButton::Left);
                    let x = f32::from(e.position.x);
                    this.sidebar.update(cx, |s, _| {
                        s.resizing = still_resizing;
                        if still_resizing {
                            s.width = x;
                        }
                    });
                    if still_resizing {
                        cx.notify();
                    }
                }
                if this
                    .home
                    .update(cx, |h, _| h.handle_mouse_move(f32::from(e.position.x)))
                {
                    cx.notify();
                }
                if !this.media_pointer(e.position, footer, shown, cx) {
                    this.track_seek_pointer(e.position, footer, height, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseUpEvent, window, cx| {
                    if this.volume.read(cx).drag {
                        let m = this.controls(footer);
                        let y = f32::from(e.position.y);
                        let hover = m.in_popup(f32::from(e.position.x), y);
                        this.volume.update(cx, |v, _| {
                            v.drag = false;
                            v.hover = hover;
                        });
                        this.command(ViewerCommand::SetVolume(m.volume_at(y)), cx);
                        return;
                    }
                    this.sidebar.update(cx, |s, _| s.resizing = false);
                    if let Some(group) = this.home.update(cx, |h, _| h.handle_mouse_up()) {
                        this.spawn_home_inertia(group, cx);
                    }
                    this.track_tab(e.position, window, true, cx);
                    this.seek.update(cx, |s, _| {
                        s.x = f32::from(e.position.x);
                        s.y = f32::from(e.position.y);
                    });
                    this.finish_seek(footer, cx);
                    let was_media_click = this
                        .image_pane
                        .update(cx, |p, _| std::mem::replace(&mut p.media_click, false));
                    if was_media_click {
                        this.command(ViewerCommand::TogglePlayback, cx);
                    }
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.title_bar.update(cx, |t, _| t.drag.take().is_some()) {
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
                        viewing: this.service.view_model().state().viewing,
                        viewing_media: this.service.view_model().viewing_media(),
                        fullscreen: window.is_fullscreen(),
                        menu_open: this.menu.is_some(),
                        picking: this.service.view_model().is_picking(),
                        display_mode: this.service.view_model().display_mode(),
                        tab_count: this.service.view_model().tab_count(),
                        active_index: this.service.view_model().active_index(),
                        list_selection: this.service.view_model().list_selection(),
                        list_columns: this.browser.read(cx).columns,
                    },
                );
                match action {
                    Some(keymap::KeyAction::Escape) => this.escape(window, cx),
                    Some(keymap::KeyAction::ToggleFullscreen) => this.toggle_fullscreen(window, cx),
                    Some(keymap::KeyAction::StepThumbnails(delta)) => {
                        this.step_thumbnails(delta, cx)
                    }
                    Some(keymap::KeyAction::ApplyThumbnailEdge(edge)) => {
                        this.apply_thumbnail_edge(edge, cx)
                    }
                    Some(keymap::KeyAction::Command {
                        command,
                        reveal_list,
                    }) => {
                        if reveal_list {
                            this.browser.update(cx, |b, _| b.reveal = true);
                        }
                        this.command(command, cx);
                    }
                    Some(keymap::KeyAction::RevealListOnly) => {
                        this.browser.update(cx, |b, _| b.reveal = true);
                    }
                    None => {}
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if shown && this.media_down(event.position, footer, cx) {
                        return;
                    }
                    if shown && this.begin_seek(event.position, footer, cx) {
                        return;
                    }
                    let in_image = this.menu.is_none()
                        && this.service.view_model().state().viewing
                        && !this.service.view_model().is_picking()
                        && inside(event.position);
                    let in_band = in_image
                        && image_pane::in_maximize_band(
                            f32::from(event.position.x) - left,
                            width - left,
                        );
                    if this.service.view_model().viewing_media()
                        && in_image
                        && event.click_count == 1
                    {
                        this.image_pane.update(cx, |p, _| p.media_click = true);
                    }
                    if this.service.view_model().viewing_media()
                        && in_image
                        && event.click_count == 2
                    {
                        this.image_pane.update(cx, |p, _| p.media_click = false);
                    }
                    if !fullscreen
                        && this.image_pane.update(cx, |p, _| {
                            p.clicks.should_toggle(in_band, event.click_count)
                        })
                    {
                        window::toggle_maximized(window);
                    }
                }),
            )
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                if !inside(event.position)
                    || this.menu.is_some()
                    || !this.service.view_model().state().viewing
                    || this.service.view_model().is_picking()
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
                if this.service.view_model().viewing_media() {
                    let steps = this.volume.update(cx, |v, _| {
                        layout::thumbnail_scroll_steps(&mut v.wheel, y, precise)
                    });
                    if steps == 0 {
                        return;
                    }
                    let next = this.service.view_model().media().volume
                        + steps as f32 * layout::VOLUME_STEP;
                    this.reveal_volume(cx);
                    this.command(ViewerCommand::SetVolume(next), cx);
                    return;
                }
                let now = Instant::now();
                let should_step = this.image_pane.update(cx, |p, _| {
                    if p.wheel_input
                        .is_none_or(|t| now.duration_since(t).as_millis() > 250)
                        || p.wheel_sum.signum() != y.signum()
                    {
                        p.wheel_sum = 0.;
                    }
                    p.wheel_input = Some(now);
                    if p.wheel_step
                        .is_some_and(|t| now.duration_since(t).as_millis() < 180)
                    {
                        p.wheel_sum = 0.;
                        return false;
                    }
                    p.wheel_sum += y;
                    if precise && p.wheel_sum.abs() < 40. {
                        return false;
                    }
                    p.wheel_sum = 0.;
                    p.wheel_step = Some(now);
                    true
                });
                if !should_step {
                    return;
                }
                this.command(
                    if y < 0. {
                        ViewerCommand::Next
                    } else {
                        ViewerCommand::Previous
                    },
                    cx,
                );
            }));
        root = self.attach_images(root, window, left, top, width, bottom, cx);
        if shown {
            root = self.attach_seek_bar(root, footer, window.scale_factor(), cx);
        }
        if shown && self.service.view_model().viewing_media() {
            root = self.attach_controls(root, footer, cx);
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
