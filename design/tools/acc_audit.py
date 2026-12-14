"""Accessory audit: composites every accessory overlay on every Pip frame (main + mini) from the PNGs on disk.
Run: py -I design/tools/acc_audit.py <tag>   -> design/acc-audit-<tag>.png (8x, dark #202020 top / light #F3F3F3 bottom)
Also prints automatic checks: overlay pixels on eyes/mouth, overlay touching the frame edge, and per-frame vertical drift
of the accessory relative to the head (a 1 px jump shows up here even when the eye can't see it)."""
import json, os, sys
from PIL import Image

D = os.path.join(os.path.dirname(__file__), "..")
SP = os.path.join(D, "sprites")
EYE = (0x2B, 0x17, 0x10); CREAM = (0xFF, 0xF4, 0xEC)
BODYC = {(0xDB, 0x76, 0x50), (0xF3, 0xA2, 0x7C)}   # BODY, HI (not SHADE: arms are SHADE)
OUTLINES = {(0x3E, 0x1D, 0x12), (0x7A, 0x3A, 0x20), (38, 38, 38), (74, 74, 74), (0x2B, 0x17, 0x10), (28, 28, 28)}   # last two: FRAME (cat ears' own rim) and its stale grey
PIP = {(0xDB, 0x76, 0x50), (0xBC, 0x5A, 0x36), (0xF3, 0xA2, 0x7C), (0x9A, 0x43, 0x2A), (0x3E, 0x1D, 0x12), (0x7A, 0x3A, 0x20), EYE,
       (144, 144, 144), (115, 115, 115), (182, 182, 182), (90, 90, 90), (38, 38, 38), (74, 74, 74), (28, 28, 28)}   # body ramp + outline (+ stale greys)
FLAT = {"glasses"}          # frame drawn without outline on purpose
ARM_MASKED = {"bandana"}   # tails hide behind raised arms, so width may differ by pose
LONE_OK = set()
MAIN = ["asleep", "thinking", "typing", "searching", "running", "needs-permission", "done", "error", "stale"]
MINI = ["asleep", "working", "thinking", "needs-permission", "done"]

