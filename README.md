# ForgeDesk 0.4.7 (alpha)

A native Rust desktop app for the **SteelSeries Apex 5** keyboard and
**original Arctis 7X** wireless headset, plus the Razer Naga V2 HyperSpeed mouse, targeting **Pop!_OS 24.04 / COSMIC**.
No account, cloud service, recording, telemetry, or Moments component.
Independent software, not endorsed by SteelSeries.

## What changed in 0.4.7

On the Keyboard page, select **Rainbow** and click **Apply lighting**.
The whole Apex 5 cycles through colors even with a preset selected.
Your individual key colors return when you apply **Static** or **Breathe**.
The preview animates independently of the keyboard.

## What changed in 0.4.6

Use the window title bar to minimize, maximize or quit. **Hide to tray**
and **Refresh devices** are at the bottom of the left sidebar. Themes and
text size live in **Appearance**. The main pages use the space previously
occupied by the theme panel.

## What changed in 0.4.5

Choose headphones or HDMI speakers and click **Apply output and levels**.
This switches the running EQ output and checks where it landed. The live
output label shows the actual device. Each slider shows its stream count.

If a game plays directly through HDMI or another device, its sound bypasses
the mixer even when Game is the default. Click **Remember → Game** beside
the warning. For an already routed game, select Game under App routing,
check **Remember app route**, and click **Route here**. New Wine rules
match the game name and launcher binary together. Existing binary rules
remain as fallbacks. Use **Remember Discord → Chat** for Discord.

## What changed in 0.4.4

**X** and the tray menu’s **Quit** exit ForgeDesk and release its active audio devices.
**Hide to tray** keeps the mixer and mappings running. Quit preserves startup
choices. To keep audio off on the next launch, use **Stop & restore** first.
That button also removes stale mixer devices when the mixer appears stopped.
Cleanup reads module IDs from pactl short output and checks for leftover devices.

## What changed in 0.4.3

The mixer shows live destinations and flags streams that bypass the channel
sliders through ForgeDesk EQ. Internal loopbacks and the EQ output are hidden.
Remembered rules check the actual output every three seconds while mixing.

For independent game and Discord playback, choose the Arctis 7X as output,
start the mixer and use **Use Game as default**. Check that the game shows
**game** and route it there if needed. Click **Remember Discord → Chat**
to route the Linux `Discord` process, including **WEBRTC VoiceEngine**.
This affects all playback from that binary. Other clients can use **Remember
app route** and **Route here**. A new route for a remembered app replaces
its rule. Leave balance centered and click **Apply output and levels** after
adjusting Game and Chat. Save your profile to include these rules.

## What changed in 0.4.2

- **Performance & HID reliability:** Cached OLED previews as a GPU texture instead of decoding images every frame, serialized OLED/RGB onto a single persistent Apex 5 HID handle, replaced per-second `date` spawns with in-process `localtime_r`, eliminated Rainbow's initial-frame flash, and validated padded 31-byte Arctis 7X battery packets.
- **Audio & session fixes:** Changed EQ preamp headroom to peak boost instead of summing all bands, separated **Stop voice filter** (`Job::StopMic`) from mixer teardown, ordered startup replay retries so `StartAudio`/`Mic` run before dependent jobs, validated saved route channels, and resolved autostart `Exec=` from the current binary path.
- **Keys, Naga & tray polish:** Tracked macro keys and `SYN_DROPPED` resyncs in `evdev`, persisted/restored active Naga thumb-grid remaps with DPI quantization tolerance, integrated Naga into Overview, left rail, Desk status, and `--diagnose`, woke minimized windows on tray signals, and polled background events while hidden in the tray.

## Naga V2 HyperSpeed

Connect the 2.4 GHz USB receiver, wake the mouse, and open **Naga mouse**.
The WoW and Desktop grids initially pass through the mouse's number-row assignments
(1 through 9, 0, minus, equals). These are local profiles based on that layout.
Select a thumb button, choose its destination, and click **Apply profile**.
Custom mappings are active until stopped or ForgeDesk quits. Choosing **Hide to tray** keeps them active.
To enable access for custom remaps, run `sudo forgedesk-input-permissions enable`
and reconnect the receiver. The default layout requires no input grab.
DPI and polling controls require OpenRazer with support for USB device 1532:00B4
and its Python client. Refresh the mouse after starting the daemon.
Sensor changes are read back. Thumb-grid changes are software mappings.

## What changed in 0.3.6

The window finishes closing on Wayland before ForgeDesk waits for a tray command.

## What's new in 0.3.3

Choose **Hide to tray** to keep ForgeDesk running in the tray. Use Open or Quit from its menu. Launching ForgeDesk again also opens the existing session. Use `forgedesk --quit` to exit from a terminal.

