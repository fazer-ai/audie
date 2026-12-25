import sys, gi, cairo
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk, Gdk, GLib
w = Gtk.Window(title='AUDIEOVER'); w.set_decorated(False); w.set_app_paintable(True); w.set_visual(w.get_screen().get_rgba_visual())
w.set_accept_focus(False); w.set_focus_on_map(False); w.set_skip_taskbar_hint(True); w.set_keep_above(True)
def draw(_, c):
    c.set_operator(cairo.OPERATOR_SOURCE); c.set_source_rgba(0, 0, 0, 0); c.paint(); a = w.get_allocation()
    c.set_source_rgba(1, .2, .6, .45); c.rectangle(400, 330, 120, 34); c.fill(); c.set_line_width(6); c.rectangle(3, 3, a.width - 6, a.height - 6); c.stroke(); return True
w.connect('draw', draw); w.set_default_size(300, 200)
getattr(w, sys.argv[1])(); w.show_all(); w.get_window().input_shape_combine_region(cairo.Region(), 0, 0)
def say(): print('size', w.get_size(), 'position', w.get_position(), 'active', w.is_active(), type(Gdk.Display.get_default()).__name__, flush=True); return True
GLib.timeout_add(1500, say); Gtk.main()
