//! The bar between the hero and the content: back, sections, search and order.
use super::{Place, Stage, id, look, motion::OPEN, order::Order, touch};
use crate::app::{
    Color32, Icon, activity::keep_arrows, icons::paint_icon_on, primary, processes::search_box,
    secondary, settings, tertiary, tr, with_alpha,
};
use eframe::egui::{self, Painter, Pos2, Rect, Stroke, Ui, Vec2, vec2};

/// Glyphs on a track with a pill that slides to the chosen one. Returns the clicked position.
fn ribbon(
    ui: &Ui,
    p: &Painter,
    r: Rect,
    part: &str,
    current: usize,
    stops: &[(Color32, &str)],
    glyph: impl Fn(&Painter, usize, Pos2, f32, Color32),
) -> Option<usize> {
    let count = stops.len();
    let step = r.width() / count as f32;
    let resp = ui
        .interact(r, id(part, 0), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, stops[current].1));
    let place = |at: Pos2| (((at.x - r.left()) / step).max(0.) as usize).min(count - 1);
    let mut choice = resp
        .interact_pointer_pos()
        .filter(|_| resp.clicked())
        .map(place);
    if resp.has_focus() {
        keep_arrows(ui, &resp);
        ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) && current > 0 {
                choice = Some(current - 1);
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) && current + 1 < count {
                choice = Some(current + 1);
            }
        });
        p.rect_stroke(
            r.expand(2.),
            20.,
            Stroke::new(1.5, stops[current].0),
            egui::StrokeKind::Outside,
        );
    }
    let still = settings::current().reduce;
    let at =
        ui.ctx()
            .animate_value_with_time(resp.id, current as f32, if still { 0. } else { 0.26 });
    // A rescan may have removed the section where it was.
    let at = at.min(count as f32 - 1.);
    let color = stops[at as usize]
        .0
        .lerp_to_gamma(stops[(at.ceil() as usize).min(count - 1)].0, at.fract());
    p.rect_filled(r, 18., with_alpha(secondary(), 14));
    let stretch = (current as f32 - at).abs().min(1.);
    let pill = Rect::from_center_size(
        r.left_center() + vec2(step * (at + 0.5), 0.),
        vec2(step - 4. + 12. * stretch, r.height() - 6. - 6. * stretch),
    );
    p.rect_filled(pill.intersect(r.shrink(2.)), 15., color);
    let hovered = resp.hover_pos().map(place);
    for (i, (tone, _)) in stops.iter().enumerate() {
        let near = (1. - (at - i as f32).abs()).clamp(0., 1.);
        let lift = ui.ctx().animate_value_with_time(
            resp.id.with(egui::IdSalt::new(i)),
            f32::from(hovered == Some(i)),
            if still { 0. } else { 0.14 },
        );
        glyph(
            p,
            i,
            r.left_center() + vec2(step * (i as f32 + 0.5), -lift * (1. - near)),
            17. + 2. * lift.max(near),
            tone.lerp_to_gamma(primary(), near),
        );
    }
    if let Some(i) = hovered {
        // Under the glyph, since the track is one wide widget.
        let mut stop = resp;
        stop.interact_rect =
            Rect::from_min_size(r.min + vec2(step * i as f32, 0.), vec2(step, r.height()));
        stop.on_hover_text(stops[i].1);
    }
    choice
}

fn sorting(p: &Painter, i: usize, at: Pos2, size: f32, color: Color32) {
    match Order::ALL[i] {
        Order::Name => {
            p.text(
                at,
                egui::Align2::CENTER_CENTER,
                "Az",
                egui::FontId::proportional(size * 0.86),
                color,
            );
        }
        Order::Size => {
            for (row, width) in [0.8, 0.52, 0.26].into_iter().enumerate() {
                let start = at + vec2(-0.4, (row as f32 - 1.) * 0.27) * size;
                p.line_segment(
                    [start, start + vec2(width * size, 0.)],
                    Stroke::new(size * 0.15, color),
                );
            }
        }
        Order::Recent => {
            let r = Rect::from_center_size(at, Vec2::splat(size));
            paint_icon_on(p, Icon::Clock, color, r);
        }
    }
}