## What's new in 0.3.2

Select Image and apply a GIF to loop it on the OLED while ForgeDesk runs.

## What's new in 0.3.1

Apply/Start actions now automatically save a session and replay it on launch.
Stop actions remove that feature from restoration. Restoration retries unavailable
devices/services every two seconds for up to about 30 seconds. The app must stay
open for animations, the clock, mappings and audio processing.
Profiles & setup includes an optional launch-at-login checkbox (off by default).
Existing named profiles remain compatible: load one and apply its desired sections
once after upgrading. Unsaved settings from older releases cannot be recovered.
The session records requested settings before sending them, so failed requests can
be retried on the next launch. Unapplied edits do not change saved device commands.
Runtime sessions are stored in `~/.config/forgedesk/session.json`.

## What's new in 0.3.0

- Flatter interface inspired by the supplied Discord reference: compact icon
  rail, denser navigation, open sections and a subtle tinted background.
- Quick theme dock on wide windows, with nine themes including Obsidian,
  Crimson and Dusk. Existing appearance preferences are retained.
- Breathing/rainbow animation uses a dedicated worker with a 60 Hz target,
  persistent HID connection and elapsed-time phases. Slow USB writes skip
  missed frames instead of queuing bursts. Audio commands no longer block RGB.
- Breathing starts at full selected brightness, matching the first write,
  and eases through a continuous cosine cycle.

Close ForgeDesk before installing this update. Existing profiles and permissions
are retained. Choose app colors in Appearance or the wide-window theme dock.
Keyboard schemes still require Apply lighting. Rainbow temporarily ignores per-key overrides.

The USB packet format and audio/headset/input functionality are retained.
Actual lighting cadence depends on the keyboard and USB driver. The build
environment cannot verify the physical LEDs; test Breathe on your Apex 5.
The new fade tests check bounds, wrap continuity, per-frame quantization and
missed-frame scheduling.

## Install on Pop!_OS 24.04

From the folder containing the downloaded Debian package:

```sh
sudo apt install ./forgedesk_0.4.7_amd64.deb
```

Reconnect the keyboard and headset dongle after installation. Put the Arctis
7X dongle switch in **USB** mode. Open **ForgeDesk** from the application menu.
The application itself runs as your normal desktop user, never as root.

To enable keyboard remapping and macros, also run:

```sh
sudo forgedesk-input-permissions enable
```

Reconnect the keyboard again. This optional command grants your active desktop
session access to the Apex 5 input device and `/dev/uinput` for virtual keyboard
output. It does not grant access to every physical keyboard. The uinput device
is shared by virtual-input applications, so other processes running as your
user can also use that permission. Disable with:

```sh
sudo forgedesk-input-permissions disable
```

Reboot after disabling to revoke already-applied ACLs. Existing package-owned
HID permissions remain available for lighting, OLED, and headset settings.

The prebuilt package requires x86-64 and glibc 2.39 or newer. It is intended
for Pop!_OS 24.04, not the older 22.04 release. On another distribution/version,
build from source using the instructions below instead of forcing installation.

## First run

1. **Overview:** refresh devices. Expected USB IDs are `1038:161c` (Apex 5)
   and `1038:12d7` (original Arctis 7X). No commands are sent to other IDs.
2. **Keyboard:** choose a color and brightness, then Apply lighting. Set text,
   a PNG/JPEG/BMP path, or the clock, then Send to OLED. Text is four lines of
   16 basic Latin characters. Images are resized to the 128 × 40 screen.
3. **Headset:** read battery, then set sidetone or sleep timer as desired.
   These two controls save to the headset only when their buttons are clicked.
4. **Audio mixer:** choose your actual headphones, set EQ, and Start mixer.
   Play sound in an app, Refresh streams, and route it to Game, Chat, Media
   or Aux. You can instead choose the corresponding ForgeDesk output inside
   each game or application. Apply output and levels after changing sliders.
5. **Microphone:** select your physical microphone and playback reference on
   the Headset page. Enable noise suppression, then choose
   **ForgeDesk-Microphone** as the input in Discord or your game. For acoustic
   echo cancellation, route the voice application's output to the generated
   **ForgeDesk voice-reference** sink. The processor uses PipeWire's WebRTC
   noise suppression; its availability depends on your PipeWire build.
6. **Keys & macros:** add a single-key remap or a sequence such as
   `CTRL+C, CTRL+V`, then Enable mappings. Keep the app open.
   **Ctrl+Alt+Esc** immediately releases the keyboard. Stop/enable after edits.
7. **Profiles & setup:** save settings under a name. Loading fills in the
   controls without immediately applying hardware or audio changes. Apply the
   desired sections, and restart audio/mappings if already active.

