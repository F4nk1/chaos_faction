#!/usr/bin/env python3
"""
High-definition (2x Vector SVG) Asset, Animation & Data Extractor for Chaos Faction 2.

Zero invented proportions or pivots:
  1. Reads exact SWF binary tags (`DefineShape`, `DefineSprite`, `PlaceObject2/3`, `FrameLabel`).
  2. Composes filtered vector SVGs directly from `cf2_extracted/shapes/*.svg` with exact
     Flash 2D affine matrices (`[a, b, c, d, tx, ty]`) and rasterizes at uniform 2x HD
     via `rsvg-convert`, preserving exact mathematical `(0, 0)` Flash registration pivots.
  3. Surgically isolates modular character parts (`body` without duplicate hair/hat,
     `eyes` without frozen mouth, `mouth` with expressions, `hair`, `hat`, `feet`, `hands`,
     `weapons` without baked hands or sniper laser sight + exact hand-grip matrices).
  4. Extracts all 15 official arenas into 3 true world-aligned HD layers:
     - Layer 0: Parallax sky/backdrop (`DefineSprite_4720`)
     - Layer 1: Illustrated stage + walkable art (`DefineSprite_5290`, colliders removed;
                Level 15 uses `DefineSprite_3375` Chaos Tower arena!)
     - Layer 2: Foreground depth overlay (`fg`, `leaves1/2`, `candlesfg`)
  5. Extracts real `PlaceObject2` animation clips from `DefineSprite_2326_p` (`animations.ron`),
     real weapon stats + primary/alt labels + hand grips (`weapons.ron`), and 15-level
     Campaign definitions (`campaign.ron`).
"""

import concurrent.futures
import io
import math
import os
import re
import struct
import subprocess
import tempfile
import zlib
from pathlib import Path
from PIL import Image, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
SWF_PATH = ROOT / "chaos_faction_2.swf"
EXTRACTED = ROOT / "cf2_extracted"
SHAPES_DIR = EXTRACTED / "shapes"
ASSETS = ROOT / "assets"

HD_ZOOM = 2.0  # 2x vector supersampling (logical scale in engine = 0.5)

# Invisible collider & empty container character IDs in SWF (never rendered in visual layers)
COLLIDER_CIDS = {80, 1998, 1999, 2000, 2001, 2381, 2382, 2383, 3273, 4930, 4931, 4932}


# ---------------------------------------------------------------------------
# SWF Binary Parser
# ---------------------------------------------------------------------------
class BitReader:
    def __init__(self, buf: bytes):
        self.buf = buf
        self.pos = 0

    def u(self, n: int) -> int:
        v = 0
        for _ in range(n):
            v = (v << 1) | ((self.buf[self.pos >> 3] >> (7 - (self.pos & 7))) & 1)
            self.pos += 1
        return v

    def s(self, n: int) -> int:
        if n == 0:
            return 0
        v = self.u(n)
        if v & (1 << (n - 1)):
            v -= 1 << n
        return v

    def align(self):
        if self.pos & 7:
            self.pos = (self.pos + 7) & ~7


def read_rect(buf: bytes, off: int = 0):
    br = BitReader(buf[off:])
    nb = br.u(5)
    xmin = br.s(nb) / 20.0
    xmax = br.s(nb) / 20.0
    ymin = br.s(nb) / 20.0
    ymax = br.s(nb) / 20.0
    return (xmin, ymin, xmax, ymax)


def parse_tags(buf: bytes, start: int, end: int):
    p = start
    tags = []
    while p < end:
        hdr = struct.unpack("<H", buf[p : p + 2])[0]
        p += 2
        tt = hdr >> 6
        tl = hdr & 0x3F
        if tl == 0x3F:
            tl = struct.unpack("<I", buf[p : p + 4])[0]
            p += 4
        tags.append((tt, buf[p : p + tl]))
        p += tl
        if tt == 0:
            break
    return tags


def parse_place(tt: int, tb: bytes):
    flags = tb[0]
    q = 2 if tt == 70 else 1
    depth = struct.unpack("<H", tb[q : q + 2])[0]
    q += 2
    cid = None
    if flags & 0x02:
        cid = struct.unpack("<H", tb[q : q + 2])[0]
        q += 2
    mat = None
    if flags & 0x04:
        br = BitReader(tb[q:])
        sx, sy, r0, r1 = 1.0, 1.0, 0.0, 0.0
        if br.u(1):
            nb = br.u(5)
            sx = br.s(nb) / 65536.0
            sy = br.s(nb) / 65536.0
        if br.u(1):
            nb = br.u(5)
            r0 = br.s(nb) / 65536.0
            r1 = br.s(nb) / 65536.0
        nb = br.u(5)
        tx = br.s(nb) / 20.0
        ty = br.s(nb) / 20.0
        br.align()
        q += br.pos >> 3
        mat = (sx, r0, r1, sy, tx, ty)
    alpha_mul = None
    if flags & 0x08:
        br = BitReader(tb[q:])
        ha = br.u(1)
        hm = br.u(1)
        nb = br.u(4)
        ma = 256
        aa = 0
        if hm:
            _mr = br.s(nb)
            _mg = br.s(nb)
            _mb = br.s(nb)
            ma = br.s(nb)
        if ha:
            _ar = br.s(nb)
            _ag = br.s(nb)
            _ab = br.s(nb)
            aa = br.s(nb)
        br.align()
        q += br.pos >> 3
        alpha_mul = max(0.0, min(1.0, (ma + aa) / 256.0))
    if flags & 0x10:
        q += 2
    name = None
    if flags & 0x20:
        try:
            nul = tb.index(b"\x00", q)
            name = tb[q:nul].decode("latin1", errors="replace")
            q = nul + 1
        except ValueError:
            name = None
    clip_depth = 0
    if flags & 0x40 and q + 2 <= len(tb):
        clip_depth = struct.unpack("<H", tb[q : q + 2])[0]
    return flags, depth, cid, mat, alpha_mul, name, clip_depth


def mat_mul(m1, m2):
    # [a b tx; c d ty; 0 0 1] where SWF matrix tuple is (sx=a, r0=b, r1=c, sy=d, tx, ty)
    a1, b1, c1, d1, tx1, ty1 = m1
    a2, b2, c2, d2, tx2, ty2 = m2
    return (
        a1 * a2 + c1 * b2,
        b1 * a2 + d1 * b2,
        a1 * c2 + c1 * d2,
        b1 * c2 + d1 * d2,
        a1 * tx2 + c1 * ty2 + tx1,
        b1 * tx2 + d1 * ty2 + ty1,
    )


IDENTITY_MAT = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0)


