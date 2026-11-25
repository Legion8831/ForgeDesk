use crate::keys::{Binding, Runner, NAMES};
use anyhow::{Context, Result};
use eframe::egui;
use std::{fs, path::PathBuf, process::Command, sync::mpsc, thread};

const ROW: [&str; 12] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "MINUS", "EQUAL",
];
type Grid = [String; 12];
type Sensors = (Option<[u16; 2]>, Option<u16>);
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
pub struct Mouse {
    pub connected: bool,
    grids: [Grid; 2],
    profile: usize,
    selected: usize,
    runner: Option<Runner>,
    status: String,
    sensor_status: String,
    sensors: Sensors,
    dpi: u16,
    rate: u16,
    pending: Option<mpsc::Receiver<Result<Sensors, String>>>,
}
impl Mouse {
    pub fn new() -> Self {
        let saved = fs::read(path()).and_then(|v| Ok(serde_json::from_slice(&v)?));
        let mut mouse = Self {
            connected: false,
            grids: saved.unwrap_or_else(|_| std::array::from_fn(|_| ROW.map(str::to_owned))),
            profile: 0,
            selected: 0,
            runner: None,
            status: String::new(),
            sensor_status: String::new(),
            sensors: (None, None),
            dpi: 1600,
            rate: 1000,
            pending: None,
        };
        mouse.refresh();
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
        self.pending = Some(rx);
        thread::spawn(move || {
            let result = (|| -> Result<Sensors> {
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
            })();
            let _ = tx.send(result.map_err(|e| e.to_string()));
        });
    }
    fn apply(&mut self) -> Result<()> {
        let changes = bindings(&self.grids[self.profile]);
        for binding in &changes {
            crate::keys::parse(binding)?;
        }
        let file = path();
        fs::create_dir_all(file.parent().unwrap())?;
        let tmp = file.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(&self.grids)?)?;
        self.runner.take();
        let runner = if changes.is_empty() {
            None
        } else {
            Some(Runner::start_for(&changes, true).context("Could not apply thumb grid")?)
        };
        fs::rename(tmp, file)?;
        self.runner = runner;
        Ok(())
    }
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if let Some(result) = self.pending.as_ref().and_then(|r| r.try_recv().ok()) {
            self.pending = None;
            match result {
                Ok(values) => {
                    self.sensors = values;
                    if let Some([x, _]) = values.0 {
                        self.dpi = x
                    }
                    if let Some(rate) = values.1 {
                        self.rate = rate
                    }
                    self.sensor_status.clear();
                }
                Err(e) => {
                    self.sensors = (None, None);
                    self.sensor_status = e;
                }
            }
        }
        if self.runner.as_ref().is_some_and(Runner::stopped) {
            self.runner.take();
            self.status = "Remapping stopped. Reconnect the receiver and apply again.".into();
        }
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
                self.status = "Normal input restored.".into();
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
                    ui.add(egui::DragValue::new(&mut self.dpi).range(100..=30000));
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
}
