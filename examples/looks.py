"""The pictures of headphones from src/headphones/looks.rs on any system, not only on Windows. Needs Python 3 and nothing else.

    python3 examples/looks.py <folder> [parts of names,with commas] [--before <commit>] [--scale 2]

For every model it writes <name>.png: large, the case, and as small as on the taskbar. All of them together are in
all.png, six in a row, in the order that is printed. With --before every file shows the old picture on the left and
the new one on the right, and only the models that have changed are there. At the end it checks that every picture
fills its cell, like the test `every_picture_fills_its_cell`.

Programs draw with `raster`, and this repeats its counting. If they differ, `raster` is right.
"""

import argparse
import math
import re
import struct
import subprocess
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOOKS = "src/headphones/looks.rs"
HEIGHT = 18.0
ROOMY = 1.6  # see headphones.rs
LINES = 16
CELL = (230, 118)
GROUND, INK, FAINT = 0x20, 0xFF, 0.22


# ---------------------------------------------------------------- reading looks.rs


def pieces(text, constants):
    """[(x, y, half width, half height, radius x, radius y, degrees clockwise, is cut out)]"""
    found = []
    for m in re.finditer(r"\b(?:([ob]|below)\(([^)]*)\)|([A-Z][A-Z_\d]*))((?:\.\w+\([^)]*\))*)", text):
        if m[3]:
            piece = constants[m[3]]
        else:
            v = [float(n) for n in m[2].split(",") if n.strip()]
            if m[1] == "below":
                piece = (9.0, v[0] + 15.0, 20.0, 15.0, 0.0, 0.0, 0.0, True)
            else:
                x, y, w, h = v[:4]
                rx, ry = (w / 2, h / 2) if m[1] == "o" else (max(min(v[4], w / 2), 0.0), max(min(v[4], h / 2), 0.0))
                piece = (x, y, w / 2, h / 2, rx, ry, 0.0, False)
        for name, value in re.findall(r"\.(\w+)\(([^)]*)\)", m[4]):
            if name == "turn":
                piece = piece[:6] + (float(value), piece[7])
            elif name == "cut":
                piece = piece[:7] + (True,)
        found.append(piece)
    return found


def read(source):
    """{name: look}, a look is a dictionary like the structures `Look` and `Figure`."""
    source = re.sub(r"//.*", "", source.split("#[cfg(test)]")[0])
    constants = {}
    for name, value in re.findall(r"\bconst ([A-Z_]+): (?:Part|Piece) = ([^;]*);", source):
        constants[name] = pieces(value, constants)[0]
    lists = lambda text: [pieces(t, constants) for t in re.findall(r"&\[(.*?)\]", text, re.S)]

    def figure(width, text, twin=False):
        more = {name: pieces(t, constants) for name, t in re.findall(r"\.(coarse|pale|single)\(&\[(.*?)\]", text, re.S)}
        shape, fine = lists(text)[:2]
        empty = {"coarse": [], "pale": [], "single": []}
        return {"width": float(width), "shape": shape, "fine": fine, "twin": twin, **empty, **more}

    cases = {}
    for name, width, text in re.findall(r"static ([A-Z]+): Figure =\s*figure\(\s*([\d.]+),([^;]*);", source):
        cases[name] = figure(width, text)
    looks = {}
    for m in re.finditer(r'\b[A-Z_\d]+ = (bud|stem|over)\(\s*"([^"]+)",\s*([\d.]+),\s*(?:&([A-Z]+),)?([^;]*);', source):
        looks[m[2]] = {"form": m[1], "case": cases.get(m[4]), "figure": figure(m[3], m[5], m[1] == "over")}
    # Anything written in a way this doesn't know must not disappear silently.
    written = len(re.findall(r"= (?:bud|stem|over)\(", source))
    if len(looks) != written:
        sys.exit(f"{written} pictures are in {LOOKS}, but only {len(looks)} could be read")
    return looks


def silhouette(figure, small):
    result = []
    for p in figure["shape"] + figure["coarse" if small else "fine"]:
        result.append(p)
        if figure["twin"]:
            result.append((figure["width"] - p[0], *p[1:6], -p[6], p[7]))
    return result + figure["single"]


