#!/usr/bin/env python3
"""Turns a rigged character (.glb) into the game's own file, `assets/characters/*.twc`.

Usage: python3 -I tools/build_character.py OUT.twc --near low.glb [--fine high.glb]
           [--far TRIANGLES] [--texture PIXELS] [--fine-texture PIXELS]
           [--grade SATURATION,GAIN] [--keep-hue] [--no-ink '#rrggbb,...'] [--prop MESH]
           [--light BONE]

* the skeleton is the .glb's own: any bones, in any order, by their names; the clips are the
  first file's, resampled at 30 frames a second;
* all the meshes of a .glb become one model with one texture (they must share the image);
* `--far` adds a model of about so many triangles, coloured by its vertices (a crowd in the
  distance needs no texture);
* `--grade` makes the colours livelier; with `--keep-hue` those too bright for it stay their own
  hue (light skin would turn yellow: its red is at the top already); `--no-ink` names colours of small parts (eyes, teeth)
  that get no outline: a part is what hangs together by its triangles;
* which meshes are seen when is the .glb's to say: a mesh with `only_in_clips` in its `extras`
  becomes a model of its own, from the finest file, and is in no other; `visibility` in the
  `extras` of a clip gives the seconds in which it is `shown`, and those in which a mesh of the
  body is `hidden`;
* `--prop` names a mesh whose file does not say so (a coin to toss): it is seen in the clips where
  its bone goes somewhere;
* a mesh whose material has no texture glows in that material's colour; `--light` names the bone
  from which it lights up what is near.

The format (little endian) is read by `parse` in crates/client/src/character.rs. Needs numpy
and pillow, and for `--far` scipy and fast_simplification.
"""
import argparse, io, json, struct
import numpy as np
from PIL import Image

FPS = 30
# metres (the .glb) to model units (`character::SCALE`)
SCALE = 0.566
# the light brightens a texture by up to this much (`character::WHITE` is 220)
ROOM = 255 / 220
TYPES = {5120: "i1", 5121: "u1", 5122: "<i2", 5123: "<u2", 5125: "<u4", 5126: "<f4"}
SIZES = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}


def text(s):
    b = s.encode()
    return struct.pack("<B", len(b)) + b


def unit(v):
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)


