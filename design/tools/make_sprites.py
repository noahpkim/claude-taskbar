"""Procedural pixel sprites for "Pip" (original mascot). Run: py make_sprites.py
Writes ../sprites/<state>.png (1x strips), sheet.png, states.json, preview.png (scaled, both themes)."""
import json, os, sys
from PIL import Image

OUT = os.path.join(os.path.dirname(__file__), "..", "sprites")
os.makedirs(OUT, exist_ok=True)
H = lambda s: tuple(int(s[i:i+2], 16) for i in (1, 3, 5)) + (255,)
BODY, SHADE, HI, DEEP = H("#DB7650"), H("#BC5A36"), H("#F3A27C"), H("#9A432A")   # one light from the top-left: HI rim, BODY, SHADE, DEEP corner
OUTL, OUTL_LIT, EYE, CREAM = H("#3E1D12"), H("#7A3A20"), H("#2B1710"), H("#FFF4EC")   # selective outline: lighter on the lit (top/left) side, darker below/right
AMBER, KEY1, KEY2 = H("#FFB224"), H("#8A8A94"), H("#5E5E68")
DROP, GLASS, GRAY = H("#7CC4FF"), H("#9FD0E8"), H("#8E93A3")


def polish_sheet(tag):
    """Contact sheet built from the PNG files on disk (dark top, light bottom). `--sheet before` is run BEFORE a redesign, `--sheet after` by the normal run."""
    sd = OUT
    def strip_frame(path, i, w, h):
        try: im = Image.open(path).convert("RGBA")
        except FileNotFoundError: return Image.new("RGBA", (w, h))
        return im.crop((i * w, 0, (i + 1) * w, h))
    states = ["asleep", "thinking", "typing", "searching", "running", "needs-permission", "done", "error", "stale"]
    minis = ["asleep", "working", "needs-permission", "done"]
    rows = [(None, 0, 0), ("cap", 1, 0), ("glasses", 2, 1), ("crown", 3, 2), ("headphones", 3, 3), ("bow", 2, 0)]
    cw, pad, sc = 24, 6, 4
    W = (len(states) + len(minis) + 2) * (cw + pad) + pad; Hh = len(rows) * (cw + pad) + pad
    out = Image.new("RGB", (W * sc, Hh * sc * 2), (0, 0, 0))
    for ti, bg in enumerate(("#232225", "#F3F3F3")):
        img = Image.new("RGBA", (W, Hh), H(bg))
        for r, (acc, pk, tint) in enumerate(rows):
            y = pad + r * (cw + pad); fi = 1
            for ci, st in enumerate(states):
                x = pad + ci * (cw + pad)
                base = f"{sd}/tint/tint{tint}-{st}.png" if tint and st != "stale" else f"{sd}/{st}.png"
                n = 1 if st == "stale" else 4
                if st == "error": n = 2
                f = fi % n
                img.alpha_composite(strip_frame(base, f, 24, 24), (x, y))
                if pk: img.alpha_composite(strip_frame(f"{sd}/ctx/pack{pk}-{st}.png", f, 24, 24), (x, y))
                if acc: img.alpha_composite(strip_frame(f"{sd}/acc/{acc}-{st}.png", f, 24, 24), (x, y))
                if tint >= 2 and st != "stale":
                    img.alpha_composite(strip_frame(f"{sd}/overlay-sweat.png", f, 24, 24), (x, y))
                if tint == 3 and st != "stale": img.alpha_composite(strip_frame(f"{sd}/pant/pant-{st}.png", f, 24, 24), (x, y))
            for ci, st in enumerate(minis):
                x = pad + (len(states) + ci) * (cw + pad) + 5; n = {"asleep": 2, "working": 2, "needs-permission": 2, "done": 2}[st]
                base = f"{sd}/tint/tint{tint}-mini-{st}.png" if tint else f"{sd}/mini-{st}.png"
                img.alpha_composite(strip_frame(base, fi % n, 14, 14), (x, y + 5))
                if pk: img.alpha_composite(strip_frame(f"{sd}/ctx/pack{min(pk, 2)}-mini-{st}.png", fi % n, 14, 14), (x, y + 5))
                if acc: img.alpha_composite(strip_frame(f"{sd}/acc/{acc}-mini-{st}.png", fi % n, 14, 14), (x, y + 5))
                if tint >= 2 and os.path.exists(f"{sd}/overlay-sweat-mini.png"):
                    img.alpha_composite(strip_frame(f"{sd}/overlay-sweat-mini.png", fi % 4, 14, 14), (x, y + 5))
            if r == 5:
                fl = Image.open(f"{sd}/flame.png").convert("RGBA").crop((0, 0, 8, 9)); img.alpha_composite(fl, (pad + (len(states) + len(minis)) * (cw + pad) + 4, y + 6))
        out.paste(img.resize((W * sc, Hh * sc), Image.NEAREST).convert("RGB"), (0, ti * Hh * sc))
    out.save(os.path.join(OUT, "..", f"polish-{tag}.png"))

if len(sys.argv) > 2 and sys.argv[1] == "--sheet":
    polish_sheet(sys.argv[2]); sys.exit(0)

CODEX = False  # True while building the Codex variant (slate body, mirrored cowlick)
CUR = None  # accessory name while building overlay strips, else None

class Cv:
    def __init__(s, w, h): s.w, s.h, s.p = w, h, {}
    def set(s, x, y, c):
        if 0 <= x < s.w and 0 <= y < s.h: s.p[(x, y)] = c
    def rect(s, x0, y0, x1, y1, c):
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1): s.set(x, y, c)
    def pix(s, pts, c, dx=0, dy=0):
        for x, y in pts: s.set(x + dx, y + dy, c)

def render(main, fx, w, h, skip=()):
    """main layer gets a 1px outline; fx layer is drawn un-outlined on top. `skip`: cells that never get outline (accessories: face, arms)."""
    out = Cv(w, h)
    for (x, y), c in main.p.items(): out.set(x, y, c)
    for (x, y) in list(main.p):
        for nx, ny in ((x+1, y), (x-1, y), (x, y+1), (x, y-1)):
            if (nx, ny) not in main.p and (nx, ny) not in skip: out.set(nx, ny, OUTL_LIT if (nx < x or ny < y) else OUTL)
    for (x, y), c in main.p.items(): out.set(x, y, c)
    for (x, y), c in fx.p.items(): out.set(x, y, c)
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    for (x, y), c in out.p.items(): img.putpixel((x, y), c)
    return img

EYES = {  # (pixels, colour) lists; left eye centred on x 7-8, right on 15-16 (mirror about x 11.5); glint = top-left cream pixel
 "open":   lambda e: [([(x, y) for x in (7, 8, 15, 16) for y in (e, e+1, e+2)], EYE), ([(7, e), (15, e)], CREAM)],
 "up":     lambda e: [([(x, y) for x in (7, 8, 15, 16) for y in (e-1, e, e+1)], EYE), ([(7, e-1), (15, e-1)], CREAM)],
 "left":   lambda e: [([(x, y) for x in (6, 7, 14, 15) for y in (e, e+1, e+2)], EYE), ([(6, e), (14, e)], CREAM)],
 "right":  lambda e: [([(x, y) for x in (8, 9, 16, 17) for y in (e, e+1, e+2)], EYE), ([(8, e), (16, e)], CREAM)],
 "closed": lambda e: [([(6, e+1), (7, e+2), (8, e+2), (9, e+1), (14, e+1), (15, e+2), (16, e+2), (17, e+1)], EYE)],
 "happy":  lambda e: [([(6, e+2), (7, e+1), (8, e+1), (9, e+2), (14, e+2), (15, e+1), (16, e+1), (17, e+2)], EYE)],
 "x":      lambda e: [([(7, e), (9, e), (8, e+1), (7, e+2), (9, e+2), (14, e), (16, e), (15, e+1), (14, e+2), (16, e+2)], EYE)],
 "wide":   lambda e: [([(x, y) for x in (7, 8, 9, 14, 15, 16) for y in (e, e+1, e+2)], EYE), ([(7, e), (14, e)], CREAM)],
}
MOUTH = {None: [], "smile": lambda m: [(10, m), (13, m), (11, m+1), (12, m+1)], "flat": lambda m: [(11, m+1), (12, m+1)],
         "gasp": lambda m: [(11, m), (12, m), (11, m+1), (12, m+1)], "frown": lambda m: [(11, m), (12, m), (10, m+1), (13, m+1)],
         "smirk": lambda m: [(12, m+1), (13, m+1), (14, m)]}
