import json
import sys

try:
    from openrazer.client import DeviceManager
    devices = list(DeviceManager().devices)

    def is_naga(device):
        vendor = getattr(device, "_vid", None)
        product = getattr(device, "_pid", None)
        if vendor is not None and product is not None:
            return (int(vendor), int(product)) == (0x1532, 0x00B4)
        name = "".join(c for c in device.name.casefold() if c.isalnum())
        return name.removeprefix("razer") in ("nagav2hyperspeed", "nagav2hyperspeedwireless")

    mice = [device for device in devices if is_naga(device)]
    if not mice:
        listed = ", ".join(device.name for device in devices) or "no devices"
        raise ValueError(f"USB receiver detected. OpenRazer reports {listed}. "
                         "Check whether Polychromatic lists the Naga, then refresh.")
    if len(mice) > 1:
        raise ValueError("OpenRazer reports multiple matching Naga receivers. Connect one and refresh.")
    mouse = mice[0]
    field = sys.argv[1]
    if field == "dpi":
        value = int(sys.argv[2])
        mouse.dpi = (value, value)
        actual = tuple(mouse.dpi)
        if len(actual) < 2 or not all(isinstance(v, int) and v > 0 for v in actual[:2]):
            raise ValueError("DPI read-back returned an invalid value.")
        if abs(actual[0] - value) > 100:
            raise ValueError(f"DPI write was not applied (device reports {actual[0]}).")
    elif field == "rate":
        value = int(sys.argv[2])
        mouse.poll_rate = value
        actual = mouse.poll_rate
        if actual != value:
            raise ValueError(f"Polling rate read-back did not match (device reports {actual} Hz).")
    def read(name):
        try:
            return getattr(mouse, name)
        except Exception:
            return None
    values = [read("dpi"), read("poll_rate")]
    if values == [None, None]:
        raise ValueError("OpenRazer found the Naga but could not read DPI or polling rate.")
    print(json.dumps(values))
except ImportError:
    sys.exit("Sensor settings require the optional OpenRazer daemon and python3-openrazer.")
except Exception as error:
    sys.exit(str(error))
