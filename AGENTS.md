# ForgeDesk

Rust desktop application for Pop!_OS 24.04, COSMIC Wayland. Preserve user
changes, saved sessions, profiles and unrelated device controls. Hardware
includes Apex 5 (1038:161c), Arctis 7X (1038:12d7) and Naga V2 HyperSpeed
(1532:00b4). Focus on software mixing. Physical ChatMix is unverified on PC.

## Mixer

- src/audio.rs owns the PipeWire EQ child, pactl modules and stream discovery.
  Each channel is a null sink whose monitor feeds a loopback to forgedesk.eq.
  EQ playback goes to physical headphones. Direct EQ playback bypasses levels.
- src/worker.rs handles jobs and checks remembered routes by exact binary.
  src/main.rs provides controls. Keep src/session.rs replay compatible.
- Check wpctl status, pw-link -l, pactl list short sinks and pactl -f json
  list sink-inputs in the desktop session. Match sink indices dynamically.
  Discord voice can appear as WEBRTC VoiceEngine with binary Discord.
  Wine games can share wine64-preloader. Avoid broad automatic game rules.
- Verify Game and Chat separately with balance centered. Preserve active calls,
  defaults and unrelated modules. Use isolated synthetic signals for level tests.

## Delivery

Run cargo test --locked and sh scripts/build-deb.sh. Inspect the amd64 package
under dist with dpkg-deb and run the extracted binary with --diagnose.
Keep Cargo.toml, Cargo.lock and README versions aligned. Review git diff,
commit completed work and push to Legion8831/ForgeDesk as requested.

Use pactl list short modules for IDs. Pop!_OS pactl JSON omits them.
Run dbus-run-session -- sh scripts/test-mixer.sh for the isolated cleanup
test with WirePlumber 0.5 policy only. X quits. Hide to tray keeps workers
alive. Stop & restore must cancel pending audio replay and clear saved jobs.

Apply output and levels moves forgedesk.eq.output and verifies its actual
sink. A game pinned to HDMI can bypass the default Game sink. Check both
legs with --diagnose (mixer_output and streams). Keep Wine rules scoped to
the game name plus binary. The private test also checks synthetic Game and
Chat peaks at a second output via pacat and parec.

Keep theme controls in Appearance. Use native window controls and keep Hide to tray in the left sidebar.

Rainbow temporarily ignores saved per-key colors. Keep the preview and HID output on the shared lighting frame logic.
