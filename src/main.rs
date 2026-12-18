#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
fn main() {
    use nova_rust::{desk::Desk, native, storage};
    use std::sync::Arc;
    struct Host {
        web: Option<(String, wry::WebView)>,
        ui: Desk,
        worker: Option<std::thread::JoinHandle<()>>,
    }
    impl eframe::App for Host {
        fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            self.ui.frame(ctx);
            if let (Some(url), Some(r)) = (&self.ui.browser, self.ui.browser_rect) {
                let p = ctx.pixels_per_point();
                let bounds = wry::Rect {
                    position: wry::dpi::PhysicalPosition::new(
                        (r.min.x * p) as i32,
                        (r.min.y * p) as i32,
                    )
                    .into(),
                    size: wry::dpi::PhysicalSize::new(
                        (r.width() * p) as u32,
                        (r.height() * p) as u32,
                    )
                    .into(),
                };
                if let Some((u, w)) = &self.web {
                    if url == u {
                        let _ = w.set_bounds(bounds);
                        return;
                    }
                }
                let result = wry::WebViewBuilder::new()
                    .with_url(url)
                    .with_bounds(bounds)
                    .with_navigation_handler(|s| s.starts_with("https://") || s == "about:blank")
                    .with_new_window_req_handler(|_| false)
                    .build_as_child(frame);
                match result {
                    Ok(w) => self.web = Some((url.clone(), w)),
                    Err(x) => {
                        self.ui.browser = None;
                        native::error(&format!("WebView2 • {x}"));
                    }
                }
            } else {
                self.web = None
            }
        }
        fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
            self.ui.bus.lock().unwrap().shutdown = true;
            if let Some(h) = self.worker.take() {
                let _ = h.join();
            }
            self.ui.events(&egui::Context::default());
            self.ui.save()
        }
    }
    if native::running() {
        return;
    }
    let dir = storage::home();
    let d = match storage::load(&dir) {
        Ok(d) => d,
        Err(x) => {
            native::error(&format!(
                "Не удалось открыть данные в {}. Файлы сохранены без изменений. {x}",
                dir.display()
            ));
            return;
        }
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1190., 820.])
            .with_min_inner_size([920., 600.])
            .with_title("Nova Rust"),
        ..Default::default()
    };
    if let Err(x) = eframe::run_native(
        "Nova Rust",
        options,
        Box::new(move |cc| {
            let mut ui = Desk::new(d, dir);
            ui.save();
            let bus = Arc::clone(&ui.bus);
            let ctx = cc.egui_ctx.clone();
            let worker = std::thread::spawn(move || unsafe { native::run(bus, ctx) });
            Ok(Box::new(Host {
                web: None,
                ui,
                worker: Some(worker),
            }))
        }),
    ) {
        native::error(&x.to_string())
    }
}
#[cfg(not(windows))]
fn main() {
    println!("Native overlay requires Windows x64. Run cargo test for headless tests.")
}