class Glb:
    def __init__(self, path, prop=None):
        self.prop = prop
        d = open(path, "rb").read()
        assert d[:4] == b"glTF", f"{path}: not a .glb"
        n = struct.unpack_from("<I", d, 12)[0]
        self.g, self.buf = json.loads(d[20:20 + n]), d[28 + n:]
        self.nodes = self.g["nodes"]
        self.skinned = {x["name"]: x for x in self.nodes if "mesh" in x and "skin" in x}
        self.parent = {c: i for i, x in enumerate(self.nodes) for c in x.get("children", [])}
        skins = {x["skin"] for x in self.nodes if "skin" in x}
        assert len(skins) == 1, f"{path}: {len(skins)} skeletons"
        skin = self.g["skins"][skins.pop()]
        inv = self.acc(skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)
        # parents before their children
        joints, order = skin["joints"], []
        while len(order) < len(joints):
            for j in joints:
                if j not in order and (self.parent.get(j) not in joints or self.parent[j] in order):
                    order.append(j)
        self.joints, self.old = order, joints
        self.names = [self.nodes[j]["name"] for j in order]
        self.parents = [order.index(self.parent[j]) if self.parent.get(j) in order else 255 for j in order]
        to_units = np.diag([1 / SCALE] * 3 + [1.0])
        self.inv = [to_units @ inv[joints.index(j)] @ np.linalg.inv(to_units) for j in order]
        for j in order:
            assert np.allclose(self.nodes[j].get("scale", 1), 1, atol=1e-3), "scaled bones"
        # {(seen as a rule, when it is the other way round): names of meshes}
        self.body, self.extras = {}, {}
        for name in self.skinned:
            seen, when = self.seen(name)
            (self.body if seen else self.extras).setdefault((seen, when), []).append(name)

    def seen(self, name):
        """Whether a mesh is seen as a rule, and the exceptions: (clip, from, to)."""
        extras, clips = self.skinned[name].get("extras", {}), self.g["animations"]
        if name == self.prop:
            joint = self.old[int(self.acc(self.primitives(name)[0]["attributes"]["JOINTS_0"])[0, 0])]
            return False, tuple((k, 0.0, 1e9) for k, a in enumerate(clips) if self.goes(a, joint))
        seen, when = "only_in_clips" not in extras, []
        for k, a in enumerate(clips):
            mine = a.get("extras", {}).get("visibility", {}).get(name, {})
            assert set(mine) <= {"hidden" if seen else "shown"}, f"{name}: {mine}"
            spans = [s for v in mine.values() for s in v]
            if not seen and a["name"] in extras["only_in_clips"]:
                spans = spans or [(0.0, 1e9)]
            when += [(k, float(a), float(b)) for a, b in spans]
        return seen, tuple(when)

    def goes(self, clip, joint):
        """Whether a bone goes somewhere in a clip (more than 1 cm), not only turns."""
        for c in clip["channels"]:
            if c["target"]["node"] == joint and c["target"]["path"] == "translation":
                v = self.acc(clip["samplers"][c["sampler"]]["output"])
                return np.linalg.norm(v - v[0], axis=1).max() > 0.01
        return False

    def primitives(self, name):
        return self.g["meshes"][self.skinned[name]["mesh"]]["primitives"]

    def glow(self, names):
        """The colour of meshes without a texture (None: they have one)."""
        mats = [self.g["materials"][p["material"]] for n in names for p in self.primitives(n)]
        bare = ["baseColorTexture" not in m["pbrMetallicRoughness"] for m in mats]
        assert all(bare) or not any(bare), f"{names}: some glow, some do not"
        return np.rint(np.array(mats[0]["emissiveFactor"]) * 255).astype(int) if bare[0] else None

    def view(self, i):
        v = self.g["bufferViews"][i]
        o = v.get("byteOffset", 0)
        return self.buf[o:o + v["byteLength"]], v.get("byteStride")

    def acc(self, i):
        a = self.g["accessors"][i]
        assert "sparse" not in a
        d, stride = self.view(a["bufferView"])
        t, k, o = np.dtype(TYPES[a["componentType"]]), SIZES[a["type"]], a.get("byteOffset", 0)
        stride = stride or t.itemsize * k
        rows = np.lib.stride_tricks.as_strided(
            np.frombuffer(d, "u1")[o:], (a["count"], t.itemsize * k), (stride, 1))
        v = np.frombuffer(rows.tobytes(), t).reshape(-1, k).astype(float)
        return v / np.iinfo(t).max if a.get("normalized") else v

    def image(self):
        used = set()
        for m in self.g["meshes"]:
            for p in m["primitives"]:
                x = self.g["materials"][p["material"]]["pbrMetallicRoughness"].get("baseColorTexture")
                if x:
                    used.add(self.g["textures"][x["index"]]["source"])
        assert len(used) == 1, "one texture for the whole character, please"
        d, _ = self.view(self.g["images"][used.pop()]["bufferView"])
        return Image.open(io.BytesIO(d)).convert("RGB")

    def mesh(self, groups):
        """Meshes as one, group after group; the last thing returned is every vertex's group."""
        P, N, U, J, W, T, G, base = [], [], [], [], [], [], [], 0
        lut = np.array([self.joints.index(j) for j in self.old])
        for group, names in enumerate(groups):
            for p in (p for n in names for p in self.primitives(n)):
                at = p["attributes"]
                P.append(self.acc(at["POSITION"]) / SCALE)
                N.append(unit(self.acc(at["NORMAL"])))
                U.append(self.acc(at["TEXCOORD_0"]) if "TEXCOORD_0" in at else np.zeros((len(P[-1]), 2)))
                J.append(lut[self.acc(at["JOINTS_0"]).astype(int)])
                W.append(self.acc(at["WEIGHTS_0"]))
                T.append(self.acc(p["indices"]).astype(int).reshape(-1, 3) + base)
                G.append(np.full(len(P[-1]), group))
                base += len(P[-1])
        w = np.vstack(W)
        return ([np.vstack(x) for x in (P, N, U, J)] + [w / w.sum(1, keepdims=True), np.vstack(T)]
                + [np.concatenate(G)])

    def clips(self):
        out = []
        for a in self.g["animations"]:
            tr = {}
            for c in a["channels"]:
                s = a["samplers"][c["sampler"]]
                assert s.get("interpolation", "LINEAR") != "CUBICSPLINE"
                tr[c["target"]["node"], c["target"]["path"]] = self.acc(s["input"])[:, 0], self.acc(s["output"])
            dur = max(t[-1] for t, _ in tr.values())
            n = round(dur * FPS) + 1
            times = np.minimum(np.arange(n) / FPS, dur)
            body = text(a["name"]) + struct.pack("<fH", dur, n)
            for j in self.joints:
                x = self.nodes[j]
                t, v = tr.get((j, "translation"), (np.zeros(1), np.array([x.get("translation", [0, 0, 0])], float)))
                pos = np.stack([np.interp(times, t, v[:, i]) for i in range(3)], 1) / SCALE
                t, v = tr.get((j, "rotation"), (np.zeros(1), np.array([x.get("rotation", [0, 0, 0, 1])], float)))
                v = v.copy()
                for k in range(1, len(v)):
                    if v[k] @ v[k - 1] < 0:
                        v[k] *= -1
                rot = unit(np.stack([np.interp(times, t, v[:, i]) for i in range(4)], 1))
                # (few bones move other than by turning: one place does for the whole clip)
                still = np.ptp(pos, 0).max() < 1e-4
                pos = pos[:1] if still else pos
                body += struct.pack("<B", not still) + pos.astype("<f4").tobytes()
                body += np.rint(rot * 32767).astype("<i2").tobytes()
            out.append(body)
        return struct.pack("<B", len(out)) + b"".join(out)

    def skeleton(self):
        out = struct.pack("<B", len(self.names))
        for n, p, m in zip(self.names, self.parents, self.inv):
            out += text(n) + struct.pack("<B", p) + m.T.astype("<f4").tobytes()
        return out


