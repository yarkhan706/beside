"""Draws Beside's icon and writes every copy of it. Needs Python with Pillow.

The mark is a fluid "b": a small drop flows into the stem, next to one big drop.
"""
import math
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
INK, PAPER = "#0A0A0A", "#E4E2DD"
# Centre and radius of each drop, in a square of 100. A neck joins the first two.
TOP, STEM, BOWL, HOLE = (31, 27, 11), (31, 62, 13), (56, 60, 25), (57, 60, 10)
REACH = 3.2
SMOOTH = 8


def neck(a, b, reach):
    """The two curves between two drops, each as four Bezier points."""
    (ax, ay, ar), (bx, by, br) = a, b
    distance = math.hypot(bx - ax, by - ay)
    limit = (ar + br) * reach
    spread = 0.5 * min(1, (limit - distance) / (limit * 0.3))
    angle, tangent = math.atan2(by - ay, bx - ax), math.acos((ar - br) / distance)
    on = lambda x, y, r, t: (x + math.cos(t) * r, y + math.sin(t) * r)
    left, right = angle + tangent * spread, angle - tangent * spread
    far = math.pi - (math.pi - tangent) * spread
    far_left, far_right = angle + far, angle - far
    p, q, r, s = on(ax, ay, ar, left), on(ax, ay, ar, right), on(bx, by, br, far_left), on(bx, by, br, far_right)
    pull = min(spread * 2.4, math.dist(p, r) / (ar + br)) * min(1, distance * 2 / (ar + br))
    turn = math.pi / 2
    first = (p, on(*p, ar * pull, left - turn), on(*r, br * pull, far_left + turn), r)
    second = (s, on(*s, br * pull, far_right - turn), on(*q, ar * pull, right + turn), q)
    return first, second


def path(scale=1.0, dx=0.0, dy=0.0):
    """The mark as SVG path data, which Android understands too."""
    n = lambda v: f"{v:.2f}"
    at = lambda p: f"{n(p[0] * scale + dx)},{n(p[1] * scale + dy)}"
    data = ""
    # The hole is drawn the other way round, which is what makes it a hole.
    for (x, y, r), turn in ((TOP, 1), (STEM, 1), (BOWL, 1), (HOLE, 0)):
        size = n(r * scale)
        data += f"M{at((x - r, y))}a{size},{size} 0,1 {turn},{n(2 * r * scale)} 0a{size},{size} 0,1 {turn},{n(-2 * r * scale)} 0Z"
    first, second = neck(TOP, STEM, REACH)
    # Clockwise like the drops, or the places where they overlap would be empty.
    data += f"M{at(second[3])}C{at(second[2])} {at(second[1])} {at(second[0])}L{at(first[3])}C{at(first[2])} {at(first[1])} {at(first[0])}Z"
    return data


def curve(points, steps=40):
    for i in range(steps + 1):
        t = i / steps
        weights = ((1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t ** 3)
        yield tuple(sum(w * p[axis] for w, p in zip(weights, points)) for axis in (0, 1))


def picture(size):
    big = size * SMOOTH
    unit = big / 100
    image = Image.new("RGBA", (big, big))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((0, 0, big - 1, big - 1), 26 * unit, fill=INK)
    for x, y, r in (TOP, STEM, BOWL):
        draw.ellipse([v * unit for v in (x - r, y - r, x + r, y + r)], fill=PAPER)
    first, second = neck(TOP, STEM, REACH)
    draw.polygon([(x * unit, y * unit) for x, y in (*curve(second), *curve(first))], fill=PAPER)
    x, y, r = HOLE
    draw.ellipse([v * unit for v in (x - r, y - r, x + r, y + r)], fill=INK)
    return image.resize((size, size), Image.LANCZOS)


def vector(size, scale, comment):
    offset = (108 - 100 * scale) / 2
    # The mark is not centred in its square of 100: move its middle to the middle.
    dx, dy = offset + (50 - 49.5) * scale, offset + (50 - 50.5) * scale
    return f"""<?xml version="1.0" encoding="utf-8"?>
<!-- {comment} Written by design/icon.py. -->
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="{size}dp"
    android:height="{size}dp"
    android:viewportWidth="108"
    android:viewportHeight="108">
    <path
        android:fillColor="{PAPER}"
        android:pathData="{path(scale, dx, dy)}" />
</vector>
"""


if __name__ == "__main__":
    picture(256).save(ROOT / "windows/icon.png")
    sizes = [16, 20, 24, 32, 40, 48, 64, 256]
    picture(256).save(ROOT / "windows/icon.ico", sizes=[(s, s) for s in sizes], append_images=[picture(s) for s in sizes[:-1]])
    (ROOT / "phone/res/drawable/icon_foreground.xml").write_text(vector(108, 0.68, "A fluid b."), encoding="utf-8")
    svg = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><rect width="100" height="100" rx="26" fill="{INK}"/><path fill="{PAPER}" d="{path()}"/></svg>\n'
    (ROOT / "design/icon.svg").write_text(svg, encoding="utf-8")
