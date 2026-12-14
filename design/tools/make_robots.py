"""Robot (Codex session) and drone (subagent) sprites. SUPERSEDED: do not run (it overwrites sprites/codex/ with v1 art); kept for STATES/MINIS, which make_robots_v2.py parses.
Overwrites sprites/codex/* with the SAME names, sizes and frame counts: <state>.png (24x24 frames), mini-<state>.png (14x14), tint<1-3>-* (heat: steam).
Also writes sprites/codex/ctx/pack<1-3>-<state>.png (battery overlay, 24x24) and design/sprint8-robots.png (contact sheet)."""
import json, os
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
SPR = os.path.join(HERE, "..", "sprites"); CX = os.path.join(SPR, "codex"); CTX = os.path.join(CX, "ctx")
os.makedirs(CTX, exist_ok=True)
H = lambda s: tuple(int(s[i:i + 2], 16) for i in (1, 3, 5)) + (255,)
OUT, HI, BODY, SHADE = H("#1C222B"), H("#9AA8BA"), H("#6E7C91"), H("#47515F")
SCR, CY, CYD, RIV = H("#0E1A22"), H("#4DD6E8"), H("#2A8FA0"), H("#C0CAD6")
AMB, AMBD, RED = H("#FFB224"), H("#8F5E10"), H("#FF7A6B")
PUFF, PUFE = H("#DCE4EC"), H("#8C99A8")
T = 3  # top row of the antenna bulb; art spans y3..22


class Cv:
    def __init__(s, w, h, grey=False): s.im = Image.new("RGBA", (w, h)); s.w, s.h, s.grey = w, h, grey
    def p(s, x, y, c):
        if 0 <= x < s.w and 0 <= y < s.h:
            if s.grey and c[:3] not in (SCR[:3],): g = int(sum(c[:3]) / 3); c = (int(g * .9 + 20), int(g * .9 + 20), int(g * .9 + 24), 255)
            s.im.putpixel((x, y), c)
    def r(s, x0, y0, x1, y1, c):
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1): s.p(x, y, c)
    def pts(s, pts, c, dx=0, dy=0):
        for x, y in pts: s.p(x + dx, y + dy, c)


def box(c, x0, y0, x1, y1, cut=True):
    """Outlined slate box: HI top/left, SHADE bottom/right, corners cut."""
    c.r(x0, y0, x1, y1, OUT); c.r(x0 + 1, y0 + 1, x1 - 1, y1 - 1, BODY)
    c.r(x0 + 1, y0 + 1, x1 - 1, y0 + 1, HI); c.r(x0 + 1, y0 + 1, x0 + 1, y1 - 1, HI)
    c.r(x0 + 1, y1 - 1, x1 - 1, y1 - 1, SHADE); c.r(x1 - 1, y0 + 2, x1 - 1, y1 - 1, SHADE)
    if cut:
        for x, y in ((x0, y0), (x1, y0), (x0, y1), (x1, y1)): c.p(x, y, (0, 0, 0, 0))


# ---- screen faces: local coords on the 12x6 screen at (6,8) ----
def eyes(o=0, y=1, h=3, col=CY): return [(2 + o + i, y + j, col) for i in (0, 1) for j in range(h)] + [(8 + o + i, y + j, col) for i in (0, 1) for j in range(h)]
def face_for(st, f):
    if st == "asleep": return [(2, 3, CYD), (3, 3, CYD), (8, 3, CYD), (9, 3, CYD)]
    if st == "thinking":
        n = (1, 2, 3, 2)[f]; return [(x + i, y, CY if k < n else CYD) for k, x in enumerate((2, 5, 8)) for i in (0, 1) for y in (2, 3)]
    if st == "typing":
        g = [(1, 1, CY), (2, 2, CY), (1, 3, CY)] + [(x, 1, CYD) for x in range(5, 5 + (3, 5, 6, 4)[f])]
        return g + ([(x, 3, CY) for x in (4, 5, 6)] if f % 2 == 0 else [])
    if st == "searching": return eyes((-1, 0, 1, 0)[f])
    if st == "running":
        o = []
        for base in (0, 6):
            x = (base + f * 3) % 12
            o += [(x, 1, CY), (x + 1, 2, CY), (x, 3, CY)]
        return o
    if st == "needs-permission":
        c = AMB if f % 2 == 0 else AMBD if f == 3 else AMB
        return [(5, y, c) for y in range(0, 4)] + [(6, y, c) for y in range(0, 4)] + [(5, 5, c), (6, 5, c)]
    if st == "done": return [(1, 3, CY), (2, 2, CY), (3, 2, CY), (4, 3, CY), (7, 3, CY), (8, 2, CY), (9, 2, CY), (10, 3, CY)]
    if st == "error": return [(x + a, 1 + b, CYD) for x in (2, 7) for a, b in ((0, 0), (2, 0), (1, 1), (0, 2), (2, 2))]
    if st == "stale": return []
    if st == "blink": return eyes(y=2, h=1)
    return eyes()


