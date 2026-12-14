"""Codex robot v3 "Bolt": a classic toy robot in Pip's pixel style - silver tin head with a small TV-screen face,
a round antenna ball on a stalk, side bolts, a separate little body with a chest light, arms and feet.
py -I make_robots_v3.py            -> design/robot-v3.png (preview next to Pip, dark + light, 1x/2x/8x)
py -I make_robots_v3.py --write    -> sprites/codex/* (same names, sizes and frame counts as before)
Drones, battery overlays and the canvas/shading come from make_robots_v2.py."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from PIL import Image
import make_robots_v2 as v2
from make_robots_v2 import Cv, rows, rect, star, puff, keyboard, H, GREY, STATES, MINIS, BANG, Z, QMARK

# silver tin, lit from the top-left like Pip; the cyan screen is the only saturated colour (amber = needs you)
METAL = dict(HI=H("#F4F7FA"), BODY=H("#D2DAE3"), SHADE=H("#9FADBD"), DEEP=H("#6F7E92"), RIM=H("#C3CEDA"))
SCREEN, SCREEN_HI, SCREEN_DIM = H("#14243A"), H("#24405F"), H("#0E1828")
CY, CYW, CYD, CYM = H("#5BE8F7"), H("#E6FEFF"), H("#2B7C93"), H("#38B6CC")
AMB, AMB2, AMBW = H("#FFB224"), H("#E0901A"), H("#FFE6A8")
RED, RED2 = H("#FF6B5B"), H("#C8473B")
FX = H("#8E93A3")
v2.BODY = METAL; v2.Cv.part.__defaults__ = (METAL, None)  # drones + battery overlays share the new metal


def bolt(st, f, heat=0):
    """Returns (canvas, dy). Head/body/arms bob by `by`; the feet stay planted."""
    by = {"running": (0, -1, 0, -1), "typing": (0, 0, 0, 0), "error": (0, 1)}.get(st, (0,) * 4)[f]
    c = Cv()
    # --- feet (planted) ---
    g = Cv()
    if st == "running":
        lf, rf = ((7, 9), (14, 16)) if f % 2 == 0 else ((8, 10), (13, 15))
    else:
        lf, rf = (8, 10), (13, 15)
    g.part(rect(lf[0], 21, lf[1], 22), GREY); g.part(rect(rf[0], 21, rf[1], 22), GREY)
    # --- body ---
    c.part(rows({16: (8, 15), 17: (7, 16), 18: (7, 16), 19: (7, 16), 20: (8, 15)}), METAL)
    c.put(c.paint, [(8, 17)], METAL["HI"])
    # chest light
    chest = {"needs-permission": (AMB, AMB2)[f % 2], "error": RED2, "asleep": CYD, "stale": CYD}.get(st, CY)
    c.put(c.paint, [(11, 18), (12, 18)], chest)
    # --- head ---
    c.part(rows({5: (6, 17), **{y: (5, 18) for y in range(6, 14)}, 14: (6, 17)}), METAL)
    c.put(c.paint, [(6, 6), (7, 6), (6, 7)], METAL["HI"])
    # side bolts (ears)
    c.part(rect(3, 8, 4, 11), GREY); c.part(rect(19, 8, 20, 11), GREY)
    c.put(c.paint, [(3, 9), (19, 9)], GREY["HI"])
    # antenna: stalk + round ball (state light)
    c.part([(11, 4), (12, 4)], flat=METAL["DEEP"])
    BALL = rows({0: (11, 12), 1: (10, 13), 2: (10, 13), 3: (11, 12)})
    ball = {"needs-permission": (AMB, AMB2)[f % 2], "thinking": (CY, CYD)[f % 2], "asleep": CYD,
            "error": RED2, "stale": GREY["SHADE"]}.get(st, RED if heat >= 3 else CY)
    c.part(BALL, flat=ball)
    c.put(c.paint, [(11, 1), (10, 2)][:1] + [(11, 1)], {CY: CYW, AMB: AMBW, RED: H("#FFC2B8")}.get(ball, ball))
    # screen face
    scr = SCREEN_DIM if st in ("asleep", "stale") else SCREEN
    c.put(c.paint, rows({7: (8, 15), 8: (7, 16), 9: (7, 16), 10: (7, 16), 11: (7, 16), 12: (8, 15)}), scr)
    c.put(c.paint, [(8, 8)], SCREEN_HI)

    def eyes(y=9, dx=0, col=CY, top=CYW):
        for x in (9 + dx, 13 + dx):
            c.put(c.paint, rect(x, y, x + 1, y + 1), col); c.put(c.paint, [(x, y)], top)

    def mouth(pts, col=CYM): c.put(c.paint, pts, col)

    # arms: (y0, y1) per side, 2 px wide nubs beside the body
    la = ra = (17, 18)
    dy = 0
    if st == "typing":
        keyboard(c, 3, 20, y=17, tap=(5 if f % 2 == 0 else 17))
        eyes(10)
        mouth([(11, 12), (12, 12)])
        la, ra = ((16, 17), (17, 18)) if f % 2 == 0 else ((17, 18), (16, 17))
    elif st == "thinking":  # loading dots cycle across the screen
        for i, x in enumerate((8, 11, 14)):
            c.put(c.paint, [(x, 10), (x + 1, 10)], CY if i == f % 3 and f < 3 else CYD)
    elif st == "needs-permission":
        col = AMB if f % 2 == 0 else AMB2
        c.put(c.paint, [(x + 11, y + 7) for x, y in BANG], col)
        ra = (11, 13) if f % 2 == 0 else (10, 12)  # waving arm up
    elif st == "done":  # ^ ^ eyes and a smile
        c.put(c.paint, [(8, 10), (9, 9), (10, 10), (13, 10), (14, 9), (15, 10)], CY)
        mouth([(10, 11), (11, 12), (12, 12), (13, 11)], CY)
        la = ra = (13, 15) if f in (1, 2) else (16, 17)
        dy = (0, -1, -1, 0)[f]
        c.part([(20, 3)] if f == 0 else star(*((20, 3), (21, 2), (20, 4))[f - 1]), flat=CYW)
    elif st == "asleep":
        c.put(c.paint, rect(9, 10, 10, 10) + rect(13, 10, 14, 10), CYD)
        zx, zy = ((20, 4), (20, 2), (20, 0), (20, 4))[f]
        c.put(c.over, [(x + zx, y + zy) for x, y in Z], FX)
    elif st == "searching":  # left eye normal, right eye a big lens that glints
        c.put(c.paint, rect(9, 9, 10, 10), CY); c.put(c.paint, [(9, 9)], CYW)
        ring = [(13, 8), (14, 8), (12, 9), (15, 9), (12, 10), (15, 10), (13, 11), (14, 11)]
        c.put(c.paint, ring, CY if f % 2 == 0 else CYM)
        c.put(c.paint, [((13, 9), (14, 9), (14, 10), (13, 10))[f]], CYW)
        mouth([(10, 12), (11, 12)])
    elif st == "running":
        eyes(9, 1); mouth([(12, 12), (13, 12)])
        la, ra = ((16, 17), (18, 19)) if f % 2 == 0 else ((18, 19), (16, 17))
        c.put(c.over, [(x, 12 + 2 * i) for i in range(3) for x in range(0, 1 + (f + i) % 2)], FX)
    elif st == "error":
        for x0 in (8, 13):
            c.put(c.paint, [(x0, 8), (x0 + 2, 8), (x0 + 1, 9), (x0, 10), (x0 + 2, 10)], RED if f == 0 else RED2)
        mouth([(10, 12), (11, 11), (12, 12), (13, 11)], RED2)
        puff(c, (14, 15)[f], (0, -1)[f] + 1)
    elif st == "stale":
        c.put(c.paint, [(x + 10, y + 7) for x, y in QMARK], CYD)
    else:
        eyes(); mouth([(11, 12), (12, 12)])
    for x0, (y0, y1) in ((5, la), (17, ra)): c.part(rect(x0, y0, x0 + 1, y1), METAL)
    for k in range(heat if st != "stale" else 0):  # overheating: steam rising beside the head
        y = 7 - ((f * 2 + k * 3) % 6); puff(c, k % 2, y)
    for layer in ("paint", "over"):
        setattr(c, layer, {(x, y + by): v for (x, y), v in getattr(c, layer).items()})
    c.parts = [({(x, y + by) for x, y in m}, pal, fl) for m, pal, fl in c.parts] + g.parts
    c.paint = {**g.paint, **c.paint}
    return c, dy + 1


def frame(st, f, heat=0):
    c, dy = bolt(st, f, heat); return c.render(dy, grey=st == "stale")


def preview(path):
    sts = [("typing", 0), ("typing", 1), ("thinking", 1), ("needs-permission", 0), ("done", 2), ("asleep", 1),
           ("searching", 0), ("running", 1), ("error", 0), ("stale", 0)]
    W = 24 * 8
    out = Image.new("RGBA", (len(sts) * (W + 8) + W + 8, W * 2 + 200), (90, 90, 90, 255))
    pip = v2.pip_frame("typing", 0)
    for row, bg in enumerate(("#202020", "#F3F3F3")):
        y = row * (W + 100)
        panel = Image.new("RGBA", (out.size[0], W + 96), H(bg)); out.alpha_composite(panel, (0, y))
        out.alpha_composite(pip.resize((W, W), Image.NEAREST), (0, y))
        for i, (st, fr) in enumerate(sts):
            im = frame(st, fr)
            out.alpha_composite(im.resize((W, W), Image.NEAREST), ((i + 1) * (W + 8), y))
        # real size row: 2x (200% DPI) and 1x
        strip = [pip] + [frame(s, fr) for s, fr in sts]
        for i, im in enumerate(strip):
            out.alpha_composite(im.resize((48, 48), Image.NEAREST), (8 + i * 56, y + W + 4))
            out.alpha_composite(im, (8 + len(strip) * 56 + 20 + i * 28, y + W + 16))
    out.convert("RGB").save(path); return path


def write():
    import json
    cx = os.path.join(v2.SPR, "codex"); ctx = os.path.join(cx, "ctx"); os.makedirs(ctx, exist_ok=True)
    for n in range(4):
        pre = f"tint{n}-" if n else ""
        for st, k in STATES.items():
            if n and st == "stale": continue
            v2.strip([frame(st, f, n) for f in range(k)]).save(os.path.join(cx, f"{pre}{st}.png"))
        for st, k in MINIS.items(): v2.strip([v2.drone(st, f, n) for f in range(k)]).save(os.path.join(cx, f"{pre}mini-{st}.png"))
    for stage in (1, 2, 3):
        for st, k in STATES.items():
            if st != "stale": v2.strip([v2.battery(stage, st, f) for f in range(k)]).save(os.path.join(ctx, f"pack{stage}-{st}.png"))
    mp = os.path.join(v2.SPR, "states.json"); meta = json.load(open(mp))
    meta.setdefault("codex", {})["body"] = ["#D2DAE3", "#9FADBD", "#F4F7FA", "#0D1B27"]
    meta["codex"]["note"] = ("Bolt robots (make_robots_v3.py) and drones: same sizes, frame counts, fps and anchors as the Pip strips. "
                             "tint1-3 = overheating (steam, red antenna at 3); no sweat/pant. ctx/pack = battery overlay left of the body "
                             "(stage 1 = 70-89% context, 2 = 90-97, 3 = 98+). Accessories are not drawn on robots.")
    json.dump(meta, open(mp, "w"), indent=1)
    v2.sprint_sheet(os.path.join(v2.HERE, "..", "sprint8-robots.png"))
    print("codex Bolt written")


if __name__ == "__main__":
    if "--write" in sys.argv: write()
    else: print(preview(sys.argv[1] if len(sys.argv) > 1 else os.path.join(v2.HERE, "..", "robot-v3.png")))