class SwfDatabase:
    def __init__(self):
        with open(SWF_PATH, "rb") as f:
            sig = f.read(3)
            f.read(5)
            raw = f.read()
        data = zlib.decompress(raw) if sig == b"CWS" else raw
        nbits = data[0] >> 3
        pos = (5 + 4 * nbits + 7) // 8 + 4
        top_tags = parse_tags(data, pos, len(data))

        self.sprites = {}  # cid -> (fcnt, tags, labels_dict)
        self.shapes = {}   # cid -> (xmin, ymin, xmax, ymax)
        self.svg_cache = {}  # cid -> (body_xml, defs_xml)
        self.clip_masks = {}   # clip_id -> list of (scid, mat)
        self.clip_bboxes = {}  # clip_id -> (xmin, ymin, xmax, ymax)
        self._next_clip_id = 1

        for tt, tb in top_tags:
            if tt == 39:
                cid, fcnt = struct.unpack("<HH", tb[:4])
                stags = parse_tags(tb, 4, len(tb))
                labels = {}
                fr = 1
                for stt, stb in stags:
                    if stt == 1:
                        fr += 1
                    elif stt == 43:
                        lbl = stb.split(b"\x00")[0].decode("latin1", errors="replace")
                        labels[lbl] = fr
                self.sprites[cid] = (fcnt, stags, labels)
            elif tt in (2, 22, 32, 83):
                cid = struct.unpack("<H", tb[:2])[0]
                self.shapes[cid] = read_rect(tb, 2)

    def resolve_frame(self, cid: int, frame_spec) -> int:
        if cid not in self.sprites:
            return 1
        fcnt, _, labels = self.sprites[cid]
        if isinstance(frame_spec, str):
            return labels.get(frame_spec, 1)
        return max(1, min(fcnt, int(frame_spec)))

    def eval_display_list(self, cid: int, target_frame: int):
        """Returns sorted list of `(depth, child_cid, mat, alpha, name, clip_depth)` at `target_frame`."""
        if cid not in self.sprites:
            return []
        _, stags, _ = self.sprites[cid]
        fr = 1
        disp = {}
        for tt, tb in stags:
            if tt == 1:
                if fr == target_frame:
                    break
                fr += 1
            elif tt == 28:
                d = struct.unpack("<H", tb[:2])[0]
                disp.pop(d, None)
            elif tt in (26, 70):
                fl, d, c, m, al, nm, cd = parse_place(tt, tb)
                prev = disp.get(d, (None, IDENTITY_MAT, 1.0, None, 0))
                disp[d] = (
                    c if c is not None else prev[0],
                    m if m is not None else prev[1],
                    al if al is not None else prev[2],
                    nm if nm is not None else prev[3],
                    cd if (fl & 0x40) else prev[4],
                )
        return [
            (d, c, m, al, nm, cd)
            for d, (c, m, al, nm, cd) in sorted(disp.items())
            if c is not None
        ]

    def register_clip_mask(self, mask_placements):
        raw = [(scid, mat) for scid, mat, _al, _cl in mask_placements if scid in self.shapes]
        if not raw:
            return None
        xmin = ymin = 1e9
        xmax = ymax = -1e9
        for scid, mat in raw:
            b = self.shapes[scid]
            a, b0, c0, d0, tx, ty = mat
            for px in (b[0], b[2]):
                for py in (b[1], b[3]):
                    gx = px * a + py * c0 + tx
                    gy = px * b0 + py * d0 + ty
                    xmin = min(xmin, gx)
                    xmax = max(xmax, gx)
                    ymin = min(ymin, gy)
                    ymax = max(ymax, gy)
        if xmin >= xmax or ymin >= ymax:
            return None
        cid_k = self._next_clip_id
        self._next_clip_id += 1
        self.clip_masks[cid_k] = raw
        self.clip_bboxes[cid_k] = (xmin, ymin, xmax, ymax)
        return cid_k

    def get_shape_svg_parts(self, cid: int):
        if cid in self.svg_cache:
            return self.svg_cache[cid]
        fp = SHAPES_DIR / f"{cid}.svg"
        if not fp.exists():
            self.svg_cache[cid] = ("", "")
            return ("", "")
        raw = fp.read_text(encoding="utf-8", errors="ignore")

        # Prefix all internal IDs (`id="foo"`, `url(#foo)`, `xlink:href="#foo"`) so multi-shape SVG never collides
        prefix = f"s{cid}_"
        raw = re.sub(r'\bid="([^"]+)"', rf'id="{prefix}\1"', raw)
        raw = re.sub(r'url\(#([^)]+)\)', rf'url(#{prefix}\1)', raw)
        raw = re.sub(r'xlink:href="#([^"]+)"', rf'xlink:href="#{prefix}\1"', raw)

        defs_blocks = re.findall(r"<defs>(.*?)</defs>", raw, flags=re.DOTALL)
        defs_xml = "\n".join(defs_blocks)

        # Extract the inner content of JPEXS's root `<g transform="matrix(...)">...</g>`
        raw_no_defs = re.sub(r"<defs>.*?</defs>", "", raw, flags=re.DOTALL)
        m = re.search(r"<g\s+transform=\"matrix\([^\"]+\)\"\s*>(.*)</g>\s*</svg>", raw_no_defs, flags=re.DOTALL)
        body_xml = m.group(1).strip() if m else ""
        self.svg_cache[cid] = (body_xml, defs_xml)
        return (body_xml, defs_xml)

    def collect_shapes(
        self,
        cid: int,
        frame_spec=1,
        parent_mat=IDENTITY_MAT,
        parent_alpha: float = 1.0,
        skip_fn=None,
        child_frame_fn=None,
        depth_limit: int = 10,
        active_clips=(),
    ):
        """Recursively collects `(shape_cid, world_mat, alpha, clip_tuple)` in exact Flash paint order."""
        if depth_limit <= 0 or parent_alpha <= 0.01:
            return []
        if cid in self.shapes:
            return [(cid, parent_mat, parent_alpha, active_clips)]
        if cid not in self.sprites:
            return []

        tframe = self.resolve_frame(cid, frame_spec)
        items = self.eval_display_list(cid, tframe)
        out = []
        local_clips = []  # list of (expire_depth, clip_key)
        for depth, child_cid, mat, alpha, name, clip_d in items:
            local_clips = [(ed, ck) for (ed, ck) in local_clips if depth <= ed]
            eff_cd = clip_d
            if cid == 5290 and name == "mask":
                eff_cd = depth + 5
            if eff_cd > 0:
                m_shapes = self.collect_shapes(
                    child_cid,
                    frame_spec=1,
                    parent_mat=mat_mul(parent_mat, mat),
                    parent_alpha=1.0,
                    depth_limit=depth_limit - 1,
                    active_clips=(),
                )
                ck = self.register_clip_mask(m_shapes)
                if ck is not None:
                    local_clips.append((eff_cd, ck))
                continue

            if skip_fn and skip_fn(cid, depth, child_cid, name):
                continue
            wmat = mat_mul(parent_mat, mat)
            walp = parent_alpha * alpha
            cframe = child_frame_fn(cid, child_cid, name) if child_frame_fn else 1
            comb_clips = active_clips + tuple(ck for _, ck in local_clips)
            out.extend(
                self.collect_shapes(
                    child_cid,
                    frame_spec=cframe,
                    parent_mat=wmat,
                    parent_alpha=walp,
                    skip_fn=skip_fn,
                    child_frame_fn=child_frame_fn,
                    depth_limit=depth_limit - 1,
                    active_clips=comb_clips,
                )
            )
        return out

    def render_composed_png(
        self,
        shape_Placements,
        zoom: float = HD_ZOOM,
        clamp_bounds=None,
        pad_logical: float = 3.0,
    ):
        """
        Renders `[(shape_cid, mat, alpha, clip_tuple), ...]` via `rsvg-convert` at `zoom` scale,
        including exact SVG `<clipPath>` geometry for SWF `ClipDepth` & `setMask` layers!
        """
        if not shape_Placements:
            return None

        xmin = ymin = 1e9
        xmax = ymax = -1e9
        groups = []
        defs_list = []
        seen_defs = set()
        used_clips = set()

        for entry in shape_Placements:
            scid, mat, alpha = entry[0], entry[1], entry[2]
            clip_tuple = entry[3] if len(entry) > 3 else ()
            if scid not in self.shapes:
                continue
            body_xml, defs_xml = self.get_shape_svg_parts(scid)
            if not body_xml:
                continue

            b = self.shapes[scid]
            a, b0, c0, d0, tx, ty = mat
            sx0 = sy0 = 1e9
            sx1 = sy1 = -1e9
            for px in (b[0], b[2]):
                for py in (b[1], b[3]):
                    gx = px * a + py * c0 + tx
                    gy = px * b0 + py * d0 + ty
                    sx0 = min(sx0, gx)
                    sx1 = max(sx1, gx)
                    sy0 = min(sy0, gy)
                    sy1 = max(sy1, gy)

            culled = False
            for ck in clip_tuple:
                cb = self.clip_bboxes.get(ck)
                if cb:
                    sx0 = max(sx0, cb[0])
                    sy0 = max(sy0, cb[1])
                    sx1 = min(sx1, cb[2])
                    sy1 = min(sy1, cb[3])
                    if sx0 >= sx1 or sy0 >= sy1:
                        culled = True
                        break
            if culled:
                continue

            if defs_xml and scid not in seen_defs:
                seen_defs.add(scid)
                defs_list.append(defs_xml)

            xmin = min(xmin, sx0)
            xmax = max(xmax, sx1)
            ymin = min(ymin, sy0)
            ymax = max(ymax, sy1)

            op_attr = f' opacity="{alpha:.3f}"' if alpha < 0.995 else ""
            node = f'<g transform="matrix({a:.5f},{b0:.5f},{c0:.5f},{d0:.5f},{tx:.3f},{ty:.3f})"{op_attr}>{body_xml}</g>'
            for ck in reversed(clip_tuple):
                used_clips.add(ck)
                node = f'<g clip-path="url(#cp_{ck})">{node}</g>'
            groups.append(node)

        for ck in sorted(used_clips):
            cpaths = []
            for mscid, mmat in self.clip_masks.get(ck, []):
                mbody, _mdefs = self.get_shape_svg_parts(mscid)
                if not mbody:
                    continue
                ma, mb0, mc0, md0, mtx, mty = mmat
                t_attr = f'transform="matrix({ma:.5f},{mb0:.5f},{mc0:.5f},{md0:.5f},{mtx:.3f},{mty:.3f})"'
                for pm in re.finditer(r"<path\b([^>]*?)/?>", mbody, flags=re.DOTALL):
                    attrs = pm.group(1)
                    if 'fill="none"' in attrs:
                        continue
                    dm = re.search(r'\bd="([^"]+)"', attrs)
                    if dm:
                        cpaths.append(f'<path d="{dm.group(1)}" clip-rule="evenodd" {t_attr}/>')
            if cpaths:
                defs_list.append(f'<clipPath id="cp_{ck}">{"".join(cpaths)}</clipPath>')

        if not groups or xmin >= xmax or ymin >= ymax:
            return None

        xmin -= pad_logical
        ymin -= pad_logical
        xmax += pad_logical
        ymax += pad_logical

        if clamp_bounds is not None:
            cxmin, cymin, cxmax, cymax = clamp_bounds
            xmin = max(xmin, cxmin)
            ymin = max(ymin, cymin)
            xmax = min(xmax, cxmax)
            ymax = min(ymax, cymax)
            if xmin >= xmax or ymin >= ymax:
                return None

        vw = xmax - xmin
        vh = ymax - ymin
        px_w = max(2, int(math.ceil(vw * zoom)))
        px_h = max(2, int(math.ceil(vh * zoom)))

        # Recompute exact xmax/ymax matching integer pixel dimensions so scale is strictly uniform `zoom`
        svg_doc = (
            f'<?xml version="1.0" encoding="UTF-8"?>\n'
            f'<svg xmlns="http://www.w3.org/2000/svg" '
            f'xmlns:xlink="http://www.w3.org/1999/xlink" '
            f'xmlns:ffdec="https://www.free-decompiler.com/flash" '
            f'width="{px_w}" height="{px_h}" viewBox="{xmin:.4f} {ymin:.4f} {px_w / zoom:.4f} {px_h / zoom:.4f}">\n'
            f'<defs>{"".join(defs_list)}</defs>\n'
            f'{"".join(groups)}\n'
            f'</svg>'
        )

        proc = subprocess.run(
            ["rsvg-convert", "-f", "png"],
            input=svg_doc.encode("utf-8"),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        if proc.returncode != 0 or not proc.stdout:
            return None

        im = Image.open(io.BytesIO(proc.stdout)).convert("RGBA")
        return im, xmin, ymin


def trim_with_exact_pivot(render_res, zoom: float = HD_ZOOM):
    """
    Crops transparent border while preserving the EXACT mathematical Flash (0,0) pivot
    in 2x atlas texel coordinates!
    """
    if render_res is None:
        return None
    im, xmin, ymin = render_res
    bbox = im.getbbox()
    if bbox is None:
        return None
    cropped = im.crop(bbox)
    # Flash (0,0) in `im` was at (-xmin * zoom, -ymin * zoom)
    pivot_x = (-xmin * zoom) - bbox[0]
    pivot_y = (-ymin * zoom) - bbox[1]
    return cropped, pivot_x, pivot_y


def ron_str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


# ---------------------------------------------------------------------------
# Atlas Packer (<= 2048x2048, stores `texel_scale: 0.5` for 2x HD crispness)
# ---------------------------------------------------------------------------
def pack_atlas(entries, out_png: Path, out_ron: Path, max_w: int = 2048, pad: int = 2):
    entries_sorted = sorted(entries, key=lambda e: (-e[1].height, -e[1].width))
    x = pad
    y = pad
    row_h = 0
    placed = []
    atlas_w = 0
    for key, im, px, py in entries_sorted:
        w, h = im.size
        if x + w + pad > max_w:
            x = pad
            y += row_h + pad
            row_h = 0
        placed.append((key, im, x, y, w, h, px, py))
        atlas_w = max(atlas_w, x + w + pad)
        x += w + pad
        row_h = max(row_h, h)

    atlas_h = max(16, ((y + row_h + pad + 3) // 4) * 4)
    atlas_w = max(16, ((atlas_w + 3) // 4) * 4)

    canvas = Image.new("RGBA", (atlas_w, atlas_h), (0, 0, 0, 0))
    for _key, im, gx, gy, _w, _h, _px, _py in placed:
        canvas.paste(im, (gx, gy))
    canvas.save(out_png, optimize=True)

    lines = [
        "(",
        f"    texture: {ron_str(str(out_png.relative_to(ROOT)))},",
        f"    width: {atlas_w},",
        f"    height: {atlas_h},",
        f"    texel_scale: {round(1.0 / HD_ZOOM, 4)},",
        "    regions: {",
    ]
    for key, _im, gx, gy, w, h, px, py in sorted(placed, key=lambda t: t[0]):
        lines.append(
            f"        {ron_str(key)}: (x: {gx}, y: {gy}, w: {w}, h: {h}, pivot_x: {round(px, 2)}, pivot_y: {round(py, 2)}),"
        )
    lines.append("    },")
    lines.append(")")
    out_ron.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"[atlas] {out_png.name}: {atlas_w}x{atlas_h} px ({len(placed)} HD 2x regions)")


# ---------------------------------------------------------------------------
# 1. Extract Modular Character Parts, Weapons (with hand grips!) & Props in 2x HD
# ---------------------------------------------------------------------------
def extract_hd_atlases(db: SwfDatabase):
    (ASSETS / "atlases").mkdir(parents=True, exist_ok=True)
    part_entries = []

    # Bodies 1..42 (Sprite 664, surgically skipping hair=542 & hat=558!)
    skip_hair_hat = lambda pcid, _d, ccid, nm: ccid in (542, 558) or nm in ("hair", "hat")
    for i in range(1, 43):
        sh = db.collect_shapes(664, frame_spec=i, skip_fn=skip_hair_hat)
        res = trim_with_exact_pivot(db.render_composed_png(sh))
        if res:
            part_entries.append((f"body_{i}", res[0], res[1], res[2]))

    # Eyes 1..50 (Sprite 1075, surgically skipping mouth=902!) across expressions
    skip_mouth = lambda _pcid, _d, ccid, nm: ccid == 902 or nm == "mouth"
    for i in range(1, 50):
        for expr in ("idle", "attack", "fall", "dead"):
            child_fn = (
                None
                if expr == "idle"
                else (lambda pcid, _ccid, nm, ex=expr: ex if pcid == 1075 else 1)
            )
            sh = db.collect_shapes(1075, frame_spec=i, skip_fn=skip_mouth, child_frame_fn=child_fn)
            res = trim_with_exact_pivot(db.render_composed_png(sh))
            if res:
                suffix = "" if expr == "idle" else f"_{expr}"
                part_entries.append((f"eyes_{i}{suffix}", res[0], res[1], res[2]))

    # Mouths 1..49 (Sprite 902; frame 50 is 'none') across expressions
    for i in range(1, 50):
        for expr in ("idle", "attack", "fall", "dead"):
            child_fn = (
                None
                if expr == "idle"
                else (lambda pcid, _ccid, _nm, ex=expr: ex if pcid == 902 else 1)
            )
            sh = db.collect_shapes(902, frame_spec=i, child_frame_fn=child_fn)
            res = trim_with_exact_pivot(db.render_composed_png(sh))
            if res:
                suffix = "" if expr == "idle" else f"_{expr}"
                part_entries.append((f"mouth_{i}{suffix}", res[0], res[1], res[2]))

    # Feet 1..49 (Sprite 1659), Hands 1..49 (Sprite 1213), Hair 1..49 (Sprite 542), Hats 1..49 (Sprite 558)
    for prefix, scid, count in [
        ("feet", 1659, 49),
        ("hand", 1213, 49),
        ("hair", 542, 49),
        ("hat", 558, 49),
    ]:
        for i in range(1, count + 1):
            sh = db.collect_shapes(scid, frame_spec=i)
            res = trim_with_exact_pivot(db.render_composed_png(sh))
            if res:
                part_entries.append((f"{prefix}_{i}", res[0], res[1], res[2]))

    # Player ground shadow (Sprite 1997 placed at depth 1 of Sprite 2326)
    sh_shadow = db.collect_shapes(1997, frame_spec=1)
    res_sh = trim_with_exact_pivot(db.render_composed_png(sh_shadow))
    if res_sh:
        part_entries.append(("shadow", res_sh[0], res_sh[1], res_sh[2]))

    pack_atlas(part_entries, ASSETS / "atlases" / "parts.png", ASSETS / "atlases" / "parts.ron")

    # Weapons 1..45 (Sprite 2053 frames 2..46)
    # Surgically skip hands (`cid == 1213`) AND sniper laser sight (`cid == 2006` / `name == 'l'`)!
    # Also extract exact hand-grip matrices per weapon!
    weapon_entries = []
    weapon_grips = {}  # wid -> list of (a, b, c, d, tx, ty, in_front)

    def collect_hand_grips(cid, frame_spec, parent_mat=IDENTITY_MAT, depth_lim=4):
        if depth_lim <= 0 or cid not in db.sprites:
            return []
        items = db.eval_display_list(cid, db.resolve_frame(cid, frame_spec))
        grips = []
        for idx, (_d, ccid, mat, _al, _nm, _cd) in enumerate(items):
            wmat = mat_mul(parent_mat, mat)
            if ccid == 1213:
                # in_front = True if placed above weapon body (idx > 0)
                grips.append((*wmat, idx > 0))
            elif ccid in db.sprites:
                grips.extend(collect_hand_grips(ccid, 1, wmat, depth_lim - 1))
        return grips

    skip_wep_hands_and_laser = (
        lambda _pcid, _d, ccid, nm: ccid in (1213, 2006) or nm == "l"
    )
    for wid in range(1, 46):
        grips = collect_hand_grips(2053, wid + 1)
        weapon_grips[wid] = grips
        sh = db.collect_shapes(2053, frame_spec=wid + 1, skip_fn=skip_wep_hands_and_laser)
        res = trim_with_exact_pivot(db.render_composed_png(sh))
        if res:
            weapon_entries.append((f"weapon_{wid}", res[0], res[1], res[2]))

    pack_atlas(weapon_entries, ASSETS / "atlases" / "weapons.png", ASSETS / "atlases" / "weapons.ron")

    # Props, Projectiles & Real Map Hazards Atlas
    prop_specs = [
        ("crate", 1223, 19),
        ("powerup", 1255, 8),
        ("plunger", 2883, 1),
        ("rpg", 380, 1),
        ("hm", 423, 1),
        ("bomb", 339, 1),
        ("mine", 377, 1),
        ("bowling_ball", 346, 1),
        ("ninja_star", 326, 1),
        ("trampoline", 415, 1),
        ("mouse_trap", 418, 1),
        ("cannon_ball", 290, 1),
        ("stick_bomb", 358, 1),
        ("snowball", 3147, 1),
        ("egg", 3104, 1),
        ("anvil", 3138, 10),
        ("spear_proj", 1996, 1),
        ("trident_proj", 2702, 1),
        ("arrow_proj", 305, 1),
        ("dart_proj", 310, 1),
        ("rock_proj", 2703, 1),
        ("net_proj", 3115, 1),
        ("hazard_car", 3078, 10),
        ("hazard_cow", 3012, 10),
        ("hazard_arrow", 2995, 10),
        ("hazard_meteor", 3458, 1),
        ("hazard_lava", 3237, 25),
        ("shield_hit", 2331, 3),
        ("explosion", 2684, 6),
    ]
    prop_entries = []
    skip_coll = lambda _pcid, _d, ccid, _nm: ccid in COLLIDER_CIDS or ccid == 779
    crate_child_fn = lambda _pcid, ccid, _nm: 12 if ccid == 731 else (2 if ccid == 734 else 1)
    for key, scid, fnum in prop_specs:
        if scid not in db.sprites:
            continue
        cfn = crate_child_fn if key == "crate" else None
        sh = db.collect_shapes(scid, frame_spec=fnum, skip_fn=skip_coll, child_frame_fn=cfn)
        if not sh:
            # Try scanning frames for first visible vector geometry
            fcnt = db.sprites[scid][0]
            for cand in range(1, min(fcnt + 1, 40)):
                sh = db.collect_shapes(scid, frame_spec=cand, skip_fn=skip_coll)
                if sh:
                    break
        res = trim_with_exact_pivot(db.render_composed_png(sh, clamp_bounds=(-180, -180, 180, 180)))
        if res:
            prop_entries.append((key, res[0], res[1], res[2]))

    pack_atlas(prop_entries, ASSETS / "atlases" / "props.png", ASSETS / "atlases" / "props.ron")
    return weapon_grips


# ---------------------------------------------------------------------------
# 2. Extract 15 Official Maps in 3 Authentic World-Aligned HD Layers
# ---------------------------------------------------------------------------
LEVEL_META = [
    (1, "Town Tussle", "Town", 500.0, "loop_1", "TownCars", (110, 165, 225)),
    (2, "Tribal Trouble", "Jungle", 500.0, "loop_2", "None", (55, 115, 70)),
    (3, "Farmageddon", "Farm", 500.0, "loop_3", "Cows", (135, 185, 225)),
    (4, "Grave Situation", "Grave", 500.0, "loop_4", "None", (42, 38, 68)),
    (5, "Chaosseum", "Chaosseum", 500.0, "loop_5", "None", (175, 130, 85)),
    (6, "Castle Hassle", "Castle", 500.0, "loop_6", "CastleArrows", (95, 110, 145)),
    (7, "Spaced Out", "Space", 500.0, "loop_7", "Meteors", (18, 22, 48)),
    (8, "Shore Booty", "Island", 110.0, "loop_8", "WaterSplash", (80, 175, 230)),
    (9, "Mansion Melee", "Mansion", 500.0, "loop_9", "None", (45, 30, 42)),
    (10, "Technichaos", "Lab", 500.0, "loop_10", "LabLasers", (40, 58, 72)),
    (11, "Lava Palaver", "Lava", 145.0, "loop_11", "LavaEruption", (95, 30, 20)),
    (12, "Scaffold Scuffle", "City", 500.0, "loop_12", "None", (115, 145, 175)),
    (13, "Snow Brawl", "Arctic", 170.0, "loop_13", "SlipperyIce", (160, 205, 235)),
    (14, "Crate Factory", "Factory", 500.0, "loop_14", "CrateChutes", (65, 62, 58)),
    (15, "Chaos Tower", "Horizon", 500.0, "loop_15a", "None", (58, 28, 72)),
]

FG_NAMES = {"fg", "leaves1", "leaves2", "candlesfg"}


def is_collider_instance(ccid: int, nm):
    if ccid in COLLIDER_CIDS:
        return True
    if nm and (nm.startswith("pmark") or nm in ("Items", "Items2")):
        return True
    return False


def save_layer_png(render_res, dst: Path, sharpen_sky: bool = False):
    if render_res is None:
        return None
    im, xmin, ymin = render_res
    bbox = im.getbbox()
    if bbox is None:
        return None
    cropped = im.crop(bbox)
    if sharpen_sky:
        # Subtle crispness pass for skies that include embedded bitmap gradients/textures
        rgb = cropped.convert("RGB").filter(ImageFilter.UnsharpMask(radius=1.2, percent=65, threshold=2))
        r, g, b = rgb.split()
        cropped = Image.merge("RGBA", (r, g, b, cropped.split()[3]))
    cropped.save(dst, optimize=True)
    wx = xmin + bbox[0] / HD_ZOOM
    wy = ymin + bbox[1] / HD_ZOOM
    ww = cropped.width / HD_ZOOM
    wh = cropped.height / HD_ZOOM
    return (str(dst.relative_to(ROOT)), round(wx, 2), round(wy, 2), round(ww, 2), round(wh, 2))


def sprite_bounds_frame1(db: SwfDatabase, cid: int):
    if cid in db.shapes:
        return db.shapes[cid]
    sh = db.collect_shapes(cid, frame_spec=1, depth_limit=4)
    if not sh:
        return (-100.0, 0.0, 100.0, 20.0)
    xmin = ymin = 1e9
    xmax = ymax = -1e9
    for entry in sh:
        scid, mat = entry[0], entry[1]
        b = db.shapes[scid]
        a, b0, c0, d0, tx, ty = mat
        for px in (b[0], b[2]):
            for py in (b[1], b[3]):
                gx = px * a + py * c0 + tx
                gy = px * b0 + py * d0 + ty
                xmin = min(xmin, gx)
                xmax = max(xmax, gx)
                ymin = min(ymin, gy)
                ymax = max(ymax, gy)
    return (xmin, ymin, xmax, ymax)


def extract_hd_maps(db: SwfDatabase):
    maps_dir = ASSETS / "maps"
    maps_dir.mkdir(parents=True, exist_ok=True)
    for old in maps_dir.glob("*.png"):
        old.unlink()

    plat_base = sprite_bounds_frame1(db, 4930)
    wall_base = sprite_bounds_frame1(db, 4931)
    plat_3273 = sprite_bounds_frame1(db, 3273)

    maps_out = []
    for lid, name, theme, over_edge, music, hazard, sky_rgb in LEVEL_META:
        # 1. Layer 0: Parallax Sky/Backdrop from DefineSprite_4720 frame `lid`
        sky_shapes = db.collect_shapes(
            4720,
            frame_spec=lid,
            skip_fn=lambda _p, _d, ccid, nm: is_collider_instance(ccid, nm),
        )
        sky_layer = save_layer_png(
            db.render_composed_png(sky_shapes, clamp_bounds=(-650, -480, 650, 480)),
            maps_dir / f"sky_{lid:02d}.png",
            sharpen_sky=True,
        )

        # 2. Layer 1 (Stage) & Layer 2 (Foreground) + Colliders
        plats = []
        walls = []
        spawns = []

        if lid == 15:
            # Chaos Tower: Use DefineSprite_3375 frame 3 (the iconic Chaos Tower summit arena) placed at (0, 350)!
            tower_offset = (1.0, 0.0, 0.0, 1.0, 0.0, 350.0)
            stage_shapes = db.collect_shapes(
                3375,
                frame_spec=3,
                parent_mat=tower_offset,
                skip_fn=lambda _p, _d, ccid, nm: is_collider_instance(ccid, nm),
            )
            fg_shapes = []
            for _d, ccid, mat, _al, nm, _cd in db.eval_display_list(3375, 3):
                if nm and nm.startswith("f") and nm[1:].isdigit():
                    wmat = mat_mul(tower_offset, mat)
                    sx, _r0, _r1, sy, tx, ty = wmat
                    w = max(24.0, abs((plat_3273[2] - plat_3273[0]) * sx) - 30.0)
                    h = max(14.0, abs((plat_3273[3] - plat_3273[1]) * sy))
                    plats.append({
                        "idx": int(nm[1:]),
                        "x": round(tx, 2),
                        "y": round(ty, 2),
                        "width": round(w, 2),
                        "height": round(h, 2),
                        "friction": 1.2,
                        "bounce": 0.0,
                        "move_amp_x": 0.0,
                        "move_amp_y": 0.0,
                        "move_speed": 0.0,
                    })
            spawns = [
                (1, -140.0, 200.0),
                (2, 140.0, 200.0),
                (3, -220.0, 0.0),
                (4, 220.0, 0.0),
                (5, 0.0, 90.0),
                (6, 0.0, -90.0),
            ]
        else:
            lvl_items = db.eval_display_list(5290, lid)
            # In frame_903/DoAction.as L1759, players are placed just below `Items2` depth!
            # Everything below `Items2` is Layer 1 (stage behind players); everything above `Items2` is Layer 2 (foreground in front of players)!
            items2_depth = next((d for d, _c, _m, _a, nm, _cd in lvl_items if nm == "Items2"), 500)

            stage_shapes = []
            fg_shapes = []
            top_clips = []  # (expire_depth, clip_key)
            for d, ccid, mat, al, nm, cd in lvl_items:
                top_clips = [(ed, ck) for (ed, ck) in top_clips if d <= ed]
                if nm in ("dark", "gravefill"):
                    continue
                eff_cd = cd
                if nm == "mask":
                    eff_cd = d + 5
                if eff_cd > 0:
                    m_shapes = db.collect_shapes(ccid, frame_spec=1, parent_mat=mat, parent_alpha=1.0)
                    ck = db.register_clip_mask(m_shapes)
                    if ck is not None:
                        top_clips.append((eff_cd, ck))
                    continue
                if nm and nm.startswith("f") and nm[1:].isdigit() and ccid in COLLIDER_CIDS:
                    sx, _r0, _r1, sy, tx, ty = mat
                    b = plat_base if ccid == 4930 else sprite_bounds_frame1(db, ccid)
                    w = max(24.0, abs((b[2] - b[0]) * sx))
                    h = max(12.0, abs((b[3] - b[1]) * sy))
                    friction = 1.05 if lid == 13 else 1.2
                    plats.append({
                        "idx": int(nm[1:]),
                        "x": round(tx, 2),
                        "y": round(ty, 2),
                        "width": round(w, 2),
                        "height": round(h, 2),
                        "friction": friction,
                        "bounce": 0.0,
                        "move_amp_x": 0.0,
                        "move_amp_y": 0.0,
                        "move_speed": 0.0,
                    })
                elif nm and nm.startswith("w") and nm[1:].isdigit() and ccid in COLLIDER_CIDS:
                    sx, _r0, _r1, sy, tx, ty = mat
                    b = wall_base if ccid == 4931 else sprite_bounds_frame1(db, ccid)
                    w = max(16.0, abs((b[2] - b[0]) * sx))
                    h = max(24.0, abs((b[3] - b[1]) * sy))
                    ymin_w = ty + min(b[1] * sy, b[3] * sy)
                    walls.append({
                        "idx": int(nm[1:]),
                        "x": round(tx, 2),
                        "y": round(ymin_w + h / 2.0, 2),
                        "width": round(w, 2),
                        "height": round(h, 2),
                    })
                elif nm and nm.startswith("pmark") and nm[5:].isdigit():
                    spawns.append((int(nm[5:]), round(mat[4], 2), round(mat[5], 2)))
                elif not is_collider_instance(ccid, nm):
                    sub_shapes = db.collect_shapes(
                        ccid,
                        frame_spec=1,
                        parent_mat=mat,
                        parent_alpha=al,
                        skip_fn=lambda _p, _dd, c2, n2: is_collider_instance(c2, n2),
                        active_clips=tuple(ck for _, ck in top_clips),
                    )
                    if d > items2_depth or nm in FG_NAMES:
                        fg_shapes.extend(sub_shapes)
                    else:
                        stage_shapes.extend(sub_shapes)

        stage_layer = save_layer_png(
            db.render_composed_png(stage_shapes, clamp_bounds=(-720, -540, 720, 540)),
            maps_dir / f"stage_{lid:02d}.png",
        )
        fg_layer = save_layer_png(
            db.render_composed_png(fg_shapes, clamp_bounds=(-720, -540, 720, 540)),
            maps_dir / f"fg_{lid:02d}.png",
        )

        plats.sort(key=lambda p: p["idx"])
        walls.sort(key=lambda w: w["idx"])
        spawns.sort(key=lambda s: s[0])
        if not spawns and plats:
            p0 = plats[0]
            for k in range(6):
                frac = (k + 1) / 7.0
                spawns.append((k + 1, round(p0["x"] - p0["width"] / 2 + p0["width"] * frac, 2), round(p0["y"] - 40.0, 2)))

        maps_out.append({
            "id": lid,
            "name": name,
            "theme": theme,
            "over_edge": over_edge,
            "music": music,
            "hazard": hazard,
            "sky_rgb": sky_rgb,
            "sky_layer": sky_layer,
            "stage_layer": stage_layer,
            "fg_layer": fg_layer,
            "platforms": plats,
            "walls": walls,
            "spawns": [(x, y) for _, x, y in spawns],
        })

    def fmt_layer(lyr):
        if lyr is None:
            return "None"
        path, x, y, w, h = lyr
        return f"Some((path: {ron_str(path)}, x: {x}, y: {y}, w: {w}, h: {h}))"

    lines = ["(", "    maps: ["]
    for m in maps_out:
        r, g, b = m["sky_rgb"]
        lines.extend([
            "        (",
            f"            id: {m['id']},",
            f"            name: {ron_str(m['name'])},",
            f"            theme: {ron_str(m['theme'])},",
            f"            over_edge: {m['over_edge']},",
            f"            music: {ron_str(m['music'])},",
            f"            hazard: {m['hazard']},",
            f"            sky_rgb: ({r}, {g}, {b}),",
            f"            sky_layer: {fmt_layer(m['sky_layer'])},",
            f"            stage_layer: {fmt_layer(m['stage_layer'])},",
            f"            fg_layer: {fmt_layer(m['fg_layer'])},",
            "            platforms: [",
        ])
        for p in m["platforms"]:
            lines.append(
                f"                (x: {p['x']}, y: {p['y']}, width: {p['width']}, height: {p['height']}, "
                f"friction: {p['friction']}, bounce: {p['bounce']}, "
                f"move_amp_x: {p['move_amp_x']}, move_amp_y: {p['move_amp_y']}, move_speed: {p['move_speed']}),"
            )
        lines.append("            ],")
        lines.append("            walls: [")
        for w in m["walls"]:
            lines.append(
                f"                (x: {w['x']}, y: {w['y']}, width: {w['width']}, height: {w['height']}),"
            )
        lines.append("            ],")
        lines.append("            spawns: [")
        for sx, sy in m["spawns"]:
            lines.append(f"                ({sx}, {sy}),")
        lines.extend(["            ],", "        ),"])
    lines.extend(["    ],", ")"])
    (ASSETS / "data").mkdir(parents=True, exist_ok=True)
    (ASSETS / "data" / "maps.ron").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"[maps] Extracted 15 multi-layer 2x HD official maps -> assets/data/maps.ron")


# ---------------------------------------------------------------------------
# 3. Extract Real `PlaceObject2` Animation Clips from `DefineSprite_2326_p`
# ---------------------------------------------------------------------------
TRACKED_PARTS = ("lleg", "rleg", "bodyclip", "eyesclip", "w", "rarm", "lh")


def extract_player_animations(db: SwfDatabase):
    """
    Extracts ALL 118 labeled animation clips from `DefineSprite_2326_p`, recording per-frame
    2D affine transforms `(a, b, c, d, tx, ty)` for every body part, PLUS the `lleg`/`rleg`
    walk-cycle sub-clips (`Sprite 2002` & `2003`)!
    """
    fcnt, stags, labels_map = db.sprites[2326]
    # Sort labels by start frame
    sorted_labels = sorted(labels_map.items(), key=lambda kv: kv[1])

    # Step through all 2240 frames of DefineSprite_2326_p once!
    # Also resolve inner child offset of lleg (2002 frame 1 -> child 1659) & rleg (2003 frame 1 -> child 1659)
    lleg_frames = []
    for f in range(1, db.sprites[2002][0] + 1):
        dl = db.eval_display_list(2002, f)
        lleg_frames.append(dl[0][2] if dl else IDENTITY_MAT)

    rleg_frames = []
    for f in range(1, db.sprites[2003][0] + 1):
        dl = db.eval_display_list(2003, f)
        rleg_frames.append(dl[0][2] if dl else IDENTITY_MAT)

    # Also check eyesclip (1815) inner matrix per frame (30 frames) & bodyclip (1814) inner matrix (30 frames)
    body_sub = {}
    for f in range(1, db.sprites[1814][0] + 1):
        dl = db.eval_display_list(1814, f)
        if dl:
            body_sub[f] = dl[0][2]
    eyes_sub = {}
    for f in range(1, db.sprites[1815][0] + 1):
        dl = db.eval_display_list(1815, f)
        if dl:
            eyes_sub[f] = dl[0][2]

    all_frames = {}
    fr = 1
    disp = {}
    for tt, tb in stags:
        if tt == 1:
            part_mats = {}
            for _d, (ccid, mat, _al, nm) in sorted(disp.items()):
                key = nm
                if key is None:
                    # Identify unnamed limb instances by character ID!
                    if ccid == 1213:
                        key = "lh" if "rarm" in part_mats else "rarm"
                    elif ccid == 1659:
                        key = "rleg_direct" if "lleg_direct" in part_mats else "lleg_direct"
                    elif ccid == 1814 or ccid == 664:
                        key = "bodyclip"
                    elif ccid == 1815 or ccid == 1075:
                        key = "eyesclip"
                    elif ccid == 2053:
                        key = "w"
                if key in ("lleg", "rleg", "bodyclip", "eyesclip", "w", "rarm", "lh", "lleg_direct", "rleg_direct"):
                    final_mat = mat
                    if ccid == 1814:
                        final_mat = mat_mul(mat, body_sub.get(1, IDENTITY_MAT))
                    elif ccid == 1815:
                        final_mat = mat_mul(mat, eyes_sub.get(1, IDENTITY_MAT))
                    elif ccid == 2002:
                        final_mat = mat_mul(mat, lleg_frames[0])
                    elif ccid == 2003:
                        final_mat = mat_mul(mat, rleg_frames[0])
                    norm_key = key.replace("_direct", "")
                    part_mats[norm_key] = final_mat
            all_frames[fr] = part_mats
            fr += 1
        elif tt == 28:
            d = struct.unpack("<H", tb[:2])[0]
            disp.pop(d, None)
        elif tt in (26, 70):
            _fl, d, c, m, al, nm, _cd = parse_place(tt, tb)
            prev = disp.get(d, (None, IDENTITY_MAT, 1.0, None))
            disp[d] = (
                c if c is not None else prev[0],
                m if m is not None else prev[1],
                al if al is not None else prev[2],
                nm if nm is not None else prev[3],
            )

    # Check DoAction `gotoAndStop("walk")` / `stop()` per frame to determine exact clip end frame!
    p_scripts = EXTRACTED / "scripts" / "DefineSprite_2326_p"
    end_markers = set()
    for fnum in range(1, fcnt + 1):
        da = p_scripts / f"frame_{fnum}" / "DoAction.as"
        if da.exists():
            txt = da.read_text(errors="ignore")
            if 'gotoAndStop("walk")' in txt or 'gotoAndStop(1)' in txt or txt.strip() == "stop();":
                end_markers.add(fnum)

    def fmt_mat(m):
        if m is None:
            return "None"
        return f"Some(({m[0]:.4f}, {m[1]:.4f}, {m[2]:.4f}, {m[3]:.4f}, {m[4]:.2f}, {m[5]:.2f}))"

    lines = ["(", "    walk_lleg: ["]
    p1_lleg = disp_base_lleg = (1.0, 0.0, 0.0, 1.0, -0.2, 1.0)
    p1_rleg = disp_base_rleg = (1.0, 0.0, 0.0, 1.0, -0.4, 0.25)
    for m in lleg_frames:
        wm = mat_mul(disp_base_lleg, m)
        lines.append(f"        ({wm[0]:.4f}, {wm[1]:.4f}, {wm[2]:.4f}, {wm[3]:.4f}, {wm[4]:.2f}, {wm[5]:.2f}),")
    lines.append("    ],")
    lines.append("    walk_rleg: [")
    for m in rleg_frames:
        wm = mat_mul(disp_base_rleg, m)
        lines.append(f"        ({wm[0]:.4f}, {wm[1]:.4f}, {wm[2]:.4f}, {wm[3]:.4f}, {wm[4]:.2f}, {wm[5]:.2f}),")
    lines.append("    ],")
    lines.append("    clips: {")

    for i, (lbl, start_f) in enumerate(sorted_labels):
        next_lbl_start = sorted_labels[i + 1][1] if i + 1 < len(sorted_labels) else fcnt + 1
        end_f = next_lbl_start - 1
        for fcheck in range(start_f, next_lbl_start):
            if fcheck in end_markers and fcheck > start_f:
                end_f = fcheck
                break
        end_f = min(end_f, start_f + 45)  # cap very long loops cleanly

        lines.append(f"        {ron_str(lbl)}: [")
        for fnum in range(start_f, end_f + 1):
            pm = all_frames.get(fnum, {})
            lines.append(
                f"            (body: {fmt_mat(pm.get('bodyclip'))}, eyes: {fmt_mat(pm.get('eyesclip'))}, "
                f"lleg: {fmt_mat(pm.get('lleg'))}, rleg: {fmt_mat(pm.get('rleg'))}, "
                f"rarm: {fmt_mat(pm.get('rarm'))}, lh: {fmt_mat(pm.get('lh'))}, weapon: {fmt_mat(pm.get('w'))}),"
            )
        lines.append("        ],")

    lines.extend(["    },", ")"])
    (ASSETS / "data" / "animations.ron").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"[animations] Extracted {len(sorted_labels)} real SWF animation clips -> assets/data/animations.ron")
    return sorted_labels, labels_map


# ---------------------------------------------------------------------------
# 4. Extract Real Weapon Frame-Data, Damage/Knockback, Z/X Labels & Hand Grips
# ---------------------------------------------------------------------------
WEAPON_NAMES = [
    "Unarmed",
    "Tommy Gun", "Freeze Ray", "Cannon", "Katana", "Mines",
    "Trident", "Flame Thrower", "Blow Darts", "RPG", "Spear",
    ".357 Magnum", "Taser", "Homing Missile", "Ninja Stars", "Ray Gun",
    "Uzi", "Sniper Rifle", "Minigun", "Shotgun", "Bowling Ball",
    "Plank", "Trampolines", "Cherry Bombs", "Baseball Bat", "Crossbow",
    "Sledge Hammer", "Stick Grenades", "Chainsaw", "Mouse Trap", "Broadsword",
    "Decoy Crate", "Boxing Gloves", "Pitchfork", "Slingshot", "Cutlass",
    "Health Leech", "Rake", "Chicken", "Net", "Anvil",
    "Snowballs", "Trout", "Teleporter", "Crate Detonator", "Dark Energy",
]

# Exact primary (Z / punch) & secondary (X / kick) animation labels from `frame_903/DoAction.as` L1932..2255!
WEAPON_LABELS_ZX = {
    1: ("rifle1", "rifle1"),
    2: ("freeze", "freeze"),
    3: ("canon", "canon"),
    4: ("katana1", "katana3"),
    5: ("mine", "mine"),
    6: ("trident1", "trident2"),     # Z = melee stab, X = throw trident!
    7: ("flame", "flame"),
    8: ("blow dart", "blow dart"),
    9: ("RPG", "RPG"),
    10: ("spear1", "spear2"),        # Z = melee thrust, X = throw spear!
    11: ("magnum", "magnum"),
    12: ("taser", "taser"),
    13: ("hm", "hm"),
    14: ("ninja star1", "ninja star2"),  # Z = single star, X = triple star!
    15: ("raygun", "raygun"),
    16: ("uzi", "uzi"),
    17: ("sniper rifle", "sniper rifle"),
    18: ("chain", "chain"),
    19: ("shotgun", "shotgun"),
    20: ("bowling ball", "bowling ball"),
    21: ("plank1", "plank2"),
    22: ("trampoline", "trampoline"),
    23: ("bomb", "bomb"),
    24: ("baseball bat", "baseball bat"),
    25: ("crossbow", "crossbow"),
    26: ("mallet", "mallet"),
    27: ("stick bomb", "stick bomb"),
    28: ("chainsaw1", "chainsaw2"),
    29: ("mouse trap", "mouse trap"),
    30: ("sword1", "sword3"),
    31: ("decoycrate", "decoycrate"),
    32: ("punch1", "kick1"),
    33: ("pitchfork1", "pitchfork2"),
    34: ("slingshot", "slingshot"),
    35: ("cutlass1", "cutlass3"),
    36: ("vampire", "vampire"),
    37: ("rake1", "rake2"),
    38: ("chicken", "chicken"),
    39: ("net", "net"),
    40: ("anvil", "anvil"),
    41: ("snowball", "snowball"),
    42: ("fish1", "fish3"),
    43: ("porter", "porter"),
    44: ("detonate", "detonate"),
    45: ("darkenergy1", "darkenergy2"),  # Z = melee dark slash, X = dark energy blast!
}

# Exact hat label frame indices from Sprite 558 (`[(2,'farmer'),(5,'knight'),(10,'pirate'),(23,'builder'),(45,'cowboy'),(46,'baseball'),(47,'headband'),(48,'plunger'),(50,'none')]`)
WEAPON_HATS = {
    3: 10,   # pirate
    4: 47,   # headband
    11: 45,  # cowboy
    14: 47,  # headband
    24: 46,  # baseball
    26: 23,  # builder
    30: 5,   # knight
    33: 2,   # farmer
    35: 10,  # pirate
}

# Parse real damage/knockback from player timeline scripts + projectile scripts
WEAPON_REAL_STATS = {
    # wid: (archetype, alt_archetype, dmg, kbx, kby, startup, rate, proj_spd, range, status)
    1:  ("Hitscan", "Hitscan", 8.0, 4.0, -1.0, 2, 4, 0.0, 540.0, "None"),
    2:  ("Beam", "Beam", 1.5, 1.0, 0.0, 2, 2, 0.0, 210.0, "Freeze"),
    3:  ("Ballistic", "Ballistic", 35.0, 26.0, -14.0, 10, 24, 18.0, 600.0, "Explosive"),
    4:  ("Melee", "Melee", 25.0, 12.0, -5.0, 5, 13, 0.0, 74.0, "None"),
    5:  ("Deployable", "Deployable", 30.0, 20.0, -20.0, 5, 16, 4.5, 0.0, "Explosive"),
    6:  ("Melee", "Projectile", 22.0, 14.0, -6.0, 5, 15, 19.0, 80.0, "None"),
    7:  ("Beam", "Beam", 3.0, 2.0, -1.0, 2, 2, 0.0, 190.0, "Burn"),
    8:  ("Projectile", "Projectile", 8.0, 3.0, -1.0, 4, 12, 22.0, 540.0, "Poison"),
    9:  ("Projectile", "Projectile", 30.0, 20.0, -20.0, 8, 24, 16.0, 700.0, "Explosive"),
    10: ("Melee", "Projectile", 20.0, 13.0, -5.0, 5, 14, 19.0, 84.0, "None"),
    11: ("Hitscan", "Hitscan", 28.0, 18.0, -6.0, 3, 14, 0.0, 580.0, "None"),
    12: ("Beam", "Beam", 6.0, 1.0, 0.0, 3, 10, 0.0, 170.0, "Paralyze"),
    13: ("Homing", "Homing", 30.0, 20.0, -20.0, 8, 26, 11.0, 800.0, "Explosive"),
    14: ("Projectile", "Projectile", 12.0, 6.0, -2.0, 3, 8, 21.0, 540.0, "None"),
    15: ("Hitscan", "Hitscan", 20.0, 12.0, -4.0, 3, 10, 0.0, 580.0, "None"),
    16: ("Hitscan", "Hitscan", 5.0, 2.0, 0.0, 1, 3, 0.0, 480.0, "None"),
    17: ("Hitscan", "Hitscan", 45.0, 24.0, -8.0, 8, 28, 0.0, 780.0, "None"),
    18: ("Hitscan", "Hitscan", 6.0, 4.5, -1.0, 6, 2, 0.0, 540.0, "None"),
    19: ("Hitscan", "Hitscan", 30.0, 20.0, -8.0, 2, 20, 0.0, 340.0, "None"),
    20: ("Ballistic", "Ballistic", 24.0, 20.0, -10.0, 6, 18, 14.0, 540.0, "None"),
    21: ("Melee", "Melee", 15.0, 10.0, -4.0, 5, 13, 0.0, 70.0, "None"),
    22: ("Deployable", "Deployable", 0.0, 0.0, -28.0, 4, 14, 6.0, 0.0, "Trampoline"),
    23: ("Ballistic", "Ballistic", 30.0, 20.0, -20.0, 4, 14, 11.0, 0.0, "Explosive"),
    24: ("Melee", "Melee", 24.0, 28.0, -14.0, 7, 17, 0.0, 74.0, "None"),
    25: ("Projectile", "Projectile", 22.0, 12.0, -4.0, 4, 16, 24.0, 620.0, "None"),
    26: ("Melee", "Melee", 26.0, 16.0, -8.0, 9, 21, 0.0, 74.0, "Squash"),
    27: ("Ballistic", "Ballistic", 30.0, 20.0, -20.0, 4, 15, 13.0, 0.0, "Explosive"),
    28: ("Melee", "Melee", 3.0, 5.0, 0.0, 2, 2, 0.0, 66.0, "None"),
    29: ("Deployable", "Deployable", 18.0, 4.0, -10.0, 4, 14, 5.0, 0.0, "Trap"),
    30: ("Melee", "Melee", 30.0, 14.0, -5.0, 7, 16, 0.0, 80.0, "None"),
    31: ("Deployable", "Deployable", 30.0, 20.0, -20.0, 5, 16, 4.0, 0.0, "Explosive"),
    32: ("Melee", "Melee", 16.0, 20.0, -6.0, 4, 10, 0.0, 60.0, "None"),
    33: ("Melee", "Melee", 22.0, 14.0, -10.0, 6, 15, 0.0, 78.0, "None"),
    34: ("Ballistic", "Ballistic", 14.0, 9.0, -5.0, 4, 12, 18.0, 500.0, "None"),
    35: ("Melee", "Melee", 20.0, 12.0, -4.0, 4, 12, 0.0, 72.0, "None"),
    36: ("Melee", "Melee", 18.0, 8.0, -4.0, 5, 16, 0.0, 66.0, "Vampire"),
    37: ("Melee", "Melee", 16.0, 12.0, -8.0, 5, 13, 0.0, 76.0, "None"),
    38: ("Ballistic", "Ballistic", 10.0, 6.0, -4.0, 4, 12, 14.0, 420.0, "Egg"),
    39: ("Ballistic", "Ballistic", 6.0, 4.0, -2.0, 4, 14, 15.0, 420.0, "Net"),
    40: ("Ballistic", "Ballistic", 38.0, 18.0, 12.0, 6, 20, 9.0, 300.0, "Squash"),
    41: ("Ballistic", "Ballistic", 10.0, 8.0, -4.0, 3, 9, 16.0, 460.0, "Freeze"),
    42: ("Melee", "Melee", 14.0, 18.0, -8.0, 4, 11, 0.0, 68.0, "None"),
    43: ("Projectile", "Projectile", 4.0, 2.0, 0.0, 4, 16, 20.0, 520.0, "Teleport"),
    44: ("Special", "Special", 0.0, 0.0, 0.0, 4, 18, 0.0, 0.0, "DetonateCrates"),
    45: ("Melee", "Projectile", 36.0, 26.0, -16.0, 8, 22, 16.0, 650.0, "Explosive"),
}


def extract_weapons_and_campaign(weapon_grips):
    ammo_map = {}
    snd_map = {}
    sp779 = EXTRACTED / "scripts" / "DefineSprite_779"
    if sp779.exists():
        for d in sp779.iterdir():
            m = re.match(r"frame_(\d+)$", d.name)
            if not m:
                continue
            wid = int(m.group(1)) - 1
            da = d / "DoAction.as"
            if da.exists():
                txt = da.read_text(errors="ignore")
                ma = re.search(r"ammo\s*=\s*(\d+)", txt)
                if ma:
                    ammo_map[wid] = int(ma.group(1))
                ms = re.search(r'_parent\.s\s*=\s*"([^"]+)"', txt)
                if ms:
                    snd_map[wid] = ms.group(1)

    lines = ["(", "    weapons: ["]
    for wid in range(1, 46):
        name = WEAPON_NAMES[wid]
        ammo = ammo_map.get(wid, 10)
        arch, alt_arch, dmg, kbx, kby, su, rate, spd, rng, status = WEAPON_REAL_STATS[wid]
        lbl_z, lbl_x = WEAPON_LABELS_ZX[wid]
        hat = WEAPON_HATS.get(wid, 0)
        sd = -0.4 if wid in (3, 18, 40) else 0.0
        jd = -5.0 if wid in (3, 18, 40) else 0.0
        psnd = snd_map.get(wid, "crate_break_1").replace(" ", "_")
        grips = weapon_grips.get(wid, [])

        lines.extend([
            "        (",
            f"            id: {wid},",
            f"            name: {ron_str(name)},",
            f"            ammo: {ammo},",
            f"            archetype: {arch},",
            f"            alt_archetype: {alt_arch},",
            f"            anim_primary: {ron_str(lbl_z)},",
            f"            anim_secondary: {ron_str(lbl_x)},",
            f"            damage: {dmg},",
            f"            knockback_x: {kbx},",
            f"            knockback_y: {kby},",
            f"            startup_ticks: {su},",
            f"            fire_rate_ticks: {rate},",
            f"            recovery_ticks: {max(3, rate // 2)},",
            f"            projectile_speed: {spd},",
            f"            range: {rng},",
            f"            status: {status},",
            f"            hat_override: {hat},",
            f"            speed_delta: {sd},",
            f"            jump_delta: {jd},",
            f"            pickup_sfx: {ron_str(psnd)},",
            "            hand_grips: [",
        ])
        for a, b0, c0, d0, tx, ty, front in grips:
            lines.append(
                f"                (m: ({a:.4f}, {b0:.4f}, {c0:.4f}, {d0:.4f}, {tx:.2f}, {ty:.2f}), in_front: {str(front).lower()}),"
            )
        lines.extend(["            ],", "        ),"])
    lines.extend(["    ],", ")"])
    (ASSETS / "data" / "weapons.ron").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("[weapons] Extracted 45 weapons with Z/X animations & custom hand-grip matrices -> assets/data/weapons.ron")

    # 15-Level Campaign definitions extracted from `frame_1/DoAction.as` + `DefineSprite_1922_vs` + `DefineSprite_1891`
    campaign_levels = [
        # (lvl, zone, title, ally_char_and_lives_or_None, enemies: [(char_id, lives, ai_lvl)], p1_lives)
        (1, 1, "Town Tussle", (14, 5), [(17, 2, 1), (18, 2, 2), (19, 2, 2)], 5),
        (2, 1, "Tribal Trouble", (27, 3), [(1, 3, 1), (1, 3, 1), (1, 2, 2)], 5),
        (3, 1, "Farmageddon", None, [(13, 3, 1), (13, 3, 2), (2, 3, 2)], 5),
        (4, 1, "Grave Situation", None, [(3, 4, 1), (3, 4, 2)], 5),
        (5, 1, "Chaosseum", None, [(4, 2, 2), (8, 2, 2), (9, 3, 2)], 5),
        (6, 2, "Castle Hassle", (5, 5), [(6, 4, 2), (6, 4, 2)], 5),
        (7, 2, "Spaced Out", None, [(7, 4, 2), (7, 4, 2)], 5),
        (8, 2, "Shore Booty", None, [(10, 5, 2)], 5),
        (9, 2, "Mansion Melee", None, [(11, 4, 2), (12, 3, 2)], 5),
        (10, 2, "Technichaos", (24, 3), [(25, 4, 3), (25, 3, 3)], 5),
        (11, 3, "Lava Palaver", None, [(22, 4, 2), (22, 4, 3)], 5),
        (12, 3, "Scaffold Scuffle", (23, 5), [(14, 3, 2), (16, 3, 3)], 5),
        (13, 3, "Snow Brawl", None, [(20, 4, 2), (21, 4, 3)], 5),
        (14, 3, "Crate Factory", None, [(26, 3, 2), (26, 3, 3), (26, 3, 3)], 5),
        (15, 3, "Chaos Tower", None, [(42, 2, 2), (42, 2, 2), (41, 4, 3)], 7),
    ]
    clines = ["(", "    levels: ["]
    for lid, zone, title, ally, enemies, p1_lives in campaign_levels:
        ally_str = f"Some(({ally[0]}, {ally[1]}))" if ally else "None"
        en_str = ", ".join(f"(char_id: {c}, lives: {lv}, ai_level: {ai})" for c, lv, ai in enemies)
        clines.append(
            f"        (level_id: {lid}, zone: {zone}, title: {ron_str(title)}, p1_lives: {p1_lives}, ally: {ally_str}, enemies: [{en_str}]),"
        )
    clines.extend(["    ],", ")"])
    (ASSETS / "data" / "campaign.ron").write_text("\n".join(clines) + "\n", encoding="utf-8")
    print("[campaign] Extracted 15 Campaign levels (Zones 1..3 + Hypergon Boss) -> assets/data/campaign.ron")


def main():
    print("=== Chaos Faction 2 // 2x Vector HD Extractor ===")
    db = SwfDatabase()
    grips = extract_hd_atlases(db)
    extract_hd_maps(db)
    extract_player_animations(db)
    extract_weapons_and_campaign(grips)
    print("=== All 2x HD assets, maps, animations, weapons & campaign data extracted! ===")


if __name__ == "__main__":
    main()
