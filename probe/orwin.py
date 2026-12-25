# A click-through, override-redirect, translucent X11 window at an absolute
# place. usage: orwin.py x y w h [variant]   (stays until killed)
import os, sys, time
x, y, w, h = (int(round(float(v))) for v in sys.argv[1:5]); V = sys.argv[5] if len(sys.argv) > 5 else 'gtk3'
if V == 'gtk3':  # what a Tauri app would do on Linux
    os.environ['GDK_BACKEND'] = 'x11'
    import gi, cairo
    gi.require_version('Gtk', '3.0')
    from gi.repository import Gtk, GLib
    win = Gtk.Window(type=Gtk.WindowType.POPUP); win.set_app_paintable(True); win.set_visual(win.get_screen().get_rgba_visual())
    def draw(_, c): c.set_operator(cairo.OPERATOR_SOURCE); c.set_source_rgba(1, .2, .6, .45); c.paint(); return True
    win.connect('draw', draw); win.resize(w, h); win.set_size_request(w, h); win.move(x, y); win.show_all()
    win.get_window().input_shape_combine_region(cairo.Region(), 0, 0); win.move(x, y)
    def say(): print('or', win.get_position(), win.get_size(), 'scale', win.get_scale_factor(), flush=True); return False
    GLib.timeout_add(500, say); Gtk.main()
from Xlib import X, display
from Xlib.ext import shape
d = display.Display(); s = d.screen(); root = s.root; empty = lambda win: win.shape_rectangles(shape.SO.Set, shape.SK.Input, 0, 0, 0, [])
if V == 'xlib24':
    win = root.create_window(x, y, w, h, 0, X.CopyFromParent, X.InputOutput, X.CopyFromParent, background_pixel=0xff3399, override_redirect=1); empty(win)
else:
    vid = next(v.visual_id for dp in s.allowed_depths if dp.depth == 32 for v in dp.visuals if v.visual_class == X.TrueColor)
    win = root.create_window(x, y, w, h, 0, 32, X.InputOutput, vid, background_pixel=0x73731745, border_pixel=0, colormap=root.create_colormap(vid, X.AllocNone), override_redirect=1)
    if V == 'xlib32': empty(win)
win.map(); d.sync()
if V == 'xlib32late': time.sleep(.5); empty(win); d.sync()
time.sleep(.3); g = win.get_geometry(); print('or', g.x, g.y, g.width, g.height, flush=True)
while True: time.sleep(1)