def robot(st, f, heat=0, grey=False):
    c = Cv(24, 24, grey)
    dy = {"done": (0, -2, -3, -1), "error": (0, 1), "asleep": (1, 1, 1, 1), "needs-permission": (0, 0, 0, 0), "running": (0, -1, 0, -1), "typing": (0, 0, 0, 0)}.get(st, (0,) * 4)[f]
    ty = T + 17 + (1 if st == "asleep" else 0)  # first tread row; treads stay on the floor
    # treads
    for x0 in (5, 13):
        c.r(x0, 20, x0 + 5, 22, OUT); c.r(x0 + 1, 21, x0 + 4, 21, SHADE)
        for k in range(4): c.p(x0 + 1 + k, 21, RIV if (k + (f if st == "running" else 0)) % 2 == 0 and st in ("running",) else SHADE)
        c.p(x0 + 1, 21, HI) if st != "running" else None
    # torso
    box(c, 6, 16 + dy, 17, 20 + dy - 1 + 0, cut=False)
    c.r(11, 18 + dy, 12, 18 + dy, CYD if st != "stale" else RIV)  # chest light
    # arms
    ar = {"typing": ((17, 18)[f % 2], (18, 17)[f % 2]), }.get(st)
    lt, rt = (17, 17)
    if ar: lt, rt = ar
    if st == "done" and f in (1, 2): lt = rt = 12  # arms up (drawn beside the head)
    for x0, top in ((4, lt), (18, rt)):
        up = (st == "needs-permission" and x0 == 18 and f in (0, 1, 2)) or (st == "done" and f in (1, 2))
        if up:
            w = 20 if x0 == 18 else 2
            yy = (8 if f != 1 else 9) if st == "needs-permission" else 9
            c.r(w, yy + dy, w + 1, yy + dy + 6, OUT) if False else None
            c.r(w, yy + dy, w + 1, yy + dy + 5, OUT); c.r(w + (0 if w == 20 else 0), yy + dy + 1, w + 1, yy + dy + 4, BODY) if False else None
            c.r(w, yy + dy + 1, w + 1, yy + dy + 4, SHADE); c.p(w, yy + dy + 1, HI)
            c.r(x0, 16 + dy, x0 + 1, 17 + dy, OUT); c.r(x0, 17 + dy, x0 + 1, 17 + dy, SHADE) if False else None
            c.r(x0, 17 + dy, x0 + 1, 17 + dy, OUT)
        else:
            c.r(x0, top + dy, x0 + 1, top + dy + 2, OUT); c.r(x0, top + dy + 1, x0 + 1, top + dy + 1, SHADE); c.p(x0, top + dy, HI)
    if st == "searching":  # magnifier in the right hand, bobbing
        yq = 11 + (0, 1, 2, 1)[f]
        c.pts([(1, 0), (2, 0), (0, 1), (3, 1), (0, 2), (3, 2), (1, 3), (2, 3)], RIV, 20, yq); c.r(21, yq + 1, 22, yq + 2, CYD)
        c.pts([(20, 4)], RIV, 0, yq); c.p(19, yq + 5, RIV) if yq + 5 < 17 else None
    # head
    box(c, 4, 6 + dy, 19, 15 + dy)
    c.r(6, 8 + dy, 17, 13 + dy, SCR)
    for y in (9, 11, 13): c.p(5, y + dy, SHADE if not heat else (RED if heat >= 2 else SHADE))  # side vent
    for x, y, col in face_for(st, f): c.p(6 + x, 8 + y + dy, col)
    if st == "stale": c.r(6, 8 + dy, 17, 13 + dy, SCR)
    # antenna
    c.pts([(11, 5), (12, 5)], SHADE, 0, dy)
    pulse = f % 2 == 0
    bulb = {"needs-permission": AMB, "done": CY, "error": SHADE, "asleep": CYD, "stale": SHADE}.get(st, CY if pulse else CYD)
    if heat >= 3: bulb = RED
    c.r(11, 3 + dy, 12, 4 + dy, OUT); c.p(11, 3 + dy, bulb); c.p(12, 3 + dy, bulb); c.p(11, 4 + dy, bulb); c.p(12, 4 + dy, bulb if bulb in (SHADE,) else (CYD if bulb == CY else bulb))
    # fx
    if st == "asleep":
        zy = (10, 8, 6, 4)[f]; c.pts([(0, 0), (1, 0), (2, 0), (1, 1), (0, 2), (1, 2), (2, 2)], CYD if f < 3 else SHADE, 20, zy)
    if st == "done" and f in (1, 2):
        for x, y in ((2, 4), (21, 5), (3, 11 if f == 1 else 8)): c.p(x, y, CY); c.p(x, y - 1, CYD) if False else None
    if st == "running":
        for y in (18, 20 if False else 17): pass
        c.r(0 + (f % 2), 18, 2 + (f % 2), 18, HI); c.r(1 - (f % 2), 14, 3 - (f % 2), 14, HI)
    # steam from the side vent (heat 1-3)
    for k in range(heat):
        y = 9 - ((f * 2 + k * 3) % 8); x = 0 if k % 2 else 1
        c.r(x, y, x + 2, y + 2, PUFE); c.p(x + 1, y + 1, PUFF); c.pts([(0, 0), (2, 0), (0, 2), (2, 2)], PUFE if False else (0, 0, 0, 0), x, y)
    return c.im


