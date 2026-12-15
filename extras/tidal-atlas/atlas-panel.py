#!/usr/bin/env python3
"""Tidal Atlas face controls for the nested DriftWM sandbox."""

import json
import math
import os
from datetime import datetime
from pathlib import Path
from socket import AF_UNIX, SOCK_STREAM, socket
from tempfile import NamedTemporaryFile
from threading import Thread

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gio, GLib, Gtk


APP_ID = "local.driftwm.AtlasPanel"
SANDBOX = Path(__file__).resolve().parents[2]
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
    runtime = Path(os.environ.get("XDG_RUNTIME_DIR", "")).resolve()
    display = os.environ.get("WAYLAND_DISPLAY", "")
    if runtime != SANDBOX / "runtime" or not display or Path(display).name != display:
        raise SystemExit("Start Tidal Atlas inside the DriftWM sandbox.")
    return runtime / "driftwm" / f"ipc-{display}.sock"


def request(path, operation):
    with socket(AF_UNIX, SOCK_STREAM) as connection:
        connection.settimeout(2)
        connection.connect(str(path))
        connection.sendall(json.dumps(operation, allow_nan=False).encode() + b"\n")
        with connection.makefile("rb") as stream:
            reply = json.loads(stream.readline())
    if "Err" in reply:
        raise ValueError(reply["Err"])
    return reply["Ok"]


def position(point):
    if not isinstance(point, list) or len(point) != 2 or not all(
        type(n) in (float, int) and math.isfinite(n) for n in point
    ):
        raise ValueError("Invalid camera position")
    return point


def slot_file(directory, index, slot):
    return directory / f"face-{index + 1}-slot-{slot}.json"


def bookmark(path, directory, index, slot, save):
    if index not in range(6) or slot not in range(1, 4):
        raise ValueError("Invalid face or bookmark slot")
    target = slot_file(directory, index, slot)
    if not save:
        point = position(json.loads(target.read_text()))
    # The menu may have stayed open across a keyboard face switch.
    state = request(path, "State")["State"]
    if state.get("active_face") != index:
        raise ValueError("Select this face before using its bookmarks")
    if not save:
        request(path, {"Camera": point})
        return
    point = position(state["camera"])
    directory.mkdir(parents=True, exist_ok=True)
    with NamedTemporaryFile(dir=directory, mode="w", delete=False) as tmp:
        json.dump(point, tmp)
    Path(tmp.name).replace(target)


def face_snapshot(state):
    return tuple(
        (face["index"], face["label"], face["windows"], face.get("tier", ""),
         tuple(face.get("active_on", [])))
        for face in state.get("faces", [])
    ), state.get("active_face")


def face_actions(path, directory, index, active):
    target = str(index + 1)
    if index == active:
        for slot in range(1, 4):
            args = (path, directory, index, slot)
            saved = slot_file(directory, index, slot).exists()
            if saved:
                yield (f"Go to bookmark {slot}", bookmark, *args, False)
            verb = "Replace" if saved else "Save"
            yield (f"{verb} bookmark {slot}", bookmark, *args, True)
    else:
        for follow, label in ((False, "Move focused window here"), (True, "Move and follow")):
            move = {"target": target, "follow": follow}
            yield (label, request, path, {"Face": {"MoveFocus": move}})
        yield ("Wake face", request, path, {"Face": {"Wake": target}})


class Panel(Gtk.Application):
    def __init__(self):
        super().__init__(application_id=APP_ID, flags=Gio.ApplicationFlags.NON_UNIQUE)
        self.ipc_socket = private_socket()
        self.buttons = {}
        self.bookmarks = SANDBOX / "state" / "atlas-bookmarks"
        self.busy = False
        self.notice = None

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
        if self.notice is not None:
            return GLib.SOURCE_CONTINUE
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
                        faces, active = face_snapshot(state)
                        if (faces, active) != previous:
                            previous = (faces, active)
                            GLib.idle_add(self.update_faces, faces, active)
        except (OSError, ValueError, KeyError, TypeError) as error:
            print(f"Tidal Atlas face panel: {error}", flush=True)
        GLib.idle_add(self.quit)

    def update_faces(self, faces, active):
        self.active = active
        for index in self.buttons.keys() - {face[0] for face in faces}:
            self.buttons.pop(index).destroy()
        for index, label, windows, tier, outputs in faces:
            button = self.buttons.get(index)
            if button is None:
                button = Gtk.Button()
                button.get_style_context().add_class("face")
                button.connect("clicked", self.switch_face, index)
                button.connect("button-press-event", self.face_menu, index)
                self.faces.add(button)
                self.buttons[index] = button
            button.set_label(label)
            plural = "window" if windows == 1 else "windows"
            visible = ", ".join(outputs) or "hidden"
            button.set_tooltip_text(
                f"{label} · {windows} {plural} · {tier} · {visible}\nRight-click for actions"
            )
            style = button.get_style_context()
            for marker, applies in (("current", index == active), ("has-windows", windows > 0)):
                if applies:
                    style.add_class(marker)
                else:
                    style.remove_class(marker)
            button.show()
        return GLib.SOURCE_REMOVE

    def run_action(self, operation, *args):
        if self.busy:
            return
        self.busy = True

        def worker():
            try:
                operation(*args)
            except (OSError, ValueError, KeyError, TypeError, OverflowError) as error:
                GLib.idle_add(self.finished, str(error))
            else:
                GLib.idle_add(self.finished, None)

        Thread(target=worker, daemon=True).start()

    def finished(self, error):
        self.busy = False
        if self.notice is not None:
            GLib.source_remove(self.notice)
        self.clock.set_text("Failed" if error else "Done")
        self.clock.set_tooltip_text(error)
        if error:
            print(f"Tidal Atlas: {error}", flush=True)
        self.notice = GLib.timeout_add_seconds(3, self.clear_notice)
        return GLib.SOURCE_REMOVE

    def clear_notice(self):
        self.notice = None
        self.clock.set_tooltip_text(None)
        self.update_clock()
        return GLib.SOURCE_REMOVE

    def switch_face(self, _button, index):
        self.run_action(request, self.ipc_socket, {"Face": {"Switch": str(index + 1)}})

    def face_menu(self, button, event, index):
        if event.button != 3:
            return False
        menu = Gtk.Menu()
        menu.attach_to_widget(button, None)

        def add(label, operation, *args):
            item = Gtk.MenuItem(label=label)
            item.connect("activate", lambda _: self.run_action(operation, *args))
            menu.append(item)

        for action in face_actions(self.ipc_socket, self.bookmarks, index, self.active):
            add(*action)
        menu.connect("selection-done", lambda widget: widget.destroy())
        menu.show_all()
        menu.popup_at_pointer(event)
        return True


if __name__ == "__main__":
    GLib.set_prgname(APP_ID)
    raise SystemExit(Panel().run([]))
