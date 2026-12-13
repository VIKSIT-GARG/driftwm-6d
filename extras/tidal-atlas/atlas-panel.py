#!/usr/bin/env python3
"""Tidal Atlas face controls for the nested DriftWM sandbox."""

import json
import os
from datetime import datetime
from pathlib import Path
from socket import AF_UNIX, SOCK_STREAM, socket
from threading import Thread

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gio, GLib, Gtk


APP_ID = "local.driftwm.AtlasPanel"
SANDBOX = Path(__file__).resolve().parents[2]
DRIFTWM = os.environ.get("DRIFTWM_ATLAS_BINARY", str(SANDBOX / "cargo-target/release/driftwm"))

STYLE = b"""
window { background-color: #172b32; color: #e4eeea; }
.wordmark { color: #e4eeea; font: 600 15px "Adwaita Sans"; }
.clock { color: #a5c4c0; font: 14px "JetBrainsMono Nerd Font Mono"; }
button.face {
  background: none;
  border: 1px solid transparent;
  border-radius: 5px;
  box-shadow: none;
  color: #a5c4c0;
  font: 14px "Adwaita Sans";
  min-height: 28px;
  padding: 0 10px;
}
button.face:hover, button.face:focus { background-color: #284244; color: #f2f7f4; }
button.face.current { background-color: #345550; color: #e4eeea; border-color: #83d8c2; }
button.face.has-windows:not(.current) { color: #e4eeea; }
"""


def private_socket():
    runtime = Path(os.environ["XDG_RUNTIME_DIR"]).resolve()
    display = os.environ["WAYLAND_DISPLAY"]
    if not runtime.is_relative_to(SANDBOX) or Path(display).name != display:
        raise SystemExit("Start Tidal Atlas inside the DriftWM sandbox.")
    return runtime / "driftwm" / f"ipc-{display}.sock"


class Panel(Gtk.Application):
    def __init__(self):
        super().__init__(application_id=APP_ID, flags=Gio.ApplicationFlags.NON_UNIQUE)
        self.ipc_socket = private_socket()
        self.buttons = {}
        self.launcher = Gio.SubprocessLauncher.new(Gio.SubprocessFlags.NONE)
        self.launcher.setenv("DRIFTWM_SOCKET", str(self.ipc_socket), True)

    def do_activate(self):
        window = Gtk.ApplicationWindow(application=self, title="Tidal Atlas")
        window.set_decorated(False)
        window.set_accept_focus(False)
        window.set_resizable(False)
        window.set_default_size(912, 54)

        provider = Gtk.CssProvider()
        provider.load_from_data(STYLE)
        Gtk.StyleContext.add_provider_for_screen(
            Gdk.Screen.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
        )

        row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=16)
        row.set_margin_start(20)
        row.set_margin_end(20)
        row.set_valign(Gtk.Align.CENTER)
        window.add(row)

        brand = Gtk.Label(label="Tidal Atlas")
        brand.get_style_context().add_class("wordmark")
        row.pack_start(brand, False, False, 0)
        self.faces = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=4)
        row.set_center_widget(self.faces)
        self.clock = Gtk.Label()
        self.clock.get_style_context().add_class("clock")
        row.pack_end(self.clock, False, False, 0)
        self.update_clock()
        GLib.timeout_add_seconds(1, self.update_clock)
        window.show_all()

        Thread(target=self.watch_faces, name="atlas-face-state", daemon=True).start()

    def update_clock(self):
        now = datetime.now().strftime("%a %H:%M")
        if self.clock.get_text() != now:
            self.clock.set_text(now)
        return GLib.SOURCE_CONTINUE

    def watch_faces(self):
        previous = None
        try:
            with socket(AF_UNIX, SOCK_STREAM) as connection:
                connection.connect(str(self.ipc_socket))
                connection.sendall(b'"Subscribe"\n')
                with connection.makefile("rb") as messages:
                    for message in messages:
                        state = json.loads(message).get("State")
                        if state is None:
                            continue
                        active = state.get("active_face")
                        faces = tuple(
                            (face["index"], face["label"], face["windows"])
                            for face in state.get("faces", [])
                        )
                        if (faces, active) != previous:
                            previous = (faces, active)
                            GLib.idle_add(self.update_faces, faces, active)
        except (OSError, ValueError) as error:
            print(f"Tidal Atlas face panel: {error}", flush=True)
        GLib.idle_add(self.quit)

    def update_faces(self, faces, active):
        for index, label, windows in faces:
            button = self.buttons.get(index)
            if button is None:
                button = Gtk.Button()
                button.get_style_context().add_class("face")
                button.connect("clicked", self.switch_face, index)
                self.faces.add(button)
                self.buttons[index] = button
            button.set_label(label)
            plural = "window" if windows == 1 else "windows"
            button.set_tooltip_text(f"{label} · {windows} {plural}")
            style = button.get_style_context()
            for marker, applies in (("current", index == active), ("has-windows", windows > 0)):
                if applies:
                    style.add_class(marker)
                else:
                    style.remove_class(marker)
            button.show()
        return GLib.SOURCE_REMOVE

    def switch_face(self, _button, index):
        self.launcher.spawnv([DRIFTWM, "msg", "face", "--switch", str(index + 1)])


if __name__ == "__main__":
    GLib.set_prgname(APP_ID)
    raise SystemExit(Panel().run([]))
