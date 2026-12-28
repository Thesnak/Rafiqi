# Cuts Rafiqi's frames out of the sheets he was drawn on (a row of figures on
# plain magenta) and writes them to res/rafiqi, all at one scale.
#
#   python scripts/make-rafiqi.py <folder with the sheets>
#
# The sheets themselves (12 MB) are not in git. Needs Pillow, numpy, scipy.
import glob
import os
import sys

import numpy as np
from PIL import Image
from scipy import ndimage as ndi

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "res", "rafiqi")
STANDS = 340  # `STANDS` in src/rafiqi/art.rs

# name: (sheet, figures, height of the first one, what stays in its place, how
# much of a jump is kept)
SHEETS = {
    "idle": ("Man_standing", 1, 1.0, "feet", 0),
    "wave": ("Man_waving", 8, 1.0, "feet", 0),
    "talk": ("Man_talking", 8, 1.0, "feet", 0),
    "walk": ("Man_walking", 8, 0.99, "head", 0),
    "celebrate": ("Man_jumping", 8, 0.98, "all", 0.35),
    "read": ("Man_reading", 4, 0.56, "feet", 0),
    "desk": ("Man_typing", 4, 0.75, "all", 0),
}


def cut(path):
    """The picture without its magenta, colours cleaned at the edges."""
    a = np.asarray(Image.open(path).convert("RGB")).astype(float)
    k = np.clip((np.minimum(a[..., 0], a[..., 2]) - a[..., 1]) / 250, 0, 1)
    k = np.clip((k - 0.12) / 0.7, 0, 1)
    back = np.array([255.0, 0.0, 255.0])
    rgb = (a - k[..., None] * back) / np.maximum(1 - k[..., None], 0.05)
    # What is left of the magenta's glow.
    over = np.clip(np.minimum(rgb[..., 0], rgb[..., 2]) - rgb[..., 1], 0, None)
    rgb[..., 0] -= over
    rgb[..., 2] -= over
    return np.dstack([np.clip(rgb, 0, 255), (1 - k) * 255]).astype("uint8")


def figures(img, count):
    """A mask for each figure, from left to right."""
    label, n = ndi.label(img[..., 3] > 100, structure=np.ones((3, 3)))
    size = ndi.sum(label > 0, label, range(1, n + 1))
    boxes = ndi.find_objects(label)
    main = sorted(np.argsort(size)[::-1][:count], key=lambda i: boxes[i][1].start)
    if size[main].min() < size[main].max() * 0.4:
        sys.exit("figures touch each other on this sheet")
    middle = lambda i: (boxes[i][1].start + boxes[i][1].stop) / 2
    groups = [[i + 1] for i in main]
    for i in range(n):
        if i not in main and size[i] > 30:
            groups[int(np.argmin([abs(middle(i) - middle(m)) for m in main]))].append(i + 1)
    # A little wider than the figure, for its soft edge.
    return [ndi.binary_dilation(np.isin(label, g), iterations=2) for g in groups]


def main(folder):
    for name, (sheet, count, tall, fixed, jump) in SHEETS.items():
        img = cut(glob.glob(os.path.join(folder, sheet + "*"))[0])
        parts = []
        for mask in figures(img, count):
            ys, xs = np.where(mask)
            t, b = ys.min(), ys.max() + 1
            row = {"feet": ys > b - (b - t) * 0.08, "head": ys < t + (b - t) * 0.35, "all": ys >= t}[fixed]
            anchor = (xs[row].min() + xs[row].max()) / 2
            one = img.copy()
            one[..., 3] = np.where(mask, one[..., 3], 0)
            parts.append((one, xs.min(), xs.max() + 1, t, b, anchor))
        ground = max(p[4] for p in parts)
        scale = STANDS * tall / (parts[0][4] - parts[0][3])
        half = max(max(p[5] - p[1], p[2] - p[5]) for p in parts) * scale + 2
        lift = [round((ground - p[4]) * scale * jump) for p in parts]
        height = max((p[4] - p[3]) * scale + up for p, up in zip(parts, lift))
        w, h = 2 * int(np.ceil(half)), int(np.ceil(height))
        for i, ((one, l, r, t, b, anchor), up) in enumerate(zip(parts, lift)):
            fig = Image.fromarray(one[t:b, l:r])
            size = (max(1, round((r - l) * scale)), min(h - up, max(1, round((b - t) * scale))))
            # Premultiplied while it is made smaller, or the edges get dark.
            fig = fig.convert("RGBa").resize(size, Image.LANCZOS).convert("RGBA")
            page = Image.new("RGBA", (w, h))
            page.paste(fig, (round(w / 2 - (anchor - l) * scale), h - up - size[1]))
            page.quantize(200, method=Image.Quantize.FASTOCTREE).save(os.path.join(OUT, f"{name}_{i}.png"), optimize=True)
        print(name, count, (w, h))


if __name__ == "__main__":
    main(sys.argv[1])