def battery(stage, st, f):
    c = Cv(24, 24); dy = {"done": (0, -2, -3, -1), "error": (0, 1), "asleep": (1,) * 4}.get(st, (0,) * 4)[f]
    segs, col = {1: (2, AMB), 2: (1, RED), 3: (0, RED)}[stage]
    c.r(1, 12 + dy, 2, 12 + dy, OUT); c.r(0, 13 + dy, 3, 21 + dy, OUT); c.r(1, 14 + dy, 2, 20 + dy, SCR)
    for k in range(segs): c.r(1, 20 - 2 * k + dy, 2, 20 - 2 * k + dy, col)
    return c.im


def drone(st, f, heat=0):
    c = Cv(14, 14); dy = {"working": (0, 1), "asleep": (2, 2), "needs-permission": (0, 1), "done": (0, -2), "thinking": (0, 1, 0)}[st][f]
    # rotor
    spin = st in ("working", "needs-permission", "thinking", "done")
    if spin: (c.r(2, 3 + dy, 11, 3 + dy, HI), c.p(2, 3 + dy, OUT), c.p(11, 3 + dy, OUT)) if f % 2 == 0 else (c.r(4, 3 + dy, 9, 3 + dy, RIV), c.pts([(2, 4), (11, 4)], SHADE, 0, dy))
    else: c.r(3, 4 + dy, 10, 4 + dy, SHADE)  # rotor stopped, drooping
    c.pts([(6, 4), (7, 4)], SHADE, 0, dy if spin else 0) if spin else None
    # body
    for y, (a, b) in enumerate(((4, 9), (2, 11), (2, 11), (2, 11), (2, 11), (4, 9))):
        yy = 5 + y + dy; c.r(a, yy, b, yy, OUT)
    c.r(3, 6 + dy, 10, 9 + dy, BODY); c.r(5, 6 + dy, 8, 6 + dy, HI) if False else c.r(3, 6 + dy, 7, 6 + dy, HI); c.r(3, 9 + dy, 10, 9 + dy, SHADE); c.r(10, 7 + dy, 10, 9 + dy, SHADE)
    c.r(4, 10 + dy, 9, 10 + dy, SHADE); c.r(4, 10 + dy, 9, 10 + dy, OUT) if False else None
    c.r(4, 6 + dy, 9, 8 + dy, SCR)  # eye socket
    eye = {"needs-permission": AMB}.get(st, CY)
    if st == "asleep": c.r(6, 8 + dy, 7, 8 + dy, CYD)
    elif st == "done": c.pts([(5, 8), (6, 7), (7, 7), (8, 8)], CY, 0, dy)
    elif st == "thinking": c.r(5 + (0, 1, 2)[f], 6 + dy, 6 + (0, 1, 2)[f], 7 + dy, CY)
    else: c.r(6, 7 + dy, 7, 8 + dy, eye)
    # skids
    c.pts([(4, 11), (9, 11)], OUT, 0, 0 if st != "asleep" else 0)
    for k in range(heat): c.p(11 + (k % 2), 2 - ((f + k) % 2) * 0 - k, PUFE if k else PUFF); c.p(11 + (k % 2), 3 - k if False else 2 - k + 1, PUFF)
    if heat >= 3: c.r(6, 7 + dy, 7, 8 + dy, RED) if st not in ("asleep", "done", "thinking") else None
    return c.im


def strip(frames):
    w, h = frames[0].size; s = Image.new("RGBA", (w * len(frames), h))
    for i, fr in enumerate(frames): s.paste(fr, (i * w, 0))
    return s


