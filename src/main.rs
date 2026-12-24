mod app;
use app::App;
use eframe::egui;

/// By default glibc raises these limits after every large image, and then each thread that
/// decoded one keeps megabytes that nobody uses.
fn return_freed_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            safe fn mallopt(option: i32, value: i32) -> i32;
        }
        const M_TRIM_THRESHOLD: i32 = -1;
        const M_MMAP_THRESHOLD: i32 = -3;
        mallopt(M_TRIM_THRESHOLD, 1 << 20);
        mallopt(M_MMAP_THRESHOLD, 1 << 20);
    }
}

/// The preferred graphics card. A Vulkan driver that draws with the processor uses several times
/// more of it than OpenGL, so without a real card this fails and OpenGL takes over.
fn pick_card(
    cards: &[wgpu::Adapter],
    surface: Option<&wgpu::Surface<'_>>,
    preference: wgpu::PowerPreference,
) -> Result<wgpu::Adapter, String> {
    cards
        .iter()
        .filter(|card| surface.is_none_or(|surface| card.is_surface_supported(surface)))
        .filter_map(|card| Some((rank(card.get_info().device_type, preference)?, card)))
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, card)| card.clone())
        .ok_or_else(|| "no graphics card with Vulkan".into())
}

/// Lower is better. `None` is never used.
fn rank(kind: wgpu::DeviceType, preference: wgpu::PowerPreference) -> Option<u8> {
    use wgpu::DeviceType::{Cpu, DiscreteGpu, IntegratedGpu, Other, VirtualGpu};
    let fast = preference == wgpu::PowerPreference::HighPerformance;
    match kind {
        IntegratedGpu => Some(u8::from(fast)),
        DiscreteGpu => Some(u8::from(!fast)),
        VirtualGpu => Some(2),
        Other => Some(3),
        Cpu => None,
    }
}

fn main() -> eframe::Result {
    return_freed_memory();
    // An AppImage starts it through a link, and process lists would show the name of the link.
    let _ = std::fs::write("/proc/self/comm", env!("CARGO_PKG_NAME"));
    if std::env::args().any(|arg| arg == app::tray::RESIDENT_FLAG) {
        app::tray::run_resident();
        return Ok(());
    }
    app::tray::retire_resident();
    let page = app::tray::requested_page();
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("sys-dashboard")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../assets/hicolor/256x256/apps/sys-dashboard.png"
                ))
                .expect("icono PNG"),
            )
            .with_transparent(true)
            .with_inner_size([1100., 820.])
            .with_min_inner_size([760., 600.]),
        ..Default::default()
    };
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        let preference =
            wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::LowPower);
        setup.power_preference = preference;
        // By default wgpu reserves blocks for games, near 240 MB here. Integrated graphics take
        // them from the memory of the system.
        let device = setup.device_descriptor.clone();
        setup.device_descriptor = std::sync::Arc::new(move |card| wgpu::DeviceDescriptor {
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..device(card)
        });
        setup.native_adapter_selector = Some(std::sync::Arc::new(move |cards, surface| {
            pick_card(cards, surface, preference)
        }));
    }
    options.wgpu_options.surface = eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY;
    let use_gl = std::env::var_os("SYSDASH_OPENGL").is_some();
    if use_gl {
        options.renderer = eframe::Renderer::Glow;
    }
    let result = eframe::run_native(
        "Sys Dashboard",
        options,
        Box::new(move |cc| {
            let mut app = App::new(&cc.egui_ctx);
            if let Some(page) = page {
                app.open_page(page);
            }
            Ok(Box::new(app))
        }),
    );
    // winit only allows one event loop per process. Retry once with a fresh one.
    if !use_gl && matches!(result, Err(eframe::Error::Wgpu(_))) {
        use std::os::unix::process::CommandExt;
        if let Ok(path) = app::tray::executable() {
            let error = std::process::Command::new(path)
                .args(std::env::args_os().skip(1))
                .env("SYSDASH_OPENGL", "1")
                .exec();
            eprintln!("OpenGL fallback failed: {error}");
        }
    }
    // Every graphics resource goes away with this process image.
    if app::tray::should_stay() {
        let error = app::tray::relaunch([app::tray::RESIDENT_FLAG.to_owned()]);
        eprintln!("SysDash tray: {error}");
    }
    result
}

// Cargo does not run the tests of a patched dependency.
#[cfg(test)]
#[path = "../vendor/eframe/src/native/unchanged.rs"]
mod unchanged;

#[cfg(test)]
mod tests {
    use super::rank;
    use wgpu::{DeviceType, PowerPreference};

    #[test]
    fn software_vulkan_is_never_used() {
        for preference in [PowerPreference::LowPower, PowerPreference::HighPerformance] {
            assert_eq!(rank(DeviceType::Cpu, preference), None);
        }
        let low = |kind| rank(kind, PowerPreference::LowPower);
        let high = |kind| rank(kind, PowerPreference::HighPerformance);
        assert!(low(DeviceType::IntegratedGpu) < low(DeviceType::DiscreteGpu));
        assert!(high(DeviceType::DiscreteGpu) < high(DeviceType::IntegratedGpu));
    }
}
