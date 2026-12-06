use anyhow::{bail, Context, Result};
use evdev::{uinput::VirtualDevice, AttributeSet, EventType, InputEvent, KeyCode};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::Duration,
};
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Binding {
    pub trigger: String,
    pub action: String,
    pub macro_mode: bool,
}
pub const NAMES: &[(&str, u16)] = &[
    ("ESC", 1),
    ("1", 2),
    ("2", 3),
    ("3", 4),
    ("4", 5),
    ("5", 6),
    ("6", 7),
    ("7", 8),
    ("8", 9),
    ("9", 10),
    ("0", 11),
    ("BACKSPACE", 14),
    ("TAB", 15),
    ("Q", 16),
    ("W", 17),
    ("E", 18),
    ("R", 19),
    ("T", 20),
    ("Y", 21),
    ("U", 22),
    ("I", 23),
    ("O", 24),
    ("P", 25),
    ("ENTER", 28),
    ("CTRL", 29),
    ("A", 30),
    ("S", 31),
    ("D", 32),
    ("F", 33),
    ("G", 34),
    ("H", 35),
    ("J", 36),
    ("K", 37),
    ("L", 38),
    ("SHIFT", 42),
    ("Z", 44),
    ("X", 45),
    ("C", 46),
    ("V", 47),
    ("B", 48),
    ("N", 49),
    ("M", 50),
    ("ALT", 56),
    ("SPACE", 57),
    ("CAPSLOCK", 58),
    ("F1", 59),
    ("F2", 60),
    ("F3", 61),
    ("F4", 62),
    ("F5", 63),
    ("F6", 64),
    ("F7", 65),
    ("F8", 66),
    ("F9", 67),
    ("F10", 68),
    ("F11", 87),
    ("F12", 88),
    ("HOME", 102),
    ("UP", 103),
    ("PAGEUP", 104),
    ("LEFT", 105),
    ("RIGHT", 106),
    ("END", 107),
    ("DOWN", 108),
    ("PAGEDOWN", 109),
    ("INSERT", 110),
    ("DELETE", 111),
    ("SUPER", 125),
    ("MINUS", 12),
    ("EQUAL", 13),
    ("LEFTBRACE", 26),
    ("RIGHTBRACE", 27),
    ("SEMICOLON", 39),
    ("APOSTROPHE", 40),
    ("GRAVE", 41),
    ("BACKSLASH", 43),
    ("COMMA", 51),
    ("DOT", 52),
    ("SLASH", 53),
    ("RIGHTSHIFT", 54),
    ("NUMLOCK", 69),
    ("SCROLLLOCK", 70),
    ("KP7", 71),
    ("KP8", 72),
    ("KP9", 73),
    ("KPMINUS", 74),
    ("KP4", 75),
    ("KP5", 76),
    ("KP6", 77),
    ("KPPLUS", 78),
    ("KP1", 79),
    ("KP2", 80),
    ("KP3", 81),
    ("KP0", 82),
    ("KPDOT", 83),
    ("KPENTER", 96),
    ("RIGHTCTRL", 97),
    ("KPSLASH", 98),
    ("SYSRQ", 99),
    ("RIGHTALT", 100),
    ("PAUSE", 119),
    ("RIGHTSUPER", 126),
    ("COMPOSE", 127),
];
fn key(s: &str) -> Result<u16> {
    let name = s.trim().to_ascii_uppercase();
    NAMES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, k)| *k)
        .with_context(|| format!("Unknown key '{s}'"))
}
#[derive(Clone)]
pub struct Parsed {
    pub trigger: u16,
    pub chords: Vec<Vec<u16>>,
    pub macro_mode: bool,
}
pub fn parse(b: &Binding) -> Result<Parsed> {
    let trigger = key(&b.trigger)?;
    if [1, 29, 56, 97, 100].contains(&trigger) {
        bail!("Esc, Ctrl and Alt are reserved for emergency release");
    }
    let chords: Vec<Vec<u16>> = b
        .action
        .split(',')
        .map(|s| s.split('+').map(key).collect())
        .collect::<Result<_>>()?;
    if chords.is_empty() || chords.len() > 16 || chords.iter().any(|c| c.is_empty() || c.len() > 6)
    {
        bail!("Use 1–16 chords with at most six keys each");
    }
    if !b.macro_mode && (chords.len() != 1 || chords[0].len() != 1) {
        bail!("A remap needs one destination key. Enable Macro for chords or sequences.");
    }
    for chord in &chords {
        let unique: BTreeSet<_> = chord.iter().collect();
        if unique.len() != chord.len() {
            bail!("Duplicate key in chord");
        }
    }
    Ok(Parsed {
        trigger,
        chords,
        macro_mode: b.macro_mode,
    })
}

