import Gio from 'gi://Gio';
import Shell from 'gi://Shell';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const INTERFACE = `
<node>
  <interface name="org.logilinux.FocusedApp">
    <method name="Get">
      <arg type="s" direction="out" name="app"/>
    </method>
  </interface>
</node>`;

export default class FocusedAppExtension extends Extension {
    enable() {
        this._dbus = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
        this._dbus.export(Gio.DBus.session, '/org/logilinux/FocusedApp');
    }

    disable() {
        this._dbus?.unexport();
        this._dbus = null;
    }

    Get() {
        // Window class and desktop file name: a rule may contain either, and they can differ
        const wmClass = global.display.focus_window?.get_wm_class();
        const appId = Shell.WindowTracker.get_default().focus_app?.get_id();
        return [wmClass, appId].filter(Boolean).join(' ');
    }
}