def weld(pos, group):
    """Vertices of a group in one place are one spot: (a vertex of each spot, the spot of each vertex)."""
    first, spot = np.unique(np.c_[group, np.rint(pos * 1e4).astype(int)], axis=0, return_index=True, return_inverse=True)[1:]
    return first, spot.ravel()


def sample(img, uv):
    h, w = img.shape[:2]
    x, y = np.clip(uv[:, 0] * w - 0.5, 0, w - 1.001), np.clip(uv[:, 1] * h - 0.5, 0, h - 1.001)
    i, j = x.astype(int), y.astype(int)
    a, c = (x - i)[:, None], (y - j)[:, None]
    return ((img[j, i] * (1 - a) + img[j, i + 1] * a) * (1 - c)
            + (img[j + 1, i] * (1 - a) + img[j + 1, i + 1] * a) * c)


def parts(tri, n):
    """For every spot, the lowest spot it hangs together with."""
    root = np.arange(n)
    while True:
        low = root[tri].min(1)
        new = root.copy()
        for k in range(3):
            np.minimum.at(new, tri[:, k], low)
        new = new[new]
        if (new == root).all():
            return root
        root = new


def bare(col, spot, tri, colours):
    """The spots without an outline: whole parts of one of these colours."""
    n = spot.max() + 1
    root, out = parts(spot[tri], n), np.zeros(n, bool)
    for r in np.unique(root):
        c = np.median(col[root[spot] == r], 0)
        if any(np.abs(c - k).max() < 14 for k in colours):
            out |= root == r
    return out


GLOW, COLOURS = 254, 255


