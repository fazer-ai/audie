# What the app itself would do, as an ordinary client: no extension, no
# restricted D-Bus call, only AT-SPI and an X11 connection to XWayland.
import gi, sys, time
gi.require_version('Atspi', '2.0')
from gi.repository import Atspi, GLib
S = Atspi.CoordType.SCREEN; WIN = Atspi.CoordType.WINDOW; BAD = -2147483648
def ext(a, ct=S): e = a.get_component_iface().get_extents(ct); return [e.x, e.y, e.width, e.height]
def showing(a): return a.get_state_set().contains(Atspi.StateType.SHOWING)
def kids(a): return [c for c in (a.get_child_at_index(i) for i in range(a.get_child_count())) if c]
class Shell:
    def __init__(s):
        s.app = next(a for a in kids(Atspi.get_desktop(0)) if a.get_name() == 'gnome-shell')
        s.app.clear_cache(); s.ui = s.app.get_child_at_index(0).get_child_at_index(0)
        # the group is the first child of uiGroup (named "Window group" since GNOME 48 or so)
        s.group = s.ui.get_child_at_index(0); s.stage = ext(s.ui)[2:]
        top = kids(s.ui); s.overview = next((c for a in top[:3] for c in [a] + kids(a) if c.get_name() == 'Overview'), None)
    def windows(s):
        """bottom to top: [x, y, w, h] with the shadow, in the shell's coordinates"""
        out = []
        for c in kids(s.group):
            c.clear_cache(); r = ext(c)
            if r[0] != BAD and r[2] > 0 and showing(c) and c.get_child_count() and r != [0, 0] + s.stage or c.get_name() in ('Wayland window', 'X11 window') and showing(c) and r[2] > 0: out.append((c, r))
        return out
    def in_overview(s): s.overview.clear_cache(); return showing(s.overview)
def frame_of(acc):
    while acc:
        if acc.get_role() in (Atspi.Role.FRAME, Atspi.Role.WINDOW, Atspi.Role.DIALOG): return acc
        acc = acc.get_parent()
def match(shell, frame):
    """windows whose size fits the accessible frame, topmost last. Browsers
    report the frame with the shadow, GTK without it."""
    frame.clear_cache(); w, h = ext(frame, WIN)[2:]; out = []
    ws = shell.windows()
    for i, (c, r) in enumerate(ws):
        dw, dh = r[2] - w, r[3] - h
        if dw == dh == 0 or (0 < dw <= 120 and 0 < dh <= 120): out.append((c, r, dw, dh, [q for _, q in ws[i + 1:]]))
    return out
def word_rel(acc, i, j, browser):
    # first and last character: GTK 4 answers a range with one character
    a, b = (Atspi.Text.get_range_extents(acc, k, k + 1, S if browser else WIN) for k in (i, j - 1))
    return [a.x, a.y, b.x + b.width - a.x, max(a.height, b.height)]
def locate(shell, acc, i, j):
    frame = frame_of(acc); m = match(shell, frame)
    if not m: return None
    c, r, dw, dh, above = m[-1]
    kit = (acc.get_application().get_toolkit_name() or '').lower(); browser = kit not in ('gtk',)
    q = word_rel(acc, i, j, browser)
    ox, oy = (0, 0) if browser else (dw / 2, dh / 2)
    a = [r[0] + ox + q[0], r[1] + oy + q[1], q[2], q[3]]
    hit = [k for k in above if k[0] < a[0] + a[2] and a[0] < k[0] + k[2] and k[1] < a[1] + a[3] and a[1] < k[1] + k[3]]
    return dict(word=a, window=r, actor=c, same_size=len(m), covered=bool(hit), overview=shell.in_overview(), kit=kit)
def xratio(shell):
    from Xlib import display
    g = display.Display().screen().root.get_geometry(); return g.width / shell.stage[0], [g.width, g.height]
