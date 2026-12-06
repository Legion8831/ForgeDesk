use crate::keys::{Binding, Runner, NAMES};
use anyhow::{Context, Result};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, process::Command, sync::mpsc, thread};

const ROW: [&str; 12] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "MINUS", "EQUAL",
];
type Grid = [String; 12];
type Sensors = (Option<[u16; 2]>, Option<u16>);
#[derive(Serialize, Deserialize)]
struct SavedNaga {
    grids: [Grid; 2],
    #[serde(default)]
    profile: usize,
    #[serde(default)]
    active: bool,
}
impl Default for SavedNaga {
    fn default() -> Self {
        Self {
            grids: std::array::from_fn(|_| ROW.map(str::to_owned)),
            profile: 0,
            active: false,
        }
    }
}
fn parse_saved(bytes: &[u8]) -> Result<SavedNaga> {
    if let Ok(mut s) = serde_json::from_slice::<SavedNaga>(bytes) {
        s.profile = s.profile.min(1);
        return Ok(s);
    }
    let grids: [Grid; 2] = serde_json::from_slice(bytes)?;
    Ok(SavedNaga {
        grids,
        profile: 0,
        active: false,
    })
}
fn label(s: &str) -> &str {
    match s {
        "MINUS" => "-",
        "EQUAL" => "=",
        other => other,
    }
}
fn bindings(grid: &Grid) -> Vec<Binding> {
    ROW.iter()
        .zip(grid)
        .filter(|(key, target)| **key != target.as_str())
        .map(|(key, target)| Binding {
            trigger: key.to_string(),
            action: target.clone(),
            macro_mode: false,
        })
        .collect()
}
fn path() -> PathBuf {
    crate::audio::config_path().join("naga-grids.json")
}
fn receiver() -> bool {
    fs::read_dir("/sys/bus/hid/devices")
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("0003:1532:00B4.")
        })
}
fn query_sensor(field: &str, value: u16) -> Result<Sensors> {
    let out = Command::new("/usr/bin/timeout")
        .args([
            "10",
            "/usr/bin/python3",
            "-I",
            "-c",
            include_str!("naga_sensor.py"),
            field,
            &value.to_string(),
        ])
        .output()?;
    anyhow::ensure!(
        out.status.success(),
        "{}",
        if out.status.code() == Some(124) {
            "OpenRazer timed out.".to_owned()
        } else {
            String::from_utf8_lossy(&out.stderr).trim().to_string()
        }
    );
    Ok(serde_json::from_slice(&out.stdout)?)
}
pub fn diagnose() -> serde_json::Value {
    let connected = receiver();
    if !connected {
        return serde_json::json!({
            "connected": false,
            "usb_id": "1532:00b4"
        });
    }
    match query_sensor("read", 0) {
        Ok((dpi, poll_rate)) => serde_json::json!({
            "connected": true,
            "usb_id": "1532:00b4",
            "dpi": dpi,
            "poll_rate": poll_rate
        }),
        Err(e) => serde_json::json!({
            "connected": true,
            "usb_id": "1532:00b4",
            "sensor_error": e.to_string()
        }),
    }
}
pub struct Mouse {
    pub connected: bool,
    grids: [Grid; 2],
    profile: usize,
    selected: usize,
    runner: Option<Runner>,
    active_bindings: Option<Vec<Binding>>,
    status: String,
    sensor_status: String,
    sensors: Sensors,
    dpi: u16,
    rate: u16,
    pending: Option<(&'static str, u16, mpsc::Receiver<Result<Sensors, String>>)>,
}
impl Mouse {
    pub fn new(screenshot: bool) -> Self {
        let saved = fs::read(path())
            .ok()
            .and_then(|v| parse_saved(&v).ok())
            .unwrap_or_default();
        let mut mouse = Self {
            connected: false,
            grids: saved.grids,
            profile: saved.profile,
            selected: 0,
            runner: None,
            active_bindings: None,
            status: String::new(),
            sensor_status: String::new(),
            sensors: (None, None),
            dpi: 1600,
            rate: 1000,
            pending: None,
        };
        if !screenshot {
            mouse.refresh();
            if saved.active && mouse.connected {
                let changes = bindings(&mouse.grids[mouse.profile]);
                if !changes.is_empty() {
                    match Runner::start_for(&changes, true) {
                        Ok(runner) => {
                            mouse.runner = Some(runner);
                            mouse.active_bindings = Some(changes);
                            mouse.status = "Custom mappings restored.".into();
                        }
                        Err(e) => {
                            mouse.status = format!("Could not restore thumb grid: {e:#}");
                        }
                    }
                }
            }
        }
        mouse
    }
    pub fn refresh(&mut self) {
        self.connected = receiver();
        if self.connected {
            self.sensor("read", 0)
        }
    }
    fn sensor(&mut self, field: &'static str, value: u16) {
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some((field, value, rx));
        thread::spawn(move || {
            let _ = tx.send(query_sensor(field, value).map_err(|e| e.to_string()));
        });
    }
    fn save_state(&self, active: bool) -> Result<()> {
        let file = path();
        fs::create_dir_all(file.parent().unwrap())?;
        let tmp = file.with_extension("tmp");
        let payload = SavedNaga {
            grids: self.grids.clone(),
            profile: self.profile,
            active,
        };
        if let Err(e) = fs::write(&tmp, serde_json::to_vec_pretty(&payload)?) {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        if let Err(e) = fs::rename(&tmp, &file) {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(())
    }
    fn apply(&mut self) -> Result<()> {
        let changes = bindings(&self.grids[self.profile]);
        for binding in &changes {
            crate::keys::parse(binding)?;
        }
        let previous = self.active_bindings.clone();
        self.runner.take();
        let runner = if changes.is_empty() {
            None
        } else {
            match Runner::start_for(&changes, true).context("Could not apply thumb grid") {
                Ok(r) => Some(r),
                Err(e) => {
                    if let Some(prev) = previous {
                        if let Ok(restored) = Runner::start_for(&prev, true) {
                            self.runner = Some(restored);
                        } else {
                            self.active_bindings = None;
                        }
                    }
                    return Err(e);
                }
            }
        };
        let active = runner.is_some();
        self.runner = runner;
        self.active_bindings = if active { Some(changes) } else { None };
        self.save_state(active)?;
        Ok(())
    }
    pub fn poll(&mut self) {
        let outcome = self.pending.as_ref().map(|(_, _, r)| r.try_recv());
        match outcome {
            Some(Ok(result)) => {
                let (field, requested, _) = self.pending.take().unwrap();
                match result {
                    Ok(values) => {
                        self.sensors = values;
                        if let Some([x, _]) = values.0 {
                            self.dpi = x;
                        }
                        if let Some(rate) = values.1 {
                            self.rate = rate;
                        }
                        if field == "dpi" && values.0.is_some_and(|[x, _]| x != requested) {
                            let actual = values.0.unwrap()[0];
                            self.sensor_status =
                                format!("Applied (hardware stepped to {actual} DPI).");
                        } else {
                            self.sensor_status.clear();
                        }
                    }
                    Err(e) => {
                        if field == "read" {
                            self.sensors = (None, None);
                        }
                        self.sensor_status = e;
                    }
                }
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                let (field, _, _) = self.pending.take().unwrap();
                if field == "read" {
                    self.sensors = (None, None);
                }
                self.sensor_status = "Sensor worker exited unexpectedly.".into();
            }
            _ => {}
        }
        if self.runner.as_ref().is_some_and(Runner::stopped) {
            self.runner.take();
            self.active_bindings = None;
            self.status = "Remapping stopped. Reconnect the receiver and apply again.".into();
        }
    }
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.poll();
        ui.heading("Razer Naga V2 HyperSpeed");
        ui.horizontal(|ui| {
            ui.label(if self.connected {
                "USB receiver connected"
            } else {
                "USB receiver offline"
            });
            if ui.button("Refresh mouse").clicked() {
                self.refresh();
            }
        });
        ui.separator();
        ui.heading("Thumb grid");
        ui.label("Source keys follow the mouse’s 1 through = layout. Apply activates this profile for this session.");
        ui.horizontal(|ui| {
            for (i, name) in ["WoW", "Desktop"].iter().enumerate() {
                ui.selectable_value(&mut self.profile, i, *name);
            }
        });
        egui::Grid::new("thumb-grid").show(ui, |ui| {
            for i in 0..12 {
                ui.selectable_value(
                    &mut self.selected,
                    i,
                    format!("{}   {}", i + 1, label(&self.grids[self.profile][i])),
                );
                if i % 3 == 2 {
                    ui.end_row();
                }
            }
        });
        let target = &mut self.grids[self.profile][self.selected];
        egui::ComboBox::from_label(format!("Button {} sends", self.selected + 1))
            .selected_text(label(target))
            .show_ui(ui, |ui| {
                for &(name, _) in NAMES {
                    ui.selectable_value(target, name.to_string(), label(name));
                }
            });
        ui.horizontal(|ui| {
            if ui.button("Apply profile").clicked() {
                self.status = match self.apply() {
                    Ok(()) => {
                        if self.runner.is_some() {
                            "Custom mappings active.".into()
                        } else {
                            "Number row passed through directly.".into()
                        }
                    }
                    Err(e) => format!("{e:#}"),
                };
            }
            if ui.button("Reset grid").clicked() {
                self.grids[self.profile] = ROW.map(str::to_owned);
            }
            if self.runner.is_some() && ui.button("Stop remapping").clicked() {
                self.runner.take();
                self.active_bindings = None;
                self.status = match self.save_state(false) {
                    Ok(()) => "Normal input restored.".into(),
                    Err(e) => format!("Normal input restored (save failed: {e:#})."),
                };
            }
        });
        ui.label(&self.status);
        ui.separator();
        ui.heading("Sensor");
        if self.pending.is_some() {
            ui.spinner();
        } else if self.connected {
            if let Some([x, y]) = self.sensors.0 {
                ui.horizontal(|ui| {
                    ui.label(format!("DPI  {x} × {y}"));
                    ui.add(
                        egui::DragValue::new(&mut self.dpi)
                            .range(100..=30000)
                            .speed(50.0),
                    );
                    if ui.button("Apply DPI").clicked() {
                        self.sensor("dpi", self.dpi);
                    }
                });
            }
            if let Some(rate) = self.sensors.1 {
                ui.horizontal(|ui| {
                    ui.label(format!("Polling  {rate} Hz"));
                    for hz in [125, 500, 1000] {
                        ui.selectable_value(&mut self.rate, hz, hz.to_string());
                    }
                    if ui.button("Apply rate").clicked() {
                        self.sensor("rate", self.rate);
                    }
                });
            }
            ui.label(&self.sensor_status);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wow_is_passthrough() {
        assert!(bindings(&ROW.map(str::to_owned)).is_empty());
        assert_eq!(ROW[9..], ["0", "MINUS", "EQUAL"]);
    }
    #[test]
    fn change_one_button() {
        let mut grid = ROW.map(str::to_owned);
        grid[10] = "F1".into();
        let changes = bindings(&grid);
        assert_eq!(changes.len(), 1);
        let mapped = crate::keys::parse(&changes[0]).unwrap();
        assert_eq!(mapped.trigger, 12);
        assert_eq!(mapped.chords, vec![vec![59]]);
    }
    #[test]
    fn legacy_and_structured_saved_grids_parse() {
        let legacy: [Grid; 2] = std::array::from_fn(|_| ROW.map(str::to_owned));
        let bytes = serde_json::to_vec(&legacy).unwrap();
        let parsed = parse_saved(&bytes).unwrap();
        assert_eq!(parsed.profile, 0);
        assert!(!parsed.active);

        let modern = SavedNaga {
            grids: legacy,
            profile: 1,
            active: true,
        };
        let parsed = parse_saved(&serde_json::to_vec(&modern).unwrap()).unwrap();
        assert_eq!(parsed.profile, 1);
        assert!(parsed.active);
    }
}
