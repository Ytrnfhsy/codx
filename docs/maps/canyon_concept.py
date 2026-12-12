"""Concept relief of the «Каньйон» map: a prototype of the height function the game will
use (step 1), shaded from above, with locations, roads and the railway drawn on top.
x grows east, z grows south (north is up), the map spans -1000..1000 m on both."""
import sys
import numpy as np
from PIL import Image, ImageDraw, ImageFont

OUT = sys.argv[1]
N = 1000                      # pixels (2 m each)
HALF = 1000.0
W = 8.0                       # water surface
xs = np.linspace(-HALF, HALF, N)
X, Z = np.meshgrid(xs, xs)    # Z rows = z


def smooth(e0, e1, v):
    t = np.clip((v - e0) / (e1 - e0), 0, 1)
    return t * t * (3 - 2 * t)


rng = np.random.default_rng(7)


def noise(scale, octaves=4, seed=0):
    """Cheap value-noise fbm on the grid."""
    out = np.zeros_like(X)
    amp, tot = 1.0, 0.0
    r = np.random.default_rng(seed)
    for o in range(octaves):
        s = scale / (2 ** o)
        g = int(2 * HALF / s) + 3
        grid = r.random((g, g))
        gx = (X + HALF) / s
        gz = (Z + HALF) / s
        i, j = gx.astype(int), gz.astype(int)
        fx, fz = gx - i, gz - j
        fx, fz = fx * fx * (3 - 2 * fx), fz * fz * (3 - 2 * fz)
        a = grid[j, i] * (1 - fx) + grid[j, i + 1] * fx
        b = grid[j + 1, i] * (1 - fx) + grid[j + 1, i + 1] * fx
        out += amp * (a * (1 - fz) + b * fz)
        tot += amp
        amp *= 0.5
    return out / tot * 2 - 1


def seg_dist(px, pz, pts):
    """Distance to a polyline and the fraction along it."""
    best = np.full(px.shape, 1e9)
    along = np.zeros(px.shape)
    lens = [np.hypot(b[0] - a[0], b[1] - a[1]) for a, b in zip(pts, pts[1:])]
    total, acc = sum(lens), 0.0
    for (a, b), L in zip(zip(pts, pts[1:]), lens):
        ax, az, bx, bz = *a, *b
        t = np.clip(((px - ax) * (bx - ax) + (pz - az) * (bz - az)) / (L * L), 0, 1)
        d = np.hypot(px - (ax + t * (bx - ax)), pz - (az + t * (bz - az)))
        m = d < best
        best = np.where(m, d, best)
        along = np.where(m, (acc + t * L) / total, along)
        acc += L
    return best, along


# ---- layout -------------------------------------------------------------------------
# mesas: centre, half sizes, height above the plain, squareness
MESAS = [
    ((620, -620), (260, 190), 62, 4),   # the great mesa: the observatory on top
    ((-260, -840), (330, 110), 52, 5),  # the northern wall behind the mining town
    ((170, -800), (160, 110), 48, 4),
    ((-880, 120), (110, 170), 40, 4),   # western butte
    ((-60, 640), (130, 85), 38, 4),     # southern mesa
    # buttes in the open valley: cover and high ground
    ((-170, -260), (34, 46), 26, 3),
    ((60, -330), (40, 30), 30, 3),
    ((420, -20), (50, 38), 32, 3),
    ((-520, -120), (36, 30), 24, 3),
]
CANYON = [(-1000, -60), (-760, -20), (-560, 60), (-400, 95), (-200, 150), (0, 190),
          (200, 230), (400, 300), (560, 390), (650, 480)]
SLOTS = [  # narrow side canyons (8-14 m)
    [(-200, 150), (-170, -20), (-130, -230)],
    [(400, 300), (360, 120), (320, -60)],
    [(200, 230), (215, 400), (170, 520)],
]
WASHES = [  # dry beds: shallow and wide
    [(-420, -700), (-380, -450), (-420, -200), (-400, 95)],
    [(560, -380), (470, -200), (400, 0), (400, 300)],
    [(-860, -420), (-700, -200), (-560, 60)],
]
BASIN = (700, 560, 250)              # the reservoir's basin
OUTLET = [(760, 760), (800, 860), (840, 1000)]   # dry spillway below the dam
DUNES = (-600, 700, 480, 300)        # centre and half sizes
QUARRY = (-720, 300, 120)

