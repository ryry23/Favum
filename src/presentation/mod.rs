mod sidebar;
mod theme;
mod title_bar;
mod window;
use crate::domain::navigation::Step;
mod browser;
mod image_cache;
mod image_pane;
mod layout;
mod menus;
mod seek_bar;
mod volume;

use crate::{
    application::{
        settings::{THUMBNAIL_EDGE, step_thumbnail_edge, thumbnail_pitch},
        viewing::{ViewerCommand, ViewerService},
    },
    domain::viewing::{Direction, DisplayMode},
};
use gpui::{prelude::*, *};
use image_cache::ImageCache;
use std::{sync::Arc, time::Instant};

type MediaFrame = ((u64, u64), Arc<gpui::RenderImage>);
pub(crate) struct Viewer {
    service: ViewerService,
    image_cache: ImageCache,
    focus: FocusHandle,
    menu: Option<menus::Popup>,
    tab_drag: Option<title_bar::TabDrag>,
    hover_tab: Option<usize>,
    tab_preview: title_bar::TabPreview,
    tab_tip_at: Option<Instant>,
    hover_favorite: Option<(crate::application::viewing::NavGroup, std::path::PathBuf)>,
    hover_nav: Option<usize>,
    image_clicks: window::ImageClicks,
    submenu_open: bool,
    browser: browser::Browser,
    navigation_width: f32,
    resizing_navigation: bool,
    direction: Direction,
    wheel_step: Option<Instant>,
    wheel_input: Option<Instant>,
    wheel_sum: f32,
    thumbnail_wheel: f32,
    seek: seek_bar::SeekBar,
    media_frame: Option<MediaFrame>,
    media_click: bool,
    volume_shown: Option<Instant>,
    volume_hide: u64,
    volume_wheel: f32,
    volume_hover: bool,
    volume_drag: bool,
    control_hover: Option<layout::Control>,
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
            .observe_release(&cx.entity(), cx, |v, window, _| v.tab_preview.clear(window))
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
        Self {
            service,
            image_cache: ImageCache::default(),
            focus,
            menu: None,
            tab_drag: None,
            hover_tab: None,
            tab_preview: Default::default(),
            tab_tip_at: None,
            hover_favorite: None,
            hover_nav: None,
            image_clicks: Default::default(),
            submenu_open: false,
            browser: Default::default(),
            navigation_width: 220.,
            resizing_navigation: false,
            direction: Direction::Next,
            wheel_step: None,
            wheel_input: None,
            wheel_sum: 0.,
            thumbnail_wheel: 0.,
            seek: seek_bar::SeekBar::default(),
            media_frame: None,
            media_click: false,
            volume_shown: None,
            volume_hide: 0,
            volume_wheel: 0.,
            volume_hover: false,
            volume_drag: false,
            control_hover: None,
            _wake: wake,
        }
    }

    fn toggle_fullscreen(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.hover_nav = None;
        self.hover_tab = None;
        self.tab_tip_at = None;
        self.resizing_navigation = false;
        self.image_clicks = Default::default();
        self.hide_volume();
        self.clear_seek();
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
        } else if self.service.state().viewing {
            self.command(ViewerCommand::ShowList, cx);
        }
    }

    fn control_only(mods: Modifiers) -> bool {
        mods.control && !mods.alt && !mods.shift && !mods.platform && !mods.function
    }
    fn apply_thumbnail_edge(&mut self, edge: u32, cx: &mut Context<Self>) {
        if self.service.state().viewing || self.service.is_picking() || self.menu.is_some() {
            return;
        }
        let old = self.service.thumbnail_edge();
        if edge == old {
            return;
        }
        self.browser.offset = layout::anchored_offset(
            self.browser.offset,
            self.browser.columns,
            thumbnail_pitch(old),
            thumbnail_pitch(edge),
            self.browser.list_width,
        );
        self.command(ViewerCommand::SetThumbnailEdge(edge), cx);
    }
    fn step_thumbnails(&mut self, delta: i32, cx: &mut Context<Self>) {
        self.apply_thumbnail_edge(
            step_thumbnail_edge(self.service.thumbnail_edge(), delta),
            cx,
        );
    }
    /// `Some` consumes the scroll so the list does not move. `None` leaves it alone.
    fn thumbnail_wheel_steps(&mut self, event: &ScrollEvent) -> Option<i32> {
        if !Self::control_only(event.modifiers) || self.service.state().viewing {
            return None;
        }
        let (x, y, precise) = match event.delta {
            ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y), true),
            ScrollDelta::Lines(p) => (p.x, p.y, false),
        };
        if y == 0. || x.abs() > y.abs() {
            return Some(0);
        }
        Some(layout::thumbnail_scroll_steps(
            &mut self.thumbnail_wheel,
            y,
            precise,
        ))
    }
    fn command(&mut self, command: ViewerCommand, cx: &mut Context<Self>) {
        if self.service.is_picking() {
            return;
        }
        self.tab_drag = None;
        match command {
            ViewerCommand::Previous => self.direction = Direction::Previous,
            ViewerCommand::Next | ViewerCommand::OpenItem(_) => self.direction = Direction::Next,
            ViewerCommand::Seek(index) => {
                let current = self.service.state().selected.unwrap_or(0);
                self.direction = if index >= current {
                    Direction::Next
                } else {
                    Direction::Previous
                };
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
            self.clear_seek();
        }
        if !matches!(
            command,
            ViewerCommand::SetVolume(_) | ViewerCommand::ToggleMute | ViewerCommand::TogglePlayback
        ) {
            self.hide_volume();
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
                | ViewerCommand::CloseTab(_)
                | ViewerCommand::ShowList
                | ViewerCommand::OpenItem(_)
        ) {
            self.hover_tab = None;
            self.tab_tip_at = None;
        }
        self.hover_nav = None;
        self.image_clicks = Default::default();
        self.service.execute(command);
        self.menu = None;
        self.submenu_open = false;
        cx.notify();
    }
    fn media_image(
        &mut self,
        window: &mut Window,
        media: &crate::application::ports::MediaSnapshot,
    ) -> Option<Arc<gpui::RenderImage>> {
        let frame = media.bgra.as_ref()?;
        if media.width == 0 || media.height == 0 {
            return None;
        }
        if self
            .media_frame
            .as_ref()
            .is_some_and(|(id, _)| *id == (media.generation, media.frame_id))
        {
            return self.media_frame.as_ref().map(|(_, image)| image.clone());
        }
        if let Some((_, old)) = self.media_frame.take() {
            let _ = window.drop_image(old);
        }
        let buffer = image::RgbaImage::from_raw(media.width, media.height, frame.as_ref().clone())?;
        let image = Arc::new(gpui::RenderImage::new(vec![image::Frame::new(buffer)]));
        self.media_frame = Some(((media.generation, media.frame_id), image.clone()));
        Some(image)
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let results = self.service.poll();
        self.image_cache.accept(results);
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height);
        let fullscreen = window.is_fullscreen();
        self.sync_tab_preview(window, fullscreen);
        let top = if fullscreen { 0. } else { title_bar::HEIGHT };
        let left = if !fullscreen {
            title_bar::split_width(width, self.navigation_width) + 5.
        } else {
            0.
        };
        let footer = layout::footer_rect(left, width, height, fullscreen);
        let shown = self.footer_available()
            && (!fullscreen || self.seek.revealed || self.seek.drag || self.volume_visible());
        let bottom = layout::content_bottom(height, fullscreen, shown).max(top);
        let inside = move |p: Point<Pixels>| p.y >= px(top) && p.x >= px(left);
        self.release_view_for_list();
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
                    if event.button == MouseButton::Middle
                        && inside(event.position)
                        && this.service.state().viewing
                        && !this.service.is_picking()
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
                        && this.service.state().viewing
                        && !this.service.is_picking()
                    {
                        this.hide_volume();
                        this.clear_seek();
                        this.menu = Some(menus::Popup::new(event.position));
                        this.submenu_open = false;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, window, cx| {
                if this.tab_drag.is_some() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.track_tab(e.position, window, false, cx);
                    } else {
                        this.tab_drag = None;
                        cx.notify();
                    }
                }
                if this.resizing_navigation {
                    this.resizing_navigation = e.pressed_button == Some(MouseButton::Left);
                    if this.resizing_navigation {
                        this.navigation_width = f32::from(e.position.x);
                        cx.notify();
                    }
                }
                if !this.media_pointer(e.position, footer, shown, cx) {
                    this.track_seek_pointer(e.position, footer, height, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseUpEvent, window, cx| {
                    if this.volume_drag {
                        this.volume_drag = false;
                        let m = this.controls(footer);
                        let y = f32::from(e.position.y);
                        this.volume_hover = m.in_popup(f32::from(e.position.x), y);
                        this.command(ViewerCommand::SetVolume(m.volume_at(y)), cx);
                        return;
                    }
                    this.resizing_navigation = false;
                    this.track_tab(e.position, window, true, cx);
                    this.seek.x = f32::from(e.position.x);
                    this.seek.y = f32::from(e.position.y);
                    this.finish_seek(footer, cx);
                    if this.media_click {
                        this.media_click = false;
                        this.command(ViewerCommand::TogglePlayback, cx);
                    }
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                if this.tab_drag.take().is_some() {
                    cx.notify();
                    return;
                }
                if key == "escape" {
                    this.escape(window, cx);
                    return;
                }
                if this.menu.is_some() {
                    return;
                }
                let viewing = this.service.state().viewing;
                let mods = event.keystroke.modifiers;
                if key == "space"
                    && viewing
                    && this.service.viewing_media()
                    && mods == Modifiers::default()
                    && !this.service.is_picking()
                {
                    if !event.is_held {
                        this.command(ViewerCommand::TogglePlayback, cx);
                    }
                    return;
                }
                if key == "f"
                    && viewing
                    && mods == Modifiers::default()
                    && !this.service.is_picking()
                {
                    if !event.is_held {
                        this.toggle_fullscreen(window, cx);
                    }
                    return;
                }
                if window.is_fullscreen() && (mods != Modifiers::default() || key == "backspace") {
                    return;
                }
                if mods.control && this.service.tab_count() > 0 {
                    let i = this.service.active_index();
                    let n = this.service.tab_count();
                    match key {
                        "w" => {
                            this.command(ViewerCommand::CloseTab(i), cx);
                            return;
                        }
                        "=" | "+" if !viewing && Self::control_only(mods) => {
                            this.step_thumbnails(1, cx);
                            return;
                        }
                        "-" if !viewing && Self::control_only(mods) => {
                            this.step_thumbnails(-1, cx);
                            return;
                        }
                        "0" if !viewing && Self::control_only(mods) => {
                            this.apply_thumbnail_edge(THUMBNAIL_EDGE, cx);
                            return;
                        }
                        "tab" => {
                            this.command(
                                ViewerCommand::SelectTab(if mods.shift {
                                    (i + n - 1) % n
                                } else {
                                    (i + 1) % n
                                }),
                                cx,
                            );
                            return;
                        }
                        _ => {}
                    }
                }
                if mods.alt || key == "backspace" {
                    let step = match key {
                        "left" if mods.alt => Some(Step::Back),
                        "right" if mods.alt => Some(Step::Forward),
                        "up" if mods.alt => Some(Step::Up),
                        "backspace" if mods == Modifiers::default() => Some(Step::Up),
                        _ => None,
                    };
                    if let Some(step) = step {
                        this.command(ViewerCommand::Navigate(step), cx);
                    }
                    return;
                }
                if key == "f5" && !window.is_fullscreen() && !this.service.is_picking() {
                    this.command(ViewerCommand::RefreshFolder, cx);
                    return;
                }
                let media = this.service.viewing_media();
                let command = match key {
                    "o" if event.keystroke.modifiers.control => Some(ViewerCommand::PickFolder),
                    "enter" if !viewing => Some(ViewerCommand::OpenItem(
                        this.service.list_selection().unwrap_or(0),
                    )),
                    "left" | "right" if viewing && !media => Some(image_pane::horizontal_command(
                        key,
                        this.service.display_mode() == DisplayMode::ToLeft,
                    )),
                    "right" if !media => Some(ViewerCommand::Next),
                    "left" if !media => Some(ViewerCommand::Previous),
                    "up" if !viewing => Some(ViewerCommand::MoveSelection(
                        -(this.browser.columns as isize),
                    )),
                    "down" if !viewing => {
                        Some(ViewerCommand::MoveSelection(this.browser.columns as isize))
                    }
                    "1" if viewing && !media => {
                        Some(ViewerCommand::SetDisplayMode(DisplayMode::Single))
                    }
                    "2" if viewing && !media => {
                        Some(ViewerCommand::SetDisplayMode(DisplayMode::ToLeft))
                    }
                    "3" if viewing && !media => {
                        Some(ViewerCommand::SetDisplayMode(DisplayMode::ToRight))
                    }
                    _ => None,
                };
                if !viewing && matches!(key, "left" | "right" | "up" | "down") {
                    this.browser.reveal = true;
                }
                if let Some(command) = command {
                    this.command(command, cx);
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
                        && this.service.state().viewing
                        && !this.service.is_picking()
                        && inside(event.position);
                    let in_band = in_image
                        && image_pane::in_maximize_band(
                            f32::from(event.position.x) - left,
                            width - left,
                        );
                    if this.service.viewing_media() && in_image && event.click_count == 1 {
                        this.media_click = true;
                    }
                    if this.service.viewing_media() && in_image && event.click_count == 2 {
                        this.media_click = false;
                    }
                    if !fullscreen && this.image_clicks.should_toggle(in_band, event.click_count) {
                        window::toggle_maximized(window);
                    }
                }),
            )
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                if !inside(event.position)
                    || this.menu.is_some()
                    || !this.service.state().viewing
                    || this.service.is_picking()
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
                if this.service.viewing_media() {
                    let steps = layout::thumbnail_scroll_steps(&mut this.volume_wheel, y, precise);
                    if steps == 0 {
                        return;
                    }
                    let next = this.service.media().volume + steps as f32 * layout::VOLUME_STEP;
                    this.reveal_volume(cx);
                    this.command(ViewerCommand::SetVolume(next), cx);
                    return;
                }
                let now = Instant::now();
                if this
                    .wheel_input
                    .is_none_or(|t| now.duration_since(t).as_millis() > 250)
                    || this.wheel_sum.signum() != y.signum()
                {
                    this.wheel_sum = 0.;
                }
                this.wheel_input = Some(now);
                if this
                    .wheel_step
                    .is_some_and(|t| now.duration_since(t).as_millis() < 180)
                {
                    this.wheel_sum = 0.;
                    return;
                }
                this.wheel_sum += y;
                if precise && this.wheel_sum.abs() < 40. {
                    return;
                }
                this.wheel_sum = 0.;
                this.wheel_step = Some(now);
                this.command(
                    if y < 0. {
                        ViewerCommand::Next
                    } else {
                        ViewerCommand::Previous
                    },
                    cx,
                );
            }));
        root = self.attach_images(root, window, left, top, width, bottom);
        if shown {
            root = self.attach_seek_bar(root, footer, window.scale_factor());
        }
        if shown && self.service.viewing_media() {
            root = self.attach_controls(root, footer);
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