ARM = {  # rows relative to top t; side L uses x=3,4 and R x=19,20; "out" shifts 1 px outward
 "down": lambda t: (t+4, t+7), "up": lambda t: (t-2, t+3), "low": lambda t: (t+9, t+11),
 "mid": lambda t: (t+2, t+5), "none": None}

def pip(t=6, b=17, eyes="open", la="down", ra="down", legs="stand", tuft="full",
        dx=0, keyboard=None, extra_main=None, extra_fx=None, ground=21, mouth=None):
    if CUR:   # accessory overlay for this exact pose; effects (sparkle, "!", Zs, magnifier) are passed so they stay in front
        fxm = Cv(24, 24); [fn(fxm) for fn in (extra_main, extra_fx) if fn]
        return acc_main(CUR, t, dx, la=la, ra=ra, tuft=tuft, eyes=eyes, fx=set(fxm.p))
    m, f = Cv(24, 24), Cv(24, 24)
    for y in range(t, b + 1):   # dome top (2-step rounding), soft bottom corners
        x0, x1 = (7, 16) if y == t else (6, 17) if y in (t + 1, b) else (5, 18)
        m.rect(x0+dx, y, x1+dx, y, BODY)
    m.rect(6+dx, b, 17+dx, b, SHADE); m.rect(18+dx, t+2, 18+dx, b-1, SHADE); m.pix([(17, t+1)], SHADE, dx)
    m.pix([(16, b), (17, b), (18, b-1)], DEEP, dx)
    m.pix([(8, t), (9, t), (7, t+1), (8, t+1), (6, t+2)], HI, dx)
    if tuft == "full" and CODEX: m.pix([(12, t-1), (11, t-2), (10, t-2), (10, t-3)], BODY, dx); m.pix([(11, t-1)], HI, dx)   # Codex: the cowlick curls the other way
    elif tuft == "full": m.pix([(11, t-1), (12, t-2), (13, t-2), (13, t-3)], BODY, dx); m.pix([(12, t-1)], HI, dx)
    elif tuft == "short": m.pix([(12, t-1), (13, t-1)], BODY, dx)
    elif tuft == "droop": m.pix([(12, t-1), (13, t-1), (14, t)], BODY, dx)
    for side, pose in (("L", la), ("R", ra)):
        spec = ARM.get(pose.replace("out", "")) if pose else None
        if not spec: continue
        y0, y1 = spec(t)
        x0 = (3 if side == "L" else 19) + (-1 if side == "L" else 1) * (1 if pose.endswith("out") else 0)
        m.rect(x0+dx, y0, x0+1+dx, y1, SHADE)
    legs_def = {"stand": [(7, 8, b+1, ground), (15, 16, b+1, ground)],
                "short": [(7, 8, b+1, b+2), (15, 16, b+1, b+2)],
                "runA": [(5, 6, b+1, ground), (15, 16, b+1, b+2)],
                "runB": [(7, 8, b+1, b+2), (17, 18, b+1, ground)],
                "foot": [(7, 8, ground, ground), (15, 16, ground, ground)],
                "none": []}[legs]
    for x0, x1, y0, y1 in legs_def: m.rect(x0+dx, y0, x1+dx, y1, SHADE); m.rect(x0+dx, y1, x1+dx, y1, DEEP)
    e = t + 3
    for pts, col in EYES[eyes](e): m.pix(pts, col, dx)
    m.pix(MOUTH[mouth](t + 7) if mouth else [], EYE, dx)
    if keyboard:
        m.rect(3, 18, 20, 20, KEY2); m.rect(3, 18, 20, 18, KEY1)
        for x in range(4, 20, 2): m.set(x, 19, KEY1)
    if extra_main: extra_main(m)
    if extra_fx: extra_fx(f)
    return render(m, f, 24, 24)

Z = [(0, 0), (1, 0), (2, 0), (1, 1), (0, 2), (1, 2), (2, 2)]
def zs(*pos): return lambda f: [f.pix(Z, GRAY, x, y) for x, y in pos]
def dots(n): return lambda f: [f.set(19 + 2*i, 3 - i, GRAY) or f.set(20 + 2*i, 3 - i, GRAY) for i in range(n)]
BANG = [(20, 0), (21, 0), (20, 1), (21, 1), (20, 2), (21, 2), (20, 3), (21, 3), (20, 5), (21, 5)]
def bang(m): m.pix(BANG, AMBER)
def drop(y): return lambda m: m.pix([(19, y), (19, y+1)], DROP)
def spark(pos): return lambda m: [m.pix([(x, y), (x-1, y), (x+1, y), (x, y-1), (x, y+1)], CREAM) for x, y in pos]
def glass(x, y):
    def f(m):
        m.pix([(x+1, y), (x+2, y), (x, y+1), (x+3, y+1), (x, y+2), (x+3, y+2), (x+1, y+3), (x+2, y+3)], CREAM)
        m.pix([(x+1, y+1), (x+2, y+1), (x+1, y+2), (x+2, y+2)], GLASS)
        m.pix([(x+3, y+4), (x+2, y+5)], KEY1)
    return f
def speed(n):
    return lambda f: [f.rect(0, 12 + 2*i, 1 + (n + i) % 2, 12 + 2*i, GRAY) for i in range(3)]

# ---------------- accessories (overlay layers, one per session/project) ----------------
# Order matters: the app's project hash indexes into ACC; new ones are only ever appended. Shapes differ, colours are secondary (colour-blind safe).
# Each accessory is pixel art anchored to the body top row t, so every pose/frame tracks the head. Rules (checked by acc_audit.py):
#  - nothing paints the face: body rows >= t+2 (eyes start at t+2 when looking up) get no accessory pixels or outline, except
#    glasses (drawn around the eyes) and headphone cups (x4-5 / x18-19, outside the eye columns 6-17);
#  - content stays >= t-2 so the outline fits in the done jump frame (t=3); only x12-13 may use t-3, the cowlick's own pixels, so hats cover it;
#  - outline is never drawn over the raised arms; the bandana tails go behind the arms.
ACC = ["cap", "headphones", "glasses", "bow", "beanie", "crown", "partyhat", "propeller", "chefhat", "catears", "flower", "bandana"]
BLUE, BLUE_D, BLUE_H = H("#4A74D9"), H("#2E4A99"), H("#86A6F0")
PHONE, PHONE_C, PHONE_H = H("#3C3C48"), H("#7A7A8C"), H("#B4B4C4")
HP, HP_D, HP_H, HP_K = H("#8A97B3"), H("#5F6B86"), H("#B8C3DA"), H("#46506A")
FRAME, GLINT = H("#2B1710"), H("#FFF4EC")
SPEC, SPEC_G = H("#1C2B5A"), H("#9FD0E8")
PINK, PINK_D, PINK_H = H("#E8508C"), H("#B02F66"), H("#F58BB5")
TEAL, TEAL_D, TEAL_H = H("#2E9C94"), H("#1E6E68"), H("#55BDB3")
SILVER, SILVER_D, GEM = H("#E4E8F0"), H("#A9B0C0"), H("#8E6FE6")
VIO, VIO_D, VIO_H = H("#8E6FE6"), H("#6A4FC0"), H("#B39DF2")
CYAN, CYAN_D, CYAN_H = H("#2BA3C6"), H("#1C7590"), H("#6CCBE3")   # never red: red is the usage tint
WHITE, WHITE_S = H("#F7F7FA"), H("#C9CDD9")
EAR, EAR_D = H("#D4D6DE"), H("#9EA2B0")
PACK, PACK_D, PACK_H = H("#5E8F6A"), H("#3F6B4B"), H("#8DBF98")
NOOUT = {"glasses", "catears"}   # the frame / dark rim (o) is its own outline
BEHIND_ARMS = {"bandana", "flower"}   # bandana tails and the flower's side petal go behind a raised arm
PAL = {"b": BLUE, "B": BLUE_D, "j": BLUE_H, "n": HP, "N": HP_D, "m": HP_H, "K": HP_K, "k": SPEC, "g": SPEC_G,
       "p": PINK, "P": PINK_D, "q": PINK_H, "t": TEAL, "T": TEAL_D, "u": TEAL_H, "w": GLINT, "W": WHITE, "x": WHITE_S,
       "s": SILVER, "S": SILVER_D, "G": GEM, "v": VIO, "V": VIO_D, "y": VIO_H, "c": CYAN, "C": CYAN_D, "h": CYAN_H, "e": EAR, "E": EAR_D, "o": FRAME}
