# Generates the Windows taskbar-preview media button icons (assets/tb-*.png): white glyphs, 32px (drawn at 16 DIP).
# Separate from make_icons.py so regenerating these never touches the app/tray icons.
import os
from PIL import Image, ImageDraw


def thumb_icon(kind, size=32, ss=8):
    big = size * ss
    im = Image.new("L", (big, big), 0)
    d = ImageDraw.Draw(im)
    u = big / 16.0                                  # glyph laid out on a 16x16 grid

    def tri(x0, x1): d.polygon([(x0 * u, 3 * u), (x1 * u, 8 * u), (x0 * u, 13 * u)], fill=255)
    def bar(x0, x1): d.rectangle([x0 * u, 3 * u, x1 * u, 13 * u], fill=255)

    if kind == "play":   tri(2.0, 8.2); bar(9.2, 10.8); bar(12.0, 13.6)
    elif kind == "next": tri(2.2, 9.6); bar(10.8, 12.6)
    elif kind == "prev": tri(13.8, 6.4); bar(3.4, 5.2)
    else:                d.rectangle([3.5 * u, 3.5 * u, 12.5 * u, 12.5 * u], fill=255)
    out = Image.new("RGBA", (size, size), (255, 255, 255, 0))
    out.putalpha(im.resize((size, size), Image.LANCZOS))
    return out


if __name__ == "__main__":
    here = os.path.dirname(os.path.abspath(__file__))
    for k in ("prev", "play", "next", "stop"):
        thumb_icon(k).save(os.path.join(here, "assets", f"tb-{k}.png"))
