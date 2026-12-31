use crate::{
    audio::{self, Engine, Snapshot},
    hardware::{self, DeviceStatus},
    keys::Runner,
    settings::Settings,
};
use anyhow::Result;
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub enum Job {
    Replay(Box<Job>, u8),
    Refresh,
    Rgb(Settings),
    RestoreRgb,
    Oled(Settings),
    Battery,
    Sidetone(u8),
    Sleep(u8),
    StartAudio(Settings),
    StopAudio,
    DefaultGame,
    Volumes(Settings),
    Route(u64, String),
    Rules(Vec<(String, String)>),
    Mic(Settings),
    StopMic,
    MicVolume(Settings, bool),
    StartKeys(Settings),
    StopKeys,
    Quit,
}
pub enum Event {
    Status(String, bool),
    Devices(DeviceStatus),
    Audio(Snapshot),
    Battery(String),
    Running(bool, bool, bool),
}
pub struct Worker {
    pub tx: mpsc::Sender<Job>,
    pub rx: mpsc::Receiver<Event>,
    join: Option<thread::JoinHandle<()>>,
}
fn send_oled(lighting: &crate::lighting::Lighting, pixels: Vec<u8>) -> Result<()> {
    let (tx, rx) = mpsc::channel();
    lighting
        .tx
        .send(crate::lighting::Command::Oled(pixels, tx))
        .map_err(|_| anyhow::anyhow!("Lighting worker stopped"))?;
    match rx.recv() {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => anyhow::bail!("{e}"),
        Err(_) => anyhow::bail!("OLED write cancelled"),
    }
}
fn next_pending_index(pending: &[(Instant, Job, u8)], now: Instant) -> Option<usize> {
    let mixer_waiting = pending
        .iter()
        .any(|(_, j, _)| matches!(j, Job::StartAudio(_)));
    let mic_waiting = pending.iter().any(|(_, j, _)| matches!(j, Job::Mic(_)));
    pending
        .iter()
        .enumerate()
        .filter(|(_, (at, job, _))| {
            if *at > now {
                return false;
            }
            if mixer_waiting && matches!(job, Job::Volumes(_) | Job::DefaultGame | Job::Rules(_)) {
                return false;
            }
            if mic_waiting && matches!(job, Job::MicVolume(_, true)) {
                return false;
            }
            true
        })
        .min_by_key(|(_, (_, job, _))| crate::session::category(job).unwrap_or("99"))
        .map(|(i, _)| i)
}
impl Worker {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let (et, er) = mpsc::channel();
        let join = thread::spawn(move || {
            let mut engine = Engine::default();
            let mut keys: Option<Runner> = None;
            let lighting = crate::lighting::Lighting::new(et.clone());
            let mut animation: Option<crate::animation::Animation> = None;
            let mut clock = false;
            let mut oled_last = Instant::now();
            let mut route_last = Instant::now();
            let mut rules: Vec<(String, String)> = vec![];
            let mut refresh_routes = false;
            let mut pending: Vec<(Instant, Job, u8)> = vec![];
            loop {
                let received = rx.recv_timeout(Duration::from_millis(25));
                let received = match received {
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(i) = next_pending_index(&pending, Instant::now()) {
                            let (_, job, tries) = pending.remove(i);
                            Ok(Job::Replay(Box::new(job), tries))
                        } else {
                            Err(mpsc::RecvTimeoutError::Timeout)
                        }
                    }
                    other => other,
                };
                match received {
                    Ok(Job::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Ok(job) => {
                        let (job, retry) = match job {
                            Job::Replay(job, tries) => (*job, Some(tries)),
                            job => {
                                if matches!(job, Job::StopAudio) {
                                    pending.retain(|(_, old, _)| {
                                        !matches!(
                                            old,
                                            Job::StartAudio(_)
                                                | Job::Volumes(_)
                                                | Job::DefaultGame
                                                | Job::Rules(_)
                                                | Job::Mic(_)
                                                | Job::MicVolume(_, _)
                                        )
                                    });
                                } else if matches!(job, Job::StopMic) {
                                    pending.retain(|(_, old, _)| {
                                        !matches!(old, Job::Mic(_) | Job::MicVolume(_, true))
                                    });
                                }
                                if let Some(key) = crate::session::category(&job) {
                                    pending.retain(|(_, old, _)| {
                                        crate::session::category(old) != Some(key)
                                    });
                                }
                                (job, None)
                            }
                        };
                        let retry_job = job.clone();
                        let lighting_job = matches!(&job, Job::Rgb(_) | Job::RestoreRgb);
                        let r = (|| -> Result<String> {
                            match job {
                                Job::Refresh => {
                                    let d = hardware::discover()?;
                                    let _ = et.send(Event::Devices(d));
                                    let a = audio::snapshot()?;
                                    let _ = et.send(Event::Audio(a));
                                    Ok("Devices and audio refreshed.".into())
                                }
                                Job::Rgb(s) => {
                                    if retry.is_some() {
                                        hardware::RgbDevice::open()?;
                                    }
                                    lighting
                                        .tx
                                        .send(crate::lighting::Command::Apply(Box::new(s)))?;
                                    Ok("Applying lighting…".into())
                                }
                                Job::RestoreRgb => {
                                    lighting.tx.send(crate::lighting::Command::Restore)?;
                                    Ok("Restoring lighting…".into())
                                }
                                Job::Oled(s) => {
                                    if s.oled_mode == "Image"
                                        && crate::animation::is_gif(&s.oled_path)
                                    {
                                        let mut clip =
                                            crate::animation::Animation::load(&s.oled_path)?;
                                        send_oled(&lighting, clip.frame().to_vec())?;
                                        clip.schedule();
                                        animation = Some(clip);
                                        clock = false;
                                        return Ok("OLED GIF playing.".into());
                                    }
                                    let p = if s.oled_mode == "Image" {
                                        hardware::image_pixels(&s.oled_path)?
                                    } else if s.oled_mode == "Clock" {
                                        hardware::text_pixels(&hardware::local_clock_text())
                                    } else {
                                        hardware::text_pixels(&s.oled_text)
                                    };
                                    send_oled(&lighting, p)?;
                                    animation = None;
                                    clock = s.oled_mode == "Clock";
                                    Ok("OLED updated.".into())
                                }
                                Job::Battery => {
                                    let _ = et.send(Event::Battery(hardware::battery()?));
                                    Ok("Battery refreshed.".into())
                                }
                                Job::Sidetone(n) => {
                                    hardware::sidetone(n)?;
                                    Ok("Sidetone saved to headset.".into())
                                }
                                Job::Sleep(n) => {
                                    hardware::sleep(n)?;
                                    Ok("Sleep timer saved to headset.".into())
                                }
                                Job::StartAudio(s) => {
                                    if retry.is_none() || !engine.active {
                                        engine.start(&s.output, s.eq)?;
                                    }
                                    rules = s.routes.clone();
                                    refresh_routes = true;
                                    set_volumes(&s)?;
                                    audio::apply_output(&s.output)?;
                                    Ok("Mixer started. Route apps below or select ForgeDesk channels in each app.".into())
                                }
                                Job::StopAudio => {
                                    refresh_routes = true;
                                    let stopped = engine.stop();
                                    audio::cleanup_leftovers()?;
                                    stopped?;
                                    Ok("Mixer and microphone filter stopped.".into())
                                }
                                Job::DefaultGame => {
                                    engine.default_game()?;
                                    Ok("New audio streams will use Game. Previous default will be restored on stop.".into())
                                }
                                Job::Volumes(s) => {
                                    refresh_routes = true;
                                    if !engine.active {
                                        anyhow::bail!("Start the mixer first");
                                    }
                                    set_volumes(&s)?;
                                    audio::apply_output(&s.output)?;
                                    Ok("Mixer output and levels applied.".into())
                                }
                                Job::Route(id, ch) => {
                                    audio::route(id, &ch)?;
                                    refresh_routes = true;
                                    Ok(format!("Stream moved to {ch}."))
                                }
                                Job::Rules(r) => {
                                    rules = r;
                                    refresh_routes = true;
                                    Ok("Automatic routes updated. Save a profile to retain them."
                                        .into())
                                }
                                Job::Mic(s) => {
                                    engine.start_mic(&s.source, &s.output)?;
                                    Ok("Voice processing active. Select ForgeDesk-Microphone in Discord or your game.".into())
                                }
                                Job::StopMic => {
                                    engine.stop_mic()?;
                                    Ok("Voice processing stopped.".into())
                                }
                                Job::MicVolume(s, processed) => {
                                    audio::mic_volume(
                                        if processed {
                                            "forgedesk.mic"
                                        } else {
                                            &s.source
                                        },
                                        s.mic_volume,
                                        s.mic_mute,
                                    )?;
                                    Ok("Microphone level applied.".into())
                                }
                                Job::StartKeys(s) => {
                                    keys = None;
                                    keys = Some(Runner::start(&s.bindings)?);
                                    Ok("Mappings active. Ctrl+Alt+Esc releases the keyboard."
                                        .into())
                                }
                                Job::StopKeys => {
                                    keys = None;
                                    Ok("Keyboard mappings stopped.".into())
                                }
                                Job::Quit | Job::Replay(_, _) => unreachable!(),
                            }
                        })();
                        if r.is_err() && retry.is_some_and(|tries| tries > 0) {
                            pending.push((
                                Instant::now() + Duration::from_secs(2),
                                retry_job,
                                retry.unwrap() - 1,
                            ));
                        }
                        if !lighting_job || r.is_err() {
                            let _ = et.send(match r {
                                Ok(s) => Event::Status(s, false),
                                Err(e) => Event::Status(format!("{e:#}"), true),
                            });
                        }
                        let _ = et.send(Event::Running(
                            engine.active,
                            engine.mic_active,
                            keys.as_ref().is_some_and(|k| !k.stopped()),
                        ));
                    }
                }
                if let Some(k) = &keys {
                    if let Ok(message) = k.messages.try_recv() {
                        let _ = et.send(Event::Status(message, false));
                        let _ = et.send(Event::Running(engine.active, engine.mic_active, false));
                    }
                }
                if let Some(clip) = &mut animation {
                    if clip.advance() {
                        if let Err(e) = send_oled(&lighting, clip.frame().to_vec()) {
                            animation = None;
                            let _ = et
                                .send(Event::Status(format!("OLED animation stopped: {e}"), true));
                        }
                    }
                }
                if clock && oled_last.elapsed() > Duration::from_secs(1) {
                    oled_last = Instant::now();
                    let pixels = hardware::text_pixels(&hardware::local_clock_text());
                    if let Err(e) = send_oled(&lighting, pixels) {
                        clock = false;
                        let _ = et.send(Event::Status(format!("Clock stopped: {e}"), true));
                    }
                }
                if refresh_routes
                    || (engine.active && route_last.elapsed() > Duration::from_secs(3))
                {
                    route_last = Instant::now();
                    refresh_routes = false;
                    match audio::snapshot() {
                        Ok(mut s) => {
                            if engine.active {
                                for stream in &mut s.streams {
                                    if let Some(channel) = stream.needed_route(&rules) {
                                        match audio::route(stream.index, channel) {
                                            Ok(()) => stream.sink = format!("forgedesk.{channel}"),
                                            Err(e) => {
                                                let _ = et.send(Event::Status(
                                                    format!("Cannot route {}: {e}", stream.name),
                                                    true,
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                            let _ = et.send(Event::Audio(s));
                        }
                        Err(e) => {
                            let _ = et.send(Event::Status(
                                format!("Cannot read audio routes: {e}"),
                                true,
                            ));
                        }
                    }
                }
            }
            drop(lighting);
            drop(keys);
            if let Err(e) = engine.stop() {
                eprintln!("Audio shutdown failed: {e}");
            }
        });
        Self {
            tx,
            rx: er,
            join: Some(join),
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.tx.send(Job::Quit);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}
pub fn set_volumes(s: &Settings) -> Result<()> {
    for (i, ch) in audio::CHANNELS.iter().enumerate() {
        let gain = if i == 0 {
            1. - s.balance.max(0.)
        } else if i == 1 {
            1. + s.balance.min(0.)
        } else {
            1.
        };
        audio::volume(
            ch,
            (s.volumes[i] as f32 * gain.clamp(0., 1.)).round() as u32,
        )?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pending_respects_mixer_and_category_order() {
        let now = Instant::now();
        let s = Settings::default();
        let pending = vec![
            (now, Job::DefaultGame, 5),
            (now, Job::Volumes(s.clone()), 5),
            (now + Duration::from_secs(1), Job::StartAudio(s.clone()), 5),
        ];
        // Dependent jobs wait while StartAudio is still pending.
        assert_eq!(next_pending_index(&pending, now), None);
        // Once StartAudio is due, it runs before Volumes/DefaultGame.
        assert_eq!(
            next_pending_index(&pending, now + Duration::from_secs(1)),
            Some(2)
        );
    }
}
