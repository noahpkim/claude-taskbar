"""Codex robot v2: three concepts (A Tinker, B Bell, C Orb), drawn in Pip's style (one chunky body, 4-tone top-left ramp, selective outline).
py -I make_robots_v2.py                 -> design/robot-concepts.png (comparison sheet; touches nothing in sprites/)
py -I make_robots_v2.py --sheet PATH    -> the sheet to PATH (earlier rounds: design/robot-concepts-r<n>.png)
py -I make_robots_v2.py --concept A --write -> sprites/codex/* for one concept, same names/sizes/frame counts as make_robots.py
States and minis come from the STATES/MINIS dicts in make_robots.py (parsed, not imported: importing it would write files)."""
import ast, os, sys
from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
SPR = os.path.join(HERE, "..", "sprites")
H = lambda s: tuple(int(s[i:i + 2], 16) for i in (1, 3, 5)) + (255,)


def _dicts():
    tree = ast.parse(open(os.path.join(HERE, "make_robots.py"), encoding="utf-8").read())
    return {t.id: ast.literal_eval(n.value) for n in tree.body if isinstance(n, ast.Assign) for t in n.targets
            if isinstance(t, ast.Name) and t.id in ("STATES", "MINIS")}
_D = _dicts(); STATES, MINIS = _D["STATES"], _D["MINIS"]

# steel-teal tin, complementary to Pip's terracotta; light from the top-left like Pip
BODY = dict(HI=H("#A6DCF0"), BODY=H("#5EA6CB"), SHADE=H("#3F7FA6"), DEEP=H("#2C5D80"), RIM=H("#86CBE4"))
GREY = dict(HI=H("#B6B6C0"), BODY=H("#8A8A94"), SHADE=H("#5E5E68"), DEEP=H("#45454D"), RIM=H("#8A8A94"))  # Pip's KEY1/KEY2 plinth grey
OUT, OUT_LIT, SPEC = H("#0D1B27"), H("#2A4C66"), H("#F4FCFF")
NAVY, NAVY_HI = H("#111C33"), H("#2A3B5E")
CY, CYW, CYD = H("#5BE8F7"), H("#E6FEFF"), H("#2B7C93")
AMB, AMBD = H("#FFB224"), H("#9A6412")
FACE, FACE_S, EYE = H("#E6F1F5"), H("#B4CCD8"), H("#13202C")
SMOKE, SMOKE_D, GRAYFX = H("#C9D2DA"), H("#8C99A8"), H("#8E93A3")


class Cv:
    """parts: [(mask set, palette)] shaded + outlined together; paint: inside-silhouette detail; over: un-outlined fx."""
    def __init__(s, w=24, h=24): s.w, s.h, s.parts, s.paint, s.over = w, h, [], {}, {}
    def part(s, pts, pal=BODY, flat=None): s.parts.append((set(pts), pal, flat)); return set(pts)
    def put(s, layer, pts, c, dx=0, dy=0):
        for x, y in pts: layer[(x + dx, y + dy)] = c

    def render(s, dy=0, grey=False):
        img, union = {}, set()
        for mask, pal, flat in s.parts:
            union |= mask
            if flat: img.update({p: flat for p in mask}); continue
            xs, ys = [p[0] for p in mask], [p[1] for p in mask]
            x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
            for (x, y) in mask:
                u, v = (x - x0) / max(1, x1 - x0), (y - y0) / max(1, y1 - y0)
                up, lf, dn, rt = ((x, y - 1) not in mask, (x - 1, y) not in mask, (x, y + 1) not in mask, (x + 1, y) not in mask)
                d = u * .55 + v * .45
                c = pal["BODY"]
                if d > .74: c = pal["SHADE"]
                if dn or (rt and v > .2): c = pal["SHADE"]
                if (dn or rt) and d > .86: c = pal["DEEP"]
                if rt and .3 < v < .65 and x1 - x0 > 6: c = pal["RIM"]     # rim light on the shadow side
                if (up or lf) and d < .34: c = pal["HI"]
                img[(x, y)] = c
        for (x, y) in list(union):  # Pip's selective outline: lighter on the lit (top/left) side
            for nx, ny in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
                if (nx, ny) not in union: img[(nx, ny)] = OUT_LIT if (nx < x or ny < y) else OUT
        img.update(s.paint); img.update(s.over)
        im = Image.new("RGBA", (s.w, s.h))
        for (x, y), c in img.items():
            y += dy
            if 0 <= x < s.w and 0 <= y < s.h:
                if grey: g = int(c[0] * .3 + c[1] * .55 + c[2] * .15); c = (g, g, min(255, g + 6), c[3])
                im.putpixel((x, y), c)
        return im


