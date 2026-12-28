"""Films the Android hide-on-scroll top bar: design/scroll-demo.mp4 (same thresholds and curve as the canvas prototype)."""
import pathlib, shutil, subprocess, sys, tempfile
HERE = pathlib.Path(__file__).parent; sys.path.insert(0, str(HERE))
from mock_gen import CSS, DARK, inbox
from playwright.sync_api import sync_playwright
FPS, DUR = 60, 7.6
MOVES = [(0.7, 1.7, 0, 330), (1.9, 2.8, 330, 620), (3.7, 4.4, 620, 470), (5.2, 6.4, 470, 0)]  # start, end, from, to
def ease(u): return 1 - (1 - u) ** 3
def pos(t):
    y = 0
    for a, b, f, g in MOVES:
        if t >= b: y = g
        elif t >= a: y = f + (g - f) * ease((t - a) / (b - a))
    return y
def bez(u, x1=.2, y1=.8, x2=.2, y2=1):
    lo, hi = 0, 1
    for _ in range(30):
        m = (lo + hi) / 2; x = 3*x1*m*(1-m)**2 + 3*x2*m*m*(1-m) + m**3
        lo, hi = (m, hi) if x < u else (lo, m)
    return 3*y1*m*(1-m)**2 + 3*y2*m*m*(1-m) + m**3
body = inbox(DARK).replace("{{ barMove }}","none").replace("{{ barFade }}","1").replace("{{ barShow }}","visible").replace(' onScroll="{{ onScroll }}"',"")
tmp = pathlib.Path(tempfile.mkdtemp()); font = (HERE/"fonts/outfit_variable.ttf").resolve().as_uri()
(tmp/"p.html").write_text(f'<!doctype html><meta charset=utf-8><style>@font-face{{font-family:Outfit;src:url("{font}");font-weight:100 900}}{CSS} .bar{{transition:none!important}}</style>{body}')
with sync_playwright() as p:
    br = p.chromium.launch(executable_path="/usr/bin/google-chrome"); pg = br.new_page(viewport=dict(width=390,height=844), device_scale_factor=2)
    pg.goto((tmp/"p.html").as_uri()); pg.wait_for_timeout(200)
    last, hidden, since, start, cur = 0, False, -9, 0.0, 0.0
    for i in range(int(FPS*DUR)):
        t = i/FPS; y = pos(t); want = hidden
        if y < 24: want, last = False, y
        elif abs(y-last) >= 8: want, last = y > last, y
        if want != hidden: hidden, since, start = want, t, cur
        cur = start + ((1 if hidden else 0) - start) * bez(min(1, (t-since)/.36))
        pg.evaluate("([y,h])=>{document.querySelector('.sc').scrollTop=y;const b=document.querySelector('.bar');b.style.transform=`translateY(${-112*h}px)`;b.style.opacity=1-h}", [y, cur])
        pg.screenshot(path=str(tmp/f"{i:04d}.jpg"), type="jpeg", quality=92)
    br.close()
subprocess.run(["ffmpeg","-y","-loglevel","error","-framerate",str(FPS),"-i",str(tmp/"%04d.jpg"),"-c:v","libx264","-crf","20","-pix_fmt","yuv420p","-movflags","+faststart",str(HERE/"scroll-demo.mp4")], check=True)
for n in (0, 70, 85, 180, 224, 236): shutil.copy(tmp/f"{n:04d}.jpg", f"/tmp/chk{n}.jpg") if len(sys.argv) > 1 else None
shutil.rmtree(tmp)