# art: (first row relative to t, rows[, x of column 0]); main rows start at x=4 unless given, mini rows at x=1
ART = {
 "cap": (-3, ["...........B......",
              "......jjbbbbbB....",
              "....jjjbbbbbbbBB..",
              "BBBBbbbbbbbbbbbB..",
              "BBB..............."], 2),
 "headphones": (-1, ["...mmnnnnnnN....",
                     "..m..........N..",
                     "mn............NK",
                     "mn............NK",
                     "nN............KK"]),
 "glasses": (1, ["..kkkk....kkkk..",
                 ".k...gkkkk...gk.",
                 ".k....k..k....k.",
                 ".k....k..k....k.",
                 ".k....k..k....k.",
                 "..kkkk....kkkk.."]),
 "bow": (-2, [".qp.qp",
              ".ppPpp",
              ".pP.pP"]),
 "beanie": (-3, ["........ww......",
                 "....uuttwwtT....",
                 "...uutttttttT...",
                 "..utttttttttTT..",
                 ".wxwxwxwxwxwxw.."]),
 "crown": (-3, ["........ss......",
                "....s...ss...s..",
                "....ssssssssss..",
                "....SSSSGGSSSS.."]),
 "partyhat": (-3, ["........ww......",
                   "........yV......",
                   ".......yqvV.....",
                   ".......yvqV.....",
                   "......yqvvqV...."]),
 "propeller": (-3, ["........KK......",
                    "....WWWWKKxxxx..",
                    "....qpppbbbB....",
                    "...qppppbbbbB..."]),
 "chefhat": (-3, ["........WW......",
                  "...WWW.WWWW.Wx..",
                  "..WWWWxWWWWxWx..",
                  "...SSSSSSSSSS..."]),
 "catears": (-2, ["..oo........oo..",      # dark rim so the ears read on the terracotta head; base line sits on head row t+1
                  ".oepo......opeo.",
                  ".oeppo....oppeo.",
                  "..oooo....oooo.."]),
 "flower": (-2, ["..WW..",                # white 4-petal bloom with a blue heart, right of the tuft
                 "WWjbWx",
                 "WxbBxx",
                 "..Wx.."], 14),
 "bandana": (0, ["...hccWccccWcC..",
                 "cCcccWccccWcCC..",
                 "c..............."]),
}
ART_MINI = {
 "cap": (-1, ["...jbbbbB...",
              "BBjbbbbbbB.."]),
 "headphones": (-1, ["...mnnnnN...",
                     "..m......N..",
                     ".mn......NK.",
                     ".nN......KK."]),
 "glasses": (1, ["....j..j....",
                 "...j.jj.j...",
                 "...j.jj.j...",
                 "....j..j...."]),
 "bow": (-2, [".qp.qp",
              ".ppPpp",
              ".pP.pP"]),
 "beanie": (-2, [".....ww.....",
                 "....uttT....",
                 "...uttttT...",
                 "..wxwxwxwx.."]),
 "crown": (-2, ["...s.ss.s...",
                "...ssGGsS..."]),
 "partyhat": (-2, [".....ww.....",
                   ".....yV.....",
                   "....yqvV....",
                   "...yvvqvV..."]),
 "propeller": (-2, ["...WWKKxx...",
                    "....qpbB....",
                    "...qppbbB..."]),
 "chefhat": (-2, ["...WW.WWx...",
                  "..WWWWWWWx..",
                  "...SSSSSS..."]),
 "catears": (-2, ["..o......o..",
                  ".opo....opo.",
                  ".opeo..oepo.",
                  "..ooo..ooo.."]),
 "flower": (-2, [".......WW...",
                 "......WbBx..",
                 ".......Wx..."]),
 "bandana": (0, ["...hcWccC...",
                 ".CccccWcCC.."]),
}
GLASSES_MINI_HAPPY = (1, ["...jjj.jjj..."])   # happy ^ / closed eyes fill the lens rows: just the top rims and the bridge

def _art(c, x0, top, rows):
    for j, row in enumerate(rows):
        for i, ch in enumerate(row):
            if ch != ".": c.set(x0 + i, top + j, PAL[ch])

def _arm_cells(t, la, ra, dx):
    cells = set()
    for side, pose in (("L", la), ("R", ra)):
        spec = ARM.get(pose.replace("out", "")) if pose else None
        if not spec: continue
        y0, y1 = spec(t)
        x0 = (3 if side == "L" else 19) + (-1 if side == "L" else 1) * (1 if pose.endswith("out") else 0)
        cells |= {(x + dx, y) for x in (x0, x0 + 1) for y in range(y0, y1 + 1)}
    return cells

def acc_main(name, t, dx=0, la="down", ra="down", tuft="full", eyes="open", fx=()):
    c = Cv(24, 24)
    if name.startswith("pack"): t = min(t, 10)   # asleep t is 11-12: keep the pack's outline on the floor row (22), not below the feet
    def R(x0, x1, y0, y1, col): c.rect(x0+dx, y0, x1+dx, y1, col)
    def P(pts, col): c.pix(pts, col, dx)
    if name in ART:
        top, rows, *x0 = ART[name]; _art(c, (x0[0] if x0 else 4) + dx, t + top, rows)
        arms = _arm_cells(t, la, ra, dx)
        if name in BEHIND_ARMS: [c.p.pop(p, None) for p in arms]
        [c.p.pop(p, None) for p in fx]
        if name in NOOUT: return _flat(c, 24, 24)
        face = {(x + dx, y) for x in range(5, 19) for y in range(t + 2, 24)}
        img = render(c, Cv(24, 24), 24, 24, skip=face | arms | set(fx))
        if name == "bow": _whiskers(img, [(x + dx, t + r) for r in (4, 6) for x in (0, 1, 22, 23)])
        return img
    if name == "pant":  # open mouth + tongue, usage >= 97%
        R(10, 13, t+7, t+7, FRAME); R(11, 12, t+8, t+8, PINK)
    elif name == "pack1":   # small satchel on the left hip: rounded body, flap, strap up the left edge
        R(1, 4, t+6, t+11, PACK); [c.p.pop((x+dx, y), None) for x, y in ((1, t+6), (4, t+6), (1, t+11), (4, t+11))]
        R(2, 3, t+6, t+7, PACK_D); P([(1, t+7), (4, t+7)], PACK_D); P([(2, t+9)], PACK_H); R(5, 5, t+2, t+7, PACK_D); P([(5, t+7)], PACK_H)
    elif name == "pack2":   # fuller pack: flap, buckle, pocket, 2 px strap with a buckle
        R(0, 4, t+4, t+11, PACK); [c.p.pop((x+dx, y), None) for x, y in ((0, t+4), (4, t+4), (0, t+11), (4, t+11))]
        R(1, 3, t+4, t+6, PACK_D); P([(0, t+5), (4, t+5), (0, t+6), (4, t+6)], PACK_D); P([(2, t+6)], PACK_H)
        R(1, 3, t+9, t+10, PACK_D); P([(1, t+8)], PACK_H); R(5, 6, t+1, t+7, PACK_D); P([(5, t+6)], PACK_H)
    elif name == "pack3":   # stuffed: lumpy lid, tight strap with a sheen, stress ticks
        R(0, 4, t+4, t+11, PACK); [c.p.pop((x+dx, y), None) for x, y in ((0, t+11), (4, t+11))]
        R(1, 3, t+3, t+3, PACK); P([(2, t+2)], PACK)
        R(0, 4, t+4, t+5, PACK_D); P([(2, t+5)], PACK_H); R(1, 3, t+8, t+10, PACK_H); P([(1, t+8), (3, t+8), (2, t+10)], PACK_D)
        R(5, 6, t, t+7, PACK_D); P([(5, t+1), (5, t+3), (5, t+5)], PACK_H); P([(0, t+2), (4, t+2), (3, t+1)], GLINT)
    return render(c, Cv(24, 24), 24, 24)

