mod app;
use app::App;
use eframe::egui;

fn main() -> eframe::Result {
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
        setup.power_preference =
            wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::LowPower);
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
