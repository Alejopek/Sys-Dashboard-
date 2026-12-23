use super::{
    App, Color32, Icon, Page, Pos2, Rect, Stroke, Vec2, age, egui, glass, glass_border, icon,
    paint_icon, secondary, spring, with_alpha,
};

pub(super) fn panel_icon(
    ui: &mut egui::Ui,
    title: &str,
    kind: Icon,
    color: Color32,
    add: impl FnOnce(&mut egui::Ui),
) {
    let width = ui.available_width();
    egui::Frame::new()
        .inner_margin(16.)
        .corner_radius(22.)
        .fill(glass())
        .stroke(Stroke::new(1.2, glass_border()))
        .show(ui, |content| {
            content.set_width((width - 34.4).max(1.));
            content.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .color(secondary())
                        .size(17.)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    icon(ui, kind, color, 16.);
                });
            });
            content.add_space(10.);
            add(content);
        });
}

pub(super) fn paint_glass_surface(ui: &egui::Ui, rect: Rect, rounding: f32) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, rounding, glass());
    painter.rect_stroke(
        rect,
        rounding,
        Stroke::new(1.2, glass_border()),
        egui::StrokeKind::Inside,
    );
}

pub(super) fn reveal(ui: &egui::Ui, delay: f32, duration: f32) -> f32 {
    let age = age(ui);
    1. - (1. - ((age - delay) / duration).clamp(0., 1.)).powi(3)
}

pub(super) fn area(p: &egui::Painter, points: &[Pos2], base: f32, color: Color32) {
    if let Some(last) = points.last() {
        curve(p, points, base, color);
        tip(p, *last, color);
    }
}

/// The mark of the present at the end of a line.
pub(super) fn tip(p: &egui::Painter, at: Pos2, color: Color32) {
    p.circle_filled(at, 6., with_alpha(color, 48));
    p.circle_filled(at, 3., color);
}

pub(super) fn curve(p: &egui::Painter, points: &[Pos2], base: f32, color: Color32) {
    let mut mesh = egui::Mesh::default();
    for (i, pt) in points.iter().enumerate() {
        mesh.colored_vertex(*pt, with_alpha(color, 82));
        mesh.colored_vertex(Pos2::new(pt.x, base), with_alpha(color, 3));
        let k = i as u32 * 2;
        if k > 0 {
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k, k - 1, k + 1);
        }
    }
    p.add(mesh);
    p.add(egui::Shape::line(points.to_vec(), Stroke::new(2., color)));
}

pub(super) struct Summary {
    pub(super) title: &'static str,
    pub(super) icon: Icon,
    pub(super) color: Color32,
    pub(super) value: String,
    pub(super) caption: String,
    pub(super) samples: Vec<f32>,
    pub(super) level: f32,
    pub(super) page: Option<Page>,
    /// The value needs the user to unlock it. The card becomes a button.
    pub(super) locked: bool,
}

impl App {
    pub(super) fn summary_cards(
        &mut self,
        ui: &mut egui::Ui,
        cards: [Summary; 4],
    ) -> Option<usize> {
        let mut unlocked = None;
        let count = if ui.available_width() < 740. { 2 } else { 4 };
        for (row, chunk) in cards.chunks(count).enumerate() {
            if row > 0 {
                ui.add_space(8.);
            }
            ui.columns(count, |cols| {
                for (col, (ui, c)) in cols.iter_mut().zip(chunk).enumerate() {
                    let i = row * count + col;
                    let t = reveal(ui, i as f32 * 0.055, 0.36);
                    let (r, resp) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 120.),
                        if c.page.is_some() || c.locked {
                            egui::Sense::click()
                        } else {
                            egui::Sense::hover()
                        },
                    );
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let hover = ui.ctx().animate_bool_with_time(
                        resp.id,
                        (c.page.is_some() || c.locked) && resp.hovered(),
                        0.16,
                    );
                    let r = r.translate(Vec2::new(
                        0.,
                        (1. - spring((age(ui) - i as f32 * 0.055) / 0.5)) * 32. - hover * 4.,
                    ));
                    ui.multiply_opacity(t);
                    paint_glass_surface(ui, r, 20.);
                    let p = ui.painter_at(r);
                    p.rect_filled(r, 20., with_alpha(c.color, (10. + hover * 15.) as u8));
                    let pos = |x, y| r.min + Vec2::new(x, y);
                    let badge = Rect::from_min_size(pos(14., 12.), Vec2::splat(28.));
                    p.rect_filled(badge, 9., with_alpha(c.color, 35));
                    paint_icon(ui, c.icon, c.color, badge.shrink(6.));
                    let label = |x, y, text: &str, size, color| {
                        p.text(
                            pos(x, y),
                            egui::Align2::LEFT_CENTER,
                            text,
                            egui::FontId::proportional(size),
                            color,
                        )
                    };
                    label(51., 26., c.title, 14., secondary());
                    if c.locked {
                        let at = Rect::from_center_size(
                            pos(r.width() - 26., 26.),
                            Vec2::splat(18. + hover * 3.),
                        );
                        p.circle_filled(
                            at.center(),
                            14. + hover * 2.,
                            with_alpha(c.color, (30. + hover * 40.) as u8),
                        );
                        paint_icon(ui, Icon::Lock, c.color, at);
                    }
                    label(
                        15.,
                        61.,
                        &c.value,
                        if r.width() < 175. {
                            18.
                        } else if r.width() < 270. {
                            21.
                        } else if r.width() > 335. {
                            32.
                        } else {
                            26.
                        },
                        secondary(),
                    );
                    label(15., 89., &c.caption, 12., c.color);
                    let w = r.width() - 32.;
                    if c.samples.len() > 1 && r.width() > 270. {
                        let max = c.samples.iter().copied().fold(0.01, f32::max);
                        let points: Vec<_> = c
                            .samples
                            .iter()
                            .enumerate()
                            .map(|(j, v)| {
                                pos(
                                    r.width()
                                        - 19.
                                        - (w * 0.36)
                                            * (1. - j as f32 / (c.samples.len() - 1).max(1) as f32),
                                    88. - 44. * t * v / max,
                                )
                            })
                            .collect();
                        area(&p, &points, r.top() + 94., c.color);
                    }
                    if c.level >= 0. && !matches!(c.icon, Icon::Network | Icon::Processes) {
                        let progress = c.level;
                        p.rect_filled(
                            Rect::from_min_size(pos(16., 105.), Vec2::new(w, 4.)),
                            2.,
                            with_alpha(c.color, 32),
                        );
                        p.rect_filled(
                            Rect::from_min_size(pos(16., 105.), Vec2::new(w * progress * t, 4.)),
                            2.,
                            c.color,
                        );
                    }
                    if c.page.is_none() && !c.locked {
                        continue;
                    }
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, c.title)
                    });
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        if let Some(page) = c.page {
                            self.page = page;
                        } else {
                            unlocked = Some(i);
                        }
                    }
                }
            });
        }
        unlocked
    }
}
