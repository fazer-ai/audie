# A transparent native Wayland toplevel with an empty input region, as large
# as the monitor: what it covers, focus, dock, overview, stacking.
from base import *
a11y_on(); print('window', launch('texteditor')); place(237, 143, 1000, 640)
STATE = """const f=global.display.get_focus_window(); const mw=global.get_window_actors().map(a=>a.meta_window);
return {focus:f?.get_title(), stack:global.display.sort_windows_by_stacking(mw).map(w=>[w.get_title(),w.get_layer(),w.is_skip_taskbar(),Object.values((q=>({x:q.x,y:q.y,w:q.width,h:q.height}))(w.get_frame_rect()))]),
fs:global.display.get_monitor_in_fullscreen(0), panel:Main.layoutManager.panelBox.visible, running:Shell.AppSystem.get_default().get_running().map(a=>a.get_id()), notes:Main.messageTray.getSources().flatMap(s=>s.notifications.map(n=>n.title)),
work:(q=>[q.x,q.y,q.width,q.height])(Main.layoutManager.getWorkAreaForMonitor(0)) }"""
def state(l): print(f'[{l}]', json.dumps(ev(STATE)), flush=True)
state('before'); shot('before')
for mode in ('fullscreen', 'maximize'):
    print('=====', mode)
    p = subprocess.Popen(['/usr/bin/python3', HERE + '/overwin.py', mode], env=dict(os.environ, GDK_BACKEND='wayland', WAYLAND_DISPLAY='wayland-9'), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    time.sleep(4); state('over shown'); shot(mode + '-1shown')
    ev(f"T.win({app_window()['id']}).activate(global.get_current_time()); await T.sleep(700); return 1"); state('source activated again'); shot(mode + '-2source-active')
    ev("const o=global.get_window_actors().map(a=>a.meta_window).find(w=>w.get_title()==='AUDIEOVER'); o?.activate(global.get_current_time()); await T.sleep(700); return 1"); state('over raised'); 
    ev('await T.click(700,420,1); return 1'); state('click on the source through it'); shot(mode + '-3clicked')
    ev('Main.overview.show(); await T.sleep(1500); return 1'); shot(mode + '-4overview'); ev('Main.overview.hide(); await T.sleep(1000); return 1')
    p.kill(); print('  over said', p.communicate()[0][-900:]); time.sleep(1)
print('=== work area over X11', subprocess.run('xprop -root _NET_WORKAREA _GTK_WORKAREAS_D0', shell=True, capture_output=True, text=True).stdout)
b = find_word()
if b:
    for l, k in (('floating', None), ('maximized', 'max'), ('tiled left', 0xff51), ('tiled right', 0xff53)):
        if k == 'max': maximize()
        elif k: place(237, 143, 1000, 640); ev(f'await T.keys(0xffeb,{k}); await T.sleep(1500); return 1'); time.sleep(1)
        print('---', l, 'truth', app_window()['frame'], app_window()['buffer'], 'states', [x.value_nick for x in b['frame'].get_state_set().get_states()]); word_rect(b); shot('inf-' + l.replace(' ', '-'))
