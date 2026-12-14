use super::*;

impl Viewer {
    pub(super) fn release_view_for_list(&mut self) {
        if !self.service.state().viewing {
            self.image_cache.present(&[], &[]);
        }
    }
    pub(super) fn attach_images(
        &mut self,
        mut root: Stateful<Div>,
        window: &mut Window,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
    ) -> Stateful<Div> {
        let edge = (((width.max(height) * window.scale_factor()).ceil() as u32).div_ceil(256)
            * 256)
            .clamp(256, 4096);
        let contents = self.service.current_contents();
        let state = self.service.state();
        let indices: Vec<_> = if state.viewing {
            contents
                .as_ref()
                .and_then(|c| state.current_unit(self.service.display_mode(), c.images.len()))
                .map(|u| u.images.collect())
                .unwrap_or_default()
        } else {
            vec![]
        };
        let current: Vec<_> = indices
            .iter()
            .map(|i| {
                self.image_cache.resolve(
                    &self
                        .service
                        .request(contents.as_ref().unwrap().images[*i].path.clone(), edge),
                )
            })
            .collect();
        let groups: Vec<Vec<_>> = contents
            .as_ref()
            .map(|c| {
                state
                    .neighbors(
                        self.service.display_mode(),
                        c.images.len(),
                        self.direction,
                        5,
                    )
                    .into_iter()
                    .map(|range| {
                        range
                            .map(|i| {
                                self.image_cache
                                    .resolve(&self.service.request(c.images[i].path.clone(), edge))
                            })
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
                    .or_else(|| self.image_cache.ratio(r))
                    .unwrap_or(1.)
            })
            .collect();
        if state.viewing {
            self.image_cache.present(&current, &ratios);
            let (retained, missing) = self.image_cache.prepare_view(
                &current,
                &groups,
                self.service.is_picking(),
                |image| {
                    let _ = window.drop_image(image);
                },
            );
            self.service.request_images(&retained, &current, missing);
        }
        let (displayed, displayed_ratios) = self.image_cache.displayed();
        let rects = layout::rects(width - left, height - top, displayed_ratios);
        for (request, rect) in displayed.iter().zip(rects) {
            if let Some(image) = self.image_cache.get(request) {
                root = root.child(
                    img(image)
                        .absolute()
                        .left(px(rect[0] + left))
                        .top(px(rect[1] + top))
                        .w(px(rect[2]))
                        .h(px(rect[3]))
                        .object_fit(ObjectFit::Contain),
                );
            } else if self.image_cache.failed(request) {
                root = root.child(
                    div()
                        .absolute()
                        .left(px(rect[0] + left))
                        .top(px(rect[1] + top))
                        .child("画像を読み込めません"),
                );
            }
        }
        root
    }
}
pub(super) fn edge_command(x: f32, width: f32) -> Option<ViewerCommand> {
    if x < width * 0.15 {
        Some(ViewerCommand::Previous)
    } else if x >= width * 0.85 {
        Some(ViewerCommand::Next)
    } else {
        None
    }
}
#[cfg(test)]
mod edge_tests {
    use super::{ViewerCommand, edge_command};
    #[test]
    fn edge_clicks_are_relative_to_image_pane() {
        assert_eq!(edge_command(149., 1000.), Some(ViewerCommand::Previous));
        assert_eq!(edge_command(150., 1000.), None);
        assert_eq!(edge_command(849., 1000.), None);
        assert_eq!(edge_command(850., 1000.), Some(ViewerCommand::Next));
    }
}
