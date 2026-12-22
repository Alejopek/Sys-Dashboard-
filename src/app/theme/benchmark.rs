//! Run with cargo test --release --locked benchmark_gallery -- --ignored --nocapture.
use super::*;
use crate::app::{install_palette, settings};
use egui::{Event, Modifiers, PointerButton, pos2, vec2};
use std::time::{Duration, Instant};

#[test]
#[ignore = "manual CPU and geometry benchmark"]
fn benchmark_gallery() {
    let previous = (settings::current(), settings::paused(), palette());
    let ctx = egui::Context::default();
    let mut app = App::new(&ctx);
    app.sound = false;
    app.paused = true;
    app.prefs.reduce = true;
    app.entered = Some((app.page, Instant::now() - Duration::from_secs(2)));
    let mut frame = eframe::Frame::_new_kittest();
    let mut time = 0.;
    let mut draw = |app: &mut App, events, switch: bool| {
        time += 1. / 60.;
        let input = egui::RawInput {
            time: Some(time),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 820.))),
            events,
            ..Default::default()
        };
        let start = Instant::now();
        let mut out = ctx.run_ui(input, |ui| {
            eframe::App::ui(app, ui, &mut frame);
            // Snapshot the old colors before the shell applies the pending mode.
            if switch && !app.theme_pending {
                app.set_light(&ctx, !app.light, pos2(890., 178.));
            }
        });
        out.textures_delta.clear();
        let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
        let elapsed = start.elapsed().as_secs_f64() * 1000.;
        let vertices: usize = primitives
            .iter()
            .map(|p| match &p.primitive {
                egui::epaint::Primitive::Mesh(mesh) => mesh.vertices.len(),
                _ => 0,
            })
            .sum();
        (elapsed, primitives.len(), vertices)
    };
    draw(
        &mut app,
        vec![Event::Key {
            key: egui::Key::Comma,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::CTRL,
        }],
        false,
    );
    assert!(app.panel.visible());
    for pos in [pos2(450., 245.), pos2(740., 567.), pos2(430., 345.)] {
        for down in [None, None, Some(true), Some(false), None] {
            let mut events = vec![Event::PointerMoved(pos)];
            if let Some(pressed) = down {
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
            draw(&mut app, events, false);
        }
    }
    assert_eq!(app.prefs.palette, 3);
    app.prefs.reduce = false;
    for animated in [false, true] {
        let mut samples = Vec::new();
        for _ in 0..4 {
            for i in 0..35 {
                samples.push(draw(&mut app, vec![], animated && i == 0));
            }
            draw(&mut app, vec![], false);
        }
        samples.sort_by(|a, b| a.0.total_cmp(&b.0));
        let n = samples.len();
        let mean = samples.iter().map(|s| s.0).sum::<f64>() / n as f64;
        let meshes = samples.iter().map(|s| s.1).sum::<usize>() / n;
        let vertices = samples.iter().map(|s| s.2).sum::<usize>() / n;
        eprintln!(
            "animated={animated} mean={mean:.3}ms p95={:.3}ms meshes={meshes} vertices={vertices}",
            samples[n * 95 / 100].0
        );
    }
    settings::activate(previous.0, previous.1);
    settings::record_times(&Default::default());
    install_palette(previous.2, previous.0.palette);
}