# ---------------------------------------------------------------- the same counting as in raster.rs


def outline(p):
    x, y, w, h, rx, ry, turn, _ = p
    if turn == 0.0:
        return None, (x - w, y - h, x + w, y + h)
    sin, cos = math.sin(math.radians(turn)), math.cos(math.radians(turn))
    points = []
    for corner, (sx, sy) in enumerate([(1, 1), (-1, 1), (-1, -1), (1, -1)]):
        for step in range(17):
            a = (corner + step / 16) * math.pi / 2
            px, py = sx * (w - rx) + rx * math.cos(a), sy * (h - ry) + ry * math.sin(a)
            points.append((x + px * cos - py * sin, y + px * sin + py * cos))
    xs, ys = zip(*points)
    return points, (min(xs), min(ys), max(xs), max(ys))


def span(p, points, y):
    if points is None:
        away = abs(y - p[1])
        if away >= p[3]:
            return None
        into = away - (p[3] - p[5])
        w = p[2] - (p[4] * (1 - math.sqrt(max(0.0, 1 - (into / p[5]) ** 2))) if into > 0 else 0.0)
        return p[0] - w, p[0] + w
    xs = []
    a = points[-1]
    for b in points:
        if (a[1] <= y) != (b[1] <= y):
            xs.append(a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]))
        a = b
    return (min(xs), max(xs)) if xs and min(xs) < max(xs) else None


class Shape:
    def __init__(self, all_pieces):
        self.parts = [(p, *outline(p)) for p in all_pieces]
        areas = [area for p, _, area in self.parts if not p[7]]
        self.area = tuple(f(a[i] for a in areas) for i, f in enumerate((min, min, max, max)))

    def cross(self, y):
        spans = []
        for p, points, area in self.parts:
            s = span(p, points, y) if area[1] <= y <= area[3] else None
            if s is None:
                continue
            if p[7]:
                spans = [t for a, b in spans for t in ((a, min(b, s[0])), (max(a, s[1]), b)) if t[0] < t[1]]
            else:
                near = [t for t in spans if not (t[1] < s[0] or t[0] > s[1])]
                spans = [t for t in spans if t not in near]
                spans.append((min([s[0]] + [t[0] for t in near]), max([s[1]] + [t[1] for t in near])))
        return spans

    def bounds(self):
        step, (left, top, right, bottom) = 1 / 32, (math.inf, math.inf, -math.inf, -math.inf)
        y = self.area[1] + step / 2
        while y < self.area[3]:
            for a, b in self.cross(y):
                left, right, top, bottom = min(left, a), max(right, b), min(top, y - step / 2), y + step / 2
            y += step
        return left, top, right, bottom


class Picture:
    def __init__(self, width, height):
        self.width, self.height = width, height
        self.rows = [[float(GROUND)] * width for _ in range(height)]

    def shape(self, all_pieces, at, k, mirror, color, alpha):
        placed = []
        for x, y, w, h, rx, ry, turn, cut in all_pieces:
            if mirror is not None:
                x, turn = mirror - x, -turn
            placed.append((at[0] + x * k, at[1] + y * k, w * k, h * k, rx * k, ry * k, turn, cut))
        shape = Shape(placed)
        left, top, right, bottom = shape.area
        first = math.floor(left)
        for y in range(max(0, math.floor(top)), min(self.height, math.ceil(bottom))):
            start, end = max(top, y), min(bottom, y + 1)
            weight = (end - start) / LINES
            row = [0.0] * (math.ceil(right) - first + 2)
            for line in range(LINES):
                for a, b in shape.cross(start + (line + 0.5) * weight):
                    for x, share in ((a - first, weight), (b - first, -weight)):
                        i = int(x)
                        row[i] += share * (1 - (x - i))
                        row[i + 1] += share * (x - i)
            total, target = 0.0, self.rows[y]
            for i, change in enumerate(row):
                total += change
                x = first + i
                if total > 0 and 0 <= x < self.width:
                    part = min(total, 1.0) * alpha
                    target[x] += (color - target[x]) * part

    def figure(self, figure, at, k, mirror=False):
        flip = figure["width"] if mirror else None
        whole = silhouette(figure, k < ROOMY)
        self.shape(whole, at, k, flip, INK, FAINT)
        self.shape(whole + figure["pale"], at, k, flip, INK, 1.0)

    def headphones(self, look, at, k):
        self.figure(look["figure"], at, k)
        if look["form"] != "over":
            gap = 1.2 if look["form"] == "bud" else 2.4
            self.figure(look["figure"], (at[0] + (look["figure"]["width"] + gap) * k, at[1]), k, True)

    def paste(self, other, left, top):
        for y, row in enumerate(other.rows):
            self.rows[top + y][left : left + other.width] = row

    def save(self, path):
        lines = b"".join(b"\0" + bytes(int(v + 0.5) for v in row) for row in self.rows)
        chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
        head = struct.pack(">IIBBBBB", self.width, self.height, 8, 0, 0, 0, 0)
        path.write_bytes(
            b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(lines)) + chunk(b"IEND", b"")
        )


