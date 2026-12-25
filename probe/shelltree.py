# End to end: locate the word with locate.py alone, draw over it with an
# X11 override-redirect window, compare with OCR of the screenshot.
from base import *
import locate as L
APP = sys.argv[1]
a11y_on(); time.sleep(1); print('window', launch(APP)); shot('launched')
b = None
for _ in range(5):
    b = b or find_word(); 
    if not b: time.sleep(3)
if not b: raise SystemExit('no text')
A = (b['acc'], b['start'], b['start'] + len(WORD)); sh = L.Shell()
def see(tag, draw=True, sc=1.0):
    w = app_window(); sh = L.Shell(); r = L.locate(sh, *A); print(f'--- {tag} truth buffer', w['buffer'], 'frame', w['frame'], w['client'])
    if not r: print('  NOT LOCATED', L.ext(L.frame_of(b['acc']), L.WIN), sh.windows()); shot(tag); return None
    print('  shell tree window', r['window'], 'EXACT' if all(abs(p - q) <= 1 for p, q in zip(r['window'], w['buffer'])) else 'WRONG', '| candidates', r['same_size'], 'covered', r['covered'], 'overview', r['overview'], r['kit'])
    p = shot(tag); img = Image.open(p).size[0] / sh.stage[0]; g = ocr(p, img); e = r['word']
    print('  word', [round(v, 1) for v in e], 'OCR', g, 'error [left, middle, right]', g and [round(e[0] - g[0], 1), round(e[1] + e[3] / 2 - g[1] - g[3] / 2, 1), round(e[0] + e[2] - g[0] - g[2], 1)])
    if draw:
        k, xs = L.xratio(sh); pr, line = ortest([v * k for v in e]); shot(tag + '-drawn'); print('  X11 ratio', k, xs, '|', line, '| shell puts it at', [q['frame'] for q in ev('return T.windows()') if q['or']]); pr.kill(); pr.wait(); time.sleep(.3)
    return r
from PIL import Image
place(237, 143, 1000, 640); r = see('floating')
place(411, 87, 900, 700); see('moved')
print('=== cost'); 
def ms(f, n=60):
    ts = []
    for _ in range(n): t = time.perf_counter(); f(); ts.append((time.perf_counter() - t) * 1000)
    return f'median {statistics.median(ts):.2f} ms, worst {max(ts):.2f} ms'
actor = r['actor'] if r else None
if r: print('  one window rectangle', ms(lambda: L.ext(r['actor'])), '| full locate', ms(lambda: L.locate(sh, *A)))
print('=== follows a drag'); w = app_window()
seq = []
for i in range(5):
    ev(f"T.win({w['id']}).move_frame(true, {300 + i * 40}, {100 + i * 20}); return 1"); t = time.perf_counter()
    while True:
        q = L.locate(sh, *A); tr = app_window()['buffer']
        if q and q['window'] == tr or time.perf_counter() - t > 2: break
    seq.append(round((time.perf_counter() - t) * 1000)); 
print('  ms until the tree agrees with the new place', seq)
ev(f"T.win({w['id']}).move_frame(true, 237, 143); await T.sleep(400); return 1")
print('=== covered by another window')
cov = subprocess.Popen(['/usr/bin/python3', HERE + '/cover.py'], env=dict(os.environ, GDK_BACKEND='wayland', GSK_RENDERER='cairo')); time.sleep(6); r = L.locate(sh, *A)
if r:
    e = r['word']; tryit('cover', lambda: ev(f"const c=global.get_window_actors().map(a=>a.meta_window).find(w=>w.get_title()==='COVERWINDOW'); c.move_frame(true,{int(e[0] - 60)},{int(e[1] - 70)}); c.activate(global.get_current_time()); await T.sleep(800); return 1")); see('covered', False)
    ev("global.get_window_actors().map(a=>a.meta_window).find(w=>w.get_title()==='COVERWINDOW').move_frame(true,20,800); await T.sleep(500); return 1"); print('  moved away: covered', L.locate(sh, *A)['covered'])
cov.kill(); cov.wait(); time.sleep(1)
print('=== overview, minimized, other workspace')
ev('Main.overview.show(); await T.sleep(1500); return 1'); r = L.locate(sh, *A); print('  overview', r and (r['overview'], r['window'])); ev('Main.overview.hide(); await T.sleep(1200); return 1'); r = L.locate(sh, *A); print('  after overview', r and (r['overview'], r['window']))
ev(f"T.win({w['id']}).minimize(); await T.sleep(1200); return 1"); r = L.locate(sh, *A); print('  minimized', r and r['window']); ev(f"T.win({w['id']}).unminimize(); T.win({w['id']}).activate(global.get_current_time()); await T.sleep(1000); return 1")
ev(f"T.win({w['id']}).change_workspace_by_index(1,true); await T.sleep(1000); return 1"); r = L.locate(sh, *A); print('  other workspace', r and r['window']); ev(f"T.win({w['id']}).change_workspace_by_index(0,true); T.win({w['id']}).activate(global.get_current_time()); await T.sleep(1000); return 1")
maximize(); see('maximized')
for k, n in ((0xff51, 'left'), (0xff53, 'right')):
    place(237, 143, 1000, 640); ev(f'await T.keys(0xffeb,{k}); await T.sleep(1500); return 1'); time.sleep(1); see('tiled-' + n)
for feat, sc in ((None, 2.0), ("['scale-monitor-framebuffer']", 1.25), ("['scale-monitor-framebuffer','xwayland-native-scaling']", 1.5)):
    print('=== scale', sc, feat); real = tryit('scale', lambda: scale(feat, sc))
    if real: place(107, 63, 660, 420); see(f"scale{sc}")
