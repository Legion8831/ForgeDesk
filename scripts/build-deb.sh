#!/bin/sh
set -eu
umask 022
cd "$(dirname "$0")/.."
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
cargo build --release --locked
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT INT TERM
mkdir -p "$stage/DEBIAN" "$stage/usr/bin" "$stage/usr/share/applications" "$stage/usr/share/icons/hicolor/scalable/apps" "$stage/usr/share/forgedesk" "$stage/usr/lib/udev/rules.d" "$stage/usr/share/doc/forgedesk"
install -m 0755 "${CARGO_TARGET_DIR:-target}/release/forgedesk" "$stage/usr/bin/forgedesk"
install -m 0755 packaging/forgedesk-input-permissions "$stage/usr/bin/forgedesk-input-permissions"
install -m 0644 packaging/70-forgedesk-hid.rules "$stage/usr/lib/udev/rules.d/70-forgedesk-hid.rules"
install -m 0644 packaging/70-forgedesk-input.rules "$stage/usr/share/forgedesk/70-forgedesk-input.rules"
install -m 0644 packaging/forgedesk.desktop "$stage/usr/share/applications/forgedesk.desktop"
install -D -m 0644 packaging/forgedesk.png "$stage/usr/share/icons/hicolor/128x128/apps/forgedesk.png"
install -m 0644 packaging/forgedesk.svg "$stage/usr/share/icons/hicolor/scalable/apps/forgedesk.svg"
install -m 0644 README.md LICENSE THIRD_PARTY.md "$stage/usr/share/doc/forgedesk/"
if [ -d licenses ]; then cp -R licenses "$stage/usr/share/doc/forgedesk/"; fi
install -m 0755 packaging/postinst "$stage/DEBIAN/postinst"
install -m 0755 packaging/postrm "$stage/DEBIAN/postrm"
cat > "$stage/DEBIAN/control" <<CONTROL
Package: forgedesk
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: amd64
Maintainer: ForgeDesk contributors <noreply@example.invalid>
Depends: python3-gi, gir1.2-ayatanaappindicator3-0.1, gir1.2-gtk-3.0, python3-pil, libc6 (>= 2.39), libgcc-s1, libgl1, libegl1, libxkbcommon0, libwayland-client0, libx11-6, libxcursor1, libxi6, libxrandr2, pipewire, pipewire-bin, pipewire-pulse, libpipewire-0.3-modules, libspa-0.2-modules, pulseaudio-utils, udev
Suggests: openrazer-daemon, python3-openrazer
Description: Native Linux controls for SteelSeries Apex 5, Arctis 7X, and Razer Naga V2 HyperSpeed
 RGB, OLED, remaps, macros, headset controls, Naga thumb-grid/sensor controls and a PipeWire audio mixer.
 Experimental independent application. No recording features.
CONTROL
mkdir -p dist
dpkg-deb --root-owner-group --build "$stage" "dist/forgedesk_${VERSION}_amd64.deb"