Apex lighting effects, live OLED clock, mappings and automatic application
routing run while the app is open. Settings are stored in
`~/.config/forgedesk/profiles/`. Static OLED/RGB state can remain on hardware;
Use onboard lighting returns RGB control to the keyboard.

## Features and boundaries

| Feature | Implementation |
| --- | --- |
| Apex 5 RGB | Direct USB HID, static/breathe/rainbow and per-key overrides |
| Apex 5 OLED | Direct USB HID, custom text, images, live local clock |
| Remapping/macros | Rust evdev/uinput backend; software only; works independently of X11 |
| Arctis 7X battery | USB dongle query; errors/offline state shown explicitly |
| Sidetone / sleep | Device commands, with explicit save buttons |
| EQ | Software 10-band stereo PipeWire filter, shared by all mixer channels |
| Game/chat mix | Four virtual outputs, individual volume and a software balance slider |
| App routing | Move live streams; optional process and Wine game rules saved in profiles |
| Microphone | Volume/mute and optional WebRTC noise suppression/echo cancellation |
| Profiles | Local named JSON files; explicit load/apply |

**Not implemented:** firmware updates, onboard key/macro programming, per-game
foreground-window profile switching, spatial/surround processing,
the 7X's physical ChatMix dial, or SteelSeries proprietary Sonar algorithms.
This is an independent functional alternative, not a complete GG clone.
The hardware protocol does not offer a verified original-7X EQ command here;
EQ and microphone gain are Linux software effects, not onboard headset settings.

EQ takes effect when starting the mixer. Stop/start to apply changes. Boosted
bands receive conservative automatic preamp reduction to reduce clipping risk.
Use Game as default is optional. Stop & restore returns the previous default
if ForgeDesk is still the current default, then removes this session's modules.
Applications may need to reselect their normal output after virtual devices
are removed. This tool never rewrites your PipeWire/WirePlumber system config.

## Validation

- Compiled release binary and Rust unit tests passed in the build environment.
- Native GUI launched and rendered through a software OpenGL/X11 test display.
- HID encoding, input parsing, duplicate-key remap handling, profile validation,
  and EQ configuration have automated tests.
- Audio, key mapping and profile backends are unchanged. Lighting scheduling
  now runs independently and reuses the HID connection.
- Native screenshots were reviewed across dark and light themes. The build
  environment has no attached Apex 5 or Arctis 7X, and no live PipeWire or
  COSMIC session, so this release does not claim a fresh hardware test.

## Troubleshooting

```sh
forgedesk --diagnose > forgedesk-diagnostics.json
```

This reads device IDs, audio endpoint/application names, OS info and session
type. It does not send device-setting commands, capture audio, or log keypresses.
Review the JSON before sharing it. For EQ errors also inspect:

```sh
cat ~/.config/forgedesk/audio.log
```

- **No device:** check USB mode, cable, and IDs in the diagnostics.
- **Permission denied:** reconnect after installing the rules. Do not run the
  whole app as root. Input permissions are a separate optional setup step.
- **Lighting/display flickers:** close OpenRGB, apex-tux, or other applications
  writing to the same device while using ForgeDesk.
- **No audio:** choose a physical output; run the mixer; route an app; verify
  its channel isn't at zero. EQ applies only to audio routed through ForgeDesk.
- **App was killed:** make sure no other ForgeDesk instance is running, then
  use Remove leftover ForgeDesk audio. The EQ child is terminated with its
  parent, but Pulse-compatible modules can remain after a crash.
- **Keys stuck or wrong:** Ctrl+Alt+Esc stops interception and releases emitted
  keys. Normal app exit also releases the device. Unplug/replug is a fallback.

## Build from source

Install a current stable Rust toolchain from https://rustup.rs, plus:

```sh
sudo apt install build-essential pkg-config libgl1 libegl1 libxkbcommon0 \
  libwayland-client0 libx11-6 libxcursor1 libxi6 libxrandr2 \
  pipewire pipewire-bin pipewire-pulse libpipewire-0.3-modules \
  libspa-0.2-modules pulseaudio-utils
cargo test --locked
cargo build --release --locked
```

Run `target/release/forgedesk`. Install the supplied HID rule manually if not
using the Debian package. `scripts/build-deb.sh` packages the current binary,
licenses, desktop entry and rules. The package dependency floor is intentionally
Pop!_OS 24.04 (glibc 2.39); a local source build may run on older releases, but
those releases are not validated here.

## Remove

```sh
sudo forgedesk-input-permissions disable
sudo apt purge forgedesk
```

Close the app before removing it. Reboot to revoke optional input ACLs.
Your profiles remain under `~/.config/forgedesk` unless you delete them yourself.

See THIRD_PARTY.md for protocol sources and license information.
