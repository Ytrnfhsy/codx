#!/usr/bin/env python3
"""Builds `assets/characters/zombie_extra.bin` from the zombie's sources: what its own file,
`zombie.bin`, does not have. Both have the same skeleton and the game loads them as one.

Usage: python3 -I tools/build_zombie.py zombie.bin zombie.glb zombie_diffuse.png OUT.bin

* models `ZombieFar` (about 1000 triangles, for a crowd in the distance) made of `zombie.bin`'s
  mesh, and `ZombieFine` (for the lobby) of the .glb: its texture becomes the colours of its
  vertices, with triangles split where the texture has more detail than they do;
* clips `Attack` (both arms up, then down on the victim at `STRIKE` s) and `Hit` (a flinch).

Format: that of `tools/convert_characters.py`, except that the file begins with b"TWC2" and
every vertex has 3 u8 sRGB colour after its material (used by models of one material `Paint`).
Needs numpy, scipy, pillow and fast_simplification.
"""
import json, math, struct, sys
import numpy as np
import fast_simplification
from PIL import Image
from scipy.spatial import cKDTree

FPS = 30
FAR_TRIS = 1000
# metres (the .glb) to model units (`character::SCALE`)
SCALE = 0.566
ATTACK, STRIKE, HIT = 0.9, 0.4, 0.3


# ---- reading zombie.bin
class Bin:
    def __init__(self, path):
        self.d, self.at = open(path, "rb").read(), 0
        assert self.r("4s")[0] == b"TWC1"
        start = self.at
        self.bones = []
        for _ in range(self.r("B")[0]):
            name, parent = self.s(), self.r("B")[0]
            self.bones.append((name, parent, np.array(self.r("16f")).reshape(4, 4).T, self.r("10f")))
        self.bone_bytes = self.d[start:self.at]
        self.clips = {}
        for _ in range(self.r("B")[0]):
            name = self.s()
            dur, n = self.r("fH")
            self.clips[name] = np.array(self.r(f"{n * len(self.bones) * 7}f")).reshape(n, -1, 7)
        assert self.r("B")[0] == 1
        self.s()
        self.mats = [(self.s(), self.r("3B")) for _ in range(self.r("B")[0])]
        spots = [self.r("3f3b4B4B") for _ in range(self.r("H")[0])]
        self.pos = np.array([v[:3] for v in spots])
        self.joints = np.array([v[6:10] for v in spots])
        self.weights = np.array([v[10:] for v in spots])
        self.verts = np.array([self.r("H3bB") for _ in range(self.r("H")[0])])
        self.idx = np.array(self.r(f"{self.r('I')[0]}H")).reshape(-1, 3)

    def r(self, f):
        v = struct.unpack_from("<" + f, self.d, self.at)
        self.at += struct.calcsize("<" + f)
        return v

    def s(self):
        n = self.r("B")[0]
        return self.r(f"{n}s")[0].decode()


def pstr(s):
    return struct.pack("<B", len(s)) + s.encode()


def unit(v):
    v = np.asarray(v, float)
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)


def smooth_normals(pos, tri):
    n = np.zeros_like(pos)
    f = np.cross(pos[tri[:, 1]] - pos[tri[:, 0]], pos[tri[:, 2]] - pos[tri[:, 0]])
    for k in range(3):
        np.add.at(n, tri[:, k], f)
    return unit(n)


def model(name, mats, pos, joints, weights, vspot, vnormal, vmat, vcolor, tri):
    """One model's bytes; the outline's normals are averaged over each spot."""
    on = np.zeros_like(pos)
    np.add.at(on, vspot, vnormal)
    on = unit(on)
    assert len(vspot) < 65536
    out = pstr(name) + struct.pack("<B", len(mats))
    for n, c in mats:
        out += pstr(n) + struct.pack("<3B", *c)
    out += struct.pack("<H", len(pos))
    for p, n, j, w in zip(pos, np.rint(on * 127).astype(int), joints, weights):
        out += struct.pack("<3f3b4B4B", *p, *n, *j, *w)
    out += struct.pack("<H", len(vspot))
    for s, n, m, c in zip(vspot, np.rint(vnormal * 127).astype(int), vmat, vcolor):
        out += struct.pack("<H3bB3B", s, *n, m, *c)
    out += struct.pack("<I", tri.size) + np.asarray(tri, "<u2").tobytes()
    print(f"{name}: {len(tri)} triangles, {len(pos)} spots, {len(vspot)} vertices")
    return out


def far(b):
    tri = b.verts[b.idx][:, :, 0]
    tmat = b.verts[b.idx[:, 0], 4]
    pos, simple = fast_simplification.simplify(b.pos.astype("f4"), tri.astype("i4"), 1 - FAR_TRIS / len(tri))
    pos, simple = pos.astype(float), simple.astype(int)
    near = cKDTree(b.pos).query(pos)[1]
    mat = tmat[cKDTree(b.pos[tri].mean(1)).query(pos[simple].mean(1))[1]]
    nrm = smooth_normals(pos, simple)
    at, vs, vm, out = {}, [], [], []
    for t, m in zip(simple, mat):
        for s in t:
            if (s, m) not in at:
                at[(s, m)] = len(vs)
                vs.append(s)
                vm.append(m)
            out.append(at[(s, m)])
    vs = np.array(vs)
    return model("ZombieFar", b.mats, pos, b.joints[near], b.weights[near], vs, nrm[vs], vm,
                 [b.mats[m][1] for m in vm], np.array(out).reshape(-1, 3))


