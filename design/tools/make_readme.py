"""Run py -I make_readme.py --strip-only for the README strip (Pillow, Windows 11).
Omit --strip-only to also capture the older card, stats, heat and settings mockups in Edge."""
import json, os, re, subprocess, sys
from functools import cache
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

D = Path(__file__).resolve().parents[1]
SP, OUT = D / "sprites", D / "readme"
OUT.mkdir(exist_ok=True)
states = json.loads((SP / "states.json").read_text())
dark = (D / "tokens.css").read_text(encoding="utf8").split("}")[0]
tokens = dict(re.findall(r"--([\w-]+):\s*(#[\da-fA-F]{6})", dark))
K = 4  # integer scale, 48 logical pixels high

def meter(width, claude, codex, pill=False):
    # ui/src/strip.css: 36px number, 8px gap, 32px lanes. Both weeks are below 80%.
    im = Image.new("RGB", (width*K, 48*K), tokens["bar"])
    draw = ImageDraw.Draw(im, "RGBA")
    def box(x, y, w, h, r, color):
        draw.rounded_rectangle((x*K, y*K, round((x+w)*K)-1, (y+h)*K-1), r*K, fill=color)

    x = 17
    if pill:
        box(x, 6, 100, 36, 18, (255, 255, 255, 15))
        draw.rounded_rectangle((x*K, 6*K, (x+100)*K-1, 42*K-1), 18*K, outline=(255, 255, 255, 23), width=K)
        x += 12
    orange, blue = tokens["mk-claude"], tokens["mk-cx"]
    number = str(max(claude, codex))
    big, small = (ImageFont.truetype("SegUIVar.ttf", size*K) for size in (16, 11))
    for font in (big, small):
        font.set_variation_by_name("Semibold Small")
    draw.text((x*K, 30*K), number, blue if codex > claude else orange, font=big, anchor="ls")
    draw.text((x*K + big.getlength(number), 30*K), "%", tokens["text-2"], font=small, anchor="ls")
    for y, pct, color in [(18, claude, orange), (26, codex, blue)]:
        box(x+44, y, 32, 4, 2, (242, 242, 242, 41))
        box(x+44, y, 32*pct/100, 4, 2, color)
    return im

@cache
def frames(name):
    im = Image.open(SP / (name + ".png")).convert("RGBA")
    return [im.crop((x, 0, x+24, 24)).resize((24*K, 24*K), Image.NEAREST) for x in range(0, im.width, 24)]

def sprite(im, x, state, ms, *layers):
    i = ms * states[state]["fps"] // 1000 % states[state]["frames"]
    for name in layers or (state,):
        tile = frames(name)[i]
        im.paste(tile, (x*K, 12*K), tile)

still = meter(182, 18, 61, pill=True)
sprite(still, 137, "running", 125, "running", "acc/headphones-running")
still.save(OUT / "taskbar.png", optimize=True)

# Quantize the static text once so its antialiasing stays fixed as the sprite palette changes.
lanes = meter(200, 42, 35).quantize(colors=128).convert("RGB")

def frame(ms):
    im = lanes.copy()
    if ms < 2000:
        sprite(im, 113, "typing", ms)
    elif ms < 3600:
        well = ImageDraw.Draw(im, "RGBA")
        well.rounded_rectangle((109*K, 2*K, 141*K-1, 46*K-1), 4*K, fill=tokens["warn"] + "29")
        sprite(im, 113, "needs-permission", ms-2000)
    else:
        sprite(im, 113, "done", ms-3600, "done", "seen/sign-done")
    if ms >= 1000:
        sprite(im, 155, "searching", ms-1000, "codex/searching")
    return im

frame(2200).save(OUT / "hero.png", optimize=True)
timeline = [frame(ms) for ms in range(0, 5000, 50)]
gif = OUT / "hero.gif"
timeline[0].save(gif, save_all=True, append_images=timeline[1:], duration=50, loop=0, disposal=1)
with Image.open(gif) as demo:
    assert demo.info["loop"] == 0 and gif.stat().st_size < 1_500_000
    meter_box = (0, 0, 100*K, 48*K)
    expected = lanes.crop(meter_box).tobytes()
    duration = 0
    for i in range(demo.n_frames):
        demo.seek(i)
        assert demo.crop(meter_box).convert("RGB").tobytes() == expected
        duration += demo.info["duration"]
    assert duration == 5000
print(f"hero.gif: {duration} ms, {gif.stat().st_size} bytes")
if "--strip-only" in sys.argv:
    sys.exit()

EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
S = 2  # integer pixel scale

def edge(page, *args):
    return subprocess.run([EDGE, "--headless", "--disable-gpu", "--allow-file-access-from-files", *args, "file:///" + page.replace("\\", "/")],
                          capture_output=True, text=True, timeout=120).stdout