def rows(spec):
    """spec: {y: (x0, x1)} -> pixel set"""
    return [(x, y) for y, (a, b) in spec.items() for x in range(a, b + 1)]
def rect(x0, y0, x1, y1): return [(x, y) for y in range(y0, y1 + 1) for x in range(x0, x1 + 1)]
def star(x, y): return [(x, y), (x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
BANG = [(0, 0), (1, 0), (0, 1), (1, 1), (0, 2), (1, 2), (0, 4), (1, 4)]          # 2x5 "!"
Z = [(0, 0), (1, 0), (2, 0), (1, 1), (0, 2), (1, 2), (2, 2)]


def keyboard(c, x0=1, x1=22, y=16, tap=None):
    """Pip's grey plinth keyboard in front of the body; the key under a tapping hand lights up."""
    c.part(rect(x0, y, x1, y + 2), GREY)
    c.put(c.paint, rect(x0, y, x1, y), GREY["BODY"]); c.put(c.paint, rect(x0, y + 1, x1, y + 2), GREY["SHADE"])
    c.put(c.paint, [(x, y + 1) for x in range(x0 + 1, x1, 2)], GREY["BODY"])
    if tap is not None: c.put(c.paint, [(tap, y + 1), (tap + 1, y + 1)], CY)


# ============ A "Tinker": rounded tin box, visor + pill eyes, antenna bulb, treads ============
CYM, RED, GLINT = H("#38B6CC"), H("#FF7A6B"), H("#6F8FC0")
QMARK = [(0, 0), (1, 0), (2, 0), (2, 1), (1, 2), (2, 2), (1, 4)]                    # 3x5 "?"
def puff(c, x, y): c.put(c.over, [(x + 1, y), (x, y + 1), (x + 2, y + 1), (x + 1, y + 2)], SMOKE_D); c.put(c.over, [(x + 1, y + 1)], SMOKE)


def tinker(st, f, heat=0):
    """Body/head/arms bob by `by` on their own; the treads stay on the floor. `dy` (done hop) moves everything."""
    by = {"running": (0, -1, 0, -1), "error": (0, 1)}.get(st, (0,) * 4)[f]
    roll = f if st in ("running", "typing") else 0
    g = Cv()  # ground: treads + axle shadow
    g.part(rows({19: (5, 18), 20: (4, 19), 21: (5, 18)}), GREY)
    g.part(rect(6, 18, 17, 18), flat=OUT)
    g.put(g.paint, [(x, 20) for x in range(5 + (roll % 3), 19, 3)], GREY["HI"]); g.put(g.paint, [(4, 20), (19, 20)], GREY["DEEP"])
    g.put(g.paint, [(x, 21) for x in range(6 + ((roll + 1) % 3), 18, 3)], GREY["DEEP"])         # tread links roll too
    c = Cv(); t, b = 5, 17
    c.part(rows({t: (6, 17), t + 1: (5, 18), **{y: (4, 19) for y in range(t + 2, b - 1)}, b - 1: (5, 18), b: (6, 17)}))
    c.put(c.paint, [(6, t + 1), (7, t + 1)], SPEC)
    c.put(c.paint, [(6, 15), (17, 15)], BODY["HI"]); c.put(c.paint, [(7, 16), (18, 16)], BODY["DEEP"])   # rivets
    vent = RED if heat >= 2 else BODY["DEEP"]
    c.put(c.paint, [(5, 10), (5, 11), (18, 10), (18, 11)], vent)                                     # cheek vents
    # antenna: stalk + bulb (state light)
    BULB = [(11, 1), (12, 1), (10, 2), (11, 2), (12, 2), (13, 2), (11, 3), (12, 3)]
    c.part([(11, 4), (12, 4)], flat=BODY["SHADE"]); c.part(BULB, flat=CY)
    bulb = {"needs-permission": (AMB, AMBD)[f % 2], "thinking": (CY, CYD)[f % 2], "asleep": CYD,
            "error": GREY["SHADE"], "stale": GREY["SHADE"]}.get(st, RED if heat >= 3 else CY)
    c.put(c.paint, BULB, bulb)
    c.put(c.paint, [(11, 2)], {CY: CYW, AMB: H("#FFE6A8"), RED: H("#FFC2B8")}.get(bulb, bulb))
    # visor band with a glass glint
    c.put(c.paint, rows({8: (7, 16), 9: (6, 17), 10: (6, 17), 11: (6, 17), 12: (7, 16)}), NAVY)
    c.put(c.paint, [(7, 8)], GLINT); c.put(c.paint, [(8, 8), (6, 9)], NAVY_HI)
    c.put(c.paint, rect(7, 13, 16, 13), BODY["SHADE"])
    def E(y0=9, o=0, dim=False):  # pill eyes: bright top, mid body, darker bottom row = rounded
        for x in (7 + o, 15 + o):
            c.put(c.paint, rect(x, y0, x + 1, y0 + 2), CYD if dim else CY)
            if not dim: c.put(c.paint, [(x, y0)], CYW); c.put(c.paint, [(x, y0 + 2), (x + 1, y0 + 2)], CYM)
    la = ra = (12, 14)
    if st == "typing": la, ra = ((13, 15), (11, 13)) if f % 2 == 0 else ((11, 13), (13, 15))
    if st == "running": la, ra = ((11, 13), (13, 15)) if f % 2 == 0 else ((13, 15), (11, 13))
    if st == "needs-permission": ra = (5, 7) if f % 2 == 0 else (6, 8)
    if st == "done" and f in (1, 2): la = ra = (6, 8)
    if st in ("asleep", "error", "stale"): la = ra = (13, 15)
    for x0, (y0, y1) in ((2, la), (20, ra)): c.part(rect(x0, y0, x0 + 1, y1))
    dy = 0
    if st == "typing":
        E(10); keyboard(c, 3, 20, tap=(3 if f % 2 == 0 else 19))
    elif st == "thinking":
        E(dim=True)
        sx = (7, 10, 13, 16)[f]
        c.put(c.paint, rect(sx, 9, sx, 11), CYW); c.put(c.paint, [(sx, 8), (sx, 12)], CY)
        c.put(c.paint, rect(sx - 1, 9, sx - 1, 11), CY); c.put(c.paint, [(sx - 2, 10)], CYD)
    elif st == "needs-permission":
        col = AMB if f % 2 == 0 else H("#E0901A")
        c.put(c.paint, [(x + 7, y + 8) for x, y in BANG] + [(x + 15, y + 8) for x, y in BANG], col)
    elif st == "done":
        c.put(c.paint, [(6, 11), (7, 10), (8, 10), (9, 11), (14, 11), (15, 10), (16, 10), (17, 11)], CY)
        dy = (0, -1, -1, 0)[f]  # 1 px hop: the bulb already touches the top edge
        c.part([(15, 2)] if f == 0 else star(*((17, 2), (19, 3), (20, 5))[f - 1]), flat=CYW)
    elif st == "asleep":
        c.put(c.paint, rect(7, 11, 8, 11) + rect(15, 11, 16, 11), CYD)
        zx, zy = ((21, 6), (21, 4), (21, 2), (21, 6))[f]
        c.put(c.over, [(x + zx, y + zy) for x, y in Z], GRAYFX)
        if f == 3: c.put(c.over, [(x + 21, y + 1) for x, y in Z], CYD)
    elif st == "searching":  # left eye glances, right eye is a big focusing lens
        lx = (7, 6, 7, 7)[f]
        c.put(c.paint, rect(lx, 9, lx + 1, 11), CY); c.put(c.paint, [(lx, 9)], CYW); c.put(c.paint, [(lx, 11), (lx + 1, 11)], CYM)
        ring = [(14, 8), (15, 8), (16, 8), (13, 9), (17, 9), (13, 10), (17, 10), (13, 11), (17, 11), (14, 12), (15, 12), (16, 12)]
        c.put(c.paint, ring, CY if f % 2 == 0 else CYM); c.put(c.paint, [(14, 8)], CYW)
        c.put(c.paint, [((15, 9), (16, 10), (15, 11), (14, 10))[f]], CYW)
    elif st == "running":
        E(o=1)
        c.put(c.over, [(x, 11 + 2 * i) for i in range(3) for x in range(0, 1 + (f + i) % 2)], GRAYFX)
    elif st == "error":
        for x0 in (7, 14):
            c.put(c.paint, [(x0, 9), (x0 + 2, 9), (x0 + 1, 10), (x0, 11), (x0 + 2, 11)], RED if f == 0 else H("#C8564A"))
        puff(c, (14, 15)[f], (1, 0)[f])  # smoke from the antenna
    elif st == "stale":
        c.put(c.paint, [(x + 10, y + 8) for x, y in QMARK], CY)
    else:
        E()
    for k in range(heat if st != "stale" else 0):   # overheating: steam puffs rise past the left cheek vent
        y = 8 - ((f * 2 + k * 3) % 7); puff(c, k % 2, y)
    for layer in ("paint", "over"):
        setattr(c, layer, {(x, y + by): v for (x, y), v in getattr(c, layer).items()})
    c.parts = [({(x, y + by) for x, y in m}, pal, fl) for m, pal, fl in c.parts] + g.parts
    c.paint = {**g.paint, **c.paint}
    return c, dy + 1  # +1: the whole robot sits 1 px lower so a hop never clips the bulb


# ============ B "Bell": bell-shaped tin toy, big goggle eyes, lid-knob light, wheel skirt ============
def bell(st, f):
    c = Cv()
    c.part(rows({6: (8, 15), 7: (6, 17), 8: (5, 18), 9: (5, 18), **{y: (4, 19) for y in range(10, 18)}}))
    c.part(rows({18: (3, 20), 19: (3, 20)}), dict(BODY, HI=BODY["BODY"], BODY=BODY["SHADE"], SHADE=BODY["DEEP"], RIM=BODY["SHADE"]))  # skirt band
    c.put(c.paint, [(5, 18), (9, 18), (14, 18), (18, 18)], BODY["BODY"])                     # rivets on the skirt
    c.put(c.paint, [(7, 7), (8, 7)], SPEC)
    c.part(rows({20: (5, 8), 21: (6, 7)}) + rows({20: (15, 18), 21: (16, 17)}), GREY)       # two wheels peeking out
    c.put(c.paint, [(6, 20), (16, 20)], GREY["HI"])
    c.part(rows({4: (9, 14), 5: (7, 16)}), GREY)                                          # lid
    c.part([(11, 2), (12, 2), (10, 3), (11, 3), (12, 3), (13, 3)], flat=CY)              # knob light
    knob = {"needs-permission": (AMB, AMBD)[f % 2], "thinking": (CY, CYD)[f % 2]}.get(st, CY)
    c.put(c.paint, [(11, 2), (12, 2), (10, 3), (11, 3), (12, 3), (13, 3)], knob); c.put(c.paint, [(11, 2)], CYW if knob == CY else knob)
    # goggles: 6x6 bezel, 4x4 navy glass
    G = [(5, 9), (13, 9)]
    for gx, gy in G:
        ring = rows({gy: (gx + 1, gx + 4), gy + 1: (gx, gx + 5), gy + 2: (gx, gx + 5), gy + 3: (gx, gx + 5), gy + 4: (gx, gx + 5), gy + 5: (gx + 1, gx + 4)})
        c.put(c.paint, ring, GREY["HI"])
        c.put(c.paint, [(gx + 5, gy + 3), (gx + 5, gy + 4), (gx + 4, gy + 5), (gx + 3, gy + 5)], GREY["BODY"])   # bezel turns away from the light
        c.put(c.paint, rect(gx + 1, gy + 1, gx + 4, gy + 4), NAVY)
    c.put(c.paint, [(10, 16), (11, 16), (12, 16), (13, 16)], BODY["DEEP"])               # speaker grille
    la = ra = (13, 15)
    if st == "typing": la, ra = ((14, 16), (12, 14)) if f % 2 == 0 else ((12, 14), (14, 16))
    if st == "needs-permission": ra = (6, 8) if f % 2 == 0 else (7, 9)
    if st == "done" and f in (1, 2): la = ra = (7, 9)
    for x0, (y0, y1) in ((2, la), (20, ra)): c.part(rect(x0, y0, x0 + 1, y1))
    dy = 0
    for k, (gx, gy) in enumerate(G):
        ix, iy = gx + 2, gy + 2
        if st == "typing": c.put(c.paint, rect(ix, iy + 1, ix + 1, iy + 2), CY); c.put(c.paint, [(ix, iy + 1)], CYW)
        elif st == "thinking":  # loading spinner around the glass
            R = ((1, 1), (2, 1), (3, 1), (4, 1), (4, 2), (4, 3), (4, 4), (3, 4), (2, 4), (1, 4), (1, 3), (1, 2))
            i0 = (f * 3 + 6 * k) % 12
            c.put(c.paint, [(gx + R[i0][0], gy + R[i0][1]), (gx + R[(i0 - 1) % 12][0], gy + R[(i0 - 1) % 12][1])], CY)
            c.put(c.paint, [(gx + R[(i0 + 1) % 12][0], gy + R[(i0 + 1) % 12][1])], CYW); c.put(c.paint, [(gx + R[(i0 - 2) % 12][0], gy + R[(i0 - 2) % 12][1])], CYD)
        elif st == "needs-permission":
            col = AMB if f % 2 == 0 else H("#E0901A")
            c.put(c.paint, [(ix, gy + 1), (ix + 1, gy + 1), (ix, gy + 2), (ix + 1, gy + 2), (ix, gy + 4), (ix + 1, gy + 4)], col)
        elif st == "done":
            c.put(c.paint, rect(gx + 1, gy + 1, gx + 4, gy + 4), CY); c.put(c.paint, [(gx + 1, gy + 1), (gx + 2, gy + 1), (gx + 1, gy + 2)], CYW)  # eyes light right up
            c.put(c.paint, [(gx + 4, gy + 4)], CYD)
        else:
            c.put(c.paint, rect(ix, iy, ix + 1, iy + 1), CY); c.put(c.paint, [(ix, iy)], CYW)
    if st == "typing": keyboard(c, 2, 21, 17, tap=(3 if f % 2 == 0 else 19))
    if st == "done":
        dy = (0, -1, -2, -1)[f]
        c.part([(15, 2)] if f == 0 else star(*((16, 1), (18, 2), (19, 4))[f - 1]), flat=CYW)
    return c, dy


# ============ C "Orb": round tin ball, light faceplate with Pip-like dark eyes, glowing ear lights, stubby feet ============
def orb(st, f):
    c = Cv()
    ball = [(x, y) for y in range(3, 20) for x in range(2, 22) if ((x - 11.5) / 8.7) ** 2 + ((y - 11.2) / 8.6) ** 2 <= 1]
    c.part(ball)
    c.put(c.paint, [(6, 5), (7, 5), (5, 6)], SPEC)
    c.part(rect(6, 20, 9, 21) + rect(14, 20, 17, 21), GREY)                               # feet
    c.put(c.paint, rect(6, 20, 17, 20) and [], OUT)
    face = rows({7: (7, 16), 8: (6, 17), 9: (6, 17), 10: (6, 17), 11: (6, 17), 12: (6, 17), 13: (7, 16)})
    c.put(c.paint, face, FACE); c.put(c.paint, rect(7, 13, 16, 13) + [(17, 12)], FACE_S); c.put(c.paint, [(7, 7), (6, 8)], H("#FFFFFF"))
    c.put(c.paint, rect(6, 15, 17, 15), BODY["SHADE"])                                    # equator seam
    c.put(c.paint, [(4, 15), (19, 15)], BODY["HI"])
    # ear lights (state light)
    ear = {"needs-permission": (AMB, AMBD)[f % 2]}.get(st, CY)
    for x0 in (1, 21):
        c.part(rect(x0, 9, x0 + 1, 13), GREY)
        c.put(c.paint, rect(x0, 10, x0 + 1, 12), ear)
    if st == "thinking":  # the light pings ear to ear
        c.put(c.paint, rect(1, 10, 2, 12) if f in (1, 2) else rect(21, 10, 22, 12), CYD)
    if st != "needs-permission": c.put(c.paint, [(1, 10), (21, 10)], CYW)
    la = ra = None
    if st == "typing": la, ra = ((16, 17), (15, 16)) if f % 2 == 0 else ((15, 16), (16, 17))
    for x0, r in ((1, la), (21, ra)):
        if r: c.part(rect(x0, r[0], x0 + 1, r[1]))
    E = lambda o=0, y=9, h=3: (c.put(c.paint, rect(8 + o, y, 9 + o, y + h - 1) + rect(14 + o, y, 15 + o, y + h - 1), EYE), c.put(c.paint, [(8 + o, y), (14 + o, y)], CY))
    dy = 0
    if st == "typing": E(0, 10, 3); keyboard(c, 2, 21, 17, tap=(3 if f % 2 == 0 else 19))
    elif st == "thinking": E((-1, 1, 1, -1)[f], 8, 3)
    elif st == "needs-permission":
        c.put(c.paint, [(x + 8, y + 8) for x, y in BANG] + [(x + 14, y + 8) for x, y in BANG], EYE)
    elif st == "done":
        c.put(c.paint, [(7, 11), (8, 10), (9, 10), (10, 11), (13, 11), (14, 10), (15, 10), (16, 11)], EYE)
        dy = (0, -1, -2, -1)[f]
        c.part(star(*((20, 3), (21, 2), (20, 1))[f]) if f < 3 else [(21, 2)], flat=CYW)
    else: E()
    return c, dy


CONCEPTS = {"A": ("Tinker", tinker), "B": ("Bell", bell), "C": ("Orb", orb)}
def frame(concept, st, f, heat=0):
    c, dy = (tinker(st, f, heat) if concept == "A" else CONCEPTS[concept][1](st, f)); return c.render(dy, grey=st == "stale")


# ---------------- comparison sheet ----------------
SHOW = [("typing", 1), ("needs-permission", 0), ("done", 2), ("thinking", 1)]
def pip_frame(st, f):
    im = Image.open(os.path.join(SPR, f"{st}.png")).convert("RGBA"); return im.crop((f * 24, 0, f * 24 + 24, 24))


def sheet(path):
    Z8, lab = 8, 70
    cellw = 24 * Z8 + 16
    who = [("Pip", None)] + [(f"{k} {v[0]}", k) for k, v in CONCEPTS.items()]
    get = lambda k, st, f: pip_frame(st, f) if k is None else frame(k, st, f)
    rowh = 24 * Z8 + 24 + 24
    pw, ph = lab + len(SHOW) * cellw, 18 + len(who) * rowh
    panels = []
    for bg, ink in (("#202020", (230, 230, 230)), ("#F3F3F3", (30, 30, 30))):
        p = Image.new("RGBA", (pw, ph), H(bg)); d = ImageDraw.Draw(p)
        for si, (st, fi) in enumerate(SHOW): d.text((lab + si * cellw, 4), f"{st} (f{fi}, 8x / 4 frames 1x)", fill=ink)
        for wi, (name, k) in enumerate(who):
            y = 18 + wi * rowh; d.text((4, y + 90), name, fill=ink)
            for si, (st, fi) in enumerate(SHOW):
                x = lab + si * cellw
                p.alpha_composite(get(k, st, fi).resize((24 * Z8, 24 * Z8), Image.NEAREST), (x, y))
                for f in range(STATES[st]): p.alpha_composite(get(k, st, f), (x + f * 30, y + 24 * Z8 + 6))
        panels.append(p)
    # taskbar rows at real size: Pip, robot, robot (2 px gap), shown 1x and 4x
    bars = []
    for k in CONCEPTS:
        for bg in ("#202020", "#F3F3F3"):
            b = Image.new("RGBA", (92, 40), H(bg))
            for i, (who_k, st, fi) in enumerate(((None, "typing", 1), (k, "needs-permission", 0), (k, "done", 2))):
                b.alpha_composite(get(who_k, st, fi), (8 + i * 26, 8))
            bars.append(b)
    barw = 92 + 8 + 92 * 4 + 16
    W = pw * 2 + 12; Ht = ph + 20 + 3 * (40 * 4 + 8) * 1 + 10
    out = Image.new("RGBA", (W, Ht), (120, 120, 120, 255)); d = ImageDraw.Draw(out)
    out.alpha_composite(panels[0], (0, 0)); out.alpha_composite(panels[1], (pw + 12, 0))
    d.text((4, ph + 4), "Taskbar at real size (Pip typing, robot needs-permission, robot done): 1x, then 4x. Dark | light", fill=(255, 255, 255))
    for i, b in enumerate(bars):
        ki, li = divmod(i, 2)
        x, y = li * (W // 2), ph + 20 + ki * (40 * 4 + 8)
        out.alpha_composite(b, (x + 30, y)); out.alpha_composite(b.resize((92 * 4, 160), Image.NEAREST), (x + 30 + 100, y))
        d.text((x + 4, y + 4), list(CONCEPTS)[ki], fill=(255, 255, 255))
    out.convert("RGB").save(path)
    return path


# ---------------- A full set: drones, battery overlay, files ----------------
def drone(st, f, heat=0):
    """14x14 mini Tinker: rounded tin box with A's navy visor + two pill eyes, a hub light on a thin mast (A's bulb), and a
    rotor blade above, kept apart from the body by a 1 px mast with clear air on both sides (wide/short blade = spin)."""
    c = Cv(14, 14)
    dy = {"working": (0, 1), "asleep": (1, 1), "needs-permission": (0, 1), "done": (1, 0), "thinking": (0, 1, 0)}[st][f]
    c.part(rows({5: (3, 10), **{y: (2, 11) for y in range(6, 10)}, 10: (3, 10)}))
    c.part([(6, 11), (7, 11)], GREY)                                                           # lift jet
    c.put(c.paint, [(3, 6), (4, 5)], SPEC)
    c.put(c.paint, [(6, 3), (7, 3)], GREY["DEEP"])                                             # mast: not outlined, so air shows beside it
    spin = st != "asleep"
    c.part(rect(2, 1, 11, 1) if not spin or f % 2 == 0 else rect(4, 1, 9, 1), flat=GREY["HI"] if spin else GREY["SHADE"])
    hub = {"needs-permission": (AMB, AMBD)[f % 2], "thinking": (CY, CYD)[f % 2], "asleep": CYD}.get(st, RED if heat >= 3 else CY)
    c.put(c.paint, [(6, 1), (7, 1)], hub)
    c.put(c.paint, rows({7: (3, 10), 8: (3, 10), 9: (4, 9)}), NAVY); c.put(c.paint, [(3, 7)], NAVY_HI)
    def E(xs=(4, 8), col=CY, top=CYW):
        for x in xs: c.put(c.paint, rect(x, 7, x + 1, 8), col); c.put(c.paint, [(x, 7)], top)
    if st == "asleep": c.put(c.paint, [(4, 8), (5, 8), (8, 8), (9, 8)], CYD)
    elif st == "done":
        c.put(c.paint, [(3, 8), (4, 7), (5, 8), (8, 8), (9, 7), (10, 8)], CY)
        c.part([(12, 3)] if f == 0 else star(12, 3), flat=CYW)
    elif st == "thinking": E(((3, 7), (4, 8), (5, 9))[f])                                    # glances left, centre, right
    elif st == "needs-permission":
        E(col=AMB if f == 0 else H("#E0901A"), top=H("#FFE6A8")); c.part([(13, 4), (13, 5), (13, 6), (13, 8)], flat=AMB)
    elif heat >= 3: E(col=RED, top=H("#FFC2B8"))
    else: E()
    for k in range(heat): c.put(c.over, [(k, 5 - ((f + k) % 2) - k)], SMOKE if k % 2 == 0 else SMOKE_D)
    return c.render(dy)


def battery(stage, st, f):
    """Context battery on the floor left of the treads (clear of the left arm); stage 1 = 2 cyan bars, 2 = 1 red bar, 3 = empty + red blink."""
    c = Cv(); dy = 1 + {"done": (0, -1, -1, 0)}.get(st, (0,) * 4)[f]
    c.part(rect(0, 16, 2, 21), flat=OUT); c.part([(1, 15)], flat=GREY["BODY"])
    c.put(c.paint, rect(1, 17, 1, 20), NAVY)
    bars = {1: ([20, 18], CY), 2: ([20], RED), 3: ([20] if f % 2 == 0 else [], RED)}[stage]
    c.put(c.paint, [(1, y) for y in bars[0]], bars[1])
    return c.render(dy)


def strip(frames):
    w, h = frames[0].size; s = Image.new("RGBA", (w * len(frames), h))
    for i, fr in enumerate(frames): s.paste(fr, (i * w, 0))
    return s


def write(concept):
    if concept != "A": raise SystemExit(f"--write: only concept A has the full set; {concept} is concept-sheet only.")
    import json
    cx = os.path.join(SPR, "codex"); ctx = os.path.join(cx, "ctx"); os.makedirs(ctx, exist_ok=True)
    for n in range(4):
        pre = f"tint{n}-" if n else ""
        for st, k in STATES.items():
            if n and st == "stale": continue
            strip([frame("A", st, f, n) for f in range(k)]).save(os.path.join(cx, f"{pre}{st}.png"))
        for st, k in MINIS.items(): strip([drone(st, f, n) for f in range(k)]).save(os.path.join(cx, f"{pre}mini-{st}.png"))
    for stage in (1, 2, 3):
        for st, k in STATES.items():
            if st != "stale": strip([battery(stage, st, f) for f in range(k)]).save(os.path.join(ctx, f"pack{stage}-{st}.png"))
    mp = os.path.join(SPR, "states.json"); meta = json.load(open(mp))
    meta.setdefault("codex", {})["body"] = ["#5EA6CB", "#3F7FA6", "#A6DCF0", "#0D1B27"]
    meta["codex"]["note"] = ("Tinker robots and drones (make_robots_v2.py --concept A): same sizes, frame counts, fps and anchors as the Pip strips. "
                             "tint1-3 = overheating (steam puffs, red cheek vents at 2+, red bulb at 3); no sweat/pant. ctx/pack = battery overlay "
                             "left of the treads (stage 1 = 70-89% context, 2 = 90-97, 3 = 98+). Accessories are not drawn on robots.")
    json.dump(meta, open(mp, "w"), indent=1)
    sprint_sheet(os.path.join(HERE, "..", "sprint8-robots.png"))
    print("codex A written")


def sprint_sheet(path):
    """Full set from the files on disk: per state all frames, then tint1-3 f0, then pack1-3 f0; minis below. Dark+light, 1x and 4x."""
    cx = os.path.join(SPR, "codex")
    fr = lambda p, i, w: Image.open(os.path.join(cx, p)).convert("RGBA").crop((i * w, 0, i * w + w, w))
    def panel(bg):
        W = 12 * 26 + 4
        im = Image.new("RGBA", (W, (len(STATES) + 2) * 26 + 4), H(bg))
        for r, (st, k) in enumerate(STATES.items()):
            y = 2 + r * 26
            for i in range(k): im.alpha_composite(fr(f"{st}.png", i, 24), (2 + i * 26, y))
            if st == "stale": continue
            for n in (1, 2, 3): im.alpha_composite(fr(f"tint{n}-{st}.png", 1 % k, 24), (2 + (3 + n) * 26, y))
            for n in (1, 2, 3):
                im.alpha_composite(fr(f"{st}.png", 1 % k, 24), (2 + (6 + n) * 26, y)); im.alpha_composite(fr(f"ctx/pack{n}-{st}.png", 1 % k, 24), (2 + (6 + n) * 26, y))
        for r, (st, k) in enumerate(MINIS.items()):
            y = 2 + len(STATES) * 26 + (r // 3) * 26; x0 = (r % 3) * 4 * 26 // 1
            for i in range(k): im.alpha_composite(fr(f"mini-{st}.png", i, 14), (2 + x0 + i * 18, y + 5))
            im.alpha_composite(fr(f"tint3-mini-{st}.png", 0, 14), (2 + x0 + 3 * 18 + 4, y + 5))
        return im
    ps = [panel("#202020"), panel("#F3F3F3")]
    w, h = ps[0].size
    # 4x of both: stack light 4x under dark 4x
    big = Image.new("RGBA", (w * 4, h * 8 + 8), (120, 120, 120, 255))
    big.alpha_composite(ps[0].resize((w * 4, h * 4), Image.NEAREST), (0, 0)); big.alpha_composite(ps[1].resize((w * 4, h * 4), Image.NEAREST), (0, h * 4 + 8))
    final = Image.new("RGBA", (w + 12 + w * 4, h * 8 + 8), (120, 120, 120, 255))
    final.alpha_composite(ps[0], (0, 0)); final.alpha_composite(ps[1], (0, h + 4)); final.alpha_composite(big, (w + 12, 0))
    final.convert("RGB").save(path)


if __name__ == "__main__":
    a = sys.argv[1:]
    if "--write" in a: write(a[a.index("--concept") + 1])
    else: print(sheet(a[a.index("--sheet") + 1] if "--sheet" in a else os.path.join(HERE, "..", "robot-concepts.png")))