impl Stage<'_> {
    /// Returns the place of the search, where the results grow from.
    pub(super) fn toolbar(&mut self, ui: &mut Ui, r: Rect) -> Rect {
        let folders = &self.library.folders;
        let place = self.view.motion.place;
        // The sections slide in from the left with a folder, and the order from the right.
        let motion = &mut self.view.motion;
        let shown = [matches!(place, Place::Folder(_)), place != Place::Shelf];
        self.moving |= motion.bar.advance(shown.map(f32::from), self.dt, OPEN);
        let [inside, listed] = motion.bar.at.map(|t| t.clamp(0., 1.));
        let current = motion.section;
        let sort = Rect::from_min_size(
            r.right_top() - vec2(108. * listed, 0.),
            vec2(108., r.height()),
        );
        let step = ((r.width() - 300.) / folders.len() as f32).clamp(25., 42.);
        let sections = Rect::from_min_size(
            r.min + vec2(44. - 30. * (1. - inside), 0.),
            vec2(step * folders.len() as f32, r.height()),
        );
        let mut search = r.with_min_x(r.left() + (sections.width() + 52.) * inside);
        search.max.x = (r.right() - 116. * listed).max(search.min.x);

        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("applications-search")
                .max_rect(search),
        );
        let focus = std::mem::take(&mut self.view.focus);
        search_box(
            &mut child,
            &mut self.view.query,
            search.width(),
            6.,
            |width| {
                if width < 210. {
                    tr("Buscar", "Search")
                } else {
                    tr(
                        "Buscar por nombre o por lo que hace",
                        "Search by name or by what it does",
                    )
                }
            },
            focus,
        );
        if place == Place::Results
            && self.view.selected.is_none()
            && !self.covered
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && ui.memory(|m| m.focused().is_none())
        {
            self.view.selected = self.view.cache.shown.first().copied();
        }

        if inside > 0.5 {
            // Uncovered by the search as it moves away.
            let mut p = ui
                .painter()
                .with_clip_rect(r.expand(4.).with_max_x(search.left() - 6.));
            p.multiply_opacity(2. * inside - 1.);
            let stops = folders.iter().map(|f| (look(f.kind).2, f.kind.label()));
            let stops: Vec<_> = stops.collect();
            let back = sections.left_center() - vec2(26., 0.);
            let left = self.back_button(ui, &p, back, stops[current].0);
            let glyph = |p: &Painter, i: usize, at, size, color| {
                paint_icon_on(
                    p,
                    look(folders[i].kind).0,
                    color,
                    Rect::from_center_size(at, Vec2::splat(size)),
                );
            };
            if let Some(i) = ribbon(ui, &p, sections, "sections", current, &stops, glyph)
                && !self.again
            {
                self.view.open = Some(folders[i].kind);
            }
            if left {
                self.view.open = None;
                let focused = ui.memory(|m| m.has_focus(id("back", 0)));
                self.view.motion.heir = focused.then(|| id("folder", current));
            }
        }
        if listed > 0.5 {
            let mut p = ui.painter().clone();
            p.multiply_opacity(2. * listed - 1.);
            let stops = Order::ALL.map(|order| (tertiary(), order.label()));
            let current = self.view.order as usize;
            if let Some(i) = ribbon(ui, &p, sort, "order", current, &stops, sorting)
                && !self.again
            {
                self.view.order = Order::ALL[i];
            }
        }
        search
    }

    fn back_button(&self, ui: &Ui, p: &Painter, at: Pos2, color: Color32) -> bool {
        let title = tr("Volver a las secciones", "Back to the sections");
        let resp = ui
            .interact(
                Rect::from_center_size(at, Vec2::splat(36.)),
                id("back", 0),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let hover = touch(ui, &resp, title, false);
        p.circle_filled(at, 18., with_alpha(color, (26. + 40. * hover) as u8));
        let tip = at - vec2(3. + 2.5 * hover, 0.);
        p.add(egui::Shape::line(
            vec![tip + vec2(5., -5.5), tip, tip + vec2(5., 5.5)],
            Stroke::new(2., color),
        ));
        resp.on_hover_text(title).clicked()
    }
}
