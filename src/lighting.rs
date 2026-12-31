use crate::{hardware, settings::Settings, worker::Event};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
pub enum Command {
    Apply(Box<Settings>),
    Oled(Vec<u8>, mpsc::Sender<Result<(), String>>),
    Restore,
    Quit,
}
pub struct Lighting {
    pub tx: mpsc::Sender<Command>,
    join: Option<thread::JoinHandle<()>>,
}
const FRAME: Duration = Duration::from_nanos(16_666_667);
pub fn breathe(seconds: f32) -> f32 {
    0.15 + 0.85 * (seconds.cos() + 1.) * 0.5
}
pub struct Frame<'a> {
    pub color: [u8; 3],
    pub brightness: f32,
    pub overrides: &'a [(u8, [u8; 3])],
}
pub fn frame(s: &Settings, seconds: f32) -> Frame<'_> {
    // Presets fill nearly every key. Keep them saved, but do not mask Rainbow.
    let mut frame = Frame {
        color: s.color,
        brightness: s.brightness,
        overrides: &s.overrides,
    };
    if s.effect == "Breathe" {
        frame.brightness *= breathe(seconds);
    } else if s.effect == "Rainbow" {
        frame.color =
            eframe::egui::ecolor::Hsva::new((seconds * 0.12).fract(), 1., 1., 1.).to_srgb();
        frame.overrides = &[];
    }
    frame
}
fn next_deadline(previous: Instant, now: Instant) -> Instant {
    let next = previous + FRAME;
    if next <= now {
        now + FRAME
    } else {
        next
    }
}
impl Lighting {
    pub fn new(events: mpsc::Sender<Event>) -> Self {
        let (tx, rx) = mpsc::channel();
        let join = thread::spawn(move || {
            let mut device = None;
            let mut active: Option<Settings> = None;
            let mut epoch = Instant::now();
            let mut next = epoch;
            loop {
                let wait = if active.is_some() {
                    next.saturating_duration_since(Instant::now())
                } else {
                    Duration::from_secs(60)
                };
                match rx.recv_timeout(wait) {
                    Ok(Command::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Ok(Command::Restore) => {
                        active = None;
                        device = None;
                        let result = hardware::onboard();
                        let _ = events.send(match result {
                            Ok(()) => Event::Status("Onboard lighting restored.".into(), false),
                            Err(e) => {
                                Event::Status(format!("Lighting restore failed: {e:#}"), true)
                            }
                        });
                    }
                    Ok(Command::Apply(s)) => {
                        active = None;
                        let f = frame(&s, 0.0);
                        let result = (|| -> anyhow::Result<()> {
                            s.validate()?;
                            if device.is_none() {
                                device = Some(hardware::RgbDevice::open()?);
                            }
                            device
                                .as_ref()
                                .unwrap()
                                .write(f.color, f.brightness, f.overrides)?;
                            Ok(())
                        })();
                        match result {
                            Ok(()) => {
                                epoch = Instant::now();
                                next = epoch + FRAME;
                                if s.effect != "Static" {
                                    active = Some(*s);
                                }
                                let _ =
                                    events.send(Event::Status("Lighting applied.".into(), false));
                            }
                            Err(e) => {
                                device = None;
                                let _ = events
                                    .send(Event::Status(format!("Lighting failed: {e:#}"), true));
                            }
                        }
                    }
                    Ok(Command::Oled(pixels, reply)) => {
                        let result = (|| -> anyhow::Result<()> {
                            if device.is_none() {
                                device = Some(hardware::RgbDevice::open()?);
                            }
                            device.as_ref().unwrap().oled(&pixels)
                        })();
                        if result.is_err() {
                            device = None;
                        }
                        let _ = reply.send(result.map_err(|e| format!("{e:#}")));
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                if let Some(s) = &active {
                    if Instant::now() >= next {
                        let t = epoch.elapsed().as_secs_f32();
                        let f = frame(s, t);
                        let result = (|| -> anyhow::Result<()> {
                            if device.is_none() {
                                device = Some(hardware::RgbDevice::open()?);
                            }
                            device
                                .as_ref()
                                .unwrap()
                                .write(f.color, f.brightness, f.overrides)
                        })();
                        if let Err(e) = result {
                            active = None;
                            device = None;
                            let _ = events.send(Event::Status(
                                format!(
                                    "Lighting animation stopped: {e:#}. Reconnect and apply again."
                                ),
                                true,
                            ));
                        }
                        // Skip missed frames instead of sending a burst of stale frames.
                        next = next_deadline(next, Instant::now());
                    }
                }
            }
        });
        Self {
            tx,
            join: Some(join),
        }
    }
}
impl Drop for Lighting {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Quit);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fade_is_continuous_and_bounded() {
        assert!((breathe(0.) - 1.).abs() < 1e-6);
        assert!((breathe(std::f32::consts::TAU) - breathe(0.)).abs() < 1e-6);
        let mut previous = 255;
        for frame in 0..1200 {
            let b = breathe(frame as f32 / 60.);
            assert!((0.15..=1.).contains(&b));
            let value = (255. * b).round() as i32;
            assert!((value - previous).abs() <= 2);
            previous = value;
        }
    }
    #[test]
    fn delayed_frames_do_not_catch_up_in_bursts() {
        let start = Instant::now();
        assert_eq!(next_deadline(start, start), start + FRAME);
        let delayed = start + Duration::from_millis(500);
        assert_eq!(next_deadline(start, delayed), delayed + FRAME);
    }
    #[test]
    fn rainbow_animates_every_report_entry_without_erasing_presets() {
        let mut s = Settings::default();
        crate::design::apply_preset(&mut s, crate::design::PRESETS[0]);
        let saved = s.overrides.clone();
        assert!(saved.len() > 90);
        s.effect = "Rainbow".into();
        s.brightness = 0.7;
        for (t, expected) in [
            (0., [179, 0, 0]),
            (1. / 0.36, [0, 179, 0]),
            (2. / 0.36, [0, 0, 179]),
        ] {
            let f = frame(&s, t);
            let report = hardware::rgb_packet(f.color, f.brightness, f.overrides);
            for entry in report[3..3 + 4 * report[2] as usize].chunks_exact(4) {
                assert_eq!(entry[1..], expected);
            }
        }
        for mode in ["Static", "Breathe"] {
            s.effect = mode.into();
            assert_eq!(frame(&s, 1.).overrides, saved);
        }
    }
}