def model(name, texture, pos, on, joints, weights, ink, vspot, vnormal, skin, tri, parts):
    """`skin`: a place in the texture for every vertex, or (`GLOW`, `COLOURS`) its colour.

    `parts`: [(how many of the triangles, seen as a rule, the exceptions)], in their order."""
    assert len(vspot) < 65536
    out = text(name) + struct.pack("<BH", texture, len(pos))
    w = np.rint(weights * 255).astype(int)
    w[np.arange(len(w)), w.argmax(1)] += 255 - w.sum(1)
    for p, n, j, k, i in zip(pos, np.rint(on * 127).astype(int), joints, w, ink):
        out += struct.pack("<3f3b4B4BB", *p, *n, *j, *k, i)
    out += struct.pack("<H", len(vspot))
    for s, n, c in zip(vspot, np.rint(vnormal * 127).astype(int), skin):
        out += struct.pack("<H3b", s, *n) + (struct.pack("<3B", *c) if texture >= GLOW else struct.pack("<2H", *c))
    out += struct.pack("<I", tri.size) + np.asarray(tri, "<u2").tobytes()
    assert sum(p[0] for p in parts) == len(tri)
    out += struct.pack("<B", len(parts))
    for n, seen, when in parts:
        out += struct.pack("<IBB", n * 3, seen, len(when)) + b"".join(struct.pack("<B2f", *w) for w in when)
    print(f"{name}: {len(tri)} triangles, {len(pos)} spots, {len(vspot)} vertices, {(np.array(ink) == 0).sum()} bare spots")
    return out


def spot_normals(spot, nrm):
    on = np.zeros((spot.max() + 1, 3))
    np.add.at(on, spot, nrm)
    return unit(on)


def whole(name, texture, glb, groups, col=None, colours=(), img=None):
    """A model of these groups of meshes as they are; with `col`, some of it may have no outline.

    With `img`, it does without the texture if colours by its vertices look the same (a few
    plain colours from a corner of the texture: what is next to them there would get mixed in,
    in the smaller copies for the distance)."""
    pos, nrm, uv, joints, weights, tri, group = glb.mesh(groups.values())
    assert uv.min() >= 0 and uv.max() <= 1, "a texture that repeats"
    first, spot = weld(pos, group)
    glow = glb.glow([n for names in groups.values() for n in names])
    ink = np.full(len(first), 0 if glow is not None else 255)
    if col is not None:
        ink[bare(col, spot, tri, colours)] = 0
    skin = np.rint(uv * 65535).astype(int)
    if glow is not None:
        texture, skin = GLOW, np.tile(glow, (len(pos), 1))
    elif img is not None:
        own = sample(img, uv)
        if np.abs(own[tri].mean(1) - sample(img, uv[tri].mean(1))).max() < 12:
            texture, skin = COLOURS, np.rint(own).astype(int)
            print(f"{name}: coloured by its vertices")
    return model(name, texture, pos[first], spot_normals(spot, nrm), joints[first],
                 weights[first], ink, spot, nrm, skin, tri,
                 [((group[tri[:, 0]] == k).sum(), *g) for k, g in enumerate(groups)])


