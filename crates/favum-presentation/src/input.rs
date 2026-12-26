use super::*;

impl Viewer {
    pub(super) fn bind_root_events(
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
        let left_pressed = e.pressed_button == Some(MouseButton::Left);
        if self.title_bar.read(cx).is_dragging() {
            if left_pressed {
                self.track_tab(e.position, window, false, cx);
            } else {
                self.title_bar.update(cx, |t, _| {
                    t.cancel_drag();
                });
                cx.notify();
            }
        }
        if self.browser.read(cx).is_dragging_col() {
            if left_pressed {
                let x = f32::from(e.position.x);
                if self.browser.update(cx, |b, _| b.drag_col(x)) {
                    cx.notify();
                }
            } else if self.browser.update(cx, |b, _| b.stop_col_drag()) {
                cx.notify();
            }
            return;
        }
        if self.browser.read(cx).is_dragging_scrollbar() {
            if left_pressed {
                let y = f32::from(e.position.y);
                if self.browser.update(cx, |b, _| b.drag_scrollbar(y)) {
                    self.mark_scroll_active(cx);
                    cx.notify();
                }
            } else if self.browser.update(cx, |b, _| b.stop_scrollbar_drag()) {
                cx.notify();
            }
            return;
        }
        if self.sidebar.read(cx).is_resizing() {
            let x = f32::from(e.position.x);
            if self
                .sidebar
                .update(cx, |s, _| s.drag_width(x, left_pressed))
            {
                cx.notify();
            }
        }
        if self.sidebar.read(cx).is_dragging_root() {
            if left_pressed {
                let y = f32::from(e.position.y);
                let count = self.service.view_model().roots().count();
                let list_top = title_bar::HEIGHT + 28.;
                if self
                    .sidebar
                    .update(cx, |s, _| s.update_root_drag(y, list_top, 28., count))
                {
                    cx.notify();
                }
            } else if self.sidebar.update(cx, |s, _| s.cancel_root_drag()) {
                cx.notify();
            }
        }
        if left_pressed {
            if self.home.update(cx, |h, _| {
                h.handle_mouse_move(f32::from(e.position.x), f32::from(e.position.y))
            }) {
                cx.notify();
            }
        } else if self.home.update(cx, |h, _| h.cancel_drag()) {
            cx.notify();
        }
        if let Some((sx, sy)) = self.window_move_from {
            if left_pressed {
                let x = f32::from(e.position.x);
                let y = f32::from(e.position.y);
                if window::moved_enough_for_window_move(x - sx, y - sy) {
                    self.window_move_from = None;
                    self.image_pane.update(cx, |p, _| p.reset_media_click());
                    window::start_caption_move(window);
                    return;
                }
            } else {
                self.window_move_from = None;
            }
        }
        if !self.media_pointer(e.position, left_pressed, footer, shown, cx) {
            self.track_seek_pointer(e.position, left_pressed, footer, height, cx);
        }
    }

