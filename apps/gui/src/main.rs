#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(test)]
mod a11y_dump_m6;
#[cfg(test)]
mod acceptance_m6_tests;
#[cfg(test)]
mod acceptance_plan_b_tests;
#[cfg(test)]
mod acceptance_tests;
mod app;
mod backup;
mod backup_model;
mod backup_view;
mod backup_worker;
mod executor;
mod features;
mod forms;
mod help;
mod i18n;
#[cfg(test)]
mod layout_tests;
mod main_view;
mod manual;
mod messages;
#[cfg(test)]
mod perf_m6;
mod preview_thread;
#[cfg(test)]
mod recovery_guide_tests;
mod restore;
mod restore_view;
mod shell;
mod startup;
mod startup_view;
#[cfg(any(test, feature = "ui-sweep"))]
mod sweep;
mod system_theme;
mod view_model;
mod widgets;
mod worker;

use eframe::egui;

use app::App;

fn requested_backends() -> wgpu::Backends {
    if cfg!(windows) {
        wgpu::Backends::DX12 | wgpu::Backends::VULKAN
    } else {
        wgpu::Backends::VULKAN
    }
}

fn native_options() -> eframe::NativeOptions {
    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut wgpu_options.wgpu_setup {
        // Respect an explicit WGPU_BACKEND override (e.g. Vulkan under Wine).
        setup.instance_descriptor.backends = requested_backends().with_env();
    }
    eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        wgpu_options,
        viewport: egui::ViewportBuilder::default()
            .with_title("WordLedger")
            // Matches the .desktop file and icon name so the shell shows the app icon.
            .with_app_id("com.paolosantucci.WordLedger")
            .with_inner_size(egui::vec2(1440.0, 900.0))
            .with_min_inner_size(egui::vec2(900.0, 640.0)),
        ..Default::default()
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "WordLedger",
        native_options(),
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use wl_backend_api::AccessMode;
    #[test]
    fn permission_increases_and_restrictions_are_distinct() {
        assert!(AccessMode::ReadWrite.rank() > AccessMode::ReadOnly.rank());
        assert!(AccessMode::ReadOnly.rank() > AccessMode::Disabled.rank());
    }

    #[test]
    fn requests_the_vulkan_backend() {
        assert!(requested_backends().contains(wgpu::Backends::VULKAN));
    }
}