def acc_mini(name, t, arm=(), eyes="open", fx=()):
    c = Cv(14, 14)
    R = lambda x0, x1, y0, y1, col: c.rect(x0, y0, x1, y1, col); P = c.pix
    if name in ART_MINI:
        top, rows = GLASSES_MINI_HAPPY if (name == "glasses" and eyes in ("happy", "closed")) else ART_MINI[name]
        _art(c, 1, t + top, rows)
        arms = set(arm)
        if name in BEHIND_ARMS: [c.p.pop(p, None) for p in arms]
        [c.p.pop(p, None) for p in fx]
        if name in NOOUT: return _flat(c, 14, 14)
        face = {(x, y) for x in range(3, 11) for y in range(t + 2, 14)}
        img = render(c, Cv(14, 14), 14, 14, skip=face | arms | set(fx))
        if name == "bow": _whiskers(img, [(0, t + 4), (13, t + 4)])
        return img
    if name == "pant": pass
    elif name == "pack1": R(1, 2, t+3, t+4, PACK)
    elif name == "pack2": R(1, 2, t+2, t+5, PACK); R(1, 2, t+2, t+2, PACK_D); P([(3, t+1)], PACK_D)
    elif name == "pack3": R(0, 2, t+1, t+5, PACK); R(0, 2, t+1, t+2, PACK_D); P([(3, t+1), (3, t+2)], PACK_D); P([(0, t), (2, t)], GLINT)
    return render(c, Cv(14, 14), 14, 14)

WHISKER = H("#9AA0AE")   # mid grey: reads on dark and light taskbars, where black whiskers vanish
def _whiskers(img, pts):   # Hello Kitty whiskers that go with the bow, beside the head; never over the body or an arm
    for x, y in pts:
        if 0 <= x < img.width and 0 <= y < img.height and img.getpixel((x, y))[3] == 0: img.putpixel((x, y), WHISKER)

def _flat(c, w, h):
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    for (x, y), col in c.p.items(): img.putpixel((x, y), col)
    return img

# 12x12 icons for the hover card / picker (PAL letters), drawn with the same 1 px outline
ICONS = {
 "cap":        ["............", "............", ".....jbbB...", "...jjbbbbB..", "...bbbbbbBB.", ".BBBBbbbbbB.", "............", "............", "............", "............", "............", "............"],
 "headphones":  ["............", "...mnnnnN...", "..m......N..", ".m........N.", ".mn......NK.", ".mn......NK.", ".mn......NK.", ".nN......KK.", "............", "............", "............", "............"],
 "glasses":     ["............", "............", "............", "............", "..bb....bb..", ".b.wbbbb.wb.", ".b..b..b..b.", "..bb....bb..", "............", "............", "............", "............"],
 "bow":        ["............", "............", "..qp....qp..", ".qppp..pppp.", ".ppppPPpppp.", ".pppP..ppPP.", "..PP....PP..", "............", "............", "............", "............", "............"],
 "beanie":     ["............", ".....ww.....", ".....ww.....", "...uutttT...", "..utttttTT..", ".utttttttTT.", ".wxwxwxwxwx.", ".xwxwxwxwxw.", "............", "............", "............", "............"],
 "crown":      ["............", "............", ".s...ss...s.", ".ss.ssss.ss.", ".ssssssssss.", ".SSSGGGGSSS.", ".SSSSSSSSSS.", "............", "............", "............", "............", "............"],
 "partyhat":   ["............", ".....ww.....", ".....ww.....", ".....yv.....", "....yqvV....", "....yvqV....", "...yvvvqV...", "...yqvvvV...", "..yvvqvvvV..", "..VVVVVVVV..", "............", "............"],
 "propeller":  ["............", ".....KK.....", ".WWWWKKxxxx.", ".....KK.....", "...qppbbP...", "..qpppbbbP..", ".qppppbbbbP.", ".qppppbbbbP.", "............", "............", "............", "............"],
 "chefhat":    ["............", "....WWW.....", "..WWWWWWW...", ".WWWWWWWWWx.", ".WWWWxWWWWx.", "..WWWWWWWx..", "..xxxxxxxS..", "..xxxxxxxS..", "............", "............", "............", "............"],
 "catears":    ["............", "............", ".e........e.", ".ee......eE.", ".epe....epE.", ".eppe..eppE.", ".eeeeeeeeEE.", "............", "............", "............", "............", "............"],
 "flower":     ["............", ".....WW.....", "....WWWx....", "..WW.WW.Wx..", ".WWWWjbWWWx.", ".WWWxbBxWxx.", "..Wx.Wx.xx..", "....Wxxx....", ".....xx.....", "............", "............", "............"],
 "bandana":     ["............", "............", "............", "....hcWccC..", "...hccccWcC.", "..ccWcccccC.", ".cCcccWccCC.", ".c.c........", "............", "............", "............", "............"],
}
def icon(name):
    c = Cv(12, 12)
    _art(c, 0, 0, ICONS[name])
    return _flat(c, 12, 12) if name in NOOUT else render(c, Cv(12, 12), 12, 12)   # glasses: flat mid-blue rims (an outline would fill the lenses)