    fn handle_mouse_up(
        &mut self,
        e: &MouseUpEvent,
        window: &Window,
        footer: layout::FooterRect,
        cx: &mut Context<Self>,
    ) {
        self.window_move_from = None;
        let handled_volume = if self.volume.read(cx).is_dragging() {
            let m = self.controls(footer);
            let y = f32::from(e.position.y);
            let hover = m.in_popup(f32::from(e.position.x), y);
            self.volume.update(cx, |v, _| v.finish_drag(hover));
            self.command(ViewerCommand::SetVolume(m.volume_at(y)), cx);
            true
        } else {
            false
        };
        self.browser.update(cx, |b, _| b.stop_col_drag());
        self.browser.update(cx, |b, _| b.stop_scrollbar_drag());
        self.sidebar.update(cx, |s, _| s.stop_resizing());
        if let Some(cmd) = self.sidebar.update(cx, |s, _| s.finish_root_drag()) {
            if let Some(cmd) = cmd {
                self.command(cmd, cx);
            }
            cx.notify();
        }
        if let Some((is_bookmark, from, to)) = self.home.update(cx, |h, _| h.handle_mouse_up()) {
            let cmd = if is_bookmark {
                ViewerCommand::MoveBookmark(from, to)
            } else {
                ViewerCommand::MoveLibrary(from, to)
            };
            self.command(cmd, cx);
        }
        if self.title_bar.read(cx).is_dragging() {
            self.track_tab(e.position, window, true, cx);
        }
        if self.seek.read(cx).is_dragging() {
            self.seek.update(cx, |s, _| {
                s.set_pointer(f32::from(e.position.x), f32::from(e.position.y))
            });
            self.finish_seek(footer, cx);
        }
        let was_media_click = self.image_pane.update(cx, |p, _| p.take_media_click());
        if was_media_click && !handled_volume {
            self.command(ViewerCommand::TogglePlayback, cx);
        }
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        if self.licenses_open {
            if is_plain_escape(event.keystroke.key.as_str(), event.keystroke.modifiers) {
                self.escape(window, cx);
            }
            return;
        }
        if self.title_bar.update(cx, |t, _| t.cancel_drag()) {
            cx.notify();
            return;
        }
        if self.sidebar.update(cx, |s, _| s.cancel_root_drag()) {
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
                has_error: self.service.view_model().error().is_some(),
                picking: self.service.view_model().is_picking(),
                is_home: self.service.view_model().is_home(),
                current_folder: self
                    .service
                    .view_model()
                    .folder()
                    .map(std::path::PathBuf::as_path),
                display_mode: self.service.view_model().display_mode(),
                spread_cover: self.service.view_model().spread_cover(),
                tab_count: self.service.view_model().tab_count(),
                active_index: self.service.view_model().active_index(),
                list_selection: self.service.view_model().list_selection(),
                list_columns: self.browser.read(cx).columns(),
                list_page_rows: self.browser.read(cx).page_rows(),
                item_count: self
                    .service
                    .view_model()
                    .current_contents()
                    .map_or(0, |c| c.item_count()),
                view_count: self.service.view_model().view_count(),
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
            Some(keymap::KeyAction::HomeMove(dir)) => {
                if self.home.update(cx, |h, _| h.move_selection(dir)) {
                    cx.notify();
                }
            }
            Some(keymap::KeyAction::HomeOpen) => {
                if let Some((is_bm, idx)) = self.home.read(cx).default_or_selected_target() {
                    let cmd = if is_bm {
                        self.service
                            .view_model()
                            .bookmarks()
                            .nth(idx)
                            .cloned()
                            .map(ViewerCommand::OpenBookmark)
                    } else {
                        self.service
                            .view_model()
                            .roots()
                            .nth(idx)
                            .cloned()
                            .map(ViewerCommand::OpenLibrary)
                    };
                    if let Some(cmd) = cmd {
                        self.command(cmd, cx);
                    }
                }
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
        self.window_move_from = None;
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
        let viewing_media = self.service.view_model().viewing_media();
        if viewing_media && in_image && event.click_count == 1 {
            self.image_pane.update(cx, |p, _| p.begin_media_click());
        }
        if viewing_media && in_image && event.click_count == 2 {
            self.image_pane.update(cx, |p, _| p.cancel_media_click());
        }
        if !fullscreen
            && self.image_pane.update(cx, |p, _| {
                p.should_toggle_maximize(in_band, event.click_count)
            })
        {
            if viewing_media
                && self
                    .image_pane
                    .update(cx, |p, _| p.take_media_click_toggled())
            {
                self.command(ViewerCommand::TogglePlayback, cx);
            }
            window::toggle_maximized(window);
        }
        let x = f32::from(event.position.x);
        let y = f32::from(event.position.y);
        if window::window_move_enabled(
            self.service.view_model().state().viewing,
            self.service.view_model().is_picking(),
            self.menu.is_some(),
            fullscreen,
        ) && window::in_window_move_area(x, y, frame.left, frame.top, frame.bottom)
        {
            self.window_move_from = Some((x, y));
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
        if perf::enabled() {
            perf::write_fields(|| {
                format!(
                    r#""kind":"view_scroll","y":{y:.3},"precise":{precise},"stepped":{should_step}"#
                )
            });
        }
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
}

fn is_plain_escape(key: &str, mods: gpui::Modifiers) -> bool {
    key == "escape" && !mods.control && !mods.alt && !mods.shift && !mods.platform && !mods.function
}

#[cfg(test)]
mod tests {
    use super::is_plain_escape;
    use gpui::Modifiers;

    #[test]
    fn licenses_modal_only_accepts_plain_escape() {
        assert!(is_plain_escape("escape", Modifiers::default()));
        assert!(!is_plain_escape(
            "escape",
            Modifiers {
                control: true,
                ..Modifiers::default()
            }
        ));
        assert!(!is_plain_escape("w", Modifiers::default()));
        assert!(!is_plain_escape(
            "w",
            Modifiers {
                control: true,
                ..Modifiers::default()
            }
        ));
        assert!(!is_plain_escape("left", Modifiers::default()));
    }
}
