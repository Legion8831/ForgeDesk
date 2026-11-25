import sys
from PIL import Image

with Image.open(sys.argv[1]) as image:
    if image.format != "GIF" or image.width * image.height > 4_000_000:
        sys.exit("Expected a GIF with at most four million pixels per frame.")
    for index in range(301):
        try:
            image.seek(index)
        except EOFError:
            break
        if index == 300:
            sys.exit("Choose a GIF with at most 300 frames.")
        frame = image.convert("RGBA").resize((128, 40), Image.Resampling.LANCZOS)
        gray = Image.new("L", frame.size)
        gray.paste(frame.convert("L"), mask=frame.getchannel("A"))
        delay = max(50, min(655350, image.info.get("duration", 100) or 100))
        sys.stdout.buffer.write(delay.to_bytes(4, "little") + gray.tobytes())
