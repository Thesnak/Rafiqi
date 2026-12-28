# Makes the app icon from res/art/logo.png, the logo as a square picture.
# Writes res/rafiqi.ico (every size Windows asks for; the small ones show the
# face closer, or nothing would be seen of it) and the package logos.
#
#   python scripts/make-icon.py
import os

from PIL import Image, ImageDraw, ImageFilter

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
LOGO = Image.open(os.path.join(ROOT, "res", "art", "logo.png")).convert("RGB")
# The part of the logo a small icon shows (left, top, right, bottom, of 1).
FACE = (0.17, 0.09, 0.83, 0.75)
SS = 8  # supersampling of the rounded corners


def draw(size):
    pad = max(1, round(size * 0.04)) if size >= 40 else 0
    tile = size - 2 * pad
    part = LOGO
    if size <= 32:
        part = LOGO.crop(tuple(round(v * LOGO.width) for v in FACE))
    part = part.resize((tile, tile), Image.LANCZOS)
    if size <= 64:
        part = part.filter(ImageFilter.UnsharpMask(0.6, 80, 0))
    mask = Image.new("L", (tile * SS, tile * SS), 0)
    # Rounder than the corners in the picture, so none of what is behind shows.
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, tile * SS - 1, tile * SS - 1), round(tile * SS * 0.23), fill=255)
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    img.paste(part, (pad, pad), mask.resize((tile, tile), Image.LANCZOS))
    return img


def main():
    frames = [draw(s) for s in ICO_SIZES]
    big = frames[-1]
    big.save(os.path.join(ROOT, "res", "rafiqi.ico"), sizes=[(s, s) for s in ICO_SIZES], append_images=frames[:-1])
    assets = os.path.join(ROOT, "package", "content", "Assets")
    draw(150).save(os.path.join(assets, "logo.png"))
    draw(256).save(os.path.join(assets, "logo44.png"))
    store()
    print("icon written:", ICO_SIZES)


def store():
    """The Microsoft Store package's logos, each at the sizes Windows asks for."""
    to = os.path.join(ROOT, "package", "store", "Assets")
    os.makedirs(to, exist_ok=True)
    for name, size in [("StoreLogo", 50), ("Square44x44Logo", 44), ("Square150x150Logo", 150)]:
        for scale in (100, 200):
            draw(size * scale // 100).save(os.path.join(to, f"{name}.scale-{scale}.png"))
    for size in (16, 20, 24, 32, 40, 48, 64, 256):
        for kind in ("", "_altform-unplated", "_altform-lightunplated"):
            draw(size).save(os.path.join(to, f"Square44x44Logo.targetsize-{size}{kind}.png"))


if __name__ == "__main__":
    main()
