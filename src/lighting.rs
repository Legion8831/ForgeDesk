use crate::{hardware, settings::Settings, worker::Event};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
pub enum Command {
    Apply(Box<Settings>),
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
                        let result = (|| -> anyhow::Result<()> {
                            s.validate()?;
                            if device.is_none() {
                                device = Some(hardware::RgbDevice::open()?);
                            }
                            device
                                .as_ref()
                                .unwrap()
                                .write(s.color, s.brightness, &s.overrides)?;
                            Ok(())
                        })();
                        match result {
                            Ok(()) => {
                                epoch = Instant::now();
                                next = epoch + FRAME;
                                if s.effect != "Static" {
                                    active = Some(*s);
                                } else {
                                    device = None;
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
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                if let Some(s) = &active {
                    if Instant::now() >= next {
                        let t = epoch.elapsed().as_secs_f32();
                        let (color, brightness) = if s.effect == "Breathe" {
                            (s.color, s.brightness * breathe(t))
                        } else {
                            (
                                eframe::egui::ecolor::Hsva::new((t * 0.12).fract(), 1., 1., 1.)
                                    .to_srgb(),
                                s.brightness,
                            )
                        };
                        if let Err(e) =
                            device
                                .as_ref()
                                .unwrap()
                                .write(color, brightness, &s.overrides)
                        {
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
}
