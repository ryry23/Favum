use super::*;
use std::time::Duration;

impl Viewer {
    pub(super) fn volume_visible(&self) -> bool {
        self.service.viewing_media()
            && self.menu.is_none()
            && self.volume_shown.is_some_and(|at| {
                Instant::now().duration_since(at) < Duration::from_millis(layout::VOLUME_HIDE_MS)
            })
    }
    pub(super) fn reveal_volume(&mut self, cx: &mut Context<Self>) {
        self.volume_shown = Some(Instant::now());
        self.volume_hide = self.volume_hide.wrapping_add(1);
        let token = self.volume_hide;
        cx.notify();
        cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(layout::VOLUME_HIDE_MS))
                .await;
            view.update(cx, |view, cx| {
                if view.volume_hide == token {
                    view.volume_shown = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
    pub(super) fn hide_volume(&mut self) {
        self.volume_shown = None;
        self.volume_wheel = 0.;
    }
    pub(super) fn attach_volume_bar(
        &self,
        mut root: Stateful<Div>,
        left: f32,
        width: f32,
        height: f32,
    ) -> Stateful<Div> {
        if !self.volume_visible() {
            return root;
        }
        let [bar_left, top, bar_w, bar_h] = layout::volume_track(left, width, height);
        if bar_h <= 0. {
            return root;
        }
        let fill_h = layout::volume_fill_h(bar_h, self.service.media().volume);
        root = root.child(
            div()
                .absolute()
                .left(px(bar_left))
                .top(px(top))
                .w(px(bar_w))
                .h(px(bar_h))
                .bg(rgb(0x3a3a3a)),
        );
        root.child(
            div()
                .absolute()
                .left(px(bar_left))
                .top(px(top + bar_h - fill_h))
                .w(px(bar_w))
                .h(px(fill_h.max(0.)))
                .bg(rgb(0xbdbdbd)),
        )
    }
}
