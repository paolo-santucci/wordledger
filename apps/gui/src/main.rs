#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(test)]
mod acceptance_tests;
mod app;
mod backup;
mod backup_model;
mod backup_view;
mod backup_worker;
#[allow(dead_code, unused_imports, reason = "the feature views use these")]
mod features;
#[allow(dead_code, reason = "the feature views use these")]
mod forms;
mod i18n;
mod main_view;
mod manual;
mod messages;
#[allow(dead_code, reason = "the document and template views use these")]
mod preview_thread;
#[cfg(test)]
mod recovery_guide_tests;
mod restore;
mod restore_view;
#[allow(dead_code, reason = "the feature views use these")]
mod shell;
mod startup;
mod startup_view;
mod view_model;
#[allow(dead_code, unused_imports, reason = "the feature views use these")]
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
            .with_title("WordLegger")
            .with_inner_size(egui::vec2(1440.0, 900.0))
            .with_min_inner_size(egui::vec2(900.0, 640.0)),
        ..Default::default()
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "WordLegger",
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
