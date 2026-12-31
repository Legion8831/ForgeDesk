use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::os::unix::process::CommandExt;
use std::{
    fs,
    io::Read,
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const CHANNELS: [&str; 4] = ["game", "chat", "media", "aux"];
pub const FREQS: [u32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Endpoint {
    pub name: String,
    pub label: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Stream {
    pub index: u64,
    pub name: String,
    pub binary: String,
    #[serde(default)]
    pub sink: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub sinks: Vec<Endpoint>,
    pub sources: Vec<Endpoint>,
    pub streams: Vec<Stream>,
    #[serde(default)]
    pub mixer_output: Option<String>,
}
pub fn run(program: &str, args: &[&str]) -> Result<String> {
    let mut c = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("Could not start {program}. Install the runtime dependencies."))?;
    let mut out = c.stdout.take().unwrap();
    let mut err = c.stderr.take().unwrap();
    let a = thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let b = thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    let status = loop {
        if let Some(s) = c.try_wait()? {
            break s;
        }
        if start.elapsed() > Duration::from_secs(8) {
            let _ = c.kill();
            let _ = c.wait();
            bail!("{program} timed out");
        }
        thread::sleep(Duration::from_millis(20));
    };
    let stdout = a.join().unwrap_or_default();
    let stderr = b.join().unwrap_or_default();
    if !status.success() {
        bail!("{program}: {}", stderr.trim());
    }
    Ok(stdout.trim().to_owned())
}
fn pactl(args: &[&str]) -> Result<String> {
    run("pactl", args)
}
fn list(what: &str) -> Result<Vec<Value>> {
    Ok(serde_json::from_str(&pactl(&[
        "-f", "json", "list", what,
    ])?)?)
}
fn endpoints(what: &str) -> Result<Vec<Endpoint>> {
    Ok(parse_endpoints(&list(what)?))
}
fn parse_endpoints(values: &[Value]) -> Vec<Endpoint> {
    values
        .iter()
        .filter_map(|v| {
            let name = v["name"].as_str()?;
            if name.starts_with("forgedesk.") || name.ends_with(".monitor") {
                return None;
            }
            Some(Endpoint {
                name: name.into(),
                label: v["description"].as_str().unwrap_or(name).into(),
            })
        })
        .collect()
}
fn playback(v: &Value, sinks: &[Value]) -> Option<Stream> {
    let p = &v["properties"];
    let node = p["node.name"].as_str().unwrap_or_default();
    let media = p["media.name"].as_str().unwrap_or_default();
    let name = p["application.name"].as_str().unwrap_or(media);
    if node.starts_with("forgedesk.")
        || node.starts_with("output.loopback-")
        || media.starts_with("loopback-")
        || media == "ForgeDesk EQ"
        || name.contains("Loopback")
        || media.contains("forgedesk.")
    {
        return None;
    }
    let sink = sinks
        .iter()
        .find(|s| s["index"] == v["sink"])
        .and_then(|s| s["name"].as_str())
        .unwrap_or("unknown");
    Some(Stream {
        index: v["index"].as_u64()?,
        name: if name.is_empty() {
            "Audio stream"
        } else {
            name
        }
        .into(),
        binary: p["application.process.binary"]
            .as_str()
            .unwrap_or_default()
            .into(),
        sink: sink.into(),
    })
}
impl Stream {
    pub fn route_key(&self) -> String {
        if matches!(
            self.binary.as_str(),
            "wine-preloader" | "wine64-preloader" | "wine" | "wine64"
        ) {
            format!("{} / {}", self.binary, self.name)
        } else {
            self.binary.clone()
        }
    }
    pub fn channel(&self) -> Option<&str> {
        self.sink
            .strip_prefix("forgedesk.")
            .filter(|ch| CHANNELS.contains(ch))
    }
    pub fn rule<'a>(&self, rules: &'a [(String, String)]) -> Option<&'a str> {
        let key = self.route_key();
        if key.is_empty() {
            return None;
        }
        rules
            .iter()
            .find(|(b, _)| *b == key)
            .or_else(|| rules.iter().find(|(b, _)| *b == self.binary))
            .map(|(_, c)| c.as_str())
    }
    pub fn needed_route<'a>(&self, rules: &'a [(String, String)]) -> Option<&'a str> {
        self.rule(rules).filter(|c| self.channel() != Some(*c))
    }
}
fn eq_input(inputs: &[Value]) -> Option<&Value> {
    inputs
        .iter()
        .find(|v| v["properties"]["node.name"] == "forgedesk.eq.output")
}
pub fn apply_output(output: &str) -> Result<()> {
    let sinks = list("sinks")?;
    let target = sinks
        .iter()
        .find(|s| s["name"] == output && !output.starts_with("forgedesk."))
        .and_then(|s| s["index"].as_u64())
        .context("Select a connected playback device")?;
    for attempt in 0..12 {
        let inputs = list("sink-inputs")?;
        let eq =
            eq_input(&inputs).context("Mixer EQ output missing. Stop and restart the mixer.")?;
        if eq["sink"].as_u64() == Some(target) {
            return Ok(());
        }
        if attempt == 0 {
            let id = eq["index"].as_u64().context("Missing EQ stream ID")?;
            pactl(&["move-sink-input", &id.to_string(), output])?;
        }
        thread::sleep(Duration::from_millis(40));
    }
    bail!("Could not verify mixer output on {output}")
}
pub fn snapshot() -> Result<Snapshot> {
    let sinks = list("sinks")?;
    let inputs = list("sink-inputs")?;
    let mixer_output = eq_input(&inputs)
        .and_then(|eq| sinks.iter().find(|s| s["index"] == eq["sink"]))
        .and_then(|s| s["name"].as_str())
        .map(str::to_owned);
    Ok(Snapshot {
        sinks: parse_endpoints(&sinks),
        sources: endpoints("sources")?,
        mixer_output,
        streams: inputs.iter().filter_map(|v| playback(v, &sinks)).collect(),
    })
}
pub fn route(index: u64, channel: &str) -> Result<()> {
    if !CHANNELS.contains(&channel) {
        bail!("Unknown channel");
    }
    pactl(&[
        "move-sink-input",
        &index.to_string(),
        &format!("forgedesk.{channel}"),
    ])?;
    Ok(())
}
pub fn volume(channel: &str, percent: u32) -> Result<()> {
    if !CHANNELS.contains(&channel) || percent > 100 {
        bail!("Invalid channel volume");
    }
    pactl(&[
        "set-sink-volume",
        &format!("forgedesk.{channel}"),
        &format!("{percent}%"),
    ])?;
    Ok(())
}
pub fn mic_volume(source: &str, percent: u32, mute: bool) -> Result<()> {
    if percent > 100 {
        bail!("Microphone volume must be 0–100");
    }
    let sources = endpoints("sources")?;
    if source != "forgedesk.mic" && !sources.iter().any(|e| e.name == source) {
        bail!("Select a connected microphone");
    }
    pactl(&["set-source-volume", source, &format!("{percent}%")])?;
    pactl(&["set-source-mute", source, if mute { "1" } else { "0" }])?;
    Ok(())
}
pub fn config_path() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        })
        .join("forgedesk")
}
pub fn eq_config(target: &str, bands: [f32; 10]) -> Result<String> {
    if target.is_empty() || target.starts_with("forgedesk.") {
        bail!("Choose a physical playback device");
    }
    if bands.iter().any(|g| !g.is_finite() || g.abs() > 12.) {
        bail!("EQ gains must be between -12 and +12 dB");
    }
    let max_boost = bands.iter().copied().fold(0.0_f32, f32::max);
    let mut nodes = vec![
        json!({"type":"builtin","name":"preamp","label":"linear","control":{"Mult":10f32.powf(-max_boost/20.)}}),
    ];
    let mut links = vec![];
    let mut prev = "preamp".to_owned();
    for (i, (freq, gain)) in FREQS.iter().zip(bands).enumerate() {
        let name = format!("eq{i}");
        nodes.push(json!({"type":"builtin","name":name,"label":"bq_peaking","control":{"Freq":freq,"Q":1.414,"Gain":gain}}));
        links.push(json!({"output":format!("{prev}:Out"),"input":format!("{name}:In")}));
        prev = name;
    }
    let module = json!({"name":"libpipewire-module-filter-chain","args":{
      "node.description":"ForgeDesk EQ","media.name":"ForgeDesk EQ",
      "filter.graph":{"nodes":nodes,"links":links,"inputs":["preamp:In"],"outputs":["eq9:Out"]},
      "audio.channels":2,"audio.position":["FL","FR"],
      "capture.props":{"node.name":"forgedesk.eq","media.class":"Audio/Sink","node.description":"ForgeDesk EQ","node.virtual":true},
      "playback.props":{"node.name":"forgedesk.eq.output","target.object":target,"node.passive":true,"node.dont-reconnect":false}
    }});
    Ok(format!("context.properties = {{ log.level = 1 }}\ncontext.spa-libs = {{ audio.convert.* = audioconvert/libspa-audioconvert support.* = support/libspa-support }}\ncontext.modules = [ {{ name = libpipewire-module-protocol-native }} {{ name = libpipewire-module-client-node }} {{ name = libpipewire-module-adapter }} {module} ]\n"))
}
#[derive(Default)]
pub struct Engine {
    modules: Vec<u32>,
    mic_module: Option<u32>,
    filter: Option<Child>,
    pub active: bool,
    pub mic_active: bool,
    old_default: Option<String>,
}
impl Engine {
    fn load(&mut self, args: &[&str]) -> Result<()> {
        let id = pactl(args)?.parse::<u32>()?;
        self.modules.push(id);
        Ok(())
    }
    pub fn start(&mut self, output: &str, bands: [f32; 10]) -> Result<()> {
        if self.active {
            bail!("Stop the mixer before changing output or EQ");
        }
        if !endpoints("sinks")?.iter().any(|e| e.name == output) {
            bail!("Select a connected playback device");
        }
        if list("sinks")?.iter().any(|v| {
            v["name"].as_str().is_some_and(|n| {
                n == "forgedesk.eq" || CHANNELS.iter().any(|ch| n == format!("forgedesk.{ch}"))
            })
        }) {
            bail!("ForgeDesk audio devices already exist. Close the other instance or use Remove leftover audio.");
        }
        let dir = config_path();
        fs::create_dir_all(&dir)?;
        let path = dir.join("equalizer.conf");
        fs::write(&path, eq_config(output, bands)?)?;
        let log = fs::File::create(dir.join("audio.log"))?;
        let mut command = Command::new("pipewire");
        command
            .arg("-c")
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log);
        // Do not leave an EQ child alive if the GUI is killed unexpectedly.
        unsafe {
            command.pre_exec(|| {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if libc::getppid() == 1 {
                    return Err(std::io::Error::other("Parent exited"));
                }
                Ok(())
            });
        }
        self.filter = Some(command.spawn().context("Could not start PipeWire EQ")?);
        let result = (|| -> Result<()> {
            let mut ready = false;
            for _ in 0..40 {
                if self.filter.as_mut().unwrap().try_wait()?.is_some() {
                    bail!("EQ process exited. See ~/.config/forgedesk/audio.log");
                }
                if list("sinks")?.iter().any(|v| v["name"] == "forgedesk.eq") {
                    ready = true;
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            if !ready {
                bail!("EQ sink did not appear; check audio.log");
            }
            for name in CHANNELS {
                self.load(&[
                    "load-module",
                    "module-null-sink",
                    &format!("sink_name=forgedesk.{name}"),
                    &format!("sink_properties=device.description=ForgeDesk-{}", name),
                    "rate=48000",
                    "channels=2",
                ])?;
                self.load(&[
                    "load-module",
                    "module-loopback",
                    &format!("source=forgedesk.{name}.monitor"),
                    "sink=forgedesk.eq",
                    "latency_msec=30",
                    "source_dont_move=true",
                    "sink_dont_move=true",
                ])?;
            }
            self.active = true;
            Ok(())
        })();
        if result.is_err() {
            let _ = self.stop();
        }
        result
    }
    pub fn default_game(&mut self) -> Result<()> {
        if !self.active {
            bail!("Start the mixer first");
        }
        if self.old_default.is_none() {
            self.old_default = Some(pactl(&["get-default-sink"])?);
        }
        pactl(&["set-default-sink", "forgedesk.game"])?;
        Ok(())
    }
    pub fn start_mic(&mut self, source: &str, output: &str) -> Result<()> {
        if self.mic_active {
            bail!("Microphone filter is already active");
        }
        if !endpoints("sources")?.iter().any(|e| e.name == source)
            || !endpoints("sinks")?.iter().any(|e| e.name == output)
        {
            bail!("Select a physical microphone and output");
        }
        let id = pactl(&[
            "load-module",
            "module-echo-cancel",
            &format!("source_master={source}"),
            &format!("sink_master={output}"),
            "source_name=forgedesk.mic",
            "sink_name=forgedesk.voice-reference",
            "aec_method=webrtc",
            "aec_args=\"webrtc.noise_suppression=true webrtc.gain_control=false\"",
            "source_properties=device.description=ForgeDesk-Microphone",
        ])?
        .parse::<u32>()?;
        self.mic_module = Some(id);
        self.mic_active = true;
        Ok(())
    }
    pub fn stop_mic(&mut self) -> Result<()> {
        let Some(id) = self.mic_module else {
            self.mic_active = false;
            return Ok(());
        };
        let current = owned_modules()?;
        if current.contains(&id) {
            pactl(&["unload-module", &id.to_string()])?;
        }
        self.mic_module = None;
        self.mic_active = false;
        Ok(())
    }
    pub fn stop(&mut self) -> Result<()> {
        let mut errors = Vec::new();
        if let Err(e) = self.stop_mic() {
            errors.push(e.to_string());
        }
        if let Some(old) = self.old_default.take() {
            if pactl(&["get-default-sink"])
                .unwrap_or_default()
                .starts_with("forgedesk.")
            {
                if let Err(e) = pactl(&["set-default-sink", &old]) {
                    errors.push(e.to_string());
                    self.old_default = Some(old);
                }
            }
        }
        // Check ownership before unloading: PipeWire can restart and reuse module IDs.
        if !self.modules.is_empty() {
            match owned_modules() {
                Ok(current) => {
                    let mut remaining = Vec::new();
                    for id in self.modules.drain(..).rev() {
                        if current.contains(&id) {
                            if let Err(e) = pactl(&["unload-module", &id.to_string()]) {
                                errors.push(e.to_string());
                                remaining.push(id);
                            }
                        }
                    }
                    remaining.reverse();
                    self.modules = remaining;
                }
                Err(e) => errors.push(e.to_string()),
            }
        }
        if let Some(mut c) = self.filter.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.active = false;
        if !errors.is_empty() {
            bail!("Cleanup: {}", errors.join("; "));
        }
        Ok(())
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        if self.active
            || self.mic_active
            || self.filter.is_some()
            || !self.modules.is_empty()
            || self.mic_module.is_some()
        {
            let _ = self.stop();
        }
    }
}
// pactl JSON omits module indices on Pop!_OS. Short output includes them.
// Ignore unrelated modules, including multiline configuration fragments.
fn module_ids(output: &str) -> Vec<u32> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let id = fields.next()?.parse().ok()?;
            let kind = fields.next()?;
            let args: Vec<_> = fields.collect();
            let owned = match kind {
                "module-null-sink" => CHANNELS
                    .iter()
                    .any(|ch| args.contains(&format!("sink_name=forgedesk.{ch}").as_str())),
                "module-loopback" => {
                    args.contains(&"sink=forgedesk.eq")
                        && CHANNELS.iter().any(|ch| {
                            args.contains(&format!("source=forgedesk.{ch}.monitor").as_str())
                        })
                }
                "module-echo-cancel" => {
                    args.contains(&"source_name=forgedesk.mic")
                        && args.contains(&"sink_name=forgedesk.voice-reference")
                }
                _ => false,
            };
            owned.then_some(id)
        })
        .collect()
}
fn owned_modules() -> Result<Vec<u32>> {
    Ok(module_ids(&pactl(&["list", "short", "modules"])?))
}
pub fn cleanup_leftovers() -> Result<()> {
    let mut errors = Vec::new();
    for id in owned_modules()?.into_iter().rev() {
        if let Err(e) = pactl(&["unload-module", &id.to_string()]) {
            errors.push(format!("{id}: {e}"));
        }
    }
    let remaining = owned_modules()?;
    if !remaining.is_empty() {
        bail!(
            "ForgeDesk modules still loaded {remaining:?}. {}",
            errors.join(", ")
        );
    }
    for sink in list("sinks")? {
        if let Some(name) = sink["name"]
            .as_str()
            .filter(|n| n.starts_with("forgedesk."))
        {
            bail!("Audio device {name} still exists. Check for a running EQ process.");
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a private PipeWire server with only fd_test_output"]
    fn isolated_mixer_cleanup() -> Result<()> {
        let sinks = list("sinks")?;
        assert_eq!(sinks.len(), 1);
        assert_eq!(sinks[0]["name"], "fd_test_output");
        let mut engine = Engine::default();
        engine.start("fd_test_output", [0.; 10])?;
        assert_eq!(owned_modules()?.len(), 8);
        let hdmi = pactl(&["load-module", "module-null-sink", "sink_name=fd_test_hdmi"])?;
        apply_output("fd_test_hdmi")?;
        assert_eq!(snapshot()?.mixer_output.as_deref(), Some("fd_test_hdmi"));
        let levels = crate::settings::Settings {
            volumes: [50, 100, 80, 80],
            ..Default::default()
        };
        crate::worker::set_volumes(&levels)?;
        assert!(Command::new("python3")
            .arg("scripts/check-levels.py")
            .status()?
            .success());
        assert!(apply_output("forgedesk.game").is_err());
        apply_output("fd_test_output")?;
        pactl(&["unload-module", &hdmi])?;
        engine.default_game()?;
        engine.stop()?;
        assert!(owned_modules()?.is_empty());
        assert_eq!(pactl(&["get-default-sink"])?, "fd_test_output");
        pactl(&[
            "load-module",
            "module-null-sink",
            "sink_name=forgedesk.chat",
        ])?;
        cleanup_leftovers()?;
        cleanup_leftovers()?;
        assert_eq!(list("sinks")?.len(), 1);
        Ok(())
    }
    #[test]
    fn wine_routes_are_per_game() {
        let mut game = Stream {
            binary: "wine64-preloader".into(),
            name: "Defilade".into(),
            sink: "hdmi".into(),
            ..Default::default()
        };
        let mut rules = vec![(game.route_key(), "game".into())];
        assert_eq!(game.needed_route(&rules), Some("game"));
        game.sink = "forgedesk.game".into();
        assert_eq!(game.needed_route(&rules), None);
        game.name = "Other".into();
        assert_eq!(game.rule(&rules), None);
        rules.push((game.binary.clone(), "media".into()));
        assert_eq!(game.rule(&rules), Some("media"));
        game.name = "Defilade".into();
        assert_eq!(game.rule(&rules), Some("game"));
    }
    #[test]
    fn short_modules_only_select_our_exact_devices() {
        let rows = "536870916\tmodule-null-sink\tsink_name=forgedesk.game rate=48000
536870917 module-loopback source=forgedesk.game.monitor sink=forgedesk.eq latency_msec=30
garbage
18 module-echo-cancel source_master=other source_name=forgedesk.mic sink_name=forgedesk.voice-reference
19 module-null-sink sink_name=forgedesk.game.other
20 module-loopback source=forgedesk.game.monitor sink=elsewhere
21 module-null-sink sink_name=other description=forgedesk.game
22 module-echo-cancel source_name=forgedesk.mic sink_name=other";
        assert_eq!(module_ids(rows), vec![536870916, 536870917, 18]);
    }
    #[test]
    fn discord_bypass_and_reconnect() {
        let mut input = json!({"index":1161,"sink":869,"properties":{"application.name":"WEBRTC VoiceEngine","application.process.binary":"Discord"}});
        let sinks = [
            json!({"index":869,"name":"forgedesk.eq"}),
            json!({"index":899,"name":"forgedesk.chat"}),
        ];
        let rules = [("Discord".into(), "chat".into())];
        let voice = playback(&input, &sinks).unwrap();
        assert_eq!(voice.sink, "forgedesk.eq");
        assert_eq!(voice.needed_route(&rules), Some("chat"));
        input["sink"] = json!(899);
        assert_eq!(playback(&input, &sinks).unwrap().needed_route(&rules), None);
        input["sink"] = json!(883);
        input["properties"]["application.process.binary"] = json!("wine64-preloader");
        assert_eq!(playback(&input, &sinks).unwrap().needed_route(&rules), None);
    }
    #[test]
    fn exclude_internal_playback() {
        for node in ["output.loopback-17458-13", "forgedesk.eq.output"] {
            assert!(playback(&json!({"index":1,"properties":{"node.name":node}}), &[]).is_none());
        }
    }
    #[test]
    fn config_escapes_target() {
        let c = eq_config("device\"with\"quotes", [0.; 10]).unwrap();
        assert!(c.contains("device\\\"with\\\"quotes"));
        assert!(c.contains("eq9:Out"));
        assert!(eq_config("forgedesk.game", [0.; 10]).is_err());
    }
    #[test]
    fn invalid_gains() {
        assert!(eq_config("test", [f32::NAN; 10]).is_err());
        assert!(eq_config("test", [13.; 10]).is_err());
    }
    #[test]
    fn preamp_uses_peak_boost_not_sum() {
        let cfg = eq_config("test", [6., 6., 6., 0., 0., 0., 0., 0., 0., 0.]).unwrap();
        let expected = 10f32.powf(-6.0 / 20.0);
        let mult_str = cfg
            .split("\"Mult\":")
            .nth(1)
            .unwrap()
            .split('}')
            .next()
            .unwrap();
        let mult: f32 = mult_str.parse().unwrap();
        assert!(
            (mult - expected).abs() < 1e-4,
            "got {mult}, expected {expected}"
        );
    }
}
