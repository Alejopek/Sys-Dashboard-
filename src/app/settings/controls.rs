//! Interactive controls shared by the panel and its sections.
use super::current;
use crate::app::{
    Icon, feedback, heat, muted, paint_icon, primary, purple, secondary, tr, with_alpha,
};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Stroke, Ui, Vec2, vec2,
};

pub(super) fn label(p: &Painter, at: Pos2, text: impl ToString, size: f32, c: Color32) {
    p.text(at, Align2::LEFT_CENTER, text, FontId::proportional(size), c);
}
pub(super) fn center(p: &Painter, at: Pos2, text: impl ToString, size: f32, c: Color32) {
    p.text(
        at,
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(size),
        c,
    );
}
pub(super) fn outline(p: &Painter, r: Rect, radius: f32, c: Color32) {
    p.rect_stroke(r, radius, Stroke::new(1.5, c), egui::StrokeKind::Inside);
}
pub(super) fn gear(p: &Painter, at: Pos2, c: Color32, angle: f32) {
    p.circle_stroke(at, 6.3, Stroke::new(3.8, c));
    for i in 0..8 {
        let dir = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4 + angle);
        p.line_segment([at + dir * 6., at + dir * 11.], Stroke::new(3.6, c));
    }
}
pub(super) fn animate(ui: &Ui, resp: &Response, value: bool) -> f32 {
    if current().reduce {
        value as u8 as f32
    } else {
        ui.ctx()
            .animate_bool_with_time(resp.id.with(egui::IdSalt::new("on")), value, 0.24)
    }
}
pub(super) fn control(
    ui: &Ui,
    r: Rect,
    title: &str,
    selected: Option<bool>,
    c: Color32,
) -> (Response, f32) {
    let resp = ui
        .interact(
            r,
            ui.scope_id().with(egui::IdSalt::new(title)),
            egui::Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| match selected {
        Some(on) => egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, title),
        None => egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), title),
    });
    if resp.has_focus() {
        outline(ui.painter(), r.expand(2.), 16., c);
    }
    let hover = if current().reduce {
        resp.hovered() as u8 as f32
    } else {
        ui.ctx()
            .animate_bool_with_time(resp.id, resp.hovered(), 0.16)
    };
    (resp, hover)
}
pub(super) fn button(ui: &Ui, r: Rect, title: &str, c: Color32, filled: bool) -> bool {
    let (resp, h) = control(ui, r, title, None, c);
    ui.painter().rect_filled(
        r,
        20.,
        if filled {
            c.lerp_to_gamma(secondary(), h * 0.16)
        } else {
            with_alpha(c, (22. + h * 22.) as u8)
        },
    );
    center(
        ui.painter(),
        r.center(),
        title,
        14.,
        if filled { primary() } else { c },
    );
    resp.clicked()
}
pub(super) fn slot(r: Rect, i: usize, count: usize) -> Rect {
    let w = (r.width() + 10.) / count as f32;
    Rect::from_min_size(r.min + vec2(w * i as f32, 0.), vec2(w - 10., r.height()))
}
pub(super) fn tile(ui: &Ui, r: Rect, title: &str, selected: bool, c: Color32) -> (bool, f32) {
    let (resp, h) = control(ui, r, title, Some(selected), c);
    let p = ui.painter();
    p.rect_filled(
        r,
        18.,
        if selected {
            with_alpha(c, 38)
        } else {
            with_alpha(secondary(), (12. + h * 15.) as u8)
        },
    );
    if selected {
        outline(p, r, 18., with_alpha(c, 185));
    }
    (resp.clicked(), h)
}
pub(super) fn switch(
    ui: &Ui,
    r: Rect,
    icon: Icon,
    title: &str,
    desc: &str,
    value: &mut bool,
    c: Color32,
) {
    let (resp, h) = control(ui, r, title, Some(*value), c);
    if resp.clicked() {
        *value = !*value;
    }
    let t = animate(ui, &resp, *value);
    let p = ui.painter();
    p.rect_filled(r, 18., with_alpha(c, (16. + t * 8. + h * 12.) as u8));
    let at = r.left_center() + vec2(32., 0.);
    p.circle_filled(at, 18. + 2. * h, with_alpha(c, 28));
    paint_icon(
        ui,
        icon,
        c,
        Rect::from_center_size(at, Vec2::splat(20. + h * 3.)),
    );
    label(
        p,
        r.left_center() + vec2(60., -10.),
        title,
        15.,
        secondary(),
    );
    label(p, r.left_center() + vec2(60., 11.), desc, 12., muted());
    knob(p, r.right_center() - vec2(38., 0.), t, c);
}
pub(super) fn knob(p: &Painter, at: Pos2, t: f32, c: Color32) {
    let (shift, size) = feedback::squash(t);
    p.rect_filled(
        Rect::from_center_size(at, vec2(44., 24.)),
        12.,
        with_alpha(secondary(), 52).lerp_to_gamma(c, t),
    );
    p.rect_filled(
        Rect::from_center_size(at + vec2(shift, 0.), size),
        12.,
        secondary().lerp_to_gamma(primary(), t),
    );
}
pub(super) fn ram_slider(ui: &Ui, r: Rect, value: &mut usize) {
    let p = ui.painter();
    p.rect_filled(r, 18., with_alpha(purple(), 16));
    let title = tr("RAM en rojo", "Red RAM threshold");
    label(p, r.min + vec2(18., 21.), title, 15., secondary());
    let track = r
        .shrink2(vec2(23., 0.))
        .with_min_y(r.top() + 34.)
        .with_max_y(r.bottom() - 6.);
    let resp = ui
        .interact(
            track.expand2(vec2(12., 0.)),
            ui.scope_id().with(egui::IdSalt::new("ram_limit")),
            egui::Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if let Some(pos) = resp.interact_pointer_pos() {
        *value = (((pos.x - track.left()) / track.width()).clamp(0., 1.) * 50.).round() as usize;
        resp.request_focus();
    }
    if resp.has_focus() {
        outline(p, r, 18., purple());
        crate::app::activity::keep_arrows(ui, &resp);
        ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                *value = value.saturating_sub(1);
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                *value = (*value + 1).min(50);
            }
        });
    }
    resp.widget_info(|| egui::WidgetInfo::slider(true, *value as f64, title));
    let text = if *value == 0 {
        "Auto".to_owned()
    } else {
        format!("{} %", value)
    };
    p.text(
        r.right_top() + vec2(-18., 21.),
        Align2::RIGHT_CENTER,
        text,
        FontId::proportional(15.),
        purple(),
    );
    for i in 0..100 {
        let pos = |i: usize| track.left_center() + vec2(track.width() * i as f32 / 100., 0.);
        p.line_segment(
            [pos(i), pos(i + 1) + vec2(0.6, 0.)],
            Stroke::new(6., heat(i as f32 / 99.)),
        );
    }
    let knob = track.left_center() + vec2(track.width() * *value as f32 / 50., 0.);
    p.circle_filled(knob, if resp.hovered() { 11. } else { 9. }, secondary());
    p.circle_filled(knob, 5., primary());
    resp.on_hover_text(tr(
        "Porcentaje de RAM total para llegar al rojo. Auto usa el máximo visible.",
        "Share of total RAM that turns red. Auto uses the highest visible usage.",
    ));
}