def fine(b, glb, png):
    d = open(glb, "rb").read()
    n = struct.unpack_from("<I", d, 12)[0]
    g, buf = json.loads(d[20:20 + n]), d[28 + n:]

    def acc(i):
        a = g["accessors"][i]
        v = g["bufferViews"][a["bufferView"]]
        t = {5126: "<f4", 5123: "<u2", 5121: "u1", 5125: "<u4"}[a["componentType"]]
        k = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
        o = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        return np.frombuffer(buf, t, a["count"] * k, o).reshape(-1, k)

    p = g["meshes"][0]["primitives"][0]
    at = p["attributes"]
    pos, nrm, uv = (acc(at[k]).astype(float) for k in ("POSITION", "NORMAL", "TEXCOORD_0"))
    pos = pos / SCALE
    names = [x[0] for x in b.bones]
    bone = np.array([names.index(g["nodes"][j]["name"]) for j in g["skins"][0]["joints"]])
    w = acc(at["WEIGHTS_0"]).astype(float)
    full = np.zeros((len(pos), len(names)))
    np.put_along_axis(full, bone[acc(at["JOINTS_0"])], 0, 1)
    for k in range(4):
        np.add.at(full, (np.arange(len(pos)), bone[acc(at["JOINTS_0"])[:, k]]), w[:, k])
    tri = acc(p["indices"]).reshape(-1, 3).astype(int)
    assert abs(pos[:, 1].max() - b.pos[:, 1].max()) < 0.1, "not the same size as zombie.bin"
    img = np.asarray(Image.open(png).convert("RGB")).astype(float)

    def paint(u):
        h, wd = img.shape[:2]
        x = np.clip(u[:, 0] * wd - 0.5, 0, wd - 1.001)
        y = np.clip(u[:, 1] * h - 0.5, 0, h - 1.001)
        i, j = x.astype(int), y.astype(int)
        a, c = (x - i)[:, None], (y - j)[:, None]
        return ((img[j, i] * (1 - a) + img[j, i + 1] * a) * (1 - c)
                + (img[j + 1, i] * (1 - a) + img[j + 1, i + 1] * a) * c)

    # split the edges whose middle the texture paints otherwise than its ends would; an edge
    # is known by where it is, so both sides of a seam split alike and no crack opens
    for _ in range(2):
        col = paint(uv)
        key = np.unique(np.rint(pos * 1e4).astype(int), axis=0, return_inverse=True)[1].ravel()
        e = np.vstack([tri[:, [0, 1]], tri[:, [1, 2]], tri[:, [2, 0]]])
        long = np.linalg.norm(pos[e[:, 0]] - pos[e[:, 1]], axis=1) > 0.035
        off = np.abs(paint(uv[e].mean(1)) - col[e].mean(1)).max(1) > 14
        split = {tuple(sorted(x)) for x in key[e[long & off]].tolist()}
        mids, P, N, U, F, T = {}, [pos], [nrm], [uv], [full], []
        count = len(pos)
        for a, bb, c in tri.tolist():
            m = []
            for x, y in ((a, bb), (bb, c), (c, a)):
                if tuple(sorted((key[x], key[y]))) not in split:
                    m.append(None)
                    continue
                k = (min(x, y), max(x, y))
                if k not in mids:
                    mids[k] = count
                    count += 1
                    P.append((pos[[x]] + pos[[y]]) / 2)
                    N.append(unit(nrm[[x]] + nrm[[y]]))
                    U.append((uv[[x]] + uv[[y]]) / 2)
                    F.append((full[[x]] + full[[y]]) / 2)
                m.append(mids[k])
            v = (a, bb, c)
            k = sum(x is not None for x in m)
            if k == 0:
                T.append(v)
            elif k == 3:
                T += [(a, m[0], m[2]), (m[0], bb, m[1]), (m[2], m[1], c), tuple(m)]
            elif k == 1:
                i = next(i for i in range(3) if m[i] is not None)
                x, y, z = v[i], v[(i + 1) % 3], v[(i + 2) % 3]
                T += [(x, m[i], z), (m[i], y, z)]
            else:
                i = next(i for i in range(3) if m[i] is None)
                x, y, z = v[i], v[(i + 1) % 3], v[(i + 2) % 3]
                q, s = m[(i + 1) % 3], m[(i + 2) % 3]
                T += [(q, z, s), (x, y, q), (x, q, s)]
        pos, nrm, uv, full = (np.vstack(x) for x in (P, N, U, F))
        tri = np.array(T)

    first, spot = np.unique(np.rint(pos * 1e4).astype(int), axis=0, return_index=True, return_inverse=True)[1:]
    spot = spot.ravel()
    j = np.argsort(-full, 1)[:, :4]
    w = np.take_along_axis(full, j, 1)
    w = np.rint(w / w.sum(1, keepdims=True) * 255).astype(int)
    w[:, 0] += 255 - w.sum(1)
    # one vertex for all of a spot that look alike
    col = np.rint(paint(uv)).astype(int)
    at, vs, vn, vc, remap = {}, [], [], [], []
    for s, n, c in zip(spot, nrm, col):
        for k in at.setdefault(s, []):
            if np.abs(vc[k] - c).max() < 24 and vn[k] @ n > 0.8:
                break
        else:
            k = len(vs)
            at[s].append(k)
            vs.append(s)
            vn.append(n)
            vc.append(c)
        remap.append(k)
    tri = np.array(remap)[tri]
    tri = tri[(tri[:, 0] != tri[:, 1]) & (tri[:, 1] != tri[:, 2]) & (tri[:, 2] != tri[:, 0])]
    return model("ZombieFine", [("Paint", (255, 255, 255))], pos[first], j[first], w[first],
                 np.array(vs), np.array(vn), [0] * len(vs), vc, tri)


