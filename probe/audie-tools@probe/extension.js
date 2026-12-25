// Test harness only (never shipped): runs code inside the shell, to move
// windows, press buttons and take screenshots.
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const IFACE = `<node><interface name="ai.fazer.ProbeTools">
<method name="Eval"><arg type="s" direction="in"/><arg type="s" direction="out"/></method></interface></node>`;
const AsyncFunction = (async () => {}).constructor;

export default class Tools extends Extension {
    enable() {
        this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE, this);
        this._dbus.export(Gio.DBus.session, '/ai/fazer/ProbeTools');
        this._name = Gio.bus_own_name(Gio.BusType.SESSION, 'ai.fazer.ProbeTools', 0, null, null, null);
    }

    disable() {
        this._dbus.unexport();
        Gio.bus_unown_name(this._name);
    }

    async EvalAsync([code], invocation) {
        let out;
        try {
            const f = new AsyncFunction('Clutter', 'Gio', 'GLib', 'Meta', 'Shell', 'St', 'Main', 'T', code);
            out = {ok: await f(Clutter, Gio, GLib, Meta, Shell, St, Main, this)};
        } catch (e) {
            out = {error: `${e}`, stack: e.stack};
        }
        invocation.return_value(new GLib.Variant('(s)', [JSON.stringify(out)]));
    }

    sleep(ms) {
        return new Promise(r => GLib.timeout_add(0, ms, () => { r(); return false; }));
    }

    win(id) {
        return global.get_window_actors().map(a => a.meta_window).find(w => w.get_id() === id);
    }

    windows() {
        const r = q => [q.x, q.y, q.width, q.height];
        return global.get_window_actors().map(a => a.meta_window).filter(w => w).map(w => ({
            id: w.get_id(), pid: w.get_pid(), title: w.get_title(), wm_class: w.get_wm_class(),
            type: w.get_window_type(), or: w.is_override_redirect(), focus: w.has_focus(), layer: w.get_layer(),
            client: w.get_client_type() === Meta.WindowClientType.X11 ? 'x11' : 'wayland',
            frame: r(w.get_frame_rect()), buffer: r(w.get_buffer_rect()), content: r(w.get_client_content_rect?.() ?? w.get_frame_rect()),
        }));
    }

    shot(path) {
        return new Promise((res, rej) => {
            const s = new Shell.Screenshot();
            const stream = Gio.File.new_for_path(path).replace(null, false, 0, null);
            s.screenshot(false, stream, (o, r) => {
                try { s.screenshot_finish(r); stream.close(null); res(path); } catch (e) { rej(e); }
            });
        });
    }

    _dev(type) {
        const seat = (Clutter.get_default_backend?.() ?? global.stage.context.get_backend()).get_default_seat();
        this[`_d${type}`] ??= seat.create_virtual_device(type);
        return this[`_d${type}`];
    }

    async click(x, y, n = 1) {
        const d = this._dev(Clutter.InputDeviceType.POINTER_DEVICE);
        const t = () => GLib.get_monotonic_time();
        d.notify_absolute_motion(t(), x, y);
        await this.sleep(150);
        for (let i = 0; i < n; i++) {
            d.notify_button(t(), 1, Clutter.ButtonState.PRESSED);
            await this.sleep(30);
            d.notify_button(t(), 1, Clutter.ButtonState.RELEASED);
            await this.sleep(60);
        }
        await this.sleep(300);
    }

    async keys(...vals) {
        const d = this._dev(Clutter.InputDeviceType.KEYBOARD_DEVICE);
        const t = () => GLib.get_monotonic_time();
        for (const v of vals) { d.notify_keyval(t(), v, Clutter.KeyState.PRESSED); await this.sleep(20); }
        for (const v of vals.reverse()) { d.notify_keyval(t(), v, Clutter.KeyState.RELEASED); await this.sleep(20); }
        await this.sleep(200);
    }
}