STATES = {"asleep": 4, "thinking": 4, "typing": 4, "searching": 4, "running": 4, "needs-permission": 4, "done": 4, "error": 2, "stale": 1}
MINIS = {"asleep": 2, "working": 2, "needs-permission": 2, "done": 2, "thinking": 3}
ROB, DR = {}, {}
for n in range(4):
    pre = f"tint{n}-" if n else ""
    for st, k in STATES.items():
        fr = [robot(st, f, n if st != "stale" else 0, grey=st == "stale") for f in range(k)]; ROB[(n, st)] = fr
        if n and st == "stale": continue
        strip(fr).save(os.path.join(CX, f"{pre}{st}.png"))
    for st, k in MINIS.items():
        fr = [drone(st, f, n) for f in range(k)]; DR[(n, st)] = fr; strip(fr).save(os.path.join(CX, f"{pre}mini-{st}.png"))
for stage in (1, 2, 3):
    for st, k in STATES.items():
        if st != "stale": strip([battery(stage, st, f) for f in range(k)]).save(os.path.join(CTX, f"pack{stage}-{st}.png"))
# tint1-typing etc exist in the old set; keep the names (done above). Update states.json note.
meta = json.load(open(os.path.join(SPR, "states.json")))
meta["codex"] = {"path": "codex/<state>.png, codex/mini-<state>.png (drones), codex/tint<1-3>-<state>.png, codex/tint<1-3>-mini-<state>.png, codex/ctx/pack<1-3>-<state>.png",
                 "note": "robots and drones: same sizes, frame counts, fps and anchors as the Pip strips. tint1-3 = overheating (1-3 steam puffs from the side vent); do NOT draw sweat or pant on top. ctx/pack = battery overlay (stage 1 = 70-89% context, 2 = 90-97, 3 = 98+). Accessories are not drawn on robots.",
                 "body": ["#4B5563", "#2F3640", "#6B7686", "#181C22"]}
json.dump(meta, open(os.path.join(SPR, "states.json"), "w"), indent=1)


def sheet(path):
    sc, pad = 3, 4
    cols = list(STATES); minis = list(MINIS)
    W = (len(cols) + len(minis)) * (24 + pad) + pad
    rows = ["states", "heat", "battery", "frames"]
    Hh = len(rows) * (24 + pad) + pad
    panels = []
    for bg in ("#232225", "#F3F3F3"):
        for z in (1, 2):
            im = Image.new("RGBA", (W, Hh), H(bg))
            for ci, st in enumerate(cols): im.alpha_composite(ROB[(0, st)][0], (pad + ci * (24 + pad), pad))
            for ci, st in enumerate(minis): im.alpha_composite(DR[(0, st)][0], (pad + (len(cols) + ci) * (24 + pad) + 5, pad + 5))
            for ti in (1, 2, 3):
                x = pad + (ti - 1) * (24 + pad); im.alpha_composite(ROB[(ti, "typing")][1], (x, pad + 28))
                im.alpha_composite(ROB[(ti, "needs-permission")][1], (x + 3 * 28, pad + 28))
                im.alpha_composite(DR[(ti, "working")][0], (x + 6 * 28 + 5, pad + 28 + 5))
            for si in (1, 2, 3):
                for k, st in enumerate(("typing", "done")): 
                    x = pad + ((si - 1) * 2 + k) * 28; im.alpha_composite(ROB[(0, st)][1], (x, pad + 56)); im.alpha_composite(battery(si, st, 1), (x, pad + 56))
            for f in range(4): im.alpha_composite(ROB[(0, "running")][f], (pad + f * 28, pad + 84)); im.alpha_composite(ROB[(0, "done")][f], (pad + (4 + f) * 28, pad + 84))
            for f in range(3): im.alpha_composite(DR[(0, "thinking")][f], (pad + (8 + f) * 28 + 5, pad + 84 + 5))
            if z == 2: im = im.resize((im.width * 2, im.height * 2), Image.NEAREST)
            panels.append(im)
    pw = max(p.width for p in panels); ph = panels[1].height
    out = Image.new("RGBA", (pw * 2 * sc // 2 * 1, 1))
    cw = panels[1].width
    sheet = Image.new("RGBA", (cw * 2, panels[1].height + panels[0].height), (0, 0, 0, 255))
    for i, p in enumerate(panels):
        col, row = i // 2, i % 2
        sheet.alpha_composite(p, (0 if row == 0 else 0, 0)) if False else None
    # layout: dark 1x | dark 2x on top row, light 1x | light 2x below
    d1, d2, l1, l2 = panels
    top = max(d1.height, d2.height); bot = max(l1.height, l2.height)
    sh = Image.new("RGBA", (d1.width + d2.width + 4, top + bot + 4), (128, 128, 128, 255))
    sh.paste(d1, (0, 0)); sh.paste(d2, (d1.width + 4, 0)); sh.paste(l1, (0, top + 4)); sh.paste(l2, (l1.width + 4, top + 4))
    sh.resize((sh.width * sc, sh.height * sc), Image.NEAREST).convert("RGB").save(path)


sheet(os.path.join(HERE, "..", "sprint8-robots.png"))
print("robots ok")