# ---- clips: quaternions xyzw, model space (x its left, y up, z ahead)
def qmul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return np.array([aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx,
                     aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz])


def conj(q):
    return q * np.array([-1, -1, -1, 1])


def turn(axis, deg):
    a = math.radians(deg) / 2
    return np.append(unit(axis) * math.sin(a), math.cos(a))


def rotate(q, v):
    return qmul(qmul(q, np.append(v, 0.0)), conj(q))[:3]


def slerp(a, b, k):
    d = a @ b
    if d < 0:
        b, d = -b, -d
    t = math.acos(min(1.0, d))
    if t < 1e-4:
        return a
    return unit(a * math.sin((1 - k) * t) + b * math.sin(k * t))


class Pose:
    def __init__(self, b, keys):
        self.b, self.keys = b, keys.copy()

    def world(self):
        q = []
        for (_, p, _, _), k in zip(self.b.bones, self.keys):
            q.append(k[3:] if p == 255 else qmul(q[p], k[3:]))
        return q

    def turned(self, bone, q):
        """Turns a bone, and all below it, by `q`."""
        i = [x[0] for x in self.b.bones].index(bone)
        g, p = self.world(), self.b.bones[i][1]
        self.keys[i, 3:] = unit(qmul(qmul(conj(g[p]), q), g[i]))
        return self

    def aimed(self, bone, to):
        """Points a bone (its +Y) that way."""
        i = [x[0] for x in self.b.bones].index(bone)
        a, to = rotate(self.world()[i], [0, 1, 0]), unit(to)
        return self.turned(bone, unit(np.append(np.cross(a, to), 1 + a @ to)))

    def arms(self, upper, lower):
        for s, x in (("L", 1), ("R", -1)):
            self.aimed("UpperArm." + s, np.array(upper) * [x, 1, 1])
            self.aimed("LowerArm." + s, np.array(lower) * [x, 1, 1])
        return self


def clip(name, dur, poses):
    """`poses`: (time, keys), eased from one to the next."""
    n = round(dur * FPS) + 1
    out = pstr(name) + struct.pack("<fH", dur, n)
    for f in range(n):
        t = min(dur, f / FPS)
        i = max(k for k in range(len(poses) - 1) if poses[k][0] <= t)
        (t0, a), (t1, z) = poses[i], poses[i + 1]
        k = min(1.0, (t - t0) / (t1 - t0))
        k = k * k * (3 - 2 * k)
        for x, y in zip(a, z):
            out += struct.pack("<7f", *(x[:3] + (y[:3] - x[:3]) * k), *slerp(x[3:], y[3:], k))
    return out


def clips(b):
    x = [1, 0, 0]
    rest = b.clips["Walk"][0]
    pose = lambda k=rest: Pose(b, k)
    up = pose().turned("Torso", turn(x, -22)).turned("Head", turn(x, -10))
    up = up.arms([0.45, 0.85, 0.25], [0.05, 0.85, 0.5]).keys
    down = pose().turned("Torso", turn(x, 14)).turned("Head", turn(x, -18))
    down = down.arms([0.30, -0.25, 0.9], [-0.05, -0.55, 0.85]).keys
    a = clip("Attack", ATTACK, [(0, rest), (STRIKE - 0.12, up), (STRIKE, down), (STRIKE + 0.12, down), (ATTACK, rest)])
    idle = b.clips["Idle"][0]
    back = pose(idle).turned("Torso", turn(x, -20)).turned("Torso", turn([0, 1, 0], 14))
    back = back.turned("Head", turn(x, -18)).keys
    h = clip("Hit", HIT, [(0, idle), (0.07, back), (HIT, idle)])
    return struct.pack("<B", 2) + a + h


def main(near, glb, png, out):
    b = Bin(near)
    data = b"TWC2" + b.bone_bytes
    data += clips(b) + struct.pack("<B", 2) + far(b) + fine(b, glb, png)
    open(out, "wb").write(data)
    print(f"{out}: {len(data)} bytes")


main(*sys.argv[1:])