fn desired_keys(physical: &BTreeSet<u16>, parsed: &HashMap<u16, Parsed>) -> BTreeSet<u16> {
    physical
        .iter()
        .filter_map(|code| match parsed.get(code) {
            Some(p) if p.macro_mode => None,
            Some(p) => Some(p.chords[0][0]),
            None => Some(*code),
        })
        .collect()
}
fn reconcile(
    physical: &BTreeSet<u16>,
    parsed: &HashMap<u16, Parsed>,
    emitted: &mut BTreeSet<u16>,
    virt: &mut VirtualDevice,
    code: u16,
    value: i32,
) -> Result<()> {
    let desired = desired_keys(physical, parsed);
    for c in emitted.difference(&desired) {
        virt.emit(&[InputEvent::new(EventType::KEY.0, *c, 0)])?;
    }
    for c in desired.difference(emitted) {
        virt.emit(&[InputEvent::new(EventType::KEY.0, *c, 1)])?;
    }
    if value == 2 {
        let target = parsed.get(&code).map(|p| p.chords[0][0]).unwrap_or(code);
        if desired.contains(&target) {
            virt.emit(&[InputEvent::new(EventType::KEY.0, target, 2)])?;
        }
    }
    *emitted = desired;
    Ok(())
}

pub struct Runner {
    stop: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
    pub messages: mpsc::Receiver<String>,
}
impl Runner {
    pub fn start(bindings: &[Binding]) -> Result<Self> {
        Self::start_for(bindings, false)
    }
    pub fn start_for(bindings: &[Binding], naga: bool) -> Result<Self> {
        let mut parsed = HashMap::new();
        for b in bindings {
            let p = parse(b)?;
            if parsed.insert(p.trigger, p).is_some() {
                bail!("Duplicate trigger key");
            }
        }
        if parsed.is_empty() {
            bail!("Add at least one binding first");
        }
        let mut devices = evdev::enumerate()
            .map(|(_, device)| device)
            .filter(|device| {
                let id = device.input_id();
                let Some(keys) = device.supported_keys() else {
                    return false;
                };
                if naga {
                    id.vendor() == 0x1532
                        && id.product() == 0x00b4
                        && (2..=13).all(|code| keys.contains(KeyCode::new(code)))
                        && !device.supported_events().contains(EventType::RELATIVE)
                        && !device.supported_events().contains(EventType::ABSOLUTE)
                        && !keys.contains(KeyCode::BTN_LEFT)
                } else {
                    id.vendor() == 0x1038 && id.product() == 0x161c && keys.contains(KeyCode::KEY_A)
                }
            });
        let mut dev = devices.next().context(if naga {
            "Naga number-row input unavailable. Connect the receiver, enable input permissions and reconnect it."
        } else { "Apex 5 keyboard input unavailable. Enable input permissions and reconnect it." })?;
        if naga && devices.next().is_some() {
            bail!("Multiple Naga keyboard interfaces found. Remap was not started.");
        }
        // Do not grab while the user is holding keys (including a click hotkey).
        if dev.get_key_state()?.iter().next().is_some() {
            bail!("Release all keyboard keys and try again");
        }
        let mut supported = AttributeSet::<KeyCode>::new();
        for c in 1..=255 {
            supported.insert(KeyCode::new(c));
        }
        if let Some(keys) = dev.supported_keys() {
            for k in keys.iter() {
                supported.insert(k);
            }
        }
        let mut virt = VirtualDevice::builder()?
            .name(if naga {
                "ForgeDesk Naga thumb grid"
            } else {
                "ForgeDesk Apex 5"
            })
            .with_keys(&supported)?
            .build()
            .context("Cannot create virtual keyboard. Install optional input permissions.")?;
        dev.set_nonblocking(true)?;
        dev.grab()?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let (tx, rx) = mpsc::channel();
        let join = thread::spawn(move || {
            let mut physical = BTreeSet::new();
            let mut emitted = BTreeSet::new();
            let result = (|| -> Result<()> {
                while !flag.load(Ordering::Relaxed) {
                    let mut resync = false;
                    match dev.fetch_events() {
                        Ok(events) => {
                            for e in events {
                                if e.event_type() == EventType::SYNCHRONIZATION && e.code() == 1 {
                                    resync = true;
                                    break;
                                }
                                if e.event_type() != EventType::KEY {
                                    continue;
                                }
                                let code = e.code();
                                let value = e.value();
                                if value == 1 {
                                    physical.insert(code);
                                } else if value == 0 {
                                    physical.remove(&code);
                                }
                                if physical.contains(&1)
                                    && (physical.contains(&29) || physical.contains(&97))
                                    && (physical.contains(&56) || physical.contains(&100))
                                {
                                    flag.store(true, Ordering::Relaxed);
                                    break;
                                }
                                if let Some(p) = parsed.get(&code) {
                                    if p.macro_mode {
                                        if value == 1 {
                                            for chord in &p.chords {
                                                if flag.load(Ordering::Relaxed) {
                                                    break;
                                                }
                                                // Do not release keys that were already held before the macro.
                                                let fresh: Vec<_> = chord
                                                    .iter()
                                                    .copied()
                                                    .filter(|c| !emitted.contains(c))
                                                    .collect();
                                                for c in &fresh {
                                                    virt.emit(&[InputEvent::new(
                                                        EventType::KEY.0,
                                                        *c,
                                                        1,
                                                    )])?;
                                                    emitted.insert(*c);
                                                }
                                                thread::sleep(Duration::from_millis(20));
                                                for c in fresh.iter().rev() {
                                                    virt.emit(&[InputEvent::new(
                                                        EventType::KEY.0,
                                                        *c,
                                                        0,
                                                    )])?;
                                                    emitted.remove(c);
                                                }
                                                if !flag.load(Ordering::Relaxed) {
                                                    thread::sleep(Duration::from_millis(20));
                                                }
                                            }
                                        }
                                    } else {
                                        reconcile(
                                            &physical,
                                            &parsed,
                                            &mut emitted,
                                            &mut virt,
                                            code,
                                            value,
                                        )?;
                                    }
                                } else {
                                    reconcile(
                                        &physical,
                                        &parsed,
                                        &mut emitted,
                                        &mut virt,
                                        code,
                                        value,
                                    )?;
                                }
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5))
                        }
                        Err(e) => return Err(e.into()),
                    }
                    if resync {
                        physical.clear();
                        if let Ok(state) = dev.get_key_state() {
                            for k in state.iter() {
                                physical.insert(k.code());
                            }
                        }
                        reconcile(&physical, &parsed, &mut emitted, &mut virt, 0, 0)?;
                    }
                }
                Ok(())
            })();
            for code in emitted {
                let _ = virt.emit(&[InputEvent::new(EventType::KEY.0, code, 0)]);
            }
            let _ = dev.ungrab();
            flag.store(true, Ordering::Relaxed);
            let label = if naga {
                "Naga thumb-grid mappings"
            } else {
                "Keyboard mappings"
            };
            let _ = tx.send(match result {
                Ok(()) => format!("{label} stopped; normal input restored."),
                Err(e) => format!("{label} stopped: {e}"),
            });
        });
        Ok(Self {
            stop,
            join: Some(join),
            messages: rx,
        })
    }
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}
impl Drop for Runner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_remaps_keep_target_held() {
        let p = parse(&Binding {
            trigger: "F6".into(),
            action: "A".into(),
            macro_mode: false,
        })
        .unwrap();
        let mut map = HashMap::new();
        map.insert(p.trigger, p);
        let both = BTreeSet::from([64, 30]);
        assert_eq!(desired_keys(&both, &map), BTreeSet::from([30]));
        assert_eq!(
            desired_keys(&BTreeSet::from([30]), &map),
            BTreeSet::from([30])
        );
    }
    #[test]
    fn macro_parse() {
        let p = parse(&Binding {
            trigger: "F6".into(),
            action: "CTRL+C, CTRL+V".into(),
            macro_mode: true,
        })
        .unwrap();
        assert_eq!(p.chords, vec![vec![29, 46], vec![29, 47]]);
    }
    #[test]
    fn reject_unsafe_or_invalid() {
        for (trigger, action) in [("ESC", "A"), ("F6", "MISSING"), ("F6", "CTRL+CTRL")] {
            assert!(parse(&Binding {
                trigger: trigger.into(),
                action: action.into(),
                macro_mode: true
            })
            .is_err());
        }
    }
    #[test]
    fn remap_is_single() {
        assert!(parse(&Binding {
            trigger: "F6".into(),
            action: "CTRL+C".into(),
            macro_mode: false
        })
        .is_err());
    }
}