h = 34 + 5 * noise(420, 4, 1) + 0.012 * (-X - Z)  # plain: higher to the north-west

for (cx, cz), (rx, rz), hh, p in MESAS:
    e = noise(60, 3, int(cx + cz) & 255) * 0.08
    d = ((np.abs(X - cx) / rx) ** p + (np.abs(Z - cz) / rz) ** p) ** (1 / p) + e
    top = smooth(1.04, 0.96, d)                 # sheer edge
    talus = smooth(1.45, 1.0, d) * 0.22         # a skirt of scree at the foot
    h += hh * np.maximum(top, talus * (1 - top))

# dunes: ridges across the south-west wind
dx, dz, rx, rz = DUNES
fade = smooth(1.0, 0.6, np.maximum(np.abs(X - dx) / rx, np.abs(Z - dz) / rz))
ridge = np.abs(np.sin((X * 0.8 + Z * 0.6) / 28 + noise(150, 2, 5) * 2.5))
h += fade * (7 * (1 - ridge) ** 1.5 + 3 * noise(90, 3, 6))

h_pre = h.copy()
# the quarry: terraces down into a pit
qx, qz, qr = QUARRY
qd = np.hypot(X - qx, Z - qz) / qr
h = np.where(qd < 1, h - 28 * np.ceil((1 - qd) * 5) / 5, h)

# washes
for pts in WASHES:
    d, _ = seg_dist(X, Z, pts)
    h -= 2.5 * smooth(16, 6, d)

# the reservoir basin and its outlet
bx, bz, br = BASIN
bd = np.hypot(X - bx, Z - bz) + 25 * noise(120, 3, 9)
floor_basin = W - 9
h = np.minimum(h, floor_basin + (h - floor_basin) * smooth(br * 0.55, br * 1.05, bd))
d, a = seg_dist(X, Z, OUTLET)
h = np.minimum(h, np.where(d < 60, W + 1.2 + 0 * a + 18 * smooth(14, 40, d), h))

# the main canyon: a flat floor falling west to east, sheer walls
d, a = seg_dist(X, Z, CANYON)
d = d + 8 * noise(50, 3, 11)
half = 34 + 18 * np.sin(a * 9.0) ** 2           # 34-52 m floor
floor = 4 + 22 * (1 - a) + W * a * 0.2          # ~26 m in the west, ~W+2 at the basin
wall = smooth(half, half + 14, d)               # 14 m of wall: ~65 degrees
h = np.minimum(h, floor + (h - floor) * wall)
for pts in SLOTS:
    d, a2 = seg_dist(X, Z, pts)
    d = d + 2.5 * noise(30, 2, 13)
    fl = floor.mean() * 0 + 10 + 14 * a2
    h = np.minimum(h, fl + (h - fl) * smooth(5, 10, d))

# ---- shading ------------------------------------------------------------------------
gz, gx = np.gradient(h, 2.0)
nrm = np.dstack([-gx, np.ones_like(h), -gz])
nrm /= np.linalg.norm(nrm, axis=2, keepdims=True)
sun = np.array([-0.55, 0.7, -0.45]); sun /= np.linalg.norm(sun)
light = np.clip((nrm @ sun), 0, 1) * 0.75 + 0.35
slope = np.hypot(gx, gz)

sand = np.array([226, 196, 140.0])
ochre = np.array([196, 120, 70.0])
red = np.array([170, 78, 52.0])
scrub = np.array([178, 160, 104.0])
col = np.zeros(h.shape + (3,))
col[:] = sand
k = smooth(0.25, 0.9, slope)[..., None]                    # rock on steep ground
col = col * (1 - k) + red * k
k2 = smooth(45, 85, h)[..., None] * (1 - k)               # ochre mesa tops
col = col * (1 - k2) + ochre * k2
k3 = (np.clip(noise(70, 3, 21), 0, 1) * 0.5 * (1 - smooth(0.1, 0.3, slope)) * fade.__rsub__(1))[..., None]
col = col * (1 - k3) + scrub * k3
# hollows darker and redder: the canyon floors, the quarry, the slots
hollow = smooth(3, 16, h_pre - h)[..., None]
col = col * (1 - hollow * 0.6) + np.array([176, 98, 66.0]) * hollow * 0.6
col *= light[..., None] * (1 - hollow * 0.25)
water = h < W
col[water] = np.array([70, 130, 160.0]) * (0.85 + 0.15 * np.clip((W - h[water]) / 8, 0, 1))[..., None]
img = Image.fromarray(np.clip(col, 0, 255).astype(np.uint8))
dr = ImageDraw.Draw(img, "RGBA")


