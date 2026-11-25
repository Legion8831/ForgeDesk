# Attribution and protocol references

ForgeDesk source is distributed under GPL-3.0-or-later. Protocol implementations
were written for this application using the published device formats below.
No SteelSeries binaries, assets or proprietary implementation are included.

- **OpenRGB**, GPL-2.0-or-later. Apex legacy lighting command/report layout,
  product ID and interface, onboard-lighting reset. Controller authors include
  Eric Samuelson (edbgon) and Filipe S. (filipesn).
  https://github.com/CalcProgrammer1/OpenRGB/tree/master/Controllers/SteelSeriesController
- **apex-tux**, Unlicense, not-jan and contributors. Apex 5 OLED product ID,
  interface 1, 642-byte legacy feature report, 128×40 row-major MSB-first pixels.
  https://github.com/not-jan/apex-tux/tree/master/apex-hardware/src
- **HeadsetControl**, GPL-3.0, Sapd and contributors. Arctis 1/7X/7P device
  family commands, original 7X PID 12d7/interface 3, battery/sidetone/sleep/save.
  https://github.com/Sapd/HeadsetControl/blob/master/lib/devices/steelseries_arctis_1.hpp
  https://github.com/Sapd/HeadsetControl/blob/master/lib/devices/protocols/steelseries_protocol.hpp
- **PipeWire**, MIT. Public module and filter graph interfaces.
  https://docs.pipewire.org/page_module_filter_chain.html
  https://docs.pipewire.org/page_pulse_module_echo_cancel.html
  https://github.com/PipeWire/pipewire/blob/master/src/daemon/filter-chain.conf.in

Rust dependency versions are pinned in Cargo.lock. Third-party license files
from the dependency sources are included under licenses/dependencies. Main
libraries include eframe/egui (MIT or Apache-2.0), hidapi Rust bindings (MIT),
evdev (MIT or Apache-2.0), serde/serde_json (MIT or Apache-2.0), image
(MIT or Apache-2.0), font8x8 (MIT), anyhow (MIT or Apache-2.0), and libc
(MIT or Apache-2.0). Their copyright notices remain with their license files.

SteelSeries, Arctis, Apex and Sonar are names used to identify compatibility.
