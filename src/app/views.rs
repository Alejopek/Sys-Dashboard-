//! Hardware pages share a card layout and a responsive grid of interactive tiles.
mod applications;
mod composition;
mod cpu;
mod gpu;
mod memory;
mod network;
mod system;

pub(super) use applications::AppsView;
pub(super) use system::MachineInfo;

use crate::app::{Icon, Summary, with_alpha};
use eframe::egui::{self, Color32, Rect, Stroke, Vec2};

fn stat(
    title: &'static str,
    icon: Icon,
    color: Color32,
    value: String,
    caption: String,
    level: f32,
) -> Summary {
    Summary {
        title,
        icon,
        color,
        value,
        caption,
        level,
        samples: vec![],
        page: None,
        locked: false,
    }
}

fn grid(
    ui: &mut egui::Ui,
    n: usize,
    min_width: f32,
    height: f32,
    paint: impl FnMut(usize, Rect, &egui::Response),
) {
    grid_with(ui, n, min_width, height, egui::Sense::hover(), paint);
}

fn grid_with(
    ui: &mut egui::Ui,
    n: usize,
    min_width: f32,
    height: f32,
    sense: egui::Sense,
    mut paint: impl FnMut(usize, Rect, &egui::Response),
) {
    if n == 0 {
        return;
    }
    let w = ui.available_width();
    let max = ((w + 10.) / (min_width + 10.)).floor().max(1.) as usize;
    let columns = n.div_ceil(n.div_ceil(max));
    let width = (w + 10.) / columns as f32 - 10.;
    let (rect, area) = ui.allocate_exact_size(
        Vec2::new(w, n.div_ceil(columns) as f32 * (height + 10.) - 10.),
        egui::Sense::hover(),
    );
    if ui.is_sizing_pass() {
        return;
    }
    for i in 0..n {
        let pos = rect.min
            + Vec2::new(
                (i % columns) as f32 * (width + 10.),
                (i / columns) as f32 * (height + 10.),
            );
        let r = Rect::from_min_size(pos, Vec2::new(width, height));
        // Sibling panels share `scope_id`, so two grids on a page would hover together.
        let resp = ui.interact(r, area.id.with(egui::IdSalt::new(i)), sense);
        paint(i, r, &resp);
    }
}

fn tile(p: &egui::Painter, r: Rect, c: Color32, hover: bool) {
    p.rect_filled(r, 15., with_alpha(c, if hover { 31 } else { 12 }));
    p.rect_stroke(
        r,
        15.,
        Stroke::new(1., with_alpha(c, if hover { 115 } else { 42 })),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::panel_icon;

    #[test]
    fn grids_in_sibling_panels_hover_separately() {
        let ctx = egui::Context::default();
        let mut hovered = Vec::new();
        for _ in 0..3 {
            hovered.clear();
            let input = egui::RawInput {
                events: vec![egui::Event::PointerMoved(egui::Pos2::new(60., 80.))],
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                for panel in 0..2 {
                    panel_icon(ui, "", Icon::Memory, Color32::WHITE, |ui| {
                        grid(ui, 1, 100., 60., |_, _, resp| {
                            if resp.hovered() {
                                hovered.push(panel);
                            }
                        });
                    });
                }
            });
            out.textures_delta.clear();
        }
        assert_eq!(hovered, [0]);
    }
}
