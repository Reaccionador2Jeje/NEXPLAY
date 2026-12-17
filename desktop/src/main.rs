use eframe::egui;
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Stream,
    Settings,
}

enum BackgroundResult {
    Health(Result<String, String>),
    Providers(Result<String, String>),
}

struct NexplayApp {
    page: Page,
    gateway: String,
    host: String,
    game: String,
    status: String,
    health: String,
    providers: String,
    busy: bool,
    tx: Sender<BackgroundResult>,
    rx: Receiver<BackgroundResult>,
}

impl NexplayApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.spacing.item_spacing = egui::vec2(12.0, 12.0);
        style.spacing.button_padding = egui::vec2(14.0, 9.0);
        cc.egui_ctx.set_style(style);

        let (tx, rx) = mpsc::channel();
        Self {
            page: Page::Home,
            gateway: String::new(),
            host: String::new(),
            game: "Desktop".to_owned(),
            status: "Configura tu gateway para comenzar.".to_owned(),
            health: "Sin comprobar".to_owned(),
            providers: "Aún no se han consultado proveedores.".to_owned(),
            busy: false,
            tx,
            rx,
        }
    }

    fn request(&mut self, providers: bool) {
        let base = self.gateway.trim().trim_end_matches('/').to_owned();
        if !(base.starts_with("https://") || base.starts_with("http://localhost") || base.starts_with("http://127.0.0.1")) {
            self.status = "Usa una URL HTTPS (HTTP solo para localhost).".into();
            return;
        }
        self.busy = true;
        self.status = "Conectando con NEXPLAY…".into();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let path = if providers { "/api/providers" } else { "/healthz" };
            let result = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .map_err(|e| e.to_string())
                .and_then(|client| client.get(format!("{base}{path}")).header("Accept", "application/json").send().map_err(|e| e.to_string()))
                .and_then(|response| response.error_for_status().map_err(|e| e.to_string()))
                .and_then(|response| response.text().map_err(|e| e.to_string()))
                .map(|body| serde_json::from_str::<serde_json::Value>(&body)
                    .map(|json| serde_json::to_string_pretty(&json).unwrap_or(body.clone()))
                    .unwrap_or(body));
            let message = if providers { BackgroundResult::Providers(result) } else { BackgroundResult::Health(result) };
            let _ = tx.send(message);
        });
    }

    fn moonlight_binary() -> Option<PathBuf> {
        let names = ["moonlight", "moonlight-qt"];
        for directory in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
            for name in names {
                let candidate = directory.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }

    fn launch_stream(&mut self) {
        let host = self.host.trim();
        let game = self.game.trim();
        if host.is_empty() || game.is_empty() {
            self.status = "Introduce la dirección del host y el nombre de la aplicación.".into();
            return;
        }
        if host.chars().any(|c| c.is_whitespace() || c == '/' || c == '\\') || game.contains('\0') {
            self.status = "La dirección o el nombre de la aplicación no son válidos.".into();
            return;
        }

        let launched = if let Some(binary) = Self::moonlight_binary() {
            Command::new(binary)
                .arg("stream")
                .arg(host)
                .arg(game)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        } else if let Some(flatpak) = Self::find_program("flatpak") {
            Command::new(flatpak)
                .args(["run", "com.moonlight_stream.Moonlight", "stream", host, game])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        } else {
            self.status = "Moonlight no está instalado. Instala Moonlight para reproducir streams de Sunshine.".into();
            return;
        };

        self.status = match launched {
            Ok(_) => "Moonlight se inició. La conexión y el vídeo dependen de que el host Sunshine esté emparejado y disponible.".into(),
            Err(error) => format!("No se pudo iniciar Moonlight: {error}"),
        };
    }

    fn find_program(name: &str) -> Option<PathBuf> {
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|directory| directory.join(name))
            .find(|candidate| candidate.is_file())
    }

    fn card<R>(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(25, 30, 43))
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(48, 58, 78)))
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.label(egui::RichText::new(title).strong().size(16.0));
                ui.add_space(8.0);
                content(ui)
            })
            .inner
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("N").size(28.0).strong().color(egui::Color32::from_rgb(91, 169, 255)));
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("NEXPLAY").strong().size(18.0));
                ui.label(egui::RichText::new("ATDEV · CLOUD GAMING").small().weak());
            });
        });
        ui.add_space(28.0);
        for (label, page) in [
            ("⌂   Inicio", Page::Home),
            ("▷   Streaming", Page::Stream),
            ("⚙   Ajustes", Page::Settings),
        ] {
            let selected = self.page == page;
            if ui.selectable_label(selected, label).clicked() {
                self.page = page;
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.separator();
            ui.label(egui::RichText::new("NEXPLAY Desktop 0.2.0").small().weak());
            ui.label(egui::RichText::new("Linux · Rust").small().weak());
        });
    }

    fn home(&mut self, ui: &mut egui::Ui) {
        ui.heading("Tu centro de juego");
        ui.label(egui::RichText::new("Controla la conexión y descubre proveedores comunitarios.").color(egui::Color32::from_rgb(164, 176, 197)));
        ui.add_space(18.0);
        ui.columns(2, |columns| {
            Self::card(&mut columns[0], "Gateway", |ui| {
                ui.label("Estado de la API");
                ui.label(egui::RichText::new(&self.health).color(egui::Color32::from_rgb(116, 205, 161)));
                if ui.button("Comprobar conexión").clicked() { self.request(false); }
            });
            Self::card(&mut columns[1], "Proveedores", |ui| {
                ui.label("Directorio comunitario");
                ui.label("Consulta los hosts publicados en la red.");
                if ui.button("Descubrir proveedores").clicked() { self.request(true); }
            });
        });
        ui.add_space(14.0);
        Self::card(ui, "Respuesta del servicio", |ui| {
            ui.label(egui::RichText::new(&self.status).color(egui::Color32::LIGHT_BLUE));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
                ui.monospace(if self.providers.starts_with('{') || self.providers.starts_with('[') { &self.providers } else { &self.health });
            });
        });
    }

    fn stream(&mut self, ui: &mut egui::Ui) {
        ui.heading("Game streaming");
        ui.label("NEXPLAY utiliza Moonlight como cliente de vídeo para hosts Sunshine.");
        ui.add_space(14.0);
        Self::card(ui, "Conectar a un host", |ui| {
            ui.label("Dirección del host Sunshine");
            ui.text_edit_singleline(&mut self.host);
            ui.add_space(6.0);
            ui.label("Aplicación publicada en Sunshine");
            ui.text_edit_singleline(&mut self.game);
            ui.add_space(10.0);
            if ui.button(egui::RichText::new("▶  Iniciar streaming").strong()).clicked() {
                self.launch_stream();
            }
        });
        ui.add_space(14.0);
        Self::card(ui, "Motor de vídeo", |ui| {
            ui.label("La decodificación de vídeo y el transporte GameStream/Sunshine los realiza Moonlight.");
            ui.label("El cliente aprovecha los decodificadores compatibles del equipo (H.264, HEVC o AV1, según hardware y host).");
            ui.add_space(8.0);
            ui.label(egui::RichText::new(&self.status).color(egui::Color32::LIGHT_BLUE));
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Ajustes");
        ui.add_space(14.0);
        Self::card(ui, "Conexión NEXPLAY", |ui| {
            ui.label("URL del Worker o gateway");
            ui.text_edit_singleline(&mut self.gateway);
            ui.label(egui::RichText::new("Ejemplo: https://nexplay.example.workers.dev").small().weak());
        });
        ui.add_space(12.0);
        Self::card(ui, "Acerca de", |ui| {
            ui.label("NEXPLAY Desktop es el cliente gráfico Linux de AtDev.");
            ui.label("La API de control y el transporte de vídeo son componentes separados.");
        });
    }
}

impl eframe::App for NexplayApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(message) = self.rx.try_recv() {
            self.busy = false;
            match message {
                BackgroundResult::Health(Ok(value)) => {
                    self.health = "Gateway disponible".into();
                    self.status = "Conexión correcta.".into();
                    self.providers = value;
                }
                BackgroundResult::Health(Err(error)) => {
                    self.health = "Sin conexión".into();
                    self.status = format!("Error de gateway: {error}");
                }
                BackgroundResult::Providers(Ok(value)) => {
                    self.providers = value;
                    self.status = "Directorio de proveedores actualizado.".into();
                }
                BackgroundResult::Providers(Err(error)) => {
                    self.status = format!("No se pudieron consultar proveedores: {error}");
                }
            }
        }

        egui::SidePanel::left("navigation")
            .exact_width(220.0)
            .frame(egui::Frame::side_top_panel(&ctx.style()).fill(egui::Color32::from_rgb(17, 21, 31)).inner_margin(16.0))
            .show(ctx, |ui| self.sidebar(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).fill(egui::Color32::from_rgb(13, 17, 26)).inner_margin(24.0))
            .show(ctx, |ui| {
                if self.busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Procesando solicitud…");
                    });
                }
                egui::ScrollArea::vertical().show(ui, |ui| match self.page {
                    Page::Home => self.home(ui),
                    Page::Stream => self.stream(ui),
                    Page::Settings => self.settings(ui),
                });
            });
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 760.0])
            .with_min_inner_size([820.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "NEXPLAY",
        options,
        Box::new(|cc| Ok(Box::new(NexplayApp::new(cc)))),
    )
}
