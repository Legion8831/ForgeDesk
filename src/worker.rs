use crate::{
    audio::{self, Engine, Snapshot},
    hardware::{self, DeviceStatus},
    keys::Runner,
    settings::Settings,
};
use anyhow::Result;
use std::{
    collections::HashSet,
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
    MicVolume(Settings, bool),
    StartKeys(Settings),
    StopKeys,
    Cleanup,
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
            let mut routed = HashSet::new();
            let mut pending: Vec<(Instant, Job, u8)> = vec![];
            loop {
                let received = rx.recv_timeout(Duration::from_millis(25));
                let received = match received {
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(i) = pending.iter().position(|(at, _, _)| *at <= Instant::now())
                        {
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
                                        hardware::oled(clip.frame())?;
                                        clip.schedule();
                                        animation = Some(clip);
                                        clock = false;
                                        return Ok("OLED GIF playing.".into());
                                    }
                                    let p = if s.oled_mode == "Image" {
                                        hardware::image_pixels(&s.oled_path)?
                                    } else if s.oled_mode == "Clock" {
                                        hardware::text_pixels(&audio::run(
                                            "date",
                                            &["+%H:%M:%S\n%a %d %b"],
                                        )?)
                                    } else {
                                        hardware::text_pixels(&s.oled_text)
                                    };
                                    hardware::oled(&p)?;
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
                                    routed.clear();
                                    set_volumes(&s)?;
                                    Ok("Mixer started. Route apps below or select ForgeDesk channels in each app.".into())
                                }
                                Job::StopAudio => {
                                    engine.stop()?;
                                    routed.clear();
                                    Ok("Mixer and microphone filter stopped.".into())
                                }
                                Job::DefaultGame => {
                                    engine.default_game()?;
                                    Ok("New audio streams will use Game. Previous default will be restored on stop.".into())
                                }
                                Job::Volumes(s) => {
                                    set_volumes(&s)?;
                                    Ok("Mixer levels applied.".into())
                                }
                                Job::Route(id, ch) => {
                                    audio::route(id, &ch)?;
                                    Ok(format!("Stream moved to {ch}."))
                                }
                                Job::Rules(r) => {
                                    rules = r;
                                    routed.clear();
                                    Ok("Automatic routes updated. Save a profile to retain them."
                                        .into())
                                }
                                Job::Mic(s) => {
                                    engine.start_mic(&s.source, &s.output)?;
                                    Ok("Voice processing active. Select ForgeDesk-Microphone in Discord or your game.".into())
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
                                Job::Cleanup => {
                                    if engine.active || engine.mic_active {
                                        anyhow::bail!("Stop this app's mixer first");
                                    }
                                    audio::cleanup_leftovers()?;
                                    Ok("Leftover ForgeDesk audio modules removed.".into())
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
                        if let Err(e) = hardware::oled(clip.frame()) {
                            animation = None;
                            let _ = et
                                .send(Event::Status(format!("OLED animation stopped: {e}"), true));
                        }
                    }
                }
                if clock && oled_last.elapsed() > Duration::from_secs(1) {
                    oled_last = Instant::now();
                    let r = audio::run("date", &["+%H:%M:%S\n%a %d %b"])
                        .and_then(|s| hardware::oled(&hardware::text_pixels(&s)));
                    if let Err(e) = r {
                        clock = false;
                        let _ = et.send(Event::Status(format!("Clock stopped: {e}"), true));
                    }
                }
                if engine.active
                    && !rules.is_empty()
                    && route_last.elapsed() > Duration::from_secs(3)
                {
                    route_last = Instant::now();
                    if let Ok(s) = audio::snapshot() {
                        let present: HashSet<_> = s
                            .streams
                            .iter()
                            .map(|v| (v.index, v.binary.clone()))
                            .collect();
                        routed.retain(|k| present.contains(k));
                        for stream in s.streams {
                            let key = (stream.index, stream.binary.clone());
                            if !routed.contains(&key) {
                                if let Some((_, channel)) = rules
                                    .iter()
                                    .find(|(b, _)| !b.is_empty() && *b == stream.binary)
                                {
                                    if audio::route(stream.index, channel).is_ok() {
                                        routed.insert(key);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            drop(lighting);
            drop(keys);
            let _ = engine.stop();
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