def simple(name, triangles, glb, img, col, colours):
    import fast_simplification
    from scipy.spatial import cKDTree
    pos, nrm, uv, joints, weights, tri, group = glb.mesh(glb.body.values())
    first, spot = weld(pos, group * 0)
    no = bare(col, spot, tri, colours)
    p, t = fast_simplification.simplify(pos[first].astype("f4"), spot[tri].astype("i4"), 1 - triangles / len(tri))
    p, t = p.astype(float), t.astype(int)
    near = cKDTree(pos[first]).query(p)[1]
    f = np.cross(p[t[:, 1]] - p[t[:, 0]], p[t[:, 2]] - p[t[:, 0]])
    n = np.zeros_like(p)
    for k in range(3):
        np.add.at(n, t[:, k], f)
    n = unit(n)
    # every corner takes the colour of the nearest place on the old surface, a little inside
    # its triangle so that borders between colours stay sharp
    r = np.random.default_rng(1)
    area = np.linalg.norm(np.cross(pos[tri[:, 1]] - pos[tri[:, 0]], pos[tri[:, 2]] - pos[tri[:, 0]]), axis=1)
    pick = tri[r.choice(len(tri), 80000, p=area / area.sum())]
    b = r.dirichlet([1, 1, 1], len(pick))[:, :, None]
    cloud = cKDTree((pos[pick] * b).sum(1))
    paint = sample(img, (uv[pick] * b).sum(1))
    at, vs, vc, out = {}, [], [], []
    mid = p[t].mean(1)
    for x, m in zip(t, mid):
        for s in x:
            c = np.rint(np.median(paint[cloud.query(p[s] * 0.6 + m * 0.4, 5)[1]], 0)).astype(int)
            for k in at.setdefault(s, []):
                if np.abs(np.mean(vc[k], 0) - c).max() < 45:
                    vc[k].append(c)
                    break
            else:
                k = len(vs)
                at[s].append(k)
                vs.append(s)
                vc.append([c])
            out.append(k)
    vs, vc = np.array(vs), [np.rint(np.mean(c, 0)).astype(int) for c in vc]
    return model(name, COLOURS, p, n, joints[first][near], weights[first][near], np.where(no[near], 0, 255),
                 vs, n[vs], vc, np.array(out).reshape(-1, 3), [(len(t), True, ())])


def main():
    a = argparse.ArgumentParser()
    a.add_argument("out")
    a.add_argument("--near", required=True)
    a.add_argument("--fine")
    a.add_argument("--far", type=int, default=0)
    a.add_argument("--texture", type=int, default=1024)
    a.add_argument("--fine-texture", type=int, default=1024)
    a.add_argument("--grade", default="1,1")
    a.add_argument("--keep-hue", action="store_true")
    a.add_argument("--no-ink", default="")
    a.add_argument("--prop")
    a.add_argument("--light")
    a = a.parse_args()
    saturation, gain = map(float, a.grade.split(","))
    colours = [np.array(list(bytes.fromhex(c.strip("# ")))) for c in a.no_ink.split(",") if c]

    def picture(glb, size):
        raw = glb.image()
        col = sample(np.asarray(raw).astype(float), glb.mesh(glb.body.values())[2])
        img = np.asarray(raw.resize((size, size), Image.LANCZOS) if raw.width != size else raw).astype(float)
        grey = (img @ [0.3, 0.59, 0.11])[:, :, None]
        img = (grey + (img - grey) * saturation) * gain * ROOM
        if a.keep_hue:
            img = img / np.maximum(img.max(2, keepdims=True) / 255, 1)
        img = np.clip(img, 0, 255)
        f = io.BytesIO()
        Image.fromarray(np.rint(img).astype("u1")).save(f, "PNG", optimize=True)
        return img, col, f.getvalue()

    near = fine = Glb(a.near, a.prop)
    img, col, png = picture(near, a.texture)
    best = img
    textures, models = [("Near", png)], [whole("Near", 0, near, near.body, col, colours)]
    if a.fine:
        fine = Glb(a.fine, a.prop)
        assert fine.names == near.names and np.allclose(fine.inv, near.inv, atol=1e-3), "two skeletons"
        best, c, p = picture(fine, a.fine_texture)
        textures.append(("Fine", p))
        assert fine.body == near.body and fine.extras == near.extras, "meshes not seen at the same times"
        models.append(whole("Fine", 1, fine, fine.body, c, colours))
    if a.far:
        models.append(simple("Far", a.far, near, img / ROOM, col, colours))
    for g, names in fine.extras.items():
        models.append(whole("+".join(names), len(textures) - 1, fine, {g: names}, img=best / ROOM))
    data = b"TWC4" + near.skeleton() + near.clips() + struct.pack("<B", len(textures))
    for n, p in textures:
        print(f"texture {n}: {len(p)} bytes")
        data += text(n) + struct.pack("<I", len(p)) + p
    data += struct.pack("<B", len(models)) + b"".join(models)
    data += struct.pack("<B", near.names.index(a.light) if a.light else 255)
    open(a.out, "wb").write(data)
    print(f"{a.out}: {len(data)} bytes, bones {near.names}")


main()