def P(x, z):
    return ((x + HALF) / 2, (z + HALF) / 2)


def line(pts, fill, width, dash=None):
    pts = [P(*p) for p in pts]
    if dash is None:
        dr.line(pts, fill=fill, width=width, joint="curve")
        return
    for a, b in zip(pts, pts[1:]):
        L = np.hypot(b[0] - a[0], b[1] - a[1])
        n = max(1, int(L / dash))
        for i in range(0, n, 2):
            t0, t1 = i / n, min(1, (i + 1) / n)
            dr.line([(a[0] + (b[0] - a[0]) * t0, a[1] + (b[1] - a[1]) * t0),
                     (a[0] + (b[0] - a[0]) * t1, a[1] + (b[1] - a[1]) * t1)], fill=fill, width=width)


# roads, the highway, the railway
HIGHWAY = [(-30, -1000), (-60, -620), (-20, -200), (0, 190), (40, 430), (20, 1000)]
ROADS = [
    [(-60, -620), (-300, -560), (-560, -470), (-660, -440)],             # town - airfield
    [(-20, -200), (260, -200), (480, -300), (560, -420), (640, -520)],   # to the mesa ramp
    [(40, 430), (300, 560), (470, 600), (700, 780), (770, 760)],          # motel - oasis - dam
    [(-20, -200), (-300, -120), (-520, 60), (-640, 220), (-720, 300)],   # to the quarry
    [(40, 430), (-200, 560), (-400, 720)],                               # to the fort
    [(-400, 95), (0, 190), (400, 300), (560, 390)],                      # the canyon floor track
]
RAIL = [(-1000, -200), (-500, -210), (0, -200), (260, -195), (700, -190), (1000, -180)]
for r in ROADS:
    line(r, (120, 96, 70, 200), 3)
line(HIGHWAY, (60, 60, 66, 230), 5)
line(HIGHWAY, (230, 210, 120, 230), 1, dash=6)
line(RAIL, (40, 36, 34, 240), 4)
line(RAIL, (200, 190, 170, 255), 2, dash=4)
# the bridges over the canyon
for (x, z) in [(0, 190)]:
    c = P(x, z)
    dr.rectangle([c[0] - 4, c[1] - 30, c[0] + 4, c[1] + 30] if x == 0 else [c[0] - 30, c[1] - 4, c[0] + 30, c[1] + 4],
                 outline=(30, 30, 30, 255), fill=(150, 150, 150, 255))
# crossings over the canyon: jeep fords (ramps down and up) and a footbridge
for (x, z) in [(-360, 110), (420, 330)]:
    c = P(x, z)
    dr.ellipse([c[0] - 7, c[1] - 7, c[0] + 7, c[1] + 7], fill=(250, 250, 250, 255), outline=(30, 30, 30, 255), width=2)
    dr.line([c[0] - 4, c[1], c[0] + 4, c[1]], fill=(30, 30, 30, 255), width=2)
fb = [P(215, 200), P(240, 265)]
dr.line(fb, fill=(250, 250, 250, 255), width=4)
dr.line(fb, fill=(30, 30, 30, 255), width=1)
# the ways up onto the great mesa: the serpentine (west), the lift (south), ladders (east)
for (x, z) in [(400, -470), (650, -400), (860, -560)]:
    c = P(x, z)
    dr.polygon([(c[0], c[1] - 8), (c[0] - 7, c[1] + 5), (c[0] + 7, c[1] + 5)], fill=(255, 255, 255, 255), outline=(0, 0, 0, 255))
# the dam
dam = [P(730, 745), P(805, 790)]
dr.line(dam, fill=(235, 235, 235, 255), width=9)
dr.line(dam, fill=(80, 80, 80, 255), width=1)

