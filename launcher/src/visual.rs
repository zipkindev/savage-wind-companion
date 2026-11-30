//! Original vector controls for the approved desktop layout.
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
pub const BG: Color32 = Color32::from_rgb(19, 26, 35);
pub const RAIL: Color32 = BG;
pub const MINT: Color32 = Color32::from_rgb(97, 239, 177);
pub const MUTED: Color32 = Color32::from_rgb(161, 173, 184);
pub const LINE: Color32 = Color32::from_rgb(58, 68, 77);

pub fn action(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let response = ui.add_enabled(enabled, egui::Button::new(label));
    button_light(ui, &response);
    response
}

pub fn build_selector(ui: &mut egui::Ui, selected: bool) -> egui::Response {
    egui::Frame::new()
        .fill(if selected {
            Color32::from_rgb(35, 82, 61)
        } else {
            Color32::from_rgb(44, 59, 75)
        })
        .stroke(Stroke::new(
            if selected { 2. } else { 1. },
            if selected { MINT } else { MUTED },
        ))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.scope(|ui| {
                ui.spacing_mut().icon_width = 26.;
                ui.spacing_mut().icon_width_inner = 14.;
                ui.spacing_mut().icon_spacing = 10.;
                ui.add_sized(
                    [190., 30.],
                    egui::RadioButton::new(
                        selected,
                        egui::RichText::new(if selected {
                            "Selected for play"
                        } else {
                            "Select for play"
                        })
                        .strong()
                        .size(15.)
                        .color(if selected {
                            MINT
                        } else {
                            Color32::WHITE
                        }),
                    ),
                )
            })
            .inner
        })
        .inner
}

/// Short lighting transitions follow actual interaction; they do not imply job progress.
pub fn button_light(ui: &egui::Ui, response: &egui::Response) {
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("light"),
        response.hovered() && response.enabled(),
        0.16,
    );
    if hover > 0.01 {
        ui.painter().rect_stroke(
            response.rect.expand(1.),
            8.,
            Stroke::new(1., MINT.gamma_multiply(hover * 0.6)),
            egui::StrokeKind::Outside,
        );
        ui.painter().line_segment(
            [
                response.rect.left_top() + Vec2::new(9., 1.),
                response.rect.right_top() + Vec2::new(-9., 1.),
            ],
            Stroke::new(1., Color32::from_white_alpha((90. * hover) as u8)),
        );
    }
    let now = ui.input(|i| i.time);
    let id = response.id.with("pressed-at");
    if response.clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(id, now));
    }
    if let Some(at) = ui.ctx().data(|d| d.get_temp::<f64>(id)) {
        let t = ((now - at) / 0.45) as f32;
        if (0. ..1.).contains(&t) {
            let rect = response.rect.shrink(3.);
            let x = rect.left() + (rect.width() + 32.) * t - 16.;
            let painter = ui.painter().with_clip_rect(rect);
            painter.line_segment(
                [
                    Pos2::new(x - 12., rect.bottom()),
                    Pos2::new(x + 12., rect.top()),
                ],
                Stroke::new(20., Color32::from_white_alpha((40. * (1. - t)) as u8)),
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
    }
}

pub fn waiting_bar(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.), Sense::hover());
    ui.painter()
        .rect_filled(rect, 3., Color32::from_rgb(39, 53, 65));
    let phase = (ui.input(|i| i.time) as f32 * 0.7).fract();
    let length = rect.width() * 0.2;
    let left = rect.left() - length + phase * (rect.width() + length);
    let segment = Rect::from_min_size(
        Pos2::new(left, rect.top()),
        Vec2::new(length, rect.height()),
    )
    .intersect(rect);
    ui.painter().rect_filled(segment, 3., MINT);
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(16));
}
#[derive(Clone, Copy)]
pub enum Icon {
    Wind,
    Home,
    Saves,
    Storage,
    Settings,
    Folder,
}
pub fn icon(p: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let at = |x: f32, y: f32| {
        Pos2::new(
            rect.left() + x * rect.width() / 24.,
            rect.top() + y * rect.height() / 24.,
        )
    };
    let stroke = Stroke::new(1.65, color);
    let line = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ));
    };
    match icon {
        Icon::Wind => {
            line(&[
                (1., 7.),
                (13., 7.),
                (16., 5.),
                (16., 3.),
                (14., 1.),
                (11., 1.),
                (9., 3.),
            ]);
            line(&[
                (1., 12.),
                (20., 12.),
                (23., 10.),
                (23., 7.),
                (21., 5.),
                (19., 5.),
            ]);
            line(&[
                (1., 17.),
                (14., 17.),
                (17., 19.),
                (17., 22.),
                (15., 24.),
                (12., 24.),
                (10., 22.),
            ]);
        }
        Icon::Home => {
            line(&[(2., 11.), (12., 2.), (22., 11.)]);
            line(&[
                (5., 9.),
                (5., 22.),
                (10., 22.),
                (10., 15.),
                (14., 15.),
                (14., 22.),
                (19., 22.),
                (19., 9.),
            ]);
        }
        Icon::Saves => {
            line(&[
                (5., 2.),
                (14., 2.),
                (20., 8.),
                (20., 22.),
                (5., 22.),
                (5., 2.),
            ]);
            line(&[(14., 2.), (14., 8.), (20., 8.)]);
            line(&[(9., 13.), (16., 13.)]);
            line(&[(9., 17.), (16., 17.)]);
        }
        Icon::Storage => {
            line(&[
                (3., 14.),
                (5., 4.),
                (19., 4.),
                (21., 14.),
                (21., 21.),
                (3., 21.),
                (3., 14.),
                (21., 14.),
            ]);
            p.circle_filled(at(17., 18.), 1., color);
        }
        Icon::Settings => {
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.;
                let d = Vec2::angled(a);
                p.line_segment(
                    [
                        at(12., 12.) + d * rect.width() * 0.34,
                        at(12., 12.) + d * rect.width() * 0.46,
                    ],
                    Stroke::new(3., color),
                );
            }
            p.circle_stroke(at(12., 12.), rect.width() * 0.34, stroke);
            p.circle_stroke(at(12., 12.), rect.width() * 0.13, stroke);
        }
        Icon::Folder => {
            line(&[
                (2., 6.),
                (2., 21.),
                (22., 21.),
                (22., 7.),
                (12., 7.),
                (9., 3.),
                (2., 3.),
                (2., 6.),
            ]);
        }
    }
}
pub fn nav(ui: &mut egui::Ui, symbol: Icon, label: &str, selected: bool) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.), Sense::click());
    if selected || response.hovered() {
        ui.painter().rect_filled(
            rect,
            8.,
            if selected {
                Color32::from_rgb(39, 83, 69)
            } else {
                Color32::from_rgb(37, 45, 52)
            },
        );
    }
    if selected {
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min + Vec2::new(0., 12.), Vec2::new(3., 20.)),
            2.,
            MINT,
        );
    }
    let color = if selected {
        Color32::WHITE
    } else {
        Color32::from_rgb(211, 218, 225)
    };
    icon(
        ui.painter(),
        Rect::from_min_size(rect.min + Vec2::new(13., 11.), Vec2::splat(22.)),
        symbol,
        color,
    );
    if rect.width() > 70. {
        ui.painter().text(
            rect.min + Vec2::new(46., 22.),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::proportional(16.),
            color,
        );
    }
    response
        .on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A quiet moving highlight marks the task that is still running off-page.
