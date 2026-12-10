use eframe::egui;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

struct Probe { adapter: String, confirmed: Arc<AtomicBool> }
impl eframe::App for Probe {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("WordLegger / Wine rendering test");
            ui.label(&self.adapter);
            ui.separator();
            ui.label("Check that this text and button are rendered correctly.");
            if ui.button("Confirm rendering and close").clicked() {
                self.confirmed.store(true, Ordering::SeqCst);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }
}
fn main() -> eframe::Result<()> {
    assert!(cfg!(target_os = "windows"));
    let confirmed = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&confirmed);
    let opts = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default().with_inner_size([600.0, 220.0]),
        ..Default::default()
    };
    eframe::run_native("WordLegger rendering smoke test", opts, Box::new(move |cc| {
        let info = cc.wgpu_render_state.as_ref().expect("wgpu required").adapter.get_info();
        assert_eq!(info.backend, wgpu::Backend::Vulkan);
        assert_eq!(info.device_type, wgpu::DeviceType::Cpu, "CPU Vulkan adapter required: {info:?}");
        Ok(Box::new(Probe { adapter: format!("{} | {:?} | {:?}", info.name, info.backend, info.device_type), confirmed: flag }))
    }))?;
    if confirmed.load(Ordering::SeqCst) { println!("WORDLEGGER_WGPU_CPU_OK"); }
    else { std::process::exit(2); }
    Ok(())
}
