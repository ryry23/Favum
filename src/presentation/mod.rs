mod title_bar;
mod window;
use crate::domain::navigation::Step;
mod browser;
mod images;
mod layout;
mod menus;

use crate::{
    application::viewing::{ViewerCommand, ViewerService},
    domain::viewing::{Direction, DisplayMode},
};
use gpui::{prelude::*, *};
use images::Images;
use std::time::Instant;

pub(crate) struct Viewer {
    service: ViewerService,
    images: Images,
    focus: FocusHandle,
    menu: Option<Point<Pixels>>,
    hover_nav: Option<usize>,
    modes: bool,
    browser: browser::Browser,
    direction: Direction,
    wheel_step: Option<Instant>,
    wheel_input: Option<Instant>,
    wheel_sum: f32,
    _wake: Task<()>,
}

impl Viewer {
    pub fn new(
        service: ViewerService,
        receiver: async_channel::Receiver<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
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
            images: Images::default(),
            focus,
            menu: None,
            hover_nav: None,
            modes: false,
            browser: Default::default(),
            direction: Direction::Next,
            wheel_step: None,
            wheel_input: None,
            wheel_sum: 0.,
            _wake: wake,
        }
    }

    fn escape(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            self.modes = false;
            cx.notify();
        } else if self.service.state().viewing {
            self.command(ViewerCommand::ShowList, cx);
        }
    }

    fn command(&mut self, command: ViewerCommand, cx: &mut Context<Self>) {
        if self.service.is_picking() {
            return;
        }
        match command {
            ViewerCommand::Previous => self.direction = Direction::Previous,
            ViewerCommand::Next | ViewerCommand::OpenItem(_) => self.direction = Direction::Next,
            _ => {}
        }
        self.hover_nav = None;
        self.service.execute(command);
        self.menu = None;
        self.modes = false;
        cx.notify();
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let results = self.service.poll();
        self.images.accept(results);
        let contents = self.service.current_contents();
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height);
        let edge = (((width.max(height) * window.scale_factor()).ceil() as u32).div_ceil(256)
            * 256)
            .clamp(256, 4096);
        let list = if !self.service.state().viewing {
            self.images.present(&[], &[]);
            Some(self.browse(width, height, window, cx))
        } else {
            None
        };
        let state = self.service.state();
        let indices: Vec<_> = if state.viewing {
            contents
                .as_ref()
                .and_then(|c| state.current_unit(c.images.len()))
                .map(|u| u.images.collect())
                .unwrap_or_default()
        } else {
            vec![]
        };
        let current: Vec<_> = indices
            .iter()
            .map(|i| {
                self.service
                    .request(contents.as_ref().unwrap().images[*i].path.clone(), edge)
            })
            .collect();
        let groups: Vec<Vec<_>> = contents
            .as_ref()
            .map(|c| {
                state
                    .neighbors(c.images.len(), self.direction, 5)
                    .into_iter()
                    .map(|range| {
                        range
                            .map(|i| self.service.request(c.images[i].path.clone(), edge))
                            .collect()
                    })
                    .collect()
            })
            .unwrap_or_default();
        let ratios: Vec<_> = indices
            .iter()
            .zip(&current)
            .map(|(i, r)| {
                state
                    .metadata
                    .get(*i)
                    .filter(|m| m.width > 0 && m.height > 0)
                    .map(|m| m.width as f32 / m.height as f32)
                    .or_else(|| self.images.ratio(r))
                    .unwrap_or(1.)
            })
            .collect();
        if state.viewing {
            self.images.present(&current, &ratios);
            let (retained, missing) =
                self.images
                    .prepare_view(&current, &groups, self.service.is_picking(), |image| {
                        let _ = window.drop_image(image);
                    });
            self.service.request_images(&retained, missing);
        }
        let (displayed, displayed_ratios) = self.images.displayed();
        let rects = layout::rects(width, height - title_bar::HEIGHT, displayed_ratios);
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
                cx.listener(|v, _, _, cx| {
                    if v.menu.is_none() {
                        v.command(ViewerCommand::Navigate(Step::Back), cx)
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|v, _, _, cx| {
                    if v.menu.is_none() {
                        v.command(ViewerCommand::Navigate(Step::Forward), cx)
                    }
                }),
            )
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(path) = paths.paths().first() {
                    this.command(ViewerCommand::ExternalFolder(path.clone()), cx);
                }
            }))
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                if event.button == MouseButton::Middle
                    && event.position.y >= px(title_bar::HEIGHT)
                    && this.service.state().viewing
                    && !this.service.is_picking()
                {
                    cx.stop_propagation();
                    this.escape(cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if this.service.state().viewing && !this.service.is_picking() {
                        this.menu = Some(event.position);
                        this.modes = false;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if this.browser.dragging {
                    this.browser.dragging = e.pressed_button == Some(MouseButton::Left);
                    if this.browser.dragging {
                        this.browser.width = f32::from(e.position.x);
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.browser.dragging = false),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                if key == "escape" {
                    this.escape(cx);
                    return;
                }
                if this.menu.is_some() {
                    return;
                }
                let viewing = this.service.state().viewing;
                let mods = event.keystroke.modifiers;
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
                let command = match key {
                    "o" if event.keystroke.modifiers.control => Some(ViewerCommand::PickFolder),
                    "enter" if !viewing => Some(ViewerCommand::OpenItem(
                        this.service.list_selection().unwrap_or(0),
                    )),
                    "right" => Some(ViewerCommand::Next),
                    "left" => Some(ViewerCommand::Previous),
                    "up" if !viewing => Some(ViewerCommand::MoveSelection(
                        -(this.browser.columns as isize),
                    )),
                    "down" if !viewing => {
                        Some(ViewerCommand::MoveSelection(this.browser.columns as isize))
                    }
                    "1" if viewing => Some(ViewerCommand::SetDisplayMode(DisplayMode::Single)),
                    "2" if viewing => Some(ViewerCommand::SetDisplayMode(DisplayMode::Spread)),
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
                cx.listener(|this, event: &MouseDownEvent, window, _| {
                    if this.menu.is_none()
                        && this.service.state().viewing
                        && !this.service.is_picking()
                        && event.position.y >= px(title_bar::HEIGHT)
                        && event.click_count == 2
                    {
                        window::toggle_maximized(window);
                    }
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                if this.menu.is_some()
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
        for (request, rect) in displayed.iter().zip(rects) {
            if let Some(image) = self.images.get(request) {
                root = root.child(
                    img(image)
                        .absolute()
                        .left(px(rect[0]))
                        .top(px(rect[1] + title_bar::HEIGHT))
                        .w(px(rect[2]))
                        .h(px(rect[3]))
                        .object_fit(ObjectFit::Contain),
                );
            } else if self.images.failed(request) {
                root = root.child(
                    div()
                        .absolute()
                        .left(px(rect[0]))
                        .top(px(rect[1] + title_bar::HEIGHT))
                        .child("画像を読み込めません"),
                );
            }
        }
        if let Some(list) = list {
            root = root.child(list);
        }
        root = root.child(self.title_bar(window, cx));
        if let Some(pos) = self.menu {
            root = root.child(self.popup(pos, width, height, cx));
        }
        root
    }
}
