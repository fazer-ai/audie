# QUESTION: does the shell's own AT-SPI tree, open to any AT-SPI client, say
# where each window is? If so, find the source window, draw, compare by OCR.
from base import *
APP = sys.argv[1]
def shell_app():
    root = Atspi.get_desktop(0)
    return next((a for a in (root.get_child_at_index(i) for i in range(root.get_child_count())) if a and a.get_name() == 'gnome-shell'), None)
def dump(a, d=0, maxd=5, idx=''):
    try: print('   ' + '  ' * d, idx, a.get_role_name(), repr(a.get_name())[:40], comp(a) if a.get_component_iface() else None, 'kids', a.get_child_count(), 'showing' if a.get_state_set().contains(Atspi.StateType.SHOWING) else '')
    except Exception as e: print('   ' + '  ' * d, 'ERR', str(e)[:90]); return
    if d < maxd:
        for k in range(min(a.get_child_count(), 40)):
            c = a.get_child_at_index(k)
            if c: dump(c, d + 1, maxd, k)
def truth(): 
    w = app_window(); print('  truth frame', w['frame'], 'buffer', w['buffer'], w['client'], 'focus', w['focus']); return w
print('a11y before', call('org.a11y.Bus', '/org/a11y/bus', 'org.freedesktop.DBus.Properties', 'GetAll', GLib.Variant('(s)', ('org.a11y.Status',)))[0])
s = shell_app(); print('gnome-shell on AT-SPI with accessibility off:', bool(s))
a11y_on(); time.sleep(1); print('window', launch(APP)); shot('launched')
print('=== shell tree'); s = shell_app(); dump(s); truth()
