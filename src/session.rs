use crate::{audio, settings::Settings, worker::Job};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub settings: Settings,
    jobs: BTreeMap<String, Job>,
}
pub fn category(job: &Job) -> Option<&'static str> {
    Some(match job {
        Job::Rgb(_) | Job::RestoreRgb => "01-lighting",
        Job::Oled(_) => "02-oled",
        Job::Sidetone(_) => "03-sidetone",
        Job::Sleep(_) => "04-sleep",
        Job::StartAudio(_) | Job::StopAudio => "05-mixer",
        Job::Volumes(_) => "06-volumes",
        Job::DefaultGame => "07-default",
        Job::Rules(_) => "08-rules",
        Job::Mic(_) | Job::StopMic => "09-mic",
        Job::MicVolume(_, _) => "10-mic-volume",
        Job::StartKeys(_) | Job::StopKeys => "11-keys",
        _ => return None,
    })
}
impl Session {
    pub fn load() -> Result<Self> {
        let path = audio::config_path().join("session.json");
        if !path.exists() {
            return Ok(Self::default());
        }
        let session: Self = serde_json::from_slice(&fs::read(path)?)?;
        session.settings.validate()?;
        for job in session.jobs.values() {
            match job {
                Job::Rgb(s)
                | Job::Oled(s)
                | Job::StartAudio(s)
                | Job::Volumes(s)
                | Job::Mic(s)
                | Job::MicVolume(s, _)
                | Job::StartKeys(s) => s.validate()?,
                Job::Sidetone(n) if *n > 18 => anyhow::bail!("Invalid session sidetone"),
                Job::Sleep(n) if *n > 90 => anyhow::bail!("Invalid session sleep timer"),
                Job::Rules(routes) => {
                    for (_, channel) in routes {
                        if !audio::CHANNELS.contains(&channel.as_str()) {
                            anyhow::bail!("Invalid saved audio route");
                        }
                    }
                }
                _ if category(job).is_none() => anyhow::bail!("Invalid session action"),
                _ => (),
            }
        }
        Ok(session)
    }
    fn record(&mut self, job: &Job, settings: &Settings) -> Result<()> {
        let Some(key) = category(job) else {
            return Ok(());
        };
        settings.validate()?;
        self.settings = settings.clone();
        match job {
            Job::StartAudio(_) => {
                self.jobs.remove("06-volumes");
                self.jobs.remove("08-rules");
                self.jobs.insert(key.into(), job.clone());
            }
            Job::StopAudio => {
                for key in [
                    "05-mixer",
                    "06-volumes",
                    "07-default",
                    "08-rules",
                    "09-mic",
                    "10-mic-volume",
                ] {
                    self.jobs.remove(key);
                }
            }
            Job::StopMic => {
                self.jobs.remove("09-mic");
                self.jobs.remove("10-mic-volume");
            }
            Job::StopKeys | Job::RestoreRgb => {
                self.jobs.remove(key);
            }
            _ => {
                self.jobs.insert(key.into(), job.clone());
            }
        }
        Ok(())
    }
    pub fn remember(&mut self, job: &Job, settings: &Settings) -> Result<()> {
        self.record(job, settings)?;
        let path = audio::config_path().join("session.json");
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path.with_extension("tmp"), serde_json::to_vec_pretty(self)?)?;
        fs::rename(path.with_extension("tmp"), path)?;
        Ok(())
    }
    pub fn jobs(&self) -> Vec<Job> {
        // Older sessions can have a different output in the last Apply job.
        let mut jobs: Vec<_> = self.jobs.values().cloned().collect();
        if let Some(Job::Volumes(applied)) = self.jobs.get("06-volumes") {
            for job in &mut jobs {
                if let Job::StartAudio(start) = job {
                    if !applied.output.is_empty() {
                        start.output.clone_from(&applied.output);
                    }
                }
            }
        }
        jobs
    }
}
fn autostart_path() -> PathBuf {
    audio::config_path()
        .parent()
        .unwrap()
        .join("autostart/forgedesk.desktop")
}
pub fn autostart_enabled() -> bool {
    autostart_path().exists()
}
pub fn set_autostart(enabled: bool) -> Result<()> {
    let path = autostart_path();
    if enabled {
        fs::create_dir_all(path.parent().unwrap())?;
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("/usr/bin/forgedesk"));
        let exec_str = exe.to_string_lossy();
        let exec_line = if exec_str.chars().any(|c| c.is_whitespace() || c == '"') {
            format!(
                "\"{}\"",
                exec_str.replace('\\', "\\\\").replace('"', "\\\"")
            )
        } else {
            exec_str.into_owned()
        };
        fs::write(
            path,
            format!(
                "[Desktop Entry]\nType=Application\nName=ForgeDesk\nExec={exec_line}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
            ),
        )?;
    } else if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_starts_on_last_applied_output() {
        let mut session = Session::default();
        let mut settings = Settings {
            output: "headset".into(),
            ..Default::default()
        };
        session
            .record(&Job::StartAudio(settings.clone()), &settings)
            .unwrap();
        settings.output = "hdmi".into();
        session
            .record(&Job::Volumes(settings.clone()), &settings)
            .unwrap();
        assert!(matches!(&session.jobs()[0], Job::StartAudio(s) if s.output=="hdmi"));
    }
    #[test]
    fn restore_order_and_stop_categories() {
        assert!(
            category(&Job::StartAudio(Settings::default()))
                < category(&Job::Mic(Settings::default()))
        );
        assert_eq!(
            category(&Job::StartKeys(Settings::default())),
            category(&Job::StopKeys)
        );
        assert!(category(&Job::Refresh).is_none());
    }
    #[test]
    fn stop_and_restart_preserve_only_current_intent() {
        let mut session = Session::default();
        let settings = Settings::default();
        for job in [
            Job::Rgb(settings.clone()),
            Job::StartAudio(settings.clone()),
            Job::Volumes(settings.clone()),
            Job::Mic(settings.clone()),
            Job::DefaultGame,
            Job::StartKeys(settings.clone()),
        ] {
            session.record(&job, &settings).unwrap();
        }
        session
            .record(&Job::StartAudio(settings.clone()), &settings)
            .unwrap();
        assert!(!session.jobs.contains_key("06-volumes"));
        session.record(&Job::StopAudio, &settings).unwrap();
        assert_eq!(session.jobs.len(), 2);
        session.record(&Job::StopKeys, &settings).unwrap();
        session.record(&Job::RestoreRgb, &settings).unwrap();
        assert!(session.jobs.is_empty());
    }
    #[test]
    fn lighting_snapshot_does_not_change_with_unapplied_controls() {
        let mut session = Session::default();
        let mut settings = Settings::default();
        session
            .record(&Job::Rgb(settings.clone()), &settings)
            .unwrap();
        settings.color = [255, 0, 0];
        session.record(&Job::Sidetone(5), &settings).unwrap();
        if let Job::Rgb(saved) = &session.jobs()[0] {
            assert_ne!(saved.color, settings.color);
        } else {
            panic!();
        }
    }
    #[test]
    fn session_roundtrip() {
        let mut session = Session::default();
        session
            .jobs
            .insert("01-lighting".into(), Job::Rgb(Settings::default()));
        let restored: Session =
            serde_json::from_slice(&serde_json::to_vec(&session).unwrap()).unwrap();
        assert!(matches!(restored.jobs()[0], Job::Rgb(_)));
    }
    #[test]
    fn stop_mic_keeps_mixer_jobs() {
        let mut session = Session::default();
        let settings = Settings::default();
        for job in [
            Job::StartAudio(settings.clone()),
            Job::Volumes(settings.clone()),
            Job::Mic(settings.clone()),
            Job::MicVolume(settings.clone(), true),
        ] {
            session.record(&job, &settings).unwrap();
        }
        session.record(&Job::StopMic, &settings).unwrap();
        assert!(session.jobs.contains_key("05-mixer"));
        assert!(session.jobs.contains_key("06-volumes"));
        assert!(!session.jobs.contains_key("09-mic"));
        assert!(!session.jobs.contains_key("10-mic-volume"));
    }
}
