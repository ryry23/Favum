use crate::application::{
    loading::ImageRequest,
    viewing::{ViewerCommand, ViewerService},
};
use crate::presentation::rendering::{TextureCache, paint_image};
use eframe::egui::{self, Color32, Sense, Stroke, StrokeKind, Vec2};

pub(crate) fn thumbnail_grid(
    ui: &mut egui::Ui,
    service: &mut ViewerService,
    textures: &TextureCache,
    columns: &mut usize,
    wanted: &mut Vec<ImageRequest>,
) {
    if service.settings().root.is_none() {
        return;
    }
    let contents = service.current_contents();
    let images = contents
        .as_ref()
        .map(|c| c.images.as_slice())
        .unwrap_or(&[]);
    if images.is_empty() {
        let message = if contents.is_none() {
            "読み込み中…"
        } else if contents.as_ref().is_some_and(|c| c.error.is_some()) {
            "フォルダを読み取れません（Ctrl+Oで変更）"
        } else {
            "画像がありません"
        };
        ui.centered_and_justified(|ui| {
            ui.label(message);
        });
        return;
    }
    let gap = 12.;
    let cell = 160_f32.min(ui.available_width().max(1.));
    *columns = ((ui.available_width() + gap) / (cell + gap))
        .floor()
        .max(1.) as usize;
    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
    let count = *columns;
    egui::ScrollArea::vertical()
        .id_salt((&service.settings().folder, "grid"))
        .show_rows(ui, cell, images.len().div_ceil(count), |ui, rows| {
            for row in rows {
                ui.horizontal(|ui| {
                    for (index, image) in images
                        .iter()
                        .enumerate()
                        .take(((row + 1) * count).min(images.len()))
                        .skip(row * count)
                    {
                        let (rect, response) =
                            ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
                        let request = service.request(image.path.clone(), 256);
                        wanted.push(request.clone());
                        ui.painter().rect_filled(rect, 2., Color32::from_gray(25));
                        if let Some(texture) = textures.get(&request) {
                            paint_image(ui, rect.shrink(3.), texture);
                        } else if textures.failed(&request) {
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "×",
                                egui::FontId::proportional(24.),
                                Color32::GRAY,
                            );
                        }
                        if service.state().selected == Some(index) || response.hovered() {
                            let color = if service.state().selected == Some(index) {
                                Color32::from_rgb(100, 160, 230)
                            } else {
                                Color32::GRAY
                            };
                            ui.painter().rect_stroke(
                                rect,
                                2.,
                                Stroke::new(1.5_f32, color),
                                StrokeKind::Inside,
                            );
                        }
                        if response.double_clicked() {
                            service.execute(ViewerCommand::OpenImage(index));
                        } else if response.clicked() {
                            service.execute(ViewerCommand::SelectImage(index));
                        }
                    }
                });
            }
        });
}