def build_S():
    S = {}  # state -> (fps, [frames])
    S["asleep"]  = (2, [pip(t=t, b=20, eyes="closed", tuft="droop", legs="foot", extra_fx=zs(*zp), la="down", ra="down")
                        for t, zp in ((11, [(19, 9)]), (12, [(20, 7)]), (11, [(20, 7), (18, 4)]), (12, [(18, 4)]))])
    S["thinking"]= (3, [pip(eyes="up", ra="mid", mouth="smirk", extra_fx=dots(n)) for n in (1, 2, 3, 2)])
    S["typing"]  = (8, [pip(eyes="open", la=a, ra=r, legs="none", keyboard=True, mouth="flat") for a, r in
                        (("low", "down"), ("down", "low"), ("low", "down"), ("down", "low"))])
    S["searching"]=(4, [pip(eyes=e, ra="mid", mouth="gasp", extra_main=glass(20, y)) for e, y in
                        (("right", 5), ("right", 6), ("up", 5), ("left", 6))])
    S["running"] = (8, [pip(t=t, legs=l, eyes="right", la="mid", ra="mid", mouth="flat", extra_fx=speed(n)) for t, l, n in
                        ((6, "runA", 0), (7, "stand", 1), (6, "runB", 0), (7, "stand", 1))])
    S["needs-permission"] = (5, [pip(eyes="wide", ra=a, mouth="gasp", extra_main=bang) for a in ("up", "upout", "up", "upout")])
    S["done"]    = (6, [pip(t=t, b=b_, eyes="happy", la="up", ra="up", legs=l, mouth="smile", extra_main=spark(p)) for t, b_, l, p in
                        ((8, 18, "stand", [(2, 3)]), (5, 16, "short", [(2, 3), (21, 5)]), (3, 14, "short", [(21, 5)]), (5, 16, "short", [(2, 6)]))])  # first frame squashes (11 rows), then stretches up
    S["error"]   = (2, [pip(t=t, b=17+(t-6)*0, eyes="x", tuft="droop", la="down", ra="down", mouth="frown") for t in (6, 7)])
    QM = [(20, 0), (21, 0), (22, 1), (21, 2), (21, 4)]
    st = pip(eyes="open", tuft="short", extra_fx=lambda f: f.pix(QM, GRAY))
    S["stale"]   = (1, [Image.merge("RGBA", (*(Image.merge("RGB", st.split()[:3]).convert("L"),)*3, st.split()[3]))])
    return S


# Sweat sits ON the face (cheek/forehead, inside the silhouette of every pose: rows 12-14 are body in all poses), outlined so it reads on orange or red.
SWEAT_L = [[(7, 12)], [(7, 12), (7, 13)], [(7, 13), (7, 14)], [(7, 14)]]            # drip running down the left cheek
SWEAT_R = [[(15, 13), (15, 14)], [(15, 14)], [], [(15, 12)]]                          # a slower bead on the right cheek
DROP_HI = H("#C8E8FF")
def _drop(i):
    m = Cv(24, 24); pts = SWEAT_L[i] + SWEAT_R[i]
    for (x, y) in pts: m.set(x, y, DROP_HI if (x, y - 1) not in pts and (x, y + 1) in pts else DROP)
    return render(m, Cv(24, 24), 24, 24)
OV = {"overlay-sweat": (3, [_drop(i) for i in range(4)])}   # main Pips only: minis never sweat
# ---- mini (14x14, 8x7 body, 2 frames) ----
def mini(t=4, eyes="open", leg=True, arm=None, extra=None, fxl=None):
    if CUR:
        fxm = Cv(14, 14); [fn(fxm) for fn in (extra, fxl) if fn]
        return acc_mini(CUR, t, arm=arm or [], eyes=eyes, fx=set(fxm.p))
    m, f = Cv(14, 14), Cv(14, 14)
    for y in range(t, t + 7):
        x0, x1 = (4, 9) if y in (t, t + 6) else (3, 10)
        m.rect(x0, y, x1, y, BODY)
    m.rect(4, t+6, 9, t+6, SHADE); m.rect(10, t+1, 10, t+5, SHADE); m.pix([(9, t+6)], DEEP)
    m.pix([(5, t), (4, t+1)], HI); m.pix([(6, t-1), (7, t-1)], BODY)
    if leg: m.pix([(4, t+7), (4, t+8), (9, t+7), (9, t+8)], SHADE); m.pix([(4, t+8), (9, t+8)], DEEP)
    ey = {"open": [(5, t+2), (5, t+3), (8, t+2), (8, t+3)], "closed": [(5, t+3), (6, t+3), (7, t+3), (8, t+3)],
          "happy": [(5, t+3), (6, t+2), (7, t+3), (8, t+3)][:0] or [(4, t+3), (5, t+2), (6, t+3), (7, t+3), (8, t+2), (9, t+3)],
          "wide": [(5, t+2), (5, t+3), (8, t+2), (8, t+3), (6, t+2), (7, t+2)][:4]}[eyes]
    m.pix(ey, EYE)
    if arm: m.pix(arm, SHADE)
    if extra: extra(m)
    if fxl: fxl(f)
    return render(m, f, 14, 14)
