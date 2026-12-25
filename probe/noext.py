# CONTROL: no extension enabled at all while the window is being located.
import os, subprocess, time, sys
import locate as L
Atspi, GLib = L.Atspi, L.GLib
W = os.path.expanduser('~/probe-doc'); os.makedirs(W + '/ff', exist_ok=True)
open(W + '/doc.html', 'w').write('<!doctype html><meta charset=utf-8><title>Probe page</title><body style="font:26px/1.6 DejaVu Sans;margin:60px"><p>while a striped ZEBRA walks slowly</p>')
open(W + '/ff/user.js', 'w').write('user_pref("browser.aboutwelcome.enabled",false);user_pref("datareporting.policy.dataSubmissionEnabled",false);user_pref("termsofuse.bypassNotification",true);\n')
print('enabled extensions', subprocess.check_output(['gsettings', 'get', 'org.gnome.shell', 'enabled-extensions'], text=True), subprocess.run(['gnome-extensions', 'list', '--active'], capture_output=True, text=True))
print('a11y', subprocess.run("gdbus call --session -d org.a11y.Bus -o /org/a11y/bus -m org.freedesktop.DBus.Properties.GetAll org.a11y.Status", shell=True, capture_output=True, text=True).stdout)
subprocess.run(['systemd-run', '--user', '--quiet', '--collect', '--unit=probe-ff', '-E', 'WAYLAND_DISPLAY=wayland-9', 'firefox', '--new-instance', '--profile', W + '/ff', 'file://' + W + '/doc.html']); time.sleep(15)
s = L.Shell(); print('NO EXTENSION, accessibility off: windows from the tree', [r for _, r in s.windows()], 'stage', s.stage)
subprocess.run("gsettings set org.gnome.shell enabled-extensions \"['audie-tools@probe']\"", shell=True); time.sleep(5)
from lib import *
print('truth, read after enabling the harness', [w['buffer'] for w in ev('return T.windows()')]); print('tree now', [r for _, r in L.Shell().windows()]); shot('noext')
