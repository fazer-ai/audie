import gi, json, os, subprocess, sys, time
gi.require_version('Atspi', '2.0')
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
OUT = os.environ['OUT']
def call(name, path, iface, method, args=None, t=20000):
    return bus.call_sync(name, path, iface, method, args, None, 0, t, None).unpack()
def ev(code):
    r = json.loads(call('ai.fazer.ProbeTools', '/ai/fazer/ProbeTools', 'ai.fazer.ProbeTools', 'Eval', GLib.Variant('(s)', (code,)))[0])
    if 'error' in r: raise RuntimeError(r['error'] + ' ' + r.get('stack', '')[:300])
    return r.get('ok')
def tryit(label, f):
    try: r = f()
    except Exception as e: r = f'ERR {type(e).__name__}: {e}'
    print(f'[{label}]', r, flush=True); return r
def shot(name):
    p = f'{OUT}/{name}.png'; ev(f'return await T.shot({json.dumps(p)})'); return p
def restart():
    subprocess.run(['systemctl', '--user', 'stop', 'probe-shell']); time.sleep(2)
    subprocess.run(['systemd-run', '--user', '--quiet', '--collect', '--unit=probe-shell', '-E', 'XDG_SESSION_TYPE=wayland', 'gnome-shell', '--mode=ubuntu', '--headless', '--virtual-monitor', '1600x1000', '--wayland-display', 'wayland-9'])
    for _ in range(40):
        try: ev('return 1'); break
        except Exception: time.sleep(1)
    time.sleep(3)
