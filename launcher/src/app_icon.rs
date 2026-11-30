use eframe::egui;

const PNG: &[u8] = include_bytes!("../assets/app-icon.png");

pub fn window_icon() -> egui::IconData {
    let image = image::load_from_memory(PNG)
        .expect("Embedded application icon must be a valid PNG")
        .into_rgba8();
    egui::IconData {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    }
}

pub fn header(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(27.), egui::Sense::hover());
    crate::visual::icon(
        ui.painter(),
        rect,
        crate::visual::Icon::Wind,
        crate::visual::MINT,
    );
}
