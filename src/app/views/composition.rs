//! Where physical memory goes, as one liquid bar and a legend that highlight each other.
use crate::app::{
    Color32, Icon, age, amber, blue, bytes, hardware::memory::Composition, muted, panel_icon,
    purple, secondary, shapes, spring, teal, tr, with_alpha,
};
use eframe::egui::{self, Pos2, Rect, Stroke, Vec2};

struct Part {
    name: &'static str,
    hint: &'static str,
    icon: Icon,
    color: Color32,
}

/// Neighbours use hues that stay apart with color blindness, so keep this order.
fn parts() -> [Part; 6] {
    [
        Part {
            name: tr("Aplicaciones", "Applications"),
            hint: tr("Lo que usan tus programas", "What your programs use"),
            icon: Icon::Processes,
            color: blue(),
        },
        Part {
            name: tr("Compartida", "Shared"),
            hint: tr(
                "Archivos temporales y memoria entre procesos",
                "Temporary files and memory between processes",
            ),
            icon: Icon::Layers,
            color: amber(),
        },
        Part {
            name: "Kernel",
            hint: tr("Estructuras internas de Linux", "Internal Linux structures"),
            icon: Icon::Shield,
            color: purple(),
        },
        Part {
            name: tr("Comprimida", "Compressed"),
            hint: tr(
                "Páginas de swap comprimidas en RAM",
                "Swap pages compressed in RAM",
            ),
            icon: Icon::Package,
            color: secondary(),
        },
        Part {
            name: tr("Caché", "Cache"),
            hint: tr(
                "Se libera sola cuando otra aplicación la necesita",
                "Released on its own when an app needs it",
            ),
            icon: Icon::Clock,
            color: teal(),
        },
        Part {
            name: tr("Libre", "Free"),
            hint: tr("Sin usar", "Unused"),
            icon: Icon::Memory,
            color: with_alpha(secondary(), 90),
        },
    ]
}

/// Widths that keep every present part visible and still fill the bar.
fn widths(values: &[u64; 6], width: f32, gap: f32) -> [f32; 6] {
    let present = values.iter().filter(|v| **v > 0).count();
    let total = values.iter().sum::<u64>().max(1) as f32;
    let minimum = 8.;
    let space = (width - gap * present.saturating_sub(1) as f32).max(0.);
    let mut result = values.map(|v| {
        if v == 0 {
            0.
        } else {
            (v as f32 / total * space).max(minimum)
        }
    });
    let extra = result.iter().sum::<f32>() - space;
    if extra > 0.
        && let Some(widest) = result.iter_mut().max_by(|a, b| a.total_cmp(b))
    {
        *widest = (*widest - extra).max(minimum);
    }
    result
}

