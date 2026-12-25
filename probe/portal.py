# What the ScreenCast and Screenshot portals show, return and persist.
from base import *
from PIL import Image
a11y_on(); print('window', launch('texteditor')); place(237, 143, 1000, 640)
P = 'org.freedesktop.portal.Desktop'; O = '/org/freedesktop/portal/desktop'; me = bus.get_unique_name()[1:].replace('.', '_'); k = 0
def wait(sec, cond):
    t = time.time()
    while time.time() - t < sec and not cond(): GLib.MainContext.default().iteration(False); time.sleep(.02)
    return time.time() - t
def request(iface, method, sig, args, opts, during=None, sec=25):
    global k; k += 1; tok = f'p{k}'; got = []
    sid = bus.signal_subscribe(P, 'org.freedesktop.portal.Request', 'Response', f'{O}/request/{me}/{tok}', None, 0, lambda *a: got.append(a[5].unpack()))
    opts = dict(opts, handle_token=GLib.Variant('s', tok))
    call(P, O, f'org.freedesktop.portal.{iface}', method, GLib.Variant(sig, tuple(args) + (opts,)))
    if during:
        wait(5, lambda: got)
        if not got: during()
    dt = wait(sec, lambda: got); bus.signal_unsubscribe(sid); return got[0] if got else None
def dialog(tag):
    shot(tag); print('  dialog windows', [(w['title'], w['wm_class'], w['frame']) for w in ev('return T.windows()')])
    root = Atspi.get_desktop(0); apps = [root.get_child_at_index(i) for i in range(root.get_child_count())]
    def walk(a, d=0):
        if a is None or d > 25: return
        yield a
        for i in range(min(a.get_child_count(), 60)): yield from walk(a.get_child_at_index(i), d + 1)
    texts = []; share = None; first = None; tick = []
    for a in apps:
        if a and 'portal' in (a.get_name() or '') or a and a.get_name() == 'gnome-shell' and tag.startswith('screenshot'):
            for n in walk(a):
                try:
                    r, nm = n.get_role_name(), n.get_name()
                    if nm: texts.append((r, nm))
                    if nm in ('Share', 'Allow') and 'button' in r: share = n
                    if r in ('check box', 'switch', 'toggle button'): tick.append(n)
                    if r in ('list item', 'radio button', 'toggle button', 'table cell') and first is None: first = n
                except GLib.Error: pass
    print('  dialog says', texts[:60]); return first, share, tick
def approve(tag):
    def f():
        first, share, tick = dialog(tag); 
        g = [w for w in ev('return T.windows()') if 'portal' in (w['wm_class'] or '')]
        for lab, n in (('choice', first), ('share', share)):
            if not n: print('  no', lab); continue
            try: print('  press', lab, n.get_name(), n.get_action_iface() and n.get_action_iface().do_action(0))
            except Exception as e: print('  press ERR', lab, e)
            time.sleep(1.2); shot(f'{tag}-{lab}')
        if g:  # by pointer, should the action not be there
            time.sleep(.5)
            if any('portal' in (w['wm_class'] or '') for w in ev('return T.windows()')):
                x, y, w_, h_ = g[0]['frame']; print('  still open, click the monitor preview, then the last header button')
                ev(f'await T.click({x + w_ / 2},{y + h_ / 2},1); await T.sleep(600); return 1'); shot(tag + '-clicked'); ev(f'await T.click({x + w_ - 45},{y + 24},1); await T.sleep(600); return 1'); shot(tag + '-clicked2')
    return f
def cast(tag, types, token=None, persist=2):
    print('=====', tag); r = request('ScreenCast', 'CreateSession', '(a{sv})', (), {'session_handle_token': GLib.Variant('s', 's' + tag)}); print('  create', r); ses = r[1]['session_handle']
    o = {'types': GLib.Variant('u', types), 'persist_mode': GLib.Variant('u', persist), 'cursor_mode': GLib.Variant('u', 1)}
    if token: o['restore_token'] = GLib.Variant('s', token)
    print('  select', request('ScreenCast', 'SelectSources', '(oa{sv})', (ses,), o))
    t = time.time(); r = request('ScreenCast', 'Start', '(osa{sv})', (ses, ''), {}, approve('cast-' + tag)); print(f'  start after {time.time()-t:.1f}s', r)
    if not r or r[0]: return None
    st = r[1]['streams']; tok = r[1].get('restore_token'); time.sleep(1.5); shot(f'cast-{tag}-running')
    try:
        fdv, fds = bus.call_with_unix_fd_list_sync(P, O, 'org.freedesktop.portal.ScreenCast', 'OpenPipeWireRemote', GLib.Variant('(oa{sv})', (ses, {})), None, 0, 10000, None, None); fd = fds.get(0); os.set_inheritable(fd, True)
        t = time.time(); g = subprocess.run(['gst-launch-1.0', '-q', 'pipewiresrc', f'fd={fd}', f'path={st[0][0]}', 'num-buffers=1', '!', 'videoconvert', '!', 'pngenc', '!', 'filesink', f'location={OUT}/frame-{tag}.png'], pass_fds=[fd], capture_output=True, text=True, timeout=40)
        print(f'  one frame in {time.time()-t:.2f}s', g.stderr[-300:]); print('  frame', Image.open(f'{OUT}/frame-{tag}.png').size)
    except Exception as e: print('  frame ERR', e)
    call(P, ses, 'org.freedesktop.portal.Session', 'Close'); time.sleep(1); return tok
print('versions', [tryit(i, lambda: call(P, O, 'org.freedesktop.DBus.Properties', 'Get', GLib.Variant('(ss)', ('org.freedesktop.portal.' + i, 'version')))) for i in ('ScreenCast', 'Screenshot', 'GlobalShortcuts')])
tok = tryit('monitor', lambda: cast('monitor', 1))
if tok: tok = tryit('restored', lambda: cast('restored', 1, tok))
tryit('window', lambda: cast('window', 2))
print('truth', app_window()['frame'])
for n in (1, 2):
    t = time.time(); r = tryit(f'screenshot {n}', lambda: request('Screenshot', 'Screenshot', '(sa{sv})', ('',), {'interactive': GLib.Variant('b', False)}, approve(f'screenshot-{n}'))); print(f'  {time.time()-t:.2f}s')
