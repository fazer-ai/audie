# launching, finding the word in the app (AT-SPI, ordinary client), and the
# test harness that reads the truth (audie-tools extension, tests only)
import re, shutil, statistics
from lib import *
gi.require_version('Atspi', '2.0')
from gi.repository import Atspi
Atspi.set_timeout(3000, 8000)
HERE = os.path.dirname(os.path.abspath(__file__)); WORD = 'ZEBRA'
LINES = ['The quick brown fox jumps over the lazy dog near the river', 'while a striped ZEBRA walks slowly across the dry field', 'and nobody in the village seems to notice it at all today.']
W = os.path.expanduser('~/probe-doc'); os.makedirs(W + '/ff', exist_ok=True)
open(W + '/doc.txt', 'w').write('\n'.join(LINES) + '\n')
open(W + '/doc.html', 'w').write('<!doctype html><meta charset=utf-8><title>Probe page</title><body style="font:26px/1.6 DejaVu Sans;margin:60px"><p>' + ' '.join(LINES) + '</p>')
open(W + '/ff/user.js', 'w').write('user_pref("browser.aboutwelcome.enabled",false);user_pref("datareporting.policy.dataSubmissionEnabled",false);user_pref("browser.shell.checkDefaultBrowser",false);user_pref("termsofuse.bypassNotification",true);\n')
denv = ev("return ['DISPLAY','XAUTHORITY'].map(k => GLib.getenv(k))")
os.environ['DISPLAY'] = denv[0] or ':0'
if denv[1]: os.environ['XAUTHORITY'] = denv[1]
CHROME = ['google-chrome', '--no-first-run', '--no-default-browser-check', '--password-store=basic', f'--user-data-dir={W}/chrome']
CMDS = {'texteditor': ['gnome-text-editor', '-s', W + '/doc.txt'], 'chrome': CHROME + ['file://' + W + '/doc.html'],
        'chrome-x11': CHROME + ['--ozone-platform=x11', 'file://' + W + '/doc.html'],
        'firefox': ['firefox', '--new-instance', '--profile', W + '/ff', 'file://' + W + '/doc.html'],
        'gedit': ['gedit', '-s', W + '/doc.txt'], 'code': ['code', '--no-sandbox', '--wait', '--disable-workspace-trust', '--skip-welcome', '--user-data-dir', W + '/code', W + '/doc.txt'],
        'writer': ['soffice', '--writer', '--norestore', '--nologo', W + '/doc.txt']}
OURS = ('COVERWINDOW', 'AUDIEOVER')
def app_window():
    ws = [w for w in ev('return T.windows()') if w['type'] == 0 and not w['or'] and w['title'] and w['title'] not in OURS]
    return max(ws, key=lambda w: w['frame'][2] * w['frame'][3], default=None)
def launch(app):
    subprocess.run(['systemd-run', '--user', '--quiet', '--collect', f'--unit=probe-{app}', '-E', 'WAYLAND_DISPLAY=wayland-9', '-E', 'GSK_RENDERER=cairo', '-E', 'GDK_DEBUG=gl-disable', '-E', 'DISPLAY=' + os.environ['DISPLAY'],
                    '-E', 'XAUTHORITY=' + os.environ.get('XAUTHORITY', ''), '-p', f'StandardOutput=append:{OUT}/app.log', '-p', f'StandardError=append:{OUT}/app.log'] + CMDS[app])
    for _ in range(90):
        time.sleep(1); w = app_window()
        if w: time.sleep(6); ev('Main.overview.hide(); return 1'); time.sleep(1); return app_window()
def a11y_on():
    call('org.a11y.Bus', '/org/a11y/bus', 'org.freedesktop.DBus.Properties', 'Set', GLib.Variant('(ssv)', ('org.a11y.Status', 'IsEnabled', GLib.Variant('b', True))))
def place(x, y, W_, H_):
    w = app_window(); ev(f"const w=T.win({w['id']}); try {{ w.unmaximize(3) }} catch(e) {{ w.unmaximize() }}; await T.sleep(700); w.move_resize_frame(true,{x},{y},{W_},{H_}); w.activate(global.get_current_time()); await T.sleep(1200); return 1"); time.sleep(.8)
def maximize():
    ev(f"const w=T.win({app_window()['id']}); try {{ w.maximize(3) }} catch(e) {{ w.maximize() }}; await T.sleep(1500); return 1"); time.sleep(.8)
