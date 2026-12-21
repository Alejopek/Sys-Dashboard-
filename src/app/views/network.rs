use super::{stat, tile};
use crate::app::feedback::Cue;
use crate::app::{
    App, Icon, amber, average, blue, bytes, chart_scaled, feedback, muted, panel_icon, purple,
    secondary, speed, teal, tr,
};
use eframe::egui::{self, Vec2};
use std::collections::VecDeque;

impl App {
    pub(crate) fn network_page(&mut self, ui: &mut egui::Ui) {
        Self::page_title(
            ui,
            tr("Red", "Network"),
            tr(
                "Tráfico en tiempo real y calidad de conexión",
                "Live traffic and connection quality",
            ),
        );
        let rate = |title, icon, color, value, h: &VecDeque<f32>| {
            let mut s = stat(
                title,
                icon,
                color,
                speed(value),
                trf!("Media  {}", "Avg  {}", speed(average(h) as u64)),
                -1.,
            );
            s.samples = h.iter().copied().collect();
            s
        };
        let delay = |title, color, v: Option<f32>, caption: &str, h: &VecDeque<f32>| {
            let mut s = stat(
                title,
                Icon::Network,
                color,
                v.map_or(tr("N/D", "N/A").into(), |v| format!("{v:.1} ms")),
                caption.into(),
                -1.,
            );
            s.samples = h.iter().copied().collect();
            s
        };
        self.summary_cards(
            ui,
            [
                rate(
                    tr("Descarga", "Download"),
                    Icon::Download,
                    teal(),
                    self.sample.down,
                    &self.download_history,
                ),
                rate(
                    tr("Subida", "Upload"),
                    Icon::Upload,
                    blue(),
                    self.sample.up,
                    &self.upload_history,
                ),
                delay(
                    "Ping",
                    purple(),
                    self.ping_ms,
                    tr("Hacia 1.1.1.1", "To 1.1.1.1"),
                    &self.latency_history,
                ),
                delay(
                    "Jitter",
                    amber(),
                    self.jitter_ms,
                    tr("Variación del ping", "Ping variation"),
                    &self.jitter_history,
                ),
            ],
        );
        ui.add_space(16.);
        let (down, up) = self.networks.iter().fold((0, 0), |(d, u), (_, n)| {
            (d + n.total_received(), u + n.total_transmitted())
        });
        ui.columns(2, |cols| {
            for (i, title, icon, c, h, total) in [
                (
                    0,
                    tr("Descarga", "Download"),
                    Icon::Download,
                    teal(),
                    &self.download_history,
                    down,
                ),
                (
                    1,
                    tr("Subida", "Upload"),
                    Icon::Upload,
                    blue(),
                    &self.upload_history,
                    up,
                ),
            ] {
                panel_icon(&mut cols[i], title, icon, c, |ui| {
                    let peak = h.iter().copied().fold(0., f32::max);
                    ui.label(
                        egui::RichText::new(trf!(
                            "Pico  {}    ·    Total  {}",
                            "Peak  {}    ·    Total  {}",
                            speed(peak as u64),
                            bytes(total)
                        ))
                        .size(13.)
                        .color(c),
                    );
                    chart_scaled(ui, h, c);
                });
            }
        });
        ui.add_space(16.);
        panel_icon(
            ui,
            tr("Interfaces e IP", "Interfaces and IPs"),
            Icon::Network,
            purple(),
            |ui| {
                if self.interfaces.is_empty() {
                    ui.label(tr(
                        "Sin direcciones IPv4 detectadas",
                        "No IPv4 addresses found",
                    ));
                }
                for address in &self.interfaces {
                    let mut parts = address.split(" · ");
                    let (kind, name, ip) = (
                        parts.next().unwrap_or(""),
                        parts.next().unwrap_or(""),
                        parts.next().unwrap_or(""),
                    );
                    let data = self
                        .networks
                        .iter()
                        .find(|(key, _)| key.as_os_str() == name)
                        .map(|(_, n)| n);
                    let (r, response) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 64.),
                        egui::Sense::click(),
                    );
                    let p = ui.painter_at(r);
                    tile(&p, r, purple(), response.hovered());
                    for (x, label, value, c) in [
                        (0.025, kind, name.to_string(), purple()),
                        (0.21, "IPv4", ip.into(), secondary()),
                        (
                            0.54,
                            tr("Recibido", "Received"),
                            data.map_or("—".into(), |n| bytes(n.total_received())),
                            teal(),
                        ),
                        (
                            0.78,
                            tr("Enviado", "Sent"),
                            data.map_or("—".into(), |n| bytes(n.total_transmitted())),
                            blue(),
                        ),
                    ] {
                        let pos = r.left_center() + Vec2::new(x * r.width(), 0.);
                        p.text(
                            pos - Vec2::new(0., 11.),
                            egui::Align2::LEFT_CENTER,
                            label,
                            egui::FontId::proportional(12.),
                            muted(),
                        );
                        p.text(
                            pos + Vec2::new(0., 10.),
                            egui::Align2::LEFT_CENTER,
                            value,
                            egui::FontId::monospace(if r.width() > 800. { 16. } else { 13. }),
                            c,
                        );
                    }
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(tr("Copiar dirección IP", "Copy IP address"))
                        .clicked()
                    {
                        ui.ctx()
                            .copy_text(ip.split('/').next().unwrap_or(ip).into());
                        if self.sound {
                            feedback::play(Cue::Enable);
                        }
                    }
                }
            },
        );
    }
}
