use crate::keys::Binding;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub color: [u8; 3],
    pub brightness: f32,
    pub effect: String,
    pub overrides: Vec<(u8, [u8; 3])>,
    pub oled_text: String,
    pub oled_path: String,
    pub oled_mode: String,
    pub sidetone: u8,
    pub sleep: u8,
    pub output: String,
    pub source: String,
    pub mic_volume: u32,
    pub mic_mute: bool,
    pub eq: [f32; 10],
    pub volumes: [u32; 4],
    pub balance: f32,
    pub bindings: Vec<Binding>,
    pub routes: Vec<(String, String)>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            color: [49, 211, 181],
            brightness: 0.7,
            effect: "Static".into(),
            overrides: vec![],
            oled_text: "ForgeDesk\nApex 5".into(),
            oled_path: String::new(),
            oled_mode: "Text".into(),
            sidetone: 6,
            sleep: 30,
            output: String::new(),
            source: String::new(),
            mic_volume: 75,
            mic_mute: false,
            eq: [0.; 10],
            volumes: [80, 80, 80, 80],
            balance: 0.,
            bindings: vec![],
            routes: vec![],
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<()> {
        if !self.brightness.is_finite()
            || !(0.0..=1.0).contains(&self.brightness)
            || !self.balance.is_finite()
            || !(-1.0..=1.0).contains(&self.balance)
        {
            bail!("Invalid brightness or balance");
        }
        if self.eq.iter().any(|v| !v.is_finite() || v.abs() > 12.)
            || self.volumes.iter().any(|v| *v > 100)
            || self.mic_volume > 100
            || self.sidetone > 18
            || self.sleep > 90
        {
            bail!("Profile setting out of range");
        }
        if !["Static", "Breathe", "Rainbow"].contains(&self.effect.as_str())
            || !["Text", "Image", "Clock"].contains(&self.oled_mode.as_str())
        {
            bail!("Unknown effect or OLED mode");
        }
        for b in &self.bindings {
            crate::keys::parse(b)?;
        }
        for (_, channel) in &self.routes {
            if !crate::audio::CHANNELS.contains(&channel.as_str()) {
                bail!("Invalid saved audio route");
            }
        }
        Ok(())
    }
    pub fn save(&self, name: &str) -> Result<()> {
        self.validate()?;
        let path = profile_path(name)?;
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, path)?;
        Ok(())
    }
    pub fn load(name: &str) -> Result<Self> {
        let s: Self = serde_json::from_slice(&fs::read(profile_path(name)?)?)?;
        s.validate()?;
        Ok(s)
    }
}
fn profile_path(name: &str) -> Result<PathBuf> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_ ".contains(c))
    {
        bail!("Use 1–64 letters, numbers, spaces, hyphens or underscores for profile names");
    }
    Ok(crate::audio::config_path()
        .join("profiles")
        .join(format!("{name}.json")))
}
pub fn profiles() -> Vec<String> {
    fs::read_dir(crate::audio::config_path().join("profiles"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension()?.to_str()? == "json" {
                Some(p.file_stem()?.to_str()?.into())
            } else {
                None
            }
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_profile_path() {
        assert!(profile_path("../../oops").is_err());
        assert!(profile_path("Gaming").is_ok());
    }
    #[test]
    fn validate_settings() {
        let mut s = Settings::default();
        s.mic_volume = 200;
        assert!(s.validate().is_err());
    }
}
