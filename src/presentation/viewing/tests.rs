use super::*;
use crate::{
    application::loading::{DecodedImage, ImageResult},
    presentation::testing::HeadlessUi,
};

#[test]
fn spread_keeps_first_image_bounds_when_partner_finishes_or_fails() {
    for dimensions in [[(4135, 5845), (4135, 5845)], [(600, 900), (400, 1000)]] {
        for first in [0, 1] {
            for failed in [false, true] {
                let mut h = HeadlessUi::default();
                let mut textures = TextureCache::default();
                let requests: Vec<_> = (0..2)
                    .map(|i| ImageRequest {
                        path: format!("{i}.png").into(),
                        edge: 256,
                        generation: 0,
                    })
                    .collect();
                let metadata: Vec<_> = dimensions
                    .map(|(width, height)| ImageMetadata { width, height })
                    .into();
                let result = |i: usize| {
                    // Deliberate thumbnail rounding: layout must still use source metadata.
                    let height = 128;
                    let width =
                        (metadata[i].width as usize * height / metadata[i].height as usize).max(1);
                    ImageResult {
                        request: requests[i].clone(),
                        result: Ok(DecodedImage {
                            size: [width, height],
                            rgba: vec![255; width * height * 4],
                        }),
                    }
                };
                textures.accept(&h.ctx, result(first));
                let id = textures.get(&requests[first]).unwrap().id();
                let ctx = h.ctx.clone();
                let mut draw_bounds = |textures: &TextureCache, area: Rect| {
                    let (_, output) = h.frame(vec![], |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            paint_spread(ui, area, &requests, &metadata, textures)
                        });
                    });
                    output
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Mesh(mesh) if mesh.texture_id == id => {
                                Some(mesh.calc_bounds())
                            }
                            _ => None,
                        })
                        .unwrap()
                };
                let wide = Rect::from_min_size(egui::pos2(10., 20.), egui::vec2(1200., 800.));
                let narrow = Rect::from_min_size(wide.min, egui::vec2(800., 800.));
                let before_wide = draw_bounds(&textures, wide);
                let before_narrow = draw_bounds(&textures, narrow);
                let partner = 1 - first;
                let completion = if failed {
                    ImageResult {
                        request: requests[partner].clone(),
                        result: Err("broken".into()),
                    }
                } else {
                    result(partner)
                };
                textures.accept(&ctx, completion);
                assert_eq!(before_wide, draw_bounds(&textures, wide));
                assert_eq!(before_narrow, draw_bounds(&textures, narrow));
                assert_ne!(
                    before_wide, before_narrow,
                    "Actual resize must still update layout"
                );
            }
        }
    }
}