def build_M():
    M = {}
    M["asleep"] = (2, [mini(t=6, eyes="closed", leg=False, fxl=lambda f: f.pix([(0, 0), (1, 0), (1, 1), (0, 2), (1, 2)], GRAY, 10, 1 + i)) for i in (0, 1)])
    M["working"] = (4, [mini(t=t, eyes="open", arm=a) for t, a in ((4, [(2, 7), (2, 8)]), (5, [(11, 7), (11, 8)]))])
    M["thinking"] = (3, [mini(eyes="open", fxl=lambda f, n=n: f.pix([(11 + (i % 2), 1 - i//2) for i in range(n)], GRAY)) for n in (1, 2, 3)])
    M["needs-permission"] = (5, [mini(eyes="wide", arm=[(11, 2), (11, 3), (11, 4), (11, 5)] if i == 0 else [(12, 3), (12, 4), (12, 5), (11, 6)],
                                      extra=lambda m: m.pix([(0, 2), (0, 3), (0, 5)], AMBER)) for i in (0, 1)])
    M["done"] = (6, [mini(t=t, eyes="happy", arm=[(2, t+2), (2, t+3), (11, t+2), (11, t+3)]) for t in (5, 3)])
    return M

S = build_S()
M = build_M()

def strip(frames):
    w, h = frames[0].size
    s = Image.new("RGBA", (w*len(frames), h), (0, 0, 0, 0))
    for i, fr in enumerate(frames): s.paste(fr, (i*w, 0))
    return s

ACC_ONLY = "--acc" in sys.argv   # --acc: rewrite only acc/ + accessories.json + accessory sheets (leaves base, codex/, ctx/ untouched)
if not ACC_ONLY:
  meta = {}
  for name, (fps, fr) in S.items():
      strip(fr).save(os.path.join(OUT, f"{name}.png")); meta[name] = dict(size=[24, 24], frames=len(fr), fps=fps)
  for name, (fps, fr) in OV.items():
      strip(fr).save(os.path.join(OUT, f"{name}.png")); meta[name] = dict(size=list(fr[0].size), frames=len(fr), fps=fps)
  for name, (fps, fr) in M.items():
      strip(fr).save(os.path.join(OUT, f"mini-{name}.png")); meta["mini-" + name] = dict(size=[14, 14], frames=len(fr), fps=fps)
  meta_codex = json.load(open(os.path.join(OUT, "states.json"))).get("codex")   # owned by make_robots_v2.py --write
  json.dump(meta, open(os.path.join(OUT, "states.json"), "w"), indent=1)

  # sheet + preview (6x, dark and light taskbar colours)
  rows = [(n, strip(f)) for n, (_, f) in list(S.items()) + list(OV.items()) + [("mini-" + k, v) for k, v in M.items()]]
  W = max(r.width for _, r in rows); Hs = sum(r.height + 2 for _, r in rows)
  sheet = Image.new("RGBA", (W, Hs), (0, 0, 0, 0)); y = 0
  for _, r in rows: sheet.paste(r, (0, y)); y += r.height + 2
  sheet.save(os.path.join(OUT, "sheet.png"))
  for bg, tag in (("#232225", "dark"), ("#F3F3F3", "light")):
      sc = 6; c = Image.new("RGBA", (W*sc, Hs*sc), H(bg)); c.alpha_composite(sheet.resize((W*sc, Hs*sc), Image.NEAREST))
      c.convert("RGB").save(os.path.join(OUT, f"preview-{tag}.png"))
  print(json.dumps(meta))

# ---- accessory overlays ----
AOUT = os.path.join(OUT, "acc"); os.makedirs(AOUT, exist_ok=True)
base_S, base_M = S, M
acc_meta = {"order": ACC, "icons": {a: f"acc/icon-{a}.png" for a in ACC}, "icon_size": [12, 12],
            "main": "acc/<accessory>-<state>.png (24x24 frames, same frame count and fps as sprites/<state>.png)",
            "mini": "acc/<accessory>-mini-<state>.png (14x14 frames, same as sprites/mini-<state>.png)"}
OVL = {}
for a in ACC:
    CUR = a
    Sa, Ma = build_S(), build_M()
    CUR = None
    OVL[a] = (Sa, Ma)
    for st_name, (fps, fr) in Sa.items():
        assert len(fr) == len(base_S[st_name][1]); strip(fr).save(os.path.join(AOUT, f"{a}-{st_name}.png"))
    for st_name, (fps, fr) in Ma.items():
        assert len(fr) == len(base_M[st_name][1]); strip(fr).save(os.path.join(AOUT, f"{a}-mini-{st_name}.png"))
    icon(a).save(os.path.join(AOUT, f"icon-{a}.png"))
json.dump(acc_meta, open(os.path.join(OUT, "accessories.json"), "w"), indent=1)

# contact sheet: accessories x states (first frame), dark and light, 4x
def contact(bg, path, sc=4):
    states = ["asleep", "thinking", "typing", "searching", "running", "needs-permission", "done", "error", "stale"]
    minis = ["asleep", "working", "needs-permission", "done"]
    cw, pad = 24, 4
    cols = len(states) + len(minis) + 1
    W = cols * (cw + pad) + pad; Hh = (len(ACC) + 1) * (cw + pad) + pad
    img = Image.new("RGBA", (W, Hh), bg)
    for r, a in enumerate([None] + ACC):
        y = pad + r * (cw + pad)
        for ci, s_ in enumerate(states):
            img.alpha_composite(base_S[s_][1][0], (pad + ci * (cw + pad), y))
            if a: img.alpha_composite(OVL[a][0][s_][1][0], (pad + ci * (cw + pad), y))
        for ci, s_ in enumerate(minis):
            x = pad + (len(states) + ci) * (cw + pad) + 5
            img.alpha_composite(base_M[s_][1][0], (x, y + 5))
            if a: img.alpha_composite(OVL[a][1][s_][1][0], (x, y + 5))
        if a: img.alpha_composite(icon(a), (pad + (cols - 1) * (cw + pad) + 6, y + 6))
    img.resize((W * sc, Hh * sc), Image.NEAREST).convert("RGB").save(path)
contact(H("#232225"), os.path.join(OUT, "..", "accessories-dark.png"))
contact(H("#F3F3F3"), os.path.join(OUT, "..", "accessories-light.png"))
if ACC_ONLY: sys.exit(0)

# ---- context backpack overlays (stage 1: 40-70%, 2: 70-90%, 3: 90%+) and the burn flame ----
COUT = os.path.join(OUT, "ctx"); os.makedirs(COUT, exist_ok=True)
PK = {}
for n in (1, 2, 3):
    CUR = f"pack{n}"
    Sp, Mp = build_S(), build_M()
    CUR = None
    PK[n] = (Sp, Mp)
    for st_name, (fps, fr) in Sp.items(): strip(fr).save(os.path.join(COUT, f"pack{n}-{st_name}.png"))
    for st_name, (fps, fr) in Mp.items(): strip(fr).save(os.path.join(COUT, f"pack{n}-mini-{st_name}.png"))
FB, FW = H("#3D8BFF"), H("#EAF4FF")
FLAME = [["...o..", "..oo..", ".ooo..", ".oomo.", "oommoo", "oowmoo", ".oooo."],
         ["....o.", "..ooo.", "..ooo.", ".oomo.", "oommoo", "oowmoo", ".oooo."],
         ["......", "..oo..", ".oooo.", ".oomo.", "oommoo", "oowwoo", ".oooo."]]
FM = H("#7FC2FF")
def flame(i):
    c = Cv(8, 9)
    for y, row in enumerate(FLAME[i]):
        for x, ch in enumerate(row):
            if ch != ".": c.set(x + 1, y + 1, {"o": FB, "m": FM, "w": FW}[ch])
    return render(c, Cv(8, 9), 8, 9)
flames = [flame(i) for i in range(3)]
strip(flames).save(os.path.join(OUT, "flame.png"))
json.dump({"stages": {"1": "40-69%", "2": "70-89%", "3": ">=90% (adds a sweat drop: about to compact)", "0": "below 40%: no overlay"},
           "main": "ctx/pack<stage>-<state>.png (24x24, same frames/fps as the base state; draw above the base sprite, below the accessory)",
           "mini": "ctx/pack<stage>-mini-<state>.png (14x14)",
           "flame": {"file": "flame.png", "frame": [8, 9], "frames": 3, "fps": 4, "anchor": "left: -6px; bottom: 0 of the 24 px sprite box (sits in the 10 px group gap), shown for the burnHot session only"}},
          open(os.path.join(OUT, "context.json"), "w"), indent=1)

def ctx_sheet(bg, path, sc=4):
    states = ["asleep", "thinking", "typing", "searching", "running", "needs-permission", "done", "error", "stale"]
    minis = ["asleep", "working", "needs-permission", "done"]
    rows = [(None, None), (1, None), (2, None), (3, None), (3, "cap"), (3, "crown"), (3, "headphones"), (2, "beanie")]
    cw, pad = 24, 6
    cols = len(states) + len(minis) + 1
    W = cols * (cw + pad) + pad; Hh = len(rows) * (cw + pad) + pad
    img = Image.new("RGBA", (W, Hh), bg)
    for r, (n, a) in enumerate(rows):
        y = pad + r * (cw + pad)
        for ci, s_ in enumerate(states):
            x = pad + ci * (cw + pad)
            img.alpha_composite(base_S[s_][1][0], (x, y))
            if n: img.alpha_composite(PK[n][0][s_][1][0], (x, y))
            if a: img.alpha_composite(OVL[a][0][s_][1][0], (x, y))
        for ci, s_ in enumerate(minis):
            x = pad + (len(states) + ci) * (cw + pad) + 5
            img.alpha_composite(base_M[s_][1][0], (x, y + 5))
            if n: img.alpha_composite(PK[n][1][s_][1][0], (x, y + 5))
            if a: img.alpha_composite(OVL[a][1][s_][1][0], (x, y + 5))
        if r == 3: img.alpha_composite(flames[0], (pad + (cols - 1) * (cw + pad) + 8, y + 8))
    img.resize((W * sc, Hh * sc), Image.NEAREST).convert("RGB").save(path)
ctx_sheet(H("#232225"), os.path.join(OUT, "..", "context-dark.png"))
ctx_sheet(H("#F3F3F3"), os.path.join(OUT, "..", "context-light.png"))

# ---- usage tint (3 steps) and pant ----
TINT = {1: ("#DE5A44", "#B83F2D", "#F28068", "#962F25"), 2: ("#DA4A42", "#B03230", "#EE7368", "#8E2528"), 3: ("#CB323B", "#9E2231", "#E65C5E", "#781927")}
TOUT = os.path.join(OUT, "tint"); os.makedirs(TOUT, exist_ok=True)
POUT = os.path.join(OUT, "pant"); os.makedirs(POUT, exist_ok=True)
TS = {}
_orig = (BODY, SHADE, HI, DEEP)
for n, cols in TINT.items():
    BODY, SHADE, HI, DEEP = (H(c) for c in cols)   # palette swap of the BASE sprite only; accessories/overlays keep their colours
    St, Mt = build_S(), build_M()
    BODY, SHADE, HI, DEEP = _orig
    TS[n] = (St, Mt)
    for st_name, (fps, fr) in St.items():
        if st_name != "stale": strip(fr).save(os.path.join(TOUT, f"tint{n}-{st_name}.png"))
    for st_name, (fps, fr) in Mt.items(): strip(fr).save(os.path.join(TOUT, f"tint{n}-mini-{st_name}.png"))
CUR = "pant"; PANT = build_S(); CUR = None
for st_name, (fps, fr) in PANT.items():
    if st_name != "stale": strip(fr).save(os.path.join(POUT, f"pant-{st_name}.png"))
def lum(h):
    c = [int(h[i:i+2], 16) / 255 for i in (1, 3, 5)]; c = [x/12.92 if x <= .04045 else ((x+.055)/1.055)**2.4 for x in c]
    return .2126*c[0] + .7152*c[1] + .0722*c[2]
print("body luminance by step:", {0: round(lum("#D8724A"), 3), **{n: round(lum(c[0]), 3) for n, c in TINT.items()}})

def tint_sheet(bg, path, sc=4):
    states = ["asleep", "thinking", "typing", "searching", "running", "needs-permission", "done", "error"]
    minis = ["asleep", "working", "needs-permission", "done"]
    rows = [(0, "cap"), (1, "cap"), (2, "cap"), (3, "cap"), (3, None), (3, "crown")]
    cw, pad = 24, 6
    cols = len(states) + len(minis)
    W = cols * (cw + pad) + pad; Hh = len(rows) * (cw + pad) + pad
    img = Image.new("RGBA", (W, Hh), bg)
    for r, (n, a) in enumerate(rows):
        y = pad + r * (cw + pad)
        Sx = base_S if n == 0 else TS[n][0]; Mx = base_M if n == 0 else TS[n][1]
        for ci, s_ in enumerate(states):
            x = pad + ci * (cw + pad)
            img.alpha_composite(Sx[s_][1][0], (x, y))
            if a: img.alpha_composite(OVL[a][0][s_][1][0], (x, y))
            if n >= 2: img.alpha_composite(OV["overlay-sweat"][1][1], (x, y))
            if n == 3: img.alpha_composite(PANT[s_][1][0], (x, y))
        for ci, s_ in enumerate(minis):
            x = pad + (len(states) + ci) * (cw + pad) + 5
            img.alpha_composite(Mx[s_][1][0], (x, y + 5))
            if a: img.alpha_composite(OVL[a][1][s_][1][0], (x, y + 5))
    img.resize((W * sc, Hh * sc), Image.NEAREST).convert("RGB").save(path)
tint_sheet(H("#232225"), os.path.join(OUT, "..", "usage-tint-dark.png"))
tint_sheet(H("#F3F3F3"), os.path.join(OUT, "..", "usage-tint-light.png"))
flames[0].save(os.path.join(OUT, "flame-icon.png"))  # 8x9, for the hover-card "Using x%" row

# ======================= Sprint 6: "seen" sign, one-shot reactions =======================
S6 = os.path.join(OUT, "seen"); os.makedirs(S6, exist_ok=True)
RX = os.path.join(OUT, "react"); os.makedirs(RX, exist_ok=True)
GOOD, GOOD_D = H("#3FA66B"), H("#2B7A4B")      # calm green (never amber; amber is needs-you only)
STICK = H("#8A5A3C")
DONE_T, ASLEEP_T = [8, 5, 3, 5], [11, 12, 11, 12]
def _sign(t, i, asleep):
    """Check-sign on a stick, left of Pip: 5x5 cream board with a green check; sways 1 px every other frame; planted in the ground when asleep."""
    c = Cv(24, 24); ft = max(0, t - 7); sway = i % 2
    end = 21 if asleep else t + 4
    for y in range(ft + 2, end + 1): c.set(2, y, STICK)
    by = ft + sway
    c.rect(3, by, 7, by + 4, CREAM)
    for x, y in ((4, 2), (5, 3), (6, 2), (7, 1)): c.set(x, by + y, GOOD)
    c.set(4, by + 3, GOOD_D) if False else None
    c.set(7, by + 4, H("#DCCFC4")); c.set(6, by + 4, H("#DCCFC4"))   # one shaded corner: same top-left light as Pip
    return render(c, Cv(24, 24), 24, 24)
SEEN = {"sign-done": (6, [_sign(DONE_T[i], i, False) for i in range(4)]), "sign-asleep": (2, [_sign(ASLEEP_T[i], i, True) for i in range(4)])}

# --- reactions: 20 frames @ 8 fps (2.5 s), play once, 24x24 overlay on the right/left of Pip; hop offsets are applied by the app to base+pack+accessory(+sweat/pant)
FLAGC, FLAGC_D = H("#8E6FE6"), H("#6A4FC0")
PENN = {"A": [(2, 0), (3, 0), (4, 0), (2, 1), (3, 1), (2, 2)], "B": [(2, 0), (3, 0), (2, 1), (3, 1), (4, 1), (2, 2), (3, 2)]}
def _commit(i):
    m, f = Cv(24, 24), Cv(24, 24)
    if i >= 18: return render(m, f, 24, 24)
    off = {0: -14, 1: -11, 2: -8, 3: -4}.get(i, 0)
    wave = ["A", "A", "A", "A", "A", "A", "A", "B", "A", "B", "A", "B", "A", "A", "A", "A", "A", "A"][i]
    if i == 17: wave = "A"
    top = 11 + off
    for y in range(top, 22 + off): m.set(1, y, STICK)
    for x, y in PENN[wave]: m.set(x, top + y, FLAGC)
    m.set(2, top + 1, FLAGC_D) if wave == "A" else None
    if i == 4:
        for x, y in ((0, 21), (3, 21), (4, 20)): f.set(x, y, H("#D8D0C8"))   # plant puff
    if i == 5: f.set(0, 21, H("#D8D0C8")); f.set(4, 21, H("#D8D0C8"))
    return render(m, f, 24, 24)
def _rocket(i):
    m, f = Cv(24, 24), Cv(24, 24)
    RC, RF, WH = H("#E5484D"), H("#FF7A3D"), H("#F5EFE8")
    if i < 4: top, shake = 15, (i % 2)
    elif i < 15: top, shake = 15 - (i - 3) * 2, 0
    else: top, shake = -9, 0
    if i < 15:
        x0 = 20 + (shake if i < 4 else 0)
        m.set(x0 + 1, top, RC)
        for y in (1, 2, 3): m.rect(x0, top + y, x0 + 2, top + y, WH)
        m.set(x0 + 1, top + 2, DROP)
        m.rect(x0, top + 4, x0 + 2, top + 4, RC); m.set(x0, top + 5, RC); m.set(x0 + 2, top + 5, RC)
        fl = 1 + (i % 2) + (2 if i >= 4 else 0)
        for k in range(fl): f.set(x0 + 1, top + 6 + k, RF if k else H("#FFF1B8"))
    puff = [(19, 21), (23, 21), (21, 20)] if 2 <= i <= 6 else [(18, 20), (20, 19), (22, 19), (23, 21), (19, 21)] if 7 <= i <= 11 else [(18, 19), (22, 18), (23, 20)] if 12 <= i <= 15 else [(19, 19)] if 16 <= i <= 17 else []
    for x, y in puff: f.set(x, y, H("#D8D0C8"))
    return render(m, f, 24, 24)
CONF = [H("#E8508C"), H("#4A74D9"), H("#2E9C94"), H("#8E6FE6"), CREAM, H("#F5D06A")]
HOP = [0, 0, -1, -2, -3, -3, -2, -1, 0, -1, -2, -3, -2, -1, 0, 0, 0, 0, 0, 0]
def _tests(i):
    f = Cv(24, 24)
    if i >= 1:
        for k in range(16):
            ang = (k / 16) * 6.2832; vx = (1.8 + (k % 3) * .6) * __import__("math").cos(ang); vy = (-1.8 - (k % 4) * .5) * abs(__import__("math").sin(ang)) - .4
            tt = i - 1; x = 12 + vx * tt * .8; y = 7 + vy * tt * .8 + .09 * tt * tt * 2.4
            if tt < 14 and 0 <= x < 24 and 0 <= y < 24: f.set(int(round(x)), int(round(y)), CONF[k % 6]); f.set(int(round(x)) + 1, int(round(y)), CONF[k % 6]) if k % 2 == 0 else None
    return render(Cv(24, 24), f, 24, 24)
REACT = {"react-commit": (8, [_commit(i) for i in range(20)]), "react-push": (8, [_rocket(i) for i in range(20)]), "react-tests": (8, [_tests(i) for i in range(20)])}
for n, (fps, fr) in SEEN.items(): strip(fr).save(os.path.join(S6, n + ".png"))
for n, (fps, fr) in REACT.items(): strip(fr).save(os.path.join(RX, n + ".png"))
meta = json.load(open(os.path.join(OUT, "states.json")))
for n, (fps, fr) in SEEN.items(): meta[n] = dict(size=[24, 24], frames=len(fr), fps=fps, loop=True, path=f"seen/{n}.png", over=n.split("-")[1])
for n, (fps, fr) in REACT.items():
    meta[n] = dict(size=[24, 24], frames=len(fr), fps=fps, loop=False, path=f"react/{n}.png", duration_ms=len(fr) * 1000 // fps)
meta["react-tests"]["hop_dy"] = HOP
meta["react-tests"]["hop_applies_to"] = "base+pack+accessory+sweat+pant (not the confetti layer); do not clip the slot"
meta["react-commit"]["note"] = "overlay left of Pip; skipped while amber; not shown with sign overlays"
json.dump(meta, open(os.path.join(OUT, "states.json"), "w"), indent=1)

def sprint6_sheet(path):
    sc, pad = 4, 5; frames_shown = list(range(0, 20, 2))
    W = (len(frames_shown) + 1) * (24 + pad) + pad
    rows = [("done", "sign-done", 4), ("asleep", "sign-asleep", 4), ("thinking", "react-commit", None), ("thinking", "react-push", None), ("thinking", "react-tests", None)]
    Hh = len(rows) * (24 + pad + 6) + pad
    out = Image.new("RGB", (W * sc, Hh * sc * 2))
    for ti, bg in enumerate(("#232225", "#F3F3F3")):
        im = Image.new("RGBA", (W, Hh), H(bg))
        for r, (base, ov, n) in enumerate(rows):
            y = pad + 6 + r * (24 + pad + 6)
            shown = range(4) if n else frames_shown
            bfr = base_S[base][1]; ofr = (SEEN.get(ov) or REACT[ov])[1]
            for k, i in enumerate(shown):
                x = pad + k * (24 + pad)
                dy = HOP[i] if ov == "react-tests" else 0
                b = bfr[i % len(bfr)] if n else bfr[0]
                if base == "thinking": im.alpha_composite(OVL["cap"][0][base][1][0], (x, y + dy)) if False else None
                im.alpha_composite(b, (x, y + dy))
                im.alpha_composite(OVL["cap"][0][base][1][i % len(bfr) if n else 0], (x, y + dy))
                im.alpha_composite(ofr[i], (x, y))
        out.paste(im.resize((W * sc, Hh * sc), Image.NEAREST).convert("RGB"), (0, ti * Hh * sc))
    out.save(path)
sprint6_sheet(os.path.join(OUT, "..", "sprint6.png"))

# ======================= Sprint 7: Codex Pip (slate body, mirrored cowlick) =======================
# Codex Pip is built in memory only, for the sprint7.png history sheet; sprites/codex/ comes from make_robots_v2.py --concept A --write
CODEX_PAL = ("#6A8BA9", "#506C88", "#9DB8D0", "#3B536B")                 # BODY, SHADE, HI, DEEP
CODEX_OUT = ("#1F2C3A", "#4A6178")                                       # OUTL, OUTL_LIT: cool dark outline for the body only (overlays keep their own)
CODEX_TINT = {1: ("#8B7BA8", "#6E5F8C", "#AD9CC8", "#55476E"), 2: ("#B0638F", "#8D4A72", "#CD88AE", "#6F3558"), 3: ("#C24D6E", "#9A3A56", "#DE7A97", "#772B42")}
def _codex_build(cols):
    global BODY, SHADE, HI, DEEP, OUTL, OUTL_LIT, CODEX
    sv = (BODY, SHADE, HI, DEEP, OUTL, OUTL_LIT)
    BODY, SHADE, HI, DEEP = (H(c) for c in cols); OUTL, OUTL_LIT = (H(c) for c in CODEX_OUT); CODEX = True
    try: return build_S(), build_M()
    finally: BODY, SHADE, HI, DEEP, OUTL, OUTL_LIT = sv; CODEX = False
CXS = {}
for n, cols in {0: CODEX_PAL, **CODEX_TINT}.items():
    CXS[n] = _codex_build(cols)
if meta_codex:   # the full run rewrote states.json: put back the robots' entry untouched
    meta = json.load(open(os.path.join(OUT, "states.json"))); meta["codex"] = meta_codex
    json.dump(meta, open(os.path.join(OUT, "states.json"), "w"), indent=1)

def sprint7_sheet(path):
    sc, pad = 4, 5
    states = ["asleep", "thinking", "typing", "searching", "running", "needs-permission", "done", "error", "stale"]
    minis = ["asleep", "working", "needs-permission", "done"]
    # rows: Claude vs Codex plain, Codex + accessory/pack/sign, heat steps 1-3 (+sweat/pant) on Codex
    rows = [("claude", 0, None, 0, None), ("codex", 0, None, 0, None), ("codex", 0, "bow", 2, None), ("codex", 1, "cap", 0, None), ("codex", 2, "crown", 0, None), ("codex", 3, "beanie", 3, None)]
    W = (len(states) + len(minis)) * (24 + pad) + pad + 20; Hh = len(rows) * (24 + pad) + pad
    out = Image.new("RGB", (W * sc, Hh * sc * 2))
    for ti, bg in enumerate(("#232225", "#F3F3F3")):
        im = Image.new("RGBA", (W, Hh), H(bg))
        for r, (who, tn, acc, pk, _) in enumerate(rows):
            y = pad + r * (24 + pad)
            for ci, st in enumerate(states):
                x = pad + ci * (24 + pad)
                if who == "claude": b = base_S[st][1][0]
                else:
                    b = CXS[tn][0][st][1][0] if st != "stale" or tn == 0 else CXS[0][0][st][1][0]
                im.alpha_composite(b, (x, y))
                if pk and st != "stale": im.alpha_composite(_flat_pack(pk, st), (x, y))
                if acc: im.alpha_composite(OVL[acc][0][st][1][0], (x, y))
                if tn >= 2 and st != "stale": im.alpha_composite(OV["overlay-sweat"][1][1], (x, y))
                if tn == 3 and st != "stale": im.alpha_composite(PANT[st][1][0], (x, y))
                if r == 1 and st == "done": im.alpha_composite(SEEN["sign-done"][1][0], (x, y))
            for ci, st in enumerate(minis):
                x = pad + (len(states) + ci) * (24 + pad) + 5 + 8
                b = base_M[st][1][0] if who == "claude" else CXS[tn][1][st][1][0]
                im.alpha_composite(b, (x, y + 5))
                if acc: im.alpha_composite(OVL[acc][1][st][1][0], (x, y + 5))
        out.paste(im.resize((W * sc, Hh * sc), Image.NEAREST).convert("RGB"), (0, ti * Hh * sc))
    out.save(path)
def _flat_pack(n, st):
    return Image.open(os.path.join(OUT, "ctx", f"pack{n}-{st}.png")).convert("RGBA").crop((0, 0, 24, 24))
sprint7_sheet(os.path.join(OUT, "..", "sprint7.png"))
polish_sheet("after")  # design/polish-after.png (polish-before.png was made with --sheet before)