def shoot(page, png, w, h):
    edge(page, f"--window-size={w},{h}", "--force-device-scale-factor=2", f"--screenshot={png}")

def rects(page):
    out = edge(page, "--virtual-time-budget=3000", "--dump-dom")
    return json.loads(re.search(r'<pre id="pos">(.*?)</pre>', out, re.S).group(1).replace("&quot;", '"').replace("&amp;", "&"))

# ---------------- page for the strip scenes ----------------
src = open(os.path.join(D, "mockup.html"), encoding="utf8").read()
head = src[:src.index("<body>")]
js = src[src.index("<script>") + 8:src.index("const SC=")]
body = f"""<body style="padding:0;width:700px;background:#0b0b0d"><div id="out" style="position:relative;height:1100px"></div><script>{js}
const wall='linear-gradient(135deg,#1c2b4d,#101a30 55%,#2b1c40)';
const place=(id,top,html)=>`<div id="${{id}}" style="position:absolute;left:10px;top:${{top}}px">${{html}}</div>`;
const sc=(o)=>scene(o,'dark',0).replace('data-theme="dark" style="','data-theme="dark" style="background:'+wall+';');
const cardScene=sc({{u1:[64,'2h 5m'],agents:[AG('api-server','typing',['working','working'],'on'),AG('pcb-notes','asleep'),AG('scratch','thinking',[],'k2')],card:hover,cardX:'88px'}});
const statsScene=sc({{stats:1,statsOpen:1,u1:[64,'2h 5m'],agents:[AG('api-server','typing',['working']),AG('pcb-notes','asleep')]}});
const cap=(t)=>`<span style="font:11px var(--font);color:var(--text-2)">${{t}}</span>`;
const col=(c,t)=>`<div style="display:flex;flex-direction:column;align-items:center;gap:6px;padding:0 14px">${{ag('api-server','typing',[],c)}}${{cap(t)}}</div>`;
const heatScene=`<div class="scene" data-theme="dark" style="width:300px;height:84px;background:${{wall}}"><div class="tb" style="height:84px;align-items:flex-start;justify-content:center"><div class="agents" style="gap:6px;padding-top:6px">${{col('','normal')}}${{col('t2','90% sweats')}}${{col('t3','97% pants')}}</div></div></div>`;
document.getElementById('out').innerHTML=place('card',150,cardScene)+place('stats',480,statsScene)+place('heat',810,heatScene);
const P={{}};
for(const id of ['card','stats','heat']){{const r=document.getElementById(id);const b=r.getBoundingClientRect();P[id]={{box:[b.left,b.top,b.width,b.height]}};}}
const pre=document.createElement('pre');pre.id='pos';pre.textContent=JSON.stringify(P);document.body.appendChild(pre);
</script></body></html>"""
tmp = os.path.join(D, "_readme_tmp.html")
open(tmp, "w", encoding="utf8").write(head + body)
pos = rects(tmp)
shot = os.path.join(D, "_readme_tmp.png"); shoot(tmp, shot, 700, 1100)
img = Image.open(shot).convert("RGB")
def crop(id, w=None, h=None):
    x, y, bw, bh = pos[id]["box"]
    return img.crop((round(x * S), round(y * S), round((x + (w or bw)) * S), round((y + (h or bh)) * S)))
crop("card", 410).save(os.path.join(OUT, "card.png"), optimize=True)
crop("stats", 330, None).save(os.path.join(OUT, "stats.png"), optimize=True)
crop("heat").save(os.path.join(OUT, "heat.png"), optimize=True)

# ---------------- settings window (dark) ----------------
ss = open(os.path.join(D, "settings-mockup.html"), encoding="utf8").read()
inj = """<script>{const w=document.querySelector('[data-theme=dark] .win');const b=w.getBoundingClientRect();
const pre=document.createElement('pre');pre.id='pos';pre.textContent=JSON.stringify({win:[b.left,b.top,b.width,b.height]});document.body.appendChild(pre);}</script></body>"""
stmp = os.path.join(D, "_readme_set.html")
open(stmp, "w", encoding="utf8").write(ss.replace("</body>", "<style>.win{height:430px!important}</style>" + inj))
sp = rects(stmp)["win"]
sshot = os.path.join(D, "_readme_set.png"); shoot(stmp, sshot, 1100, 700)
pad = 8
Image.open(sshot).convert("RGB").crop((round((sp[0] - pad) * S), round((sp[1] - 2) * S), round((sp[0] + sp[2] + pad) * S), round((sp[1] + sp[3] + pad) * S))).save(os.path.join(OUT, "settings.png"), optimize=True)
for f in (tmp, shot, stmp, sshot): os.remove(f)
for n in sorted(os.listdir(OUT)): print(n, os.path.getsize(os.path.join(OUT, n)) // 1024, "KB", Image.open(os.path.join(OUT, n)).size)