def frames(path, size):
    im = Image.open(path).convert("RGBA")
    return [im.crop((i * size, 0, (i + 1) * size, size)) for i in range(im.width // size)]

def opaque(im): return {(x, y) for y in range(im.height) for x in range(im.width) if im.getpixel((x, y))[3]}

def head_top(im, mini):
    """first row with a wide run of body colour (skips the tuft); stale is grey so fall back to any opaque wide row"""
    need = 5 if mini else 8
    for y in range(im.height):
        row = [im.getpixel((x, y)) for x in range(im.width)]
        if sum(1 for p in row if p[3] and (p[:3] in BODYC or (p[0] == p[1] == p[2] and 120 < p[0] < 200))) >= need: return y
    return None

def face(im, mini):
    """eye/mouth ink and eye glints inside the head columns (also their grey values in the greyscale stale frame)"""
    lo, hi = (3, 10) if mini else (5, 18)
    ink = {EYE, CREAM, (28, 28, 28), (246, 246, 246)}
    return {(x, y) for (x, y) in opaque(im) if lo <= x <= hi and im.getpixel((x, y))[:3] in ink}

def check(acc):
    issues = []
    for mini, states, size in ((False, MAIN, 24), (True, MINI, 14)):
        pre = "mini-" if mini else ""
        for st in states:
            base = frames(os.path.join(SP, f"{pre}{st}.png"), size)
            ov = frames(os.path.join(SP, "acc", f"{acc}-{pre}{st}.png"), size)
            if len(ov) != len(base): issues.append(f"{pre}{st}: {len(ov)} frames vs base {len(base)}"); continue
            rel, xs = [], []
            for i, (b, o) in enumerate(zip(base, ov)):
                op = opaque(o)
                if not op: issues.append(f"{pre}{st}[{i}]: empty overlay"); continue
                hit = face(b, mini) & op
                # pixels of the face the overlay paints with a DIFFERENT colour = covered (glasses may re-ink the same eye colour)
                hit = {p for p in hit if o.getpixel(p)[:3] != b.getpixel(p)[:3]}
                if hit: issues.append(f"{pre}{st}[{i}]: covers face px {sorted(hit)}")
                # content (not outline) on the border means its outline is cut off, unless it only recolours Pip's own border pixel (the cowlick tip)
                edge = {p for p in op if (p[0] in (0, size - 1) or p[1] in (0, size - 1)) and o.getpixel(p)[:3] not in OUTLINES and not b.getpixel(p)[3]}
                if edge: issues.append(f"{pre}{st}[{i}]: touches frame edge {sorted(edge)[:4]}")
                # effects: never paint over the amber "!", sparkles, Zs, dots, magnifier, speed lines, keyboard
                fx = sorted(p for p in op if b.getpixel(p)[3] and b.getpixel(p)[:3] not in PIP and p not in face(b, mini))
                if fx: issues.append(f"{pre}{st}[{i}]: covers effect px {fx[:6]}")
                # outline gap: accessory colour sitting directly on the background (no outline, no Pip pixel next to it)
                if acc not in FLAT:
                    gap = sorted(p for p in op if o.getpixel(p)[:3] not in OUTLINES and any(
                        0 <= q[0] < size and 0 <= q[1] < size and not o.getpixel(q)[3] and not b.getpixel(q)[3]
                        for q in ((p[0]+1, p[1]), (p[0]-1, p[1]), (p[0], p[1]+1), (p[0], p[1]-1))))
                    if gap: issues.append(f"{pre}{st}[{i}]: outline gap at {gap[:6]}")
                # stray pixel: a content pixel with no content neighbour (8-way)
                cont = {p for p in op if o.getpixel(p)[:3] not in OUTLINES}
                lone = sorted(p for p in cont if not any((p[0]+dx_, p[1]+dy_) in cont for dx_ in (-1, 0, 1) for dy_ in (-1, 0, 1) if dx_ or dy_))
                if lone and acc not in LONE_OK: issues.append(f"{pre}{st}[{i}]: lone pixel(s) {lone}")
                fxb = {p for p in opaque(b) if b.getpixel(p)[:3] not in PIP and p not in face(b, mini)}
                touch = any((p[0]+u, p[1]+v) in cont for p in fxb for u, v in ((1, 0), (-1, 0), (0, 1), (0, -1)))
                xs.append(None if touch or not cont else (min(x for x, _ in cont), max(x for x, _ in cont)))   # frames where an effect sits in front are skipped
                ht = head_top(b, mini)
                body = [y for (x, y) in op if o.getpixel((x, y))[:3] not in OUTLINES]   # content, not outline (outline can be cut at the top edge)
                rel.append(None if ht is None or not body else min(body) - ht)
            if acc not in ARM_MASKED and len({x for x in xs if x}) > 1: issues.append(f"{pre}{st}: x-extent changes by frame {xs}")
            if len({r for r in rel if r is not None}) > 1: issues.append(f"{pre}{st}: top-vs-head offset varies by frame {rel}")
    ic = Image.open(os.path.join(SP, "acc", f"icon-{acc}.png")).convert("RGBA")
    if ic.size != (12, 12): issues.append(f"icon size {ic.size}")
    edge = sorted(p for p in opaque(ic) if (p[0] in (0, 11) or p[1] in (0, 11)) and ic.getpixel(p)[:3] not in OUTLINES)
    if edge: issues.append(f"icon: content on the border (outline cut) {edge[:6]}")
    return issues

def sheet(tag, order, sc=8, pad=3):
    cols = []
    for st in MAIN: cols += [(False, st, i) for i in range(len(frames(os.path.join(SP, f"{st}.png"), 24)))]
    cols.append(None)
    for st in MINI: cols += [(True, st, i) for i in range(len(frames(os.path.join(SP, f"mini-{st}.png"), 14)))]
    cols += [None, "icon"]
    cw = 24 + pad
    W = pad + sum(cw if c not in (None,) else 6 for c in cols)
    rows = [None] + order
    Hh = pad + len(rows) * cw
    out = Image.new("RGB", (W * sc, Hh * sc * 2))
    for ti, bg in enumerate(((0x20, 0x20, 0x20, 255), (0xF3, 0xF3, 0xF3, 255))):
        im = Image.new("RGBA", (W, Hh), bg)
        for r, acc in enumerate(rows):
            y = pad + r * cw; x = pad
            for c in cols:
                if c is None: x += 6; continue
                if c == "icon":
                    if acc: im.alpha_composite(Image.open(os.path.join(SP, "acc", f"icon-{acc}.png")).convert("RGBA"), (x + 6, y + 6))
                    x += cw; continue
                mini, st, i = c; pre = "mini-" if mini else ""; size = 14 if mini else 24; off = 5 if mini else 0
                im.alpha_composite(frames(os.path.join(SP, f"{pre}{st}.png"), size)[i], (x + off, y + off))
                if acc: im.alpha_composite(frames(os.path.join(SP, "acc", f"{acc}-{pre}{st}.png"), size)[i], (x + off, y + off))
                x += cw
        out.paste(im.resize((W * sc, Hh * sc), Image.NEAREST).convert("RGB"), (0, ti * Hh * sc))
    path = os.path.join(D, f"acc-audit-{tag}.png"); out.save(path); return path

def taskbar(order):
    """design/accessories-sheet.png: every accessory at real 1x on a 48 px dark and light taskbar (main Pips cycling states, then minis),
    then the same bars at 2x (200% display scaling), the way the app shows them (integer scale, nearest neighbour)."""
    sts = ["thinking", "typing", "searching", "running", "done", "asleep", "needs-permission", "error", "thinking", "done", "typing", "searching"]
    msts = ["working", "thinking", "done", "asleep", "working", "needs-permission"] * 2
    W = 12 + len(order) * 28 + 16 + len(order) * 18 + 8
    bars = []
    for bg in ((0x20, 0x20, 0x20, 255), (0xF3, 0xF3, 0xF3, 255)):
        bar = Image.new("RGBA", (W, 48), bg); x = 12
        for k, a in enumerate(order):
            st = sts[k % len(sts)]
            bar.alpha_composite(frames(os.path.join(SP, f"{st}.png"), 24)[0], (x, 12))
            bar.alpha_composite(frames(os.path.join(SP, "acc", f"{a}-{st}.png"), 24)[0], (x, 12)); x += 28
        x += 16
        for k, a in enumerate(order):
            st = msts[k]
            bar.alpha_composite(frames(os.path.join(SP, f"mini-{st}.png"), 14)[0], (x, 17))
            bar.alpha_composite(frames(os.path.join(SP, "acc", f"{a}-mini-{st}.png"), 14)[0], (x, 17)); x += 18
        bars.append(bar)
    out = Image.new("RGB", (W * 2, 48 + 96 * 2))   # top: 1x dark | 1x light; below: each bar at 2x
    out.paste(bars[0].convert("RGB"), (0, 0)); out.paste(bars[1].convert("RGB"), (W, 0))
    for i, b in enumerate(bars): out.paste(b.resize((W * 2, 96), Image.NEAREST).convert("RGB"), (0, 48 + i * 96))
    path = os.path.join(D, "accessories-sheet.png"); out.save(path); return path

if __name__ == "__main__":
    tag = sys.argv[1] if len(sys.argv) > 1 else "after"
    order = json.load(open(os.path.join(SP, "accessories.json")))["order"]
    print(sheet(tag, order))
    if tag == "after": print(taskbar(order))
    for a in order:
        iss = check(a)
        print(f"{a}: {len(iss)} issue(s)"); [print("  " + s) for s in iss]