pub fn activity_shimmer(ui: &egui::Ui, response: &egui::Response) {
    let rect = response.rect.shrink(4.);
    let phase = (ui.input(|i| i.time) as f32 / 2.4).fract();
    let center = rect.left() - 28. + phase * (rect.width() + 56.);
    let painter = ui.painter().with_clip_rect(rect);
    for offset in -14i32..=14 {
        let alpha = (1. - offset.abs() as f32 / 15.) * 130.;
        let x = center + offset as f32 * 2.;
        painter.line_segment(
            [
                Pos2::new(x, rect.bottom() - 1.),
                Pos2::new(x + 2., rect.bottom() - 1.),
            ],
            Stroke::new(
                2.,
                Color32::from_rgba_unmultiplied(97, 239, 177, alpha as u8),
            ),
        );
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));
}
pub fn badge(ui: &mut egui::Ui, text: &str, accent: bool) {
    egui::Frame::new()
        .fill(if accent {
            Color32::from_rgb(39, 67, 58)
        } else {
            Color32::from_rgb(45, 55, 64)
        })
        .corner_radius(12)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(text)
                    .size(13.)
                    .color(if accent { MINT } else { MUTED }),
            );
        });
}
/// A bounded surface: decorations stay behind content and never claim input.
pub fn surface(ui: &mut egui::Ui, accent: bool, content: impl FnOnce(&mut egui::Ui)) -> Rect {
    egui::Frame::new()
        .fill(if accent {
            Color32::from_rgb(32, 57, 51)
        } else {
            Color32::from_rgb(35, 47, 61)
        })
        .stroke(Stroke::new(
            if accent { 2. } else { 1. },
            if accent {
                MINT.gamma_multiply(0.75)
            } else {
                Color32::from_rgb(52, 67, 82)
            },
        ))
        .corner_radius(14)
        .shadow(egui::epaint::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(65),
        })
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if accent {
                let rect = Rect::from_min_size(
                    ui.max_rect().right_top() + Vec2::new(-68., 12.),
                    Vec2::splat(60.),
                );
                icon(
                    ui.painter(),
                    rect,
                    Icon::Wind,
                    Color32::from_rgb(54, 95, 76),
                );
            }
            content(ui);
        })
        .response
        .rect
}
