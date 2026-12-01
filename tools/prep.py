#!/usr/bin/env python3
"""Build the data files in data/ from the sources earth uses.

Run once, by hand, after fetching the sources into a folder:

    tools/prep.py SRC

SRC must hold:
  etopo.ascii            today's Earth at a quarter degree, from NOAA's ETOPO 2022
                         (OPeNDAP ascii, every 15th point of the 60 s grid)
  paleo/*/*.nc           Scotese and Wright (2018), PALEOMAP PaleoDEMs at 1 degree
                         (Zenodo 5460860, CC BY 4.0)
  cliopatria.geojson     Cliopatria, the Seshat borders of states (CC BY 4.0)
  bluemarble.jpg         NASA's Blue Marble, land and oceans (public domain), from
                         Wikimedia Commons: File:Whole_world_-_land_and_oceans.jpg

Needs numpy, h5py and Pillow. The events in tools/events.src.tsv get the place
each one had on the old map of its time from the GPlates web service.
"""

import glob
import json
import math
import re
import struct
import sys
import urllib.request
import zlib
from pathlib import Path

import h5py
import numpy as np

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data"
NOW = 2026


def code(h: np.ndarray) -> np.ndarray:
    """Heights in metres as one signed byte each: 10 m steps near sea level,
    70 m steps above 200 m and 90 m steps below 200 m of depth."""
    h = np.asarray(h, dtype=np.float64)
    up = np.where(h < 200, h / 10, 20 + (h - 200) / 70)
    d = -h
    down = np.where(d < 200, d / 10, 20 + (d - 200) / 90)
    out = np.where(h >= 0, np.minimum(127, np.round(up)), -np.clip(np.round(down), 1, 128))
    return out.astype(np.int8)


def pack(rows: np.ndarray) -> bytes:
    """A grid of codes as zlib, each row stored as its difference from the
    row above, which zlib packs far better."""
    a = rows.astype(np.uint8)
    d = a.copy()
    d[1:] = a[1:] - a[:-1]
    return zlib.compress(d.tobytes(), 9)


def today(src: Path) -> None:
    text = (src / "etopo.ascii").read_text()
    body = text.split("z.z[720][1440]", 1)[1]
    rows = []
    for line in body.strip().splitlines():
        if not line.startswith("["):
            break
        rows.append([float(v) for v in line.split(",")[1:]])
    z = np.array(rows)
    assert z.shape == (720, 1440), z.shape
    z = z[::-1]  # north first
    (DATA / "today.z").write_bytes(pack(code(z)))
    print("today", z.shape, (DATA / "today.z").stat().st_size)


def colours(src: Path) -> None:
    from PIL import Image

    im = Image.open(src / "bluemarble.jpg").convert("RGB").resize((2048, 1024), Image.LANCZOS)
    im.save(DATA / "today.jpg", quality=90)
    print("colours", im.size, (DATA / "today.jpg").stat().st_size)


def paleo(src: Path) -> list[float]:
    maps = []
    for f in glob.glob(str(src / "paleo" / "*" / "*.nc")):
        m = re.search(r"PALEOMAP_1deg_(.+?)_?([\d.]+)Ma\.nc$", f)
        age = float(m.group(2))
        name = m.group(1).replace("_", " ").replace("-", " ").strip()
        z = h5py.File(f)["z"][:]
        assert z.shape == (181, 361), (f, z.shape)
        maps.append((age, name, code(z[::-1, :360])))
    maps.sort(key=lambda m: m[0])
    blob = b"".join(pack(m[2]) for m in maps)
    # Each map packed on its own, so the app unpacks only the ones it shows.
    index = "".join(f"{m[0]:g}\t{m[1]}\t{len(pack(m[2]))}\n" for m in maps)
    (DATA / "paleo.z").write_bytes(blob)
    (DATA / "paleo.txt").write_text(index)
    print("paleo", len(maps), len(blob))
    return [m[0] for m in maps]


def simplify(pts: np.ndarray, tol: float) -> np.ndarray:
    """Douglas-Peucker on a ring of (lon, lat) points."""
    n = len(pts)
    if n < 4:
        return pts
    keep = np.zeros(n, bool)
    keep[0] = keep[-1] = True
    stack = [(0, n - 1)]
    while stack:
        a, b = stack.pop()
        if b - a < 2:
            continue
        p, q = pts[a], pts[b]
        seg = pts[a + 1 : b]
        dx, dy = q - p
        ln = math.hypot(dx, dy)
        if ln == 0:
            dist = np.hypot(seg[:, 0] - p[0], seg[:, 1] - p[1])
        else:
            dist = np.abs(dx * (seg[:, 1] - p[1]) - dy * (seg[:, 0] - p[0])) / ln
        i = int(np.argmax(dist))
        if dist[i] > tol:
            keep[a + 1 + i] = True
            stack.append((a, a + 1 + i))
            stack.append((a + 1 + i, b))
    return pts[keep]