def cell(look, scale):
    """The same places as on a sheet of looks.rs."""
    picture = Picture(round(CELL[0] * scale), round(CELL[1] * scale))
    if look:
        picture.headphones(look, (8 * scale, 8 * scale), 4.6 * scale)
        # The taskbar of a regular screen, whatever the scale is.
        picture.headphones(look, (172 * scale, 8 * scale), 1.0)
        if look["form"] != "over":
            k = 2.4 * scale
            picture.figure(look["case"], (194 * scale - look["case"]["width"] * k / 2, 46 * scale), k)
    return picture


def misses(name, look):
    for what, figure in ((name, look["figure"]), (f"the case of {name}", look["case"])):
        for small in (True, False) if figure else ():
            left, top, right, bottom = Shape(silhouette(figure, small)).bounds()
            wide = abs(left) < 0.6 and abs(right - figure["width"]) < 0.6
            tall = top > -0.2 and bottom < HEIGHT + 0.2 and abs(top + bottom - HEIGHT) < 0.6
            if not (wide and tall and (figure is look["case"] or bottom - top > 13.5)):
                box = f"left {left:.2f}, top {top:.2f}, right {right:.2f}, bottom {bottom:.2f}"
                yield f"{what}: the width is {figure['width']}, the picture takes {box}"


def main():
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument("folder", type=Path)
    args.add_argument("names", nargs="?", default="")
    args.add_argument("--before", metavar="commit")
    args.add_argument("--scale", type=float, default=2.0)
    args = args.parse_args()

    looks = read((ROOT / LOOKS).read_text(encoding="utf-8"))
    old = {}
    if args.before:
        shown = subprocess.run(["git", "show", f"{args.before}:{LOOKS}"], cwd=ROOT, capture_output=True)
        if shown.returncode:
            sys.exit(shown.stderr.decode())
        old = read(shown.stdout.decode("utf-8"))
    chosen = [n for n in looks if any(part in n for part in args.names.split(","))]
    if args.before:
        chosen = [n for n in chosen if looks[n] != old.get(n)]
    if not chosen:
        sys.exit("Nothing has changed" if args.before else "There are no such names")

    args.folder.mkdir(parents=True, exist_ok=True)
    cells = []
    for name in chosen:
        picture = cell(looks[name], args.scale)
        if args.before:
            both = Picture(picture.width * 2, picture.height)
            both.paste(cell(old.get(name), args.scale), 0, 0)
            both.paste(picture, picture.width, 0)
            picture = both
        picture.save(args.folder / f"{name}.png")
        cells.append(picture)
    columns = 3 if args.before else 6
    sheet = Picture(cells[0].width * min(columns, len(cells)), cells[0].height * math.ceil(len(cells) / columns))
    for i, picture in enumerate(cells):
        sheet.paste(picture, i % columns * picture.width, i // columns * picture.height)
    sheet.save(args.folder / "all.png")
    for i in range(0, len(chosen), columns):
        print(" | ".join(chosen[i : i + columns]))

    wrong = [line for name in chosen for line in misses(name, looks[name])]
    print("\n".join(wrong) or "Every picture fills its cell")
    sys.exit(bool(wrong))


if __name__ == "__main__":
    main()
