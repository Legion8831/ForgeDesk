mod animation;
mod audio;
mod design;
mod hardware;
mod keys;
mod lighting;
mod naga;
mod session;
mod settings;
mod tray;
mod worker;
use eframe::egui::{self, Color32, RichText};
use settings::Settings;
use std::{sync::OnceLock, time::Duration};
use worker::{Event, Job, Worker};

struct App {
    hide_to_tray: bool,
    naga: naga::Mouse,
    session: session::Session,
    appearance: design::Appearance,
    lighting_name: String,
    worker: Worker,
    settings: Settings,
    devices: hardware::DeviceStatus,
    audio: audio::Snapshot,
    page: usize,
    status: String,
    error: bool,
    battery: String,
    mixer: bool,
    mic: bool,
    mappings: bool,
    profile: String,
    profiles: Vec<String>,
    new_key: String,
    new_action: String,
    macro_mode: bool,
    rgb_usage: u8,
    rgb_color: [u8; 3],
    route_channel: String,
    remember_routes: bool,
    screenshot: Option<String>,
    frames: u64,
    oled_cache_key: (String, String, String),
    oled_texture: Option<egui::TextureHandle>,
}
impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut appearance = design::Appearance::load();
        let args: Vec<_> = std::env::args().collect();
        if let Some(theme) = args
            .iter()
            .position(|s| s == "--theme")
            .and_then(|i| args.get(i + 1))
            .and_then(|s| s.parse::<usize>().ok())
        {
            appearance.theme = theme.min(design::THEMES.len() - 1);
        }
        appearance.apply(&cc.egui_ctx);
        let worker = Worker::new();
        let _ = worker.tx.send(Job::Refresh);
        let screenshot = args
            .iter()
            .position(|s| s == "--screenshot")
            .and_then(|i| args.get(i + 1))
            .cloned();
        let (session, startup_error) = match session::Session::load() {
            Ok(s) => (s, None),
            Err(e) => (
                session::Session::default(),
                Some(format!("Cannot restore session: {e}")),
            ),
        };
        if screenshot.is_none() {
            for job in session.jobs() {
                let _ = worker.tx.send(Job::Replay(Box::new(job), 15));
            }
        }
        let is_screenshot = screenshot.is_some();
        Self {
            hide_to_tray: false,
            naga: naga::Mouse::new(is_screenshot),
            settings: session.settings.clone(),
            session,
            appearance,
            lighting_name: "Custom".into(),
            worker,

            devices: Default::default(),
            audio: Default::default(),
            page: args
                .iter()
                .position(|s| s == "--page")
                .and_then(|i| args.get(i + 1))
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0)
                .min(7),
            status: startup_error
                .clone()
                .unwrap_or_else(|| "Restoring last session…".into()),
            error: startup_error.is_some(),
            battery: "Not queried".into(),
            mixer: false,
            mic: false,
            mappings: false,
            profile: "My setup".into(),
            profiles: settings::profiles(),
            new_key: "F6".into(),
            new_action: "CTRL+C, CTRL+V".into(),
            macro_mode: true,
            rgb_usage: 4,
            rgb_color: [255, 170, 60],
            route_channel: "game".into(),
            remember_routes: false,
            screenshot,
            frames: 0,
            oled_cache_key: (String::new(), String::new(), String::new()),
            oled_texture: None,
        }
    }
    pub(crate) fn on_window_reopen(&mut self, ctx: &egui::Context) {
        self.appearance.apply(ctx);
        self.oled_texture = None;
    }
    pub(crate) fn poll_background(&mut self) {
        while let Ok(event) = self.worker.rx.try_recv() {
            match event {
                Event::Status(s, e) => {
                    self.status = s;
                    self.error = e;
                }
                Event::Devices(d) => self.devices = d,
                Event::Audio(s) => {
                    self.audio = s;
                }
                Event::Battery(b) => self.battery = b,
                Event::Running(a, m, k) => {
                    if self.mappings && !k && self.screenshot.is_none() {
                        if let Err(e) = self.session.remember(&Job::StopKeys, &self.settings) {
                            self.result(Err(e));
                        }
                    }
                    self.mixer = a;
                    self.mic = m;
                    self.mappings = k;
                }
            }
        }
        self.naga.poll();
    }
    fn accent(&self) -> Color32 {
        design::palette(self.appearance.theme).accent
    }
    fn send(&mut self, job: Job) {
        if self.screenshot.is_none() {
            if let Err(e) = self.session.remember(&job, &self.settings) {
                self.result(Err(e.context("Could not save session")));
                return;
            }
        }
        let _ = self.worker.tx.send(job);
        self.status = "Applying…".into();
        self.error = false;
    }
    fn result(&mut self, r: anyhow::Result<String>) {
        match r {
            Ok(s) => {
                self.status = s;
                self.error = false
            }
            Err(e) => {
                self.status = e.to_string();
                self.error = true
            }
        }
    }
    fn header(ui: &mut egui::Ui, title: &str, sub: &str) {
        ui.label(RichText::new(title).size(23.).strong());
        ui.label(RichText::new(sub).color(ui.visuals().weak_text_color()));
        ui.add_space(10.);
    }
    fn overview(&mut self, ui: &mut egui::Ui) {
        let p = design::palette(self.appearance.theme);
        design::heading(
            ui,
            "Your workspace",
            "Your devices, sound and shortcuts. All in one place.",
            p,
        );
        ui.add_space(12.);
        design::label(ui, "DEVICES", p);
        self.device_card(ui, 0, p);
        ui.separator();
        self.device_card(ui, 1, p);
        ui.separator();
        self.device_card(ui, 2, p);
        ui.separator();
        ui.add_space(10.);
        design::full_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                design::label(ui, "YOUR SOUND", p);
                design::pill(
                    ui,
                    if self.mixer {
                        "Mixer running"
                    } else {
                        "Mixer stopped"
                    },
                    self.mixer,
                    p,
                );
            });
            ui.label(
                RichText::new("A separate space for every sound.")
                    .size(23.)
                    .strong(),
            );
            ui.label(
                RichText::new("Game, Chat, Media and Aux. Tune the balance to suit your desk.")
                    .color(p.muted),
            );
            ui.add_space(8.);
            ui.columns(4, |cols| {
                for (i, name) in ["GAME", "CHAT", "MEDIA", "AUX"].iter().enumerate() {
                    cols[i].label(RichText::new(*name).size(11.).color(p.muted));
                    cols[i].label(
                        RichText::new(format!("{}%", self.settings.volumes[i]))
                            .size(25.)
                            .color(p.accent),
                    );
                }
            });
            ui.small("Chosen channel levels; use Apply output and levels to send changes.");
            if design::primary(ui, "Open audio mixer", p, true).clicked() {
                self.page = 3;
            }
        });
        ui.add_space(10.);
        ui.columns(2, |cols| {
            design::full_card(&mut cols[0], p, |ui| {
                design::label(ui, "MAKE IT YOURS", p);
                ui.label(
                    RichText::new(design::THEMES[self.appearance.theme])
                        .size(20.)
                        .strong(),
                );
                ui.label(RichText::new("Nine themes. Choose your atmosphere.").color(p.muted));
                if ui.button("Change appearance").clicked() {
                    self.page = 6;
                }
            });
            design::full_card(&mut cols[1], p, |ui| {
                design::label(ui, "CURRENT WORKSPACE", p);
                ui.label(RichText::new(&self.profile).size(20.).strong());
                ui.label(
                    RichText::new(format!("{} saved profiles", self.profiles.len())).color(p.muted),
                );
                if ui.button("Manage profiles").clicked() {
                    self.page = 5;
                }
            });
        });
        ui.add_space(8.);
        ui.collapsing("Connection details", |ui| {
            for detail in &self.devices.details {
                ui.monospace(detail);
            }
            ui.label("Keep the headset dongle in USB mode. Refresh devices after reconnecting.");
            ui.small("USB detection confirms presence, not write permissions.");
        });
    }
    fn device_card(&mut self, ui: &mut egui::Ui, device: u8, p: design::Palette) {
        let (connected, icon, name, sub, page) = match device {
            0 => (
                self.devices.apex,
                1,
                "Apex 5",
                "Lighting · OLED · Key bindings",
                1,
            ),
            1 => (
                self.devices.arctis,
                2,
                "Arctis 7X",
                "Battery · Sidetone · Microphone",
                2,
            ),
            _ => (
                self.naga.connected,
                7,
                "Naga V2 HyperSpeed",
                "Thumb grid · DPI · Polling rate",
                7,
            ),
        };
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(54., 64.), egui::Sense::hover());
            design::icon(ui.painter(), r.center(), icon, p.accent, 28.);
            ui.vertical(|ui| {
                ui.strong(name);
                ui.label(RichText::new(sub).color(p.muted));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Open controls").clicked() {
                    self.page = page;
                }
                design::pill(
                    ui,
                    if connected {
                        "Connected"
                    } else {
                        "Not connected"
                    },
                    connected,
                    p,
                );
            });
        });
    }
    fn keyboard(&mut self, ui: &mut egui::Ui) {
        let p = design::palette(self.appearance.theme);
        design::heading(
            ui,
            "Apex 5",
            "Find your colors. Make every key feel like yours.",
            p,
        );
        design::full_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                design::label(ui, "LIGHTING PREVIEW", p);
                design::pill(ui, &self.lighting_name, true, p);
            });
            if let Some(key) = design::keyboard(ui, &self.settings, Some(self.rgb_usage), p) {
                self.rgb_usage = key;
                self.rgb_color = self
                    .settings
                    .overrides
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, c)| *c)
                    .unwrap_or(self.settings.color);
            }
            ui.small("Click a key to select it. This previews your chosen colors, not a hardware readback.");
            ui.horizontal_wrapped(|ui| {
                if design::primary(ui, "Apply lighting", p, self.devices.apex).clicked() {
                    self.send(Job::Rgb(self.settings.clone()));
                }
                if ui
                    .add_enabled(
                        self.devices.apex,
                        egui::Button::new("Restore onboard lighting"),
                    )
                    .clicked()
                {
                    self.send(Job::RestoreRgb);
                }
                if !self.devices.apex {
                    ui.label(RichText::new("Connect your keyboard to apply").color(p.muted));
                }
            });
        });
        ui.add_space(6.);
        design::full_card(ui, p, |ui| {
            design::label(ui, "COLOR COLLECTION", p);
            ui.horizontal_wrapped(|ui| {
                for preset in design::PRESETS {
                    if design::swatch(ui, preset, p).clicked() {
                        design::apply_preset(&mut self.settings, preset);
                        self.lighting_name = preset.name.into();
                        self.status =
                            format!("{} selected. Click Apply lighting when ready.", preset.name);
                        self.error = false;
                    }
                }
            });
            ui.add_space(4.);
            ui.horizontal_wrapped(|ui| {
                ui.label("Base color");
                if ui
                    .color_edit_button_srgb(&mut self.settings.color)
                    .changed()
                {
                    self.lighting_name = "Custom".into();
                }
                ui.add(
                    egui::Slider::new(&mut self.settings.brightness, 0.0..=1.0).text("Brightness"),
                );
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Motion");
                for effect in ["Static", "Breathe", "Rainbow"] {
                    ui.selectable_value(&mut self.settings.effect, effect.into(), effect);
                }
            });
            ui.small("Schemes use per-key colors. Clear overrides for a uniform base color or full-keyboard rainbow.");
            ui.collapsing("Selected key & overrides", |ui| {
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("ledkey")
                        .selected_text(hid_label(self.rgb_usage))
                        .show_ui(ui, |ui| {
                            for (name, code) in led_keys() {
                                ui.selectable_value(&mut self.rgb_usage, *code, name);
                            }
                        });
                    ui.color_edit_button_srgb(&mut self.rgb_color);
                    if ui.button("Set key color").clicked() {
                        self.settings
                            .overrides
                            .retain(|(k, _)| *k != self.rgb_usage);
                        self.settings
                            .overrides
                            .push((self.rgb_usage, self.rgb_color));
                        self.lighting_name = "Custom".into();
                    }
                    if ui.button("Clear overrides").clicked() {
                        self.settings.overrides.clear();
                        self.lighting_name = "Custom".into();
                    }
                });
                ui.label(format!(
                    "{} custom key colors",
                    self.settings.overrides.len()
                ));
            });
        });
        ui.add_space(6.);
        design::full_card(ui, p, |ui| {
            design::label(ui, "OLED STUDIO", p);
            ui.horizontal(|ui| {
                for mode in ["Text", "Image", "Clock"] {
                    ui.selectable_value(&mut self.settings.oled_mode, mode.into(), mode);
                }
            });
            if self.settings.oled_mode == "Image" {
                ui.label("Image path · GIF, PNG, JPEG or BMP");
                ui.add(
                    egui::TextEdit::singleline(&mut self.settings.oled_path)
                        .desired_width(ui.available_width()),
                );
                if animation::is_gif(&self.settings.oled_path) {
                    ui.small("Apply to play the GIF on your keyboard.");
                }
            } else if self.settings.oled_mode == "Text" {
                ui.add(
                    egui::TextEdit::multiline(&mut self.settings.oled_text)
                        .desired_rows(4)
                        .desired_width(360.),
                );
                ui.small("Four lines, 16 characters each. Basic Latin text.");
            } else {
                ui.small("Preview example. The keyboard clock uses your computer's local time.");
            }
            let cache_key = (
                self.settings.oled_mode.clone(),
                self.settings.oled_path.clone(),
                self.settings.oled_text.clone(),
            );
            if self.oled_texture.is_none() || self.oled_cache_key != cache_key {
                let preview = if self.settings.oled_mode == "Image" {
                    if animation::is_gif(&self.settings.oled_path) {
                        hardware::text_pixels("GIF PLAYBACK")
                    } else {
                        hardware::image_pixels(&self.settings.oled_path)
                            .unwrap_or_else(|_| vec![0; 5120])
                    }
                } else if self.settings.oled_mode == "Clock" {
                    hardware::text_pixels("09:41:00\nMon 16 Nov")
                } else {
                    hardware::text_pixels(&self.settings.oled_text)
                };
                let pixels: Vec<Color32> = preview
                    .iter()
                    .map(|&v| {
                        if v >= 128 {
                            Color32::WHITE
                        } else {
                            Color32::BLACK
                        }
                    })
                    .collect();
                let image = egui::ColorImage {
                    size: [128, 40],
                    pixels,
                };
                self.oled_texture = Some(ui.ctx().load_texture(
                    "oled-preview",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
                self.oled_cache_key = cache_key;
            }
            let scale = (ui.available_width() / 128.).min(3.);
            let (r, _) =
                ui.allocate_exact_size(egui::vec2(128. * scale, 40. * scale), egui::Sense::hover());
            ui.painter().rect_filled(r, 7., Color32::BLACK);
            if let Some(tex) = &self.oled_texture {
                ui.painter().image(
                    tex.id(),
                    r.shrink(2.),
                    egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
                    Color32::WHITE,
                );
            }
            ui.horizontal_wrapped(|ui| {
                if design::primary(ui, "Send to OLED", p, self.devices.apex).clicked() {
                    self.send(Job::Oled(self.settings.clone()));
                }
                if ui
                    .add_enabled(self.devices.apex, egui::Button::new("Clear display"))
                    .clicked()
                {
                    let mut s = self.settings.clone();
                    s.oled_mode = "Text".into();
                    s.oled_text.clear();
                    self.send(Job::Oled(s));
                }
            });
            ui.small("Keep ForgeDesk open for animations and the live clock.");
        });
    }
    fn headset(&mut self, ui: &mut egui::Ui) {
        Self::header(
            ui,
            "Arctis 7X",
            "Hardware controls through the USB wireless dongle",
        );
        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.battery).size(28.).color(self.accent()));
            if ui
                .add_enabled(self.devices.arctis, egui::Button::new("Read battery"))
                .clicked()
            {
                self.send(Job::Battery);
            }
        });
        if !self.devices.arctis {
            ui.colored_label(
                if design::palette(self.appearance.theme).light {
                    Color32::from_rgb(149, 88, 28)
                } else {
                    Color32::from_rgb(242, 204, 133)
                },
                "Expected USB ID 1038:12d7. Connect the dongle in USB mode, then refresh.",
            );
        }
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.settings.sidetone, 0..=18).text("Sidetone"));
            if ui
                .add_enabled(self.devices.arctis, egui::Button::new("Save sidetone"))
                .clicked()
            {
                self.send(Job::Sidetone(self.settings.sidetone));
            }
        });
        ui.horizontal(|ui| {
            ui.add(
                egui::Slider::new(&mut self.settings.sleep, 0..=90).text("Sleep timer / minutes"),
            );
            if ui
                .add_enabled(self.devices.arctis, egui::Button::new("Save timer"))
                .clicked()
            {
                self.send(Job::Sleep(self.settings.sleep));
            }
        });
        ui.small("0 disables the sleep timer. Values shown are your chosen settings, not a hardware readback.");
        ui.separator();
        ui.label(RichText::new("MICROPHONE").color(self.accent()));
        choose_endpoint(
            ui,
            "Microphone",
            "source",
            &mut self.settings.source,
            &self.audio.sources,
        );
        choose_endpoint(
            ui,
            "Playback reference",
            "mic-output",
            &mut self.settings.output,
            &self.audio.sinks,
        );
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.settings.mic_volume, 0..=100).text("Input level"));
            ui.checkbox(&mut self.settings.mic_mute, "Mute");
            if ui.button("Apply mic level").clicked() {
                self.send(Job::MicVolume(self.settings.clone(), self.mic));
            }
        });
        if ui
            .add_enabled(
                !self.mic,
                egui::Button::new("Enable voice noise suppression"),
            )
            .clicked()
        {
            self.send(Job::Mic(self.settings.clone()));
        }
        if self.mic {
            ui.colored_label(
                self.accent(),
                "Voice filter active. Choose ForgeDesk-Microphone in your voice app.",
            );
            if ui.button("Stop voice filter").clicked() {
                self.send(Job::StopMic);
            }
        }
        ui.label("Voice processing uses PipeWire's WebRTC filter. No microphone audio is recorded. For echo cancellation, route the voice app's playback to ForgeDesk voice-reference.");
        ui.label("EQ and game/chat balance are software controls on the Mixer page. Physical ChatMix dial integration is not included for the original 7X.");
    }
    fn mixer(&mut self, ui: &mut egui::Ui) {
        Self::header(
            ui,
            "Audio mixer",
            "Separate game, chat, music and everything else",
        );
        choose_endpoint(
            ui,
            "Headphones / output",
            "output",
            &mut self.settings.output,
            &self.audio.sinks,
        );
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.mixer, egui::Button::new("Start mixer"))
                .clicked()
            {
                self.send(Job::StartAudio(self.settings.clone()));
            }
            if ui.button("Stop & restore").clicked() {
                self.send(Job::StopAudio);
            }
            if ui
                .add_enabled(self.mixer, egui::Button::new("Use Game as default"))
                .clicked()
            {
                self.send(Job::DefaultGame);
            }
            ui.colored_label(
                if self.mixer {
                    self.accent()
                } else {
                    Color32::GRAY
                },
                if self.mixer { "RUNNING" } else { "STOPPED" },
            );
        });
        if self.mixer {
            let live = self.audio.mixer_output.as_deref();
            let label = self
                .audio
                .sinks
                .iter()
                .find(|e| Some(e.name.as_str()) == live)
                .map(|e| e.label.as_str())
                .unwrap_or("Disconnected");
            ui.label(format!("Live mixer output → {label}"));
            if live != Some(self.settings.output.as_str()) {
                ui.colored_label(
                    Color32::YELLOW,
                    "Selected output differs. Click Apply output and levels to switch.",
                );
            }
            for stream in self.audio.streams.clone() {
                if stream.channel().is_some() {
                    continue;
                }
                let destination = self
                    .audio
                    .sinks
                    .iter()
                    .find(|e| e.name == stream.sink)
                    .map(|e| e.label.as_str())
                    .unwrap_or(&stream.sink)
                    .to_owned();
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        Color32::YELLOW,
                        format!("{} bypasses the sliders → {destination}", stream.name),
                    );
                    if !stream.binary.is_empty() && stream.rule(&self.settings.routes).is_none() {
                        if ui.button("Remember → Game").clicked() {
                            self.settings
                                .routes
                                .push((stream.route_key(), "game".into()));
                            self.send(Job::Rules(self.settings.routes.clone()));
                        }
                    } else if stream.binary.is_empty() && ui.button("Move to Game").clicked() {
                        self.send(Job::Route(stream.index, "game".into()));
                    }
                });
            }
        }
        let p = design::palette(self.appearance.theme);
        ui.add_space(6.);
        ui.columns(4, |columns| {
            for (i, ch) in audio::CHANNELS.iter().enumerate() {
                design::full_card(&mut columns[i], p, |ui| {
                    ui.vertical_centered(|ui| {
                        design::label(ui, &ch.to_uppercase(), p);
                        ui.label(
                            RichText::new(format!("{}", self.settings.volumes[i]))
                                .size(34.)
                                .strong()
                                .color(p.accent),
                        );
                        ui.horizontal(|ui| {
                            ui.add_space((ui.available_width() - 36.).max(0.) / 2.);
                            ui.spacing_mut().slider_width = 150.;
                            ui.add(
                                egui::Slider::new(&mut self.settings.volumes[i], 0..=100)
                                    .vertical()
                                    .show_value(false),
                            );
                        });
                        ui.small("PERCENT");
                        let count = self
                            .audio
                            .streams
                            .iter()
                            .filter(|s| s.channel() == Some(*ch))
                            .count();
                        ui.small(format!("{count} streams"));
                    });
                });
            }
        });
        ui.add_space(6.);
        ui.add(
            egui::Slider::new(&mut self.settings.balance, -1.0..=1.0)
                .text("Balance: -1 Game / 0 Both / +1 Chat"),
        );
        if ui
            .add_enabled(self.mixer, egui::Button::new("Apply output and levels"))
            .clicked()
        {
            self.send(Job::Volumes(self.settings.clone()));
        }
        ui.collapsing("10-band equalizer",|ui|{
   ui.horizontal(|ui|{if ui.button("Flat").clicked(){self.settings.eq=[0.;10];}
if ui.button("Bass lift").clicked(){self.settings.eq=[3.,3.,2.,0.,0.,0.,0.,0.,0.,0.];}
if ui.button("Voice clarity").clicked(){self.settings.eq=[-3.,-2.,-1.,0.,1.,2.,3.,2.,0.,-1.];}});
   ui.horizontal(|ui|{for(i,f)in audio::FREQS.iter().enumerate(){ui.vertical(|ui|{ui.add(egui::Slider::new(&mut self.settings.eq[i],-12.0..=12.0).vertical().step_by(0.5));ui.small(if *f>=1000{format!("{}k",f/1000)}else{f.to_string()});});}});
   ui.small("Stop and start the mixer to apply EQ changes. Automatic preamp reduction provides headroom for boosted bands.");
  });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("APP ROUTING").color(self.accent()));
            if ui
                .add_enabled(self.mixer, egui::Button::new("Remember Discord → Chat"))
                .clicked()
            {
                self.settings.routes.retain(|(b, _)| b != "Discord");
                self.settings.routes.push(("Discord".into(), "chat".into()));
                self.send(Job::Rules(self.settings.routes.clone()));
            }
            if ui.button("Refresh streams").clicked() {
                self.send(Job::Refresh);
            }
        });
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("route-channel")
                .selected_text(&self.route_channel)
                .show_ui(ui, |ui| {
                    for ch in audio::CHANNELS {
                        ui.selectable_value(&mut self.route_channel, ch.into(), ch);
                    }
                });
            ui.checkbox(&mut self.remember_routes, "Remember app route");
            ui.small("Routing a remembered app updates its rule.");
        });
        for stream in self.audio.streams.clone() {
            ui.horizontal(|ui| {
                ui.label(&stream.name);
                ui.small(&stream.binary);
                let destination = match stream.sink.as_str() {
                    "forgedesk.eq" => "EQ (bypasses sliders)",
                    name => name.strip_prefix("forgedesk.").unwrap_or("Other output"),
                };
                ui.label(format!("→ {destination}"))
                    .on_hover_text(&stream.sink);
                let remembered = stream.rule(&self.settings.routes).is_some();
                if ui
                    .add_enabled(self.mixer, egui::Button::new("Route here"))
                    .clicked()
                {
                    if (self.remember_routes || remembered) && !stream.binary.is_empty() {
                        self.settings
                            .routes
                            .retain(|(b, _)| *b != stream.route_key());
                        self.settings
                            .routes
                            .push((stream.route_key(), self.route_channel.clone()));
                        self.send(Job::Rules(self.settings.routes.clone()));
                    } else {
                        self.send(Job::Route(stream.index, self.route_channel.clone()));
                    }
                }
            });
        }
        if self.audio.streams.is_empty() {
            ui.label("Play sound in an app, then refresh to see it here.");
        }
        ui.collapsing("Remembered routes", |ui| {
            for (b, c) in &self.settings.routes {
                ui.label(format!("{b} → {c}"));
            }
            if ui.button("Clear remembered routes").clicked() {
                self.settings.routes.clear();
                self.send(Job::Rules(vec![]));
            }
            ui.small(
                "Save your profile to keep these routes. They run only while the mixer is active.",
            );
        });
    }
    fn bindings(&mut self, ui: &mut egui::Ui) {
        Self::header(
            ui,
            "Keys & macros",
            "Software mappings for the Apex 5 on Wayland or X11",
        );
        ui.label("Enable optional input permissions during installation. Mappings apply only while ForgeDesk is open and enabled.");
        ui.colored_label(self.accent(), "Emergency stop: Ctrl + Alt + Esc");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("trigger")
                .selected_text(&self.new_key)
                .show_ui(ui, |ui| {
                    for (n, _) in keys::NAMES {
                        ui.selectable_value(&mut self.new_key, (*n).into(), *n);
                    }
                });
            ui.checkbox(&mut self.macro_mode, "Macro sequence");
        });
        ui.text_edit_singleline(&mut self.new_action);
        ui.small("Remap: one key, e.g. F9. Macro: CTRL+C, CTRL+V. Separate chords with commas; combine keys with +.");
        if ui.button("Add binding").clicked() {
            let b = keys::Binding {
                trigger: self.new_key.clone(),
                action: self.new_action.clone(),
                macro_mode: self.macro_mode,
            };
            match keys::parse(&b) {
                Ok(_) => {
                    self.settings.bindings.retain(|v| v.trigger != b.trigger);
                    self.settings.bindings.push(b);
                }
                Err(e) => self.result(Err(e)),
            }
        }
        let mut remove = None;
        for (i, b) in self.settings.bindings.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.monospace(format!("{} → {}", b.trigger, b.action));
                ui.label(if b.macro_mode { "macro" } else { "remap" });
                if ui.small_button("Remove").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.settings.bindings.remove(i);
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.mappings, egui::Button::new("Enable mappings"))
                .clicked()
            {
                self.send(Job::StartKeys(self.settings.clone()));
            }
            if ui
                .add_enabled(self.mappings, egui::Button::new("Stop mappings"))
                .clicked()
            {
                self.send(Job::StopKeys);
            }
            ui.colored_label(
                if self.mappings {
                    self.accent()
                } else {
                    Color32::GRAY
                },
                if self.mappings { "ACTIVE" } else { "OFF" },
            );
        });
        ui.small("Stop and enable mappings again after editing. Macros use brief 20 ms press/release intervals. Esc, Ctrl and Alt cannot be used as triggers.");
    }
    fn profiles(&mut self, ui: &mut egui::Ui) {
        Self::header(
            ui,
            "Profiles & setup",
            "Keep your setup local, in plain JSON",
        );
        let mut autostart = session::autostart_enabled();
        if ui
            .checkbox(&mut autostart, "Launch ForgeDesk when I log in")
            .changed()
        {
            self.result(session::set_autostart(autostart).map(|_| "Login startup updated.".into()));
        }
        ui.label("Applied settings are saved automatically and restored when ForgeDesk opens. Stopping a feature disables its restoration.");
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.profile);
            if ui.button("Save current settings").clicked() {
                let r = self
                    .settings
                    .save(&self.profile)
                    .map(|_| "Profile saved.".into());
                self.result(r);
                self.profiles = settings::profiles();
            }
        });
        for p in self.profiles.clone() {
            ui.horizontal(|ui|{ui.label(&p);if ui.button("Load").clicked(){match Settings::load(&p){Ok(s)=>{self.settings=s;self.lighting_name="Custom profile".into();self.profile=p.clone();self.status="Profile loaded. Apply lighting, OLED, headset settings and restart the mixer/mappings as needed.".into();self.error=false;},Err(e)=>self.result(Err(e))}}});
        }
        ui.label("Loading changes the controls without immediately writing to devices. Apply the parts you want from each page.");
        ui.separator();
        ui.label("Runtime: PipeWire + pipewire-pulse + pactl. The GUI uses native Wayland with an X11 fallback.");
        ui.label("Permissions: the supplied rules grant your active desktop session access to these two USB models. Keyboard remapping needs the separate optional input rules.");
        if ui.button("Stop and remove ForgeDesk audio").clicked() {
            self.send(Job::StopAudio);
        }
        ui.small("Stops the mixer and voice filter, removes leftover devices and clears audio startup jobs.");
        ui.label("Firmware updating, GG cloud services and recording are not included. This is an independent app, not a SteelSeries product.");
    }
    fn appearance_page(&mut self, ui: &mut egui::Ui) {
        let p = design::palette(self.appearance.theme);
        design::heading(
            ui,
            "Appearance",
            "Choose the look of your workspace. Device settings stay as they are.",
            p,
        );
        let before = (self.appearance.theme, self.appearance.large_text);
        let width = (ui.available_width() - 24.) / 3.;
        for start in [0, 3, 6] {
            ui.columns(3, |cols| {
                for (i, column) in cols.iter_mut().enumerate() {
                    let index = start + i;
                    let t = design::palette(index);
                    let (r, response) =
                        column.allocate_exact_size(egui::vec2(width, 120.), egui::Sense::click());
                    column.painter().rect_filled(r, 4., t.card);
                    column.painter().rect_stroke(
                        r,
                        4.,
                        egui::Stroke::new(
                            if self.appearance.theme == index {
                                2.
                            } else {
                                1_f32
                            },
                            if self.appearance.theme == index {
                                p.accent
                            } else {
                                p.border
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    let mini = egui::Rect::from_min_size(
                        r.min + egui::vec2(14., 14.),
                        egui::vec2(width - 28., 64.),
                    );
                    column.painter().rect_filled(mini, 6., t.bg);
                    column.painter().rect_filled(
                        egui::Rect::from_min_size(mini.min, egui::vec2(30., 64.)),
                        6.,
                        t.sidebar,
                    );
                    column.painter().rect_filled(
                        egui::Rect::from_min_size(
                            mini.min + egui::vec2(6., 12.),
                            egui::vec2(18., 5.),
                        ),
                        2.,
                        t.accent,
                    );
                    for row in 0..3 {
                        column.painter().rect_filled(
                            egui::Rect::from_min_size(
                                mini.min + egui::vec2(40., 12. + row as f32 * 18.),
                                egui::vec2(width - 90., 9.),
                            ),
                            3.,
                            if row == 0 { t.accent } else { t.border },
                        );
                    }
                    column.painter().text(
                        r.left_bottom() + egui::vec2(16., -20.),
                        egui::Align2::LEFT_CENTER,
                        design::THEMES[index],
                        egui::FontId::proportional(14.),
                        t.text,
                    );
                    if response.clicked() {
                        self.appearance.theme = index;
                    }
                }
            });
            ui.add_space(8.);
        }
        design::full_card(ui, p, |ui| {
            ui.checkbox(&mut self.appearance.large_text, "Larger text");
            ui.label(RichText::new("Appearance is remembered automatically. Lighting schemes are on the Keyboard page.").color(p.muted));
        });
        if before != (self.appearance.theme, self.appearance.large_text) {
            self.appearance.apply(ui.ctx());
            let r = self.appearance.save().map(|_| "Appearance saved.".into());
            self.result(r);
        }
    }
}
fn choose_endpoint(
    ui: &mut egui::Ui,
    label: &str,
    id: &str,
    selected: &mut String,
    items: &[audio::Endpoint],
) {
    ui.vertical(|ui| {
        ui.label(
            RichText::new(label)
                .size(12.)
                .color(ui.visuals().weak_text_color()),
        );
        let text = items
            .iter()
            .find(|e| e.name == *selected)
            .map(|e| e.label.as_str())
            .unwrap_or("Choose a device…");
        egui::ComboBox::from_id_salt(id)
            .selected_text(text)
            .width(ui.available_width().min(520.))
            .show_ui(ui, |ui| {
                for e in items {
                    ui.selectable_value(selected, e.name.clone(), &e.label);
                }
            });
    });
}
fn led_keys() -> &'static [(String, u8)] {
    static KEYS: OnceLock<Vec<(String, u8)>> = OnceLock::new();
    KEYS.get_or_init(|| {
        let mut result: Vec<_> = (b'A'..=b'Z')
            .enumerate()
            .map(|(i, c)| ((c as char).to_string(), 4 + i as u8))
            .collect();
        for (i, c) in "1234567890".chars().enumerate() {
            result.push((c.to_string(), 0x1e + i as u8));
        }
        for i in 0..12 {
            result.push((format!("F{}", i + 1), 0x3a + i));
        }
        for (name, id) in [
            ("Enter", 0x28),
            ("Escape", 0x29),
            ("Backspace", 0x2a),
            ("Tab", 0x2b),
            ("Space", 0x2c),
            ("Minus", 0x2d),
            ("Equals", 0x2e),
            ("Left bracket", 0x2f),
            ("Right bracket", 0x30),
            ("Backslash", 0x31),
            ("ISO hash", 0x32),
            ("Semicolon", 0x33),
            ("Quote", 0x34),
            ("Grave", 0x35),
            ("Comma", 0x36),
            ("Period", 0x37),
            ("Slash", 0x38),
            ("Caps Lock", 0x39),
            ("Print Screen", 0x46),
            ("Scroll Lock", 0x47),
            ("Pause", 0x48),
            ("Insert", 0x49),
            ("Home", 0x4a),
            ("Page Up", 0x4b),
            ("Delete", 0x4c),
            ("End", 0x4d),
            ("Page Down", 0x4e),
            ("Right", 0x4f),
            ("Left", 0x50),
            ("Down", 0x51),
            ("Up", 0x52),
            ("Num Lock", 0x53),
            ("Keypad /", 0x54),
            ("Keypad *", 0x55),
            ("Keypad -", 0x56),
            ("Keypad +", 0x57),
            ("Keypad Enter", 0x58),
            ("Keypad 1", 0x59),
            ("Keypad 2", 0x5a),
            ("Keypad 3", 0x5b),
            ("Keypad 4", 0x5c),
            ("Keypad 5", 0x5d),
            ("Keypad 6", 0x5e),
            ("Keypad 7", 0x5f),
            ("Keypad 8", 0x60),
            ("Keypad 9", 0x61),
            ("Keypad 0", 0x62),
            ("Keypad period", 0x63),
            ("ISO backslash", 0x64),
            ("Left Ctrl", 0xe0),
            ("Left Shift", 0xe1),
            ("Left Alt", 0xe2),
            ("Left Super", 0xe3),
            ("Right Ctrl", 0xe4),
            ("Right Shift", 0xe5),
            ("Right Alt", 0xe6),
            ("Right Super", 0xe7),
        ] {
            result.push((name.into(), id));
        }
        result
    })
}
fn hid_label(code: u8) -> String {
    led_keys()
        .iter()
        .find(|(_, c)| *c == code)
        .map(|(s, _)| s.clone())
        .unwrap_or_else(|| format!("HID {code:02x}"))
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frames += 1;
        self.poll_background();
        let p = design::palette(self.appearance.theme);
        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(p.sidebar)
                    .inner_margin(egui::Margin::symmetric(18, 12)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let color = if self.error {
                        if p.light {
                            Color32::from_rgb(170, 49, 48)
                        } else {
                            Color32::from_rgb(255, 166, 148)
                        }
                    } else {
                        p.accent
                    };
                    let (r, _) = ui.allocate_exact_size(egui::vec2(8., 8.), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 3., color);
                    ui.label(RichText::new(&self.status).size(13.).color(if self.error {
                        color
                    } else {
                        p.muted
                    }));
                });
            });
        egui::SidePanel::left("device_rail")
            .exact_width(60.)
            .resizable(false)
            .frame(egui::Frame::new().fill(p.field).inner_margin(8))
            .show(ctx, |ui| {
                for (page, symbol, name) in [
                    (0, 0, "Workspace"),
                    (1, 1, "Apex 5"),
                    (2, 2, "Arctis 7X"),
                    (7, 7, "Naga V2"),
                    (3, 3, "Audio"),
                ] {
                    let (r, response) =
                        ui.allocate_exact_size(egui::vec2(44., 44.), egui::Sense::click());
                    let selected = self.page == page;
                    ui.painter().rect_filled(
                        r.shrink(2.),
                        if selected { 12. } else { 21. },
                        if selected { p.accent } else { p.card },
                    );
                    design::icon(
                        ui.painter(),
                        r.center(),
                        symbol,
                        if selected { p.bg } else { p.text },
                        22.,
                    );
                    if response.clicked() {
                        self.page = page;
                    }
                    response.on_hover_text(name);
                    ui.add_space(3.);
                }
                ui.separator();
                let response = ui.add_sized([44., 36.], egui::Button::new("•••"));
                if response.clicked() {
                    self.page = 6;
                }
                response.on_hover_text("Appearance");
            });
        egui::SidePanel::left("navigation")
            .exact_width(204.)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.sidebar)
                    .inner_margin(egui::Margin::symmetric(10, 14)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(32., 36.), egui::Sense::hover());
                    ui.painter().rect_filled(r.shrink(2.), 8., p.accent);
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        "F",
                        egui::FontId::proportional(23.),
                        if p.light { Color32::WHITE } else { p.bg },
                    );
                    ui.label(RichText::new("ForgeDesk").size(21.).strong());
                });
                ui.add_space(18.);
                design::label(ui, "WORKSPACE", p);
                ui.add_space(5.);
                for (pos, &(page, name)) in [
                    (0, "Overview"),
                    (1, "Keyboard"),
                    (2, "Headset"),
                    (7, "Naga mouse"),
                    (3, "Audio mixer"),
                    (4, "Keys & macros"),
                    (5, "Profiles & setup"),
                    (6, "Appearance"),
                ]
                .iter()
                .enumerate()
                {
                    if pos == 6 {
                        ui.add_space(20.);
                        design::label(ui, "PERSONAL", p);
                        ui.add_space(4.);
                    }
                    let (r, response) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 34.),
                        egui::Sense::click(),
                    );
                    let selected = self.page == page;
                    if selected || response.hovered() {
                        ui.painter().rect_filled(
                            r,
                            4.,
                            if selected {
                                p.accent.gamma_multiply(0.12)
                            } else {
                                p.card
                            },
                        );
                    }
                    if selected {
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(
                                r.left_top() + egui::vec2(0., 10.),
                                egui::vec2(3., 23.),
                            ),
                            2.,
                            p.accent,
                        );
                    }
                    let color = if selected { p.accent } else { p.muted };
                    design::icon(
                        ui.painter(),
                        egui::pos2(r.left() + 20., r.center().y),
                        page,
                        color,
                        19.,
                    );
                    ui.painter().text(
                        egui::pos2(r.left() + 40., r.center().y),
                        egui::Align2::LEFT_CENTER,
                        name,
                        egui::FontId::proportional(if self.appearance.large_text {
                            16.
                        } else {
                            14.
                        }),
                        color,
                    );
                    if response.clicked() {
                        self.page = page;
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        RichText::new(format!("v{}  /  LINUX", env!("CARGO_PKG_VERSION")))
                            .size(11.)
                            .color(p.muted),
                    );
                    ui.label(
                        RichText::new("Your desk. Locally yours.")
                            .size(12.)
                            .color(p.muted),
                    );
                });
            });
        egui::TopBottomPanel::top("toolbar")
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(22, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    design::label(ui, "PERSONAL DESK", p);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button("Minimize")
                            .on_hover_text("Minimize to dock")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                        if ui.button("Quit").clicked() {
                            self.hide_to_tray = false;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button("Hide to tray").clicked() {
                            self.hide_to_tray = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button("Refresh devices").clicked() {
                            self.naga.refresh();
                            self.send(Job::Refresh);
                        }
                        design::pill(
                            ui,
                            &format!(
                                "{} / 3 devices",
                                self.devices.apex as usize
                                    + self.devices.arctis as usize
                                    + self.naga.connected as usize
                            ),
                            self.devices.apex || self.devices.arctis || self.naga.connected,
                            p,
                        );
                    });
                });
            });
        if ctx.available_rect().width() > 1080. && self.page != 6 {
            egui::SidePanel::right("theme_dock")
                .exact_width(184.)
                .resizable(false)
                .frame(egui::Frame::new().fill(p.sidebar).inner_margin(14))
                .show(ctx, |ui| {
                    ui.strong("Your atmosphere");
                    ui.add_space(6.);
                    ui.label(RichText::new("COLOR THEMES").size(11.).color(p.muted));
                    for row in 0..3 {
                        ui.horizontal(|ui| {
                            for col in 0..3 {
                                let index = row * 3 + col;
                                let t = design::palette(index);
                                let (r, response) = ui.allocate_exact_size(
                                    egui::vec2(44., 38.),
                                    egui::Sense::click(),
                                );
                                design::backdrop(ui.painter(), r, t);
                                if self.appearance.theme == index {
                                    ui.painter().rect_stroke(
                                        r,
                                        3.,
                                        egui::Stroke::new(2_f32, p.accent),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                if response.clicked() {
                                    self.appearance.theme = index;
                                    self.appearance.apply(ctx);
                                    if let Err(e) = self.appearance.save() {
                                        self.result(Err(e));
                                    }
                                }
                                response.on_hover_text(design::THEMES[index]);
                            }
                        });
                    }
                    ui.add_space(6.);
                    ui.label(design::THEMES[self.appearance.theme]);
                    if ui.button("All appearance settings").clicked() {
                        self.page = 6;
                    }
                    ui.add_space(20.);
                    ui.separator();
                    ui.strong("Desk status");
                    ui.label(
                        RichText::new(if self.devices.apex {
                            "Apex 5 connected"
                        } else {
                            "Apex 5 offline"
                        })
                        .color(p.muted),
                    );
                    ui.label(
                        RichText::new(if self.devices.arctis {
                            "Arctis 7X connected"
                        } else {
                            "Arctis 7X offline"
                        })
                        .color(p.muted),
                    );
                    ui.label(
                        RichText::new(if self.naga.connected {
                            "Naga V2 connected"
                        } else {
                            "Naga V2 offline"
                        })
                        .color(p.muted),
                    );
                    ui.label(
                        RichText::new(if self.mixer {
                            "Audio mixer running"
                        } else {
                            "Audio mixer stopped"
                        })
                        .color(p.muted),
                    );
                });
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(26, 16)),
            )
            .show(ctx, |ui| {
                design::backdrop(ui.painter(), ui.max_rect().expand2(egui::vec2(26., 16.)), p);
                egui::ScrollArea::vertical()
                    .id_salt(("page", self.page))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width().min(1280.));
                        match self.page {
                            0 => self.overview(ui),
                            1 => self.keyboard(ui),
                            2 => {
                                design::full_card(ui, p, |ui| self.headset(ui));
                            }
                            3 => self.mixer(ui),
                            4 => {
                                design::full_card(ui, p, |ui| self.bindings(ui));
                            }
                            5 => {
                                design::full_card(ui, p, |ui| self.profiles(ui));
                            }
                            7 => self.naga.ui(ui),
                            _ => self.appearance_page(ui),
                        }
                        ui.add_space(14.);
                    });
            });
        if self.screenshot.is_some() && self.frames == 10 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        if let Some(path) = &self.screenshot {
            for e in ctx.input(|i| i.events.clone()) {
                if let egui::Event::Screenshot { image, .. } = e {
                    let data: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                    let _ = image::save_buffer(
                        path,
                        &data,
                        image.size[0] as u32,
                        image.size[1] as u32,
                        image::ColorType::Rgba8,
                    );
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}
fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--diagnose") {
        let report = serde_json::json!({"version":env!("CARGO_PKG_VERSION"),"devices":hardware::discover().map(|v|serde_json::to_value(v).unwrap()).unwrap_or_else(|e|serde_json::json!({"error":e.to_string()})),"naga":naga::diagnose(),"audio":audio::snapshot().map(|v|serde_json::to_value(v).unwrap()).unwrap_or_else(|e|serde_json::json!({"error":e.to_string()})),"pipewire":audio::run("pipewire",&["--version"]).unwrap_or_else(|e|e.to_string()),"session":std::env::var("XDG_SESSION_TYPE").unwrap_or_default(),"os":std::fs::read_to_string("/etc/os-release").unwrap_or_default()});
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
        return Ok(());
    }
    if std::env::args().any(|a| a == "--quit") {
        tray::signal("quit").map_err(|e| eframe::Error::AppCreation(Box::new(e)))?;
        return Ok(());
    }
    let config_dir = audio::config_path();
    std::fs::create_dir_all(&config_dir).map_err(|e| eframe::Error::AppCreation(Box::new(e)))?;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(config_dir.join("instance.lock"))
        .map_err(|e| eframe::Error::AppCreation(Box::new(e)))?;
    {
        use std::os::fd::AsRawFd;
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            if let Err(e) = tray::signal("show") {
                eprintln!("Could not reopen ForgeDesk: {e}");
            }
            return Ok(());
        }
    }
    let _lock = lock;
    tray::run()
}
