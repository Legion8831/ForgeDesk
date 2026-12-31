"""Measure only the synthetic HDMI monitor in scripts/test-mixer.sh."""
import array
import math
import subprocess
import tempfile
import time

options = ["--raw", "--latency-msec=30", "--rate=48000", "--channels=2", "--format=s16le"]
tone = array.array("h", [int(2000 * math.sin(i * math.pi / 24))
                         for i in range(48000) for _ in range(2)]).tobytes()


def peak(channel):
    with tempfile.TemporaryFile() as data:
        capture = subprocess.Popen(["parec", "-d", "fd_test_hdmi.monitor", *options], stdout=data)
        try:
            time.sleep(0.25)
            subprocess.run(["pacat", "-d", "forgedesk." + channel, *options],
                           input=tone, check=True, timeout=6)
            time.sleep(0.2)
        finally:
            capture.terminate()
            capture.wait()
        data.seek(0)
        samples = array.array("h", data.read())
        assert len(samples) > 48000
        return max(map(abs, samples))


game, chat = peak("game"), peak("chat")
print("Synthetic HDMI peaks", game, chat)
assert chat > 500 and 0.08 < game / chat < 0.2, (game, chat)
