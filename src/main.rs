#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod desktop;
mod http;
mod transfer;

use std::{error::Error, net::Ipv4Addr};

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        rfd::MessageDialog::new()
            .set_title("FileTran")
            .set_description(format!(
                "无法启动文件互传 / Could not start FileTran\n{error}"
            ))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let listener = std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    let shared = transfer::Transfer::new(listener.local_addr()?.port())?;
    listener.set_nonblocking(true)?;
    let listener = {
        let _guard = runtime.enter();
        tokio::net::TcpListener::from_std(listener)?
    };
    runtime.spawn(http::start(listener, shared.clone()));

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/FileTran.png"))?;
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_icon(icon)
        .with_title("FileTran · 文件互传")
        .with_inner_size([1020.0, 720.0])
        .with_min_inner_size([860.0, 620.0]);
    #[cfg(target_os = "linux")]
    let viewport = viewport.with_app_id("com.filetran.desktop");

    let options = eframe::NativeOptions {
        viewport,
        // Direct3D 12 uses the graphics drivers shipped with Windows on ARM.
        #[cfg(all(windows, target_arch = "aarch64"))]
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "FileTran",
        options,
        Box::new(|context| {
            Ok(Box::new(desktop::Desktop::new(
                context,
                shared,
                runtime.handle().clone(),
            )))
        }),
    )?;
    Ok(())
}