def scale(feat, sc):
    subprocess.run(['gsettings', 'set', 'org.gnome.mutter', 'experimental-features', feat] if feat else ['gsettings', 'reset', 'org.gnome.mutter', 'experimental-features']); time.sleep(3)
    st = call('org.gnome.Mutter.DisplayConfig', '/org/gnome/Mutter/DisplayConfig', 'org.gnome.Mutter.DisplayConfig', 'GetCurrentState')
    mon = st[1][0]; mode = mon[1][0]; real = min(mode[5], key=lambda s: abs(s - sc)); print('  layout', st[3].get('layout-mode'), 'scales', [round(s, 2) for s in mode[5]])
    if abs(real - sc) > .1: return None
    call('org.gnome.Mutter.DisplayConfig', '/org/gnome/Mutter/DisplayConfig', 'org.gnome.Mutter.DisplayConfig', 'ApplyMonitorsConfig',
         GLib.Variant('(uua(iiduba(ssa{sv}))a{sv})', (st[0], 1, [(0, 0, real, 0, True, [(mon[0][0], mode[0], {})])], {})))
    time.sleep(4); return real
def rect(e): return [e.x, e.y, e.width, e.height]
def comp(a, ct=Atspi.CoordType.SCREEN): return rect(a.get_component_iface().get_extents(ct))
def find_word():
    root = Atspi.get_desktop(0); best = None; count = 0; t0 = time.time(); stack = []; apps = []
    for i in range(root.get_child_count()):
        a = root.get_child_at_index(i)
        if a:
            apps.append(a.get_name())
            if a.get_name() not in ('gnome-shell', 'ibus-extension-gtk3', 'xdg-desktop-portal-gtk', 'xdg-desktop-portal-gnome'): stack.append((a, 0, None))
    while stack and count < 5000 and time.time() - t0 < 40:
        a, depth, frame = stack.pop(); count += 1
        try:
            a.get_attributes()
            if a.get_role() in (Atspi.Role.FRAME, Atspi.Role.WINDOW, Atspi.Role.DIALOG) and frame is None: frame = a
            if 'Text' in a.get_interfaces():
                nchar = Atspi.Text.get_character_count(a); s = Atspi.Text.get_text(a, 0, min(nchar, 100000)) if nchar else ''
                i = s.find(WORD)
                if i >= 0 and (best is None or depth > best['depth']): best = dict(acc=a, start=i, depth=depth, frame=frame, role=a.get_role_name(), len=nchar)
            for k in range(min(a.get_child_count(), 300)):
                c = a.get_child_at_index(k)
                if c: stack.append((c, depth + 1, frame))
        except GLib.Error: pass
    print(f'  word: apps={apps} nodes={count} {time.time()-t0:.1f}s', best and (best['role'], best['start'], best['len']))
    return best
def range_ext(b, i, j, ct=Atspi.CoordType.WINDOW): return rect(Atspi.Text.get_range_extents(b['acc'], i, j, ct))
def word_rect(b):
    """word relative to the window, plus every number needed to explain it"""
    r = range_ext(b, b['start'], b['start'] + len(WORD)); whole = range_ext(b, 0, b['len']); box = comp(b['acc'], Atspi.CoordType.WINDOW); fr = comp(b['frame'], Atspi.CoordType.WINDOW)
    print('  app says: word', r, 'whole text', whole, 'its element', box, 'frame', fr, 'frame(screen)', comp(b['frame']))
    return r, whole, box, fr
def ocr(png, scale=1):
    big = png[:-4] + '-big.png'; subprocess.run(['convert', png, '-colorspace', 'Gray', '-resize', '300%', big]); best = None
    for psm in ('11', '3'):
        tsv = subprocess.run(['tesseract', big, '-', '--psm', psm, 'tsv'], capture_output=True, text=True).stdout
        for l in tsv.splitlines()[1:]:
            c = l.split('\t')
            if len(c) > 11 and WORD in c[11].upper(): best = [round(int(v) / 3 / scale, 1) for v in c[6:10]]; break
        if best: break
    os.remove(big); return best
def ortest(r):
    p = subprocess.Popen(['/usr/bin/python3', HERE + '/orwin.py'] + [str(v) for v in r], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    line = p.stdout.readline().strip(); time.sleep(.8); return p, line