font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 15)
small = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 12)
TIER = {"A": (220, 40, 40), "B": (240, 150, 20), "C": (250, 230, 90)}
LOCS = [
    (1, "Мідний Яр", (-120, -640), "A"),
    (2, "Аеродром", (-660, -440), "A"),
    (3, "Обсерваторія", (620, -620), "A"),
    (4, "Дамба", (770, 770), "A"),
    (5, "Станція «Сухий Ключ»", (260, -200), "A"),
    (6, "Кар'єр", (-720, 300), "B"),
    (7, "Мотель «Сім кактусів»", (40, 430), "B"),
    (8, "Скельні житла", (-380, 70), "B"),
    (9, "Старий форт", (-400, 720), "B"),
    (10, "Оазис", (470, 600), "C"),
    (11, "Табір археологів", (-360, -10), "C"),
    (12, "Уламки літака", (130, 20), "B"),
    (13, "Сонячна станція", (660, 110), "B"),
]
HAMLETS = [(-470, -130), (560, -120), (300, 760), (-880, 560), (820, 60)]
for x, z in HAMLETS:
    c = P(x, z)
    dr.rectangle([c[0] - 4, c[1] - 4, c[0] + 4, c[1] + 4], fill=TIER["C"] + (255,), outline=(0, 0, 0, 255))
for n, name, (x, z), t in LOCS:
    c = P(x, z)
    r = 13
    dr.ellipse([c[0] - r, c[1] - r, c[0] + r, c[1] + r], fill=TIER[t] + (255,), outline=(0, 0, 0, 255), width=2)
    s = str(n)
    w = dr.textlength(s, font=font)
    dr.text((c[0] - w / 2, c[1] - 9), s, fill=(0, 0, 0, 255), font=font)
    tx, ty = c[0] + 16, c[1] - 9
    if x > 500:
        tx = c[0] - 16 - dr.textlength(name, font=font)
    dr.text((tx, ty), name, fill=(255, 255, 255, 255), font=font, stroke_width=3, stroke_fill=(30, 20, 15, 255))

# open / tight areas
for (x, z, txt) in [(-250, -330, "відкрита долина"), (-560, 600, "дюни"), (120, 60, "долина вітрів"),
                    (620, -640 + 90, "плато"), (-60, 0, "щілина"), (330, 40, "щілина"),
                    (-560, 130, "Червоний каньйон"), (640, 520, "водосховище")]:
    c = P(x, z)
    dr.text(c, txt, fill=(255, 255, 240, 255), font=small, stroke_width=2, stroke_fill=(40, 30, 20, 255))

# legend, scale, north
dr.rectangle([8, 8, 236, 192], fill=(255, 250, 240, 225), outline=(0, 0, 0, 255))
y = 14
for t, txt in [("A", "лут високий"), ("B", "лут середній"), ("C", "лут низький / хутори")]:
    dr.ellipse([16, y, 30, y + 14], fill=TIER[t] + (255,), outline=(0, 0, 0, 255))
    dr.text((38, y), txt, fill=(0, 0, 0, 255), font=small)
    y += 20
dr.line([(16, y + 7), (34, y + 7)], fill=(60, 60, 66, 255), width=5); dr.text((38, y), "траса", fill=(0, 0, 0, 255), font=small); y += 20
dr.line([(16, y + 7), (34, y + 7)], fill=(40, 36, 34, 255), width=4); dr.text((38, y), "залізниця", fill=(0, 0, 0, 255), font=small); y += 20
dr.line([(16, y + 7), (34, y + 7)], fill=(120, 96, 70, 255), width=3); dr.text((38, y), "ґрунтові дороги", fill=(0, 0, 0, 255), font=small); y += 20
dr.ellipse([18, y + 1, 32, y + 13], fill=(250, 250, 250, 255), outline=(30, 30, 30, 255), width=2); dr.text((38, y), "брід/з'їзд для джипів", fill=(0, 0, 0, 255), font=small); y += 20
dr.polygon([(25, y), (18, y + 13), (32, y + 13)], fill=(255, 255, 255, 255), outline=(0, 0, 0, 255)); dr.text((38, y), "підйом на плато", fill=(0, 0, 0, 255), font=small)
dr.line([(N - 130, N - 20), (N - 30, N - 20)], fill=(0, 0, 0, 255), width=3)
dr.text((N - 112, N - 40), "200 м", fill=(0, 0, 0, 255), font=small, stroke_width=2, stroke_fill=(255, 255, 255, 255))
dr.polygon([(N - 30, 14), (N - 40, 40), (N - 20, 40)], fill=(0, 0, 0, 255))
dr.text((N - 35, 42), "Пн", fill=(0, 0, 0, 255), font=small, stroke_width=2, stroke_fill=(255, 255, 255, 255))
img.save(OUT, optimize=True)
print("height range", float(h.min()), float(h.max()), "water px", int(water.sum()))