def unwrap(pts: np.ndarray) -> np.ndarray:
    """Make a ring that crosses the date line run on past 180 degrees,
    so it never jumps across the whole map."""
    lon = pts[:, 0].copy()
    for i in range(1, len(lon)):
        while lon[i] - lon[i - 1] > 180:
            lon[i] -= 360
        while lon[i] - lon[i - 1] < -180:
            lon[i] += 360
    return np.column_stack([lon, pts[:, 1]])


def ring_area(pts: np.ndarray) -> float:
    x, y = pts[:, 0], pts[:, 1]
    return 0.5 * abs(np.dot(x, np.roll(y, -1)) - np.dot(y, np.roll(x, -1)))


def empires(src: Path) -> None:
    d = json.load(open(src / "cliopatria.geojson"))
    names: dict[str, int] = {}
    out = bytearray()
    count = kept_pts = 0
    for f in d["features"]:
        p = f["properties"]
        if p["Type"] != "POLITY":
            continue
        g = f["geometry"]
        polys = g["coordinates"] if g["type"] == "MultiPolygon" else [g["coordinates"]]
        rings = []
        for poly in polys:
            for k, r in enumerate(poly):
                pts = unwrap(np.array(r, dtype=np.float64)[:, :2])
                s = simplify(pts, 0.1)
                if len(s) < 4 or (ring_area(s) < 0.02 and k > 0):
                    continue
                rings.append(s)
        rings = [r for r in rings if ring_area(r) >= 0.02] or rings[:1]
        if not rings:
            continue
        big = max(rings, key=ring_area)
        cx, cy = big[:-1, 0].mean(), big[:-1, 1].mean()
        idx = names.setdefault(p["Name"], len(names))
        out += struct.pack(
            "<HhhIhhH",
            idx,
            p["FromYear"],
            p["ToYear"],
            min(int(p["Area"]), 2**32 - 1),
            round(cy * 60),
            round(((cx + 180) % 360 - 180) * 60),
            len(rings),
        )
        for r in rings:
            q = np.round(r[:-1] * 60).astype(np.int64)  # arc minutes, closing point dropped
            out += struct.pack("<H", len(q))
            prev = (0, 0)
            for x, y in q:
                out += struct.pack("<hh", x - prev[0], y - prev[1])
                prev = (x, y)
            kept_pts += len(q)
        count += 1
    table = "\n".join(names).encode()
    blob = struct.pack("<I", len(table)) + table + struct.pack("<I", count) + bytes(out)
    (DATA / "empires.z").write_bytes(zlib.compress(blob, 9))
    print("empires", count, "shapes", kept_pts, "points", len(names), "names", (DATA / "empires.z").stat().st_size)


def years_ago(when: str) -> float:
    unit = {"Ga": 1e9, "Ma": 1e6, "ka": 1e3}
    for u, k in unit.items():
        if when.endswith(u):
            return float(when[:-2]) * k
    if when.endswith("BC"):
        return NOW + float(when[:-2]) - 1
    if when.endswith("AD"):
        return NOW - float(when[:-2])
    raise ValueError(when)


def reconstruct(lat: float, lon: float, age: float) -> tuple[float, float] | None:
    url = (
        "https://gws.gplates.org/reconstruct/reconstruct_points/"
        f"?points={lon},{lat}&time={age:g}&model=PALEOMAP"
    )
    req = urllib.request.Request(url, headers={"User-Agent": "earth-data-prep"})
    with urllib.request.urlopen(req, timeout=60) as r:
        c = json.load(r).get("coordinates") or []
    # A point on no plate at that time (on sea floor made since) comes back as 999.99.
    return (c[0][1], c[0][0]) if c and c[0] and abs(c[0][1]) <= 90 else None


def events(ages: list[float]) -> None:
    rows = []
    for line in (ROOT / "tools" / "events.src.tsv").read_text().splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        when, kind, lat, lon, title, text = line.split("\t")
        ago = years_ago(when)
        plat = plon = ""
        if lat and 2.5e6 <= ago <= 542.5e6:
            age = min(ages, key=lambda a: abs(a - ago / 1e6))
            got = reconstruct(float(lat), float(lon), age)
            if got:
                plat, plon = f"{got[0]:.2f}", f"{got[1]:.2f}"
            print(f"  {title}: {age:g} Ma -> {plat} {plon}")
        rows.append((ago, kind, lat, lon, plat, plon, title, text))
    rows.sort(key=lambda r: -r[0])
    with open(DATA / "events.tsv", "w") as f:
        for r in rows:
            f.write(f"{r[0]:g}\t" + "\t".join(r[1:]) + "\n")
    print("events", len(rows))


def main() -> None:
    src = Path(sys.argv[1])
    DATA.mkdir(exist_ok=True)
    today(src)
    colours(src)
    ages = paleo(src)
    empires(src)
    events(ages)


if __name__ == "__main__":
    main()
