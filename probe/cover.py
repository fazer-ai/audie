import gi, sys
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk
a = Gtk.Application(application_id='ai.fazer.cover')
def act(a):
    w = Gtk.ApplicationWindow(application=a, title='COVERWINDOW'); w.set_default_size(260, 160); w.set_child(Gtk.Label(label='cover')); w.present()
a.connect('activate', act); a.run()