pub(super) fn panel(ui: &mut egui::Ui, memory: &Composition) {
    panel_icon(
        ui,
        tr("Composición de la memoria", "Memory composition"),
        Icon::Layers,
        blue(),
        |ui| {
            let values = memory.parts();
            let parts = parts();
            let elapsed = age(ui);
            let ctx = ui.ctx().clone();
            let id = ui.scope_id().with(egui::IdSalt::new("composition"));
            let previous: Option<usize> = ui.data(|d| d.get_temp(id));
            let mut hovered = None;
            let lift: [f32; 6] = std::array::from_fn(|i| {
                let on = previous == Some(i);
                if crate::app::settings::current().reduce {
                    on as u8 as f32
                } else {
                    ctx.animate_bool_with_time(id.with(egui::IdSalt::new(i)), on, 0.18)
                }
            });
            let focus = lift.iter().copied().fold(0., f32::max);

            let (bar, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.), egui::Sense::hover());
            if ui.is_sizing_pass() {
                return;
            }
            let p = ui.painter().clone();
            let track = bar.shrink2(Vec2::new(0., 5.));
            let mut x = track.left();
            for (i, width) in widths(&values, track.width(), 3.).into_iter().enumerate() {
                if width <= 0. {
                    continue;
                }
                let part = &parts[i];
                let cell = Rect::from_min_size(
                    Pos2::new(x, track.top()),
                    Vec2::new(width, track.height()),
                );
                x += width + 3.;
                let resp = ui.interact(
                    cell.expand2(Vec2::new(1.5, 5.)),
                    id.with(egui::IdSalt::new(("cell", i))),
                    egui::Sense::hover(),
                );
                if resp.hovered() {
                    hovered = Some(i);
                }
                // Parts rise one after the other when the page opens.
                let t = spring((elapsed - 0.06 * i as f32) / 0.5);
                let shape = cell
                    .expand2(Vec2::new(0., 5. * lift[i]))
                    .with_min_y(cell.bottom() + 5. * lift[i] - (cell.height() + 10. * lift[i]) * t);
                let radius = 7. + 7. * lift[i];
                p.rect_filled(
                    shape,
                    radius,
                    part.color.gamma_multiply(1. - 0.5 * (focus - lift[i])),
                );
                // Reclaimable memory carries a hatch, so it never reads as occupied.
                if i == 4 {
                    let clip = p.with_clip_rect(shape.shrink(1.));
                    let mut at = shape.left() - shape.height();
                    while at < shape.right() {
                        clip.line_segment(
                            [
                                Pos2::new(at, shape.bottom()),
                                Pos2::new(at + shape.height(), shape.top()),
                            ],
                            Stroke::new(3., with_alpha(crate::app::primary(), 70)),
                        );
                        at += 11.;
                    }
                }
                if width > 34. && t > 0.6 {
                    crate::app::icons::paint_icon_on(
                        &p,
                        part.icon,
                        crate::app::primary(),
                        Rect::from_center_size(shape.center(), Vec2::splat(19. + 4. * lift[i])),
                    );
                }
                resp.on_hover_text(format!(
                    "{}  ·  {}\n{}",
                    part.name,
                    bytes(values[i]),
                    part.hint
                ));
            }
            ui.add_space(10.);
            let total = memory.total.max(1) as f32;
            super::grid(ui, 6, 176., 58., |i, r, resp| {
                if resp.hovered() {
                    hovered = Some(i);
                }
                let part = &parts[i];
                let h = lift[i];
                p.rect_filled(r, 15., with_alpha(part.color, (9. + 22. * h) as u8));
                shapes::badge(
                    &p,
                    r.left_center() + Vec2::new(27., 0.),
                    15.,
                    [6, 8, 5, 10, 7, 4][i],
                    part.icon,
                    if i == 5 { muted() } else { part.color },
                    h,
                );
                let width = r.width() - 60.;
                shapes::fit(
                    &p,
                    r.min + Vec2::new(52., 20.),
                    part.name,
                    12.,
                    muted(),
                    width,
                );
                shapes::fit(
                    &p,
                    r.min + Vec2::new(52., 39.),
                    &format!(
                        "{}  ·  {:.0}%",
                        bytes(values[i]),
                        values[i] as f32 / total * 100.
                    ),
                    15.,
                    secondary(),
                    width,
                );
                resp.clone().on_hover_text(part.hint);
            });
            if hovered != previous {
                ui.data_mut(|d| match hovered {
                    Some(i) => {
                        d.insert_temp(id, i);
                    }
                    None => d.remove::<usize>(id),
                });
                ctx.request_repaint();
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::widths;

    #[test]
    fn segments_fill_the_bar_and_small_ones_stay_visible() {
        for values in [
            [900, 50, 30, 0, 700, 20],
            [1, 1, 1, 1, 1_000_000, 1],
            [0, 0, 0, 0, 0, 5],
        ] {
            let result = widths(&values, 600., 3.);
            let present = values.iter().filter(|v| **v > 0).count() as f32;
            let sum: f32 = result.iter().sum();
            assert!((sum + 3. * (present - 1.) - 600.).abs() < 0.01);
            for (value, width) in values.iter().zip(result) {
                assert_eq!(*value == 0, width == 0.);
                assert!(width == 0. || width >= 8.);
            }
        }
    }
}
