#!/bin/sh
# Run with dbus-run-session -- sh scripts/test-mixer.sh
set -eu
cd "$(dirname "$0")/.."
export GIO_USE_VFS=local
d=$(mktemp -d)
export XDG_RUNTIME_DIR="$d" PIPEWIRE_RUNTIME_DIR="$d" XDG_CONFIG_HOME="$d/config" PULSE_SERVER="unix:$d/pulse/native"
unset PIPEWIRE_REMOTE
pipewire >"$d/log" 2>&1 &
pw=$!
cleanup() {
    kill "$pw" ${wp:-} ${pulse:-} 2>/dev/null || true
    wait || true
    rm -rf "$d"
}
trap cleanup EXIT
sleep .5
pipewire-pulse >>"$d/log" 2>&1 &
pulse=$!
export XDG_STATE_HOME="$d/state"
wireplumber -p policy >>"$d/log" 2>&1 &
wp=$!
sleep 1
pactl info | head -2
pactl load-module module-null-sink sink_name=fd_test_output
pactl list short sinks
cargo test --locked -- --ignored --exact audio::tests::isolated_mixer_cleanup --nocapture
pactl list short sinks
