"""README animations -> ../readme/ (react-commit.gif, react-push.gif, react-tests.gif, done-sign.gif).
Composed from the real sprite strips, the same layers the app stacks. Run: py -I make_reactions.py"""
import json, os
from PIL import Image

D = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
SP, OUT = os.path.join(D, "sprites"), os.path.join(D, "readme")
STATES = json.load(open(os.path.join(SP, "states.json")))
K, PAD, BG = 6, 4, "#232225"  # pixel scale, room for the hop, dark taskbar (--bar)
STEP = 125  # ms per gif frame = the reactions' 8 fps

def strip(path):
    im = Image.open(os.path.join(SP, path)).convert("RGBA")
    return [im.crop((i * 24, 0, i * 24 + 24, 24)) for i in range(im.width // 24)]

def pose(state):  # base + cap, as the strip draws a main Pip
    base, cap = strip(f"{state}.png"), strip(f"acc/cap-{state}.png")
    return [Image.alpha_composite(b, c) for b, c in zip(base, cap)], STATES[state]["fps"]

def canvas():
    return Image.new("RGBA", (24 + 2 * PAD, 24 + PAD), BG)

def at(frames, fps, t_ms):
    return frames[int(t_ms * fps / 1000) % len(frames)]

def save(name, ims):
    big = [im.convert("RGB").resize((im.width * K, im.height * K), Image.NEAREST) for im in ims]
    # GIF delays use whole centiseconds. Alternate 12 and 13 to keep 8 fps.
    big[0].save(os.path.join(OUT, name), save_all=True, append_images=big[1:], duration=[120, 130] * (len(big) // 2), loop=0, disposal=1)
    print(name, len(big), "frames")

def reaction(kind):
    body, fps = pose("done")
    fx = strip(f"react/react-{kind}.png")
    hop = STATES[f"react-{kind}"].get("hop_dy") or [0] * len(fx)
    ims = []
    for i in range(len(fx) + 8):  # play once, then 1 s of plain Pip before the loop restarts
        im = canvas()
        dy = hop[i] if i < len(fx) else 0
        im.alpha_composite(at(body, fps, i * STEP), (PAD, PAD + dy))
        if i < len(fx): im.alpha_composite(fx[i], (PAD, PAD))
        ims.append(im)
    save(f"react-{kind}.gif", ims)

def done_sign():
    ims = []
    for state, secs in (("done", 2.5), ("asleep", 3.5)):
        body, fps = pose(state)
        sign = strip(f"seen/sign-{state}.png")
        for i in range(int(secs * 1000 / STEP)):
            im = canvas()
            j = int(i * STEP * fps / 1000) % len(body)  # the sign shares the base frame index
            im.alpha_composite(body[j], (PAD, PAD)); im.alpha_composite(sign[j], (PAD, PAD))
            ims.append(im)
    save("done-sign.gif", ims)

for k in ("commit", "push", "tests"): reaction(k)
done_sign()
