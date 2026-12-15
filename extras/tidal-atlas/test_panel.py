"""Run with /usr/bin/python3 -I extras/tidal-atlas/test_panel.py (no display needed)."""

import importlib.util
import json
import os
from pathlib import Path
from socket import socket, socketpair
from tempfile import TemporaryDirectory
from threading import Thread
import unittest
from unittest.mock import Mock, patch

spec = importlib.util.spec_from_file_location("panel", Path(__file__).with_name("atlas-panel.py"))
panel = importlib.util.module_from_spec(spec)
spec.loader.exec_module(panel)


class ConnectedSocket(socket):
    def connect(self, path):
        # The test supplies an already connected Unix socket pair.
        pass


class PanelTests(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.directory = Path(tmp.name) / "marks"
        self.path = Path(tmp.name) / "ipc.sock"
        self.messages = []
        self.error = None
        self.state = {"active_face": 0, "camera": [-23.5, 90]}
        self.enterContext(patch.object(panel, "socket", self.connect_peer))

    def connect_peer(self, family, kind):
        client, server = socketpair(family, kind)
        thread = Thread(target=self.handle, args=(server,), daemon=True)
        thread.start()
        self.addCleanup(thread.join)
        return ConnectedSocket(family, kind, fileno=client.detach())

    def handle(self, server):
        with server, server.makefile("rb") as stream:
            message = json.loads(stream.readline())
            self.messages.append(message)
            if message == "State":
                reply = {"Ok": {"State": self.state}}
            elif self.error:
                reply = {"Err": self.error}
            elif "Camera" in message:
                x, y = message["Camera"]
                reply = {"Ok": {"Camera": {"x": x, "y": y}}}
            else:
                reply = {"Ok": {"Faces": []}}
            server.sendall(json.dumps(reply).encode() + b"\n")

    def actions(self, index):
        active = self.state.get("active_face")
        return {label: (fn, args) for label, fn, *args in
                panel.face_actions(self.path, self.directory, index, active)}

    def run_item(self, index, label):
        fn, args = self.actions(index)[label]
        fn(*args)

    def test_same_slot_on_all_six_faces(self):
        for i in range(6):
            self.state.update(active_face=i, camera=[-23.5, i])
            self.run_item(i, "Save bookmark 1")
        for i in reversed(range(6)):
            self.state.update(active_face=i, camera=[0, 0])
            self.run_item(i, "Go to bookmark 1")
            self.assertEqual(self.messages[-1], {"Camera": [-23.5, i]})

    def test_replacement_keeps_other_slots(self):
        for slot in range(1, 4):
            self.run_item(0, f"Save bookmark {slot}")
        self.state["camera"] = [42, -5]
        self.run_item(0, "Replace bookmark 2")
        for slot in range(1, 4):
            self.run_item(0, f"Go to bookmark {slot}")
            expected = [42, -5] if slot == 2 else [-23.5, 90]
            self.assertEqual(self.messages[-1], {"Camera": expected})

    def test_stale_menu_and_disabled_faces(self):
        self.run_item(0, "Save bookmark 1")
        actions = self.actions(0)
        for state in ({"active_face": 1}, {}):
            self.state = state
            for label in ("Go to bookmark 1", "Replace bookmark 1"):
                fn, args = actions[label]
                with self.assertRaisesRegex(ValueError, "Select this face"):
                    fn(*args)
        self.assertEqual(self.messages, ["State"] * 5)

    def test_corrupt_slot_never_moves_camera(self):
        self.directory.mkdir()
        for value in ("bad", "[1]", "[true, 2]", "[1e999, 0]"):
            panel.slot_file(self.directory, 0, 1).write_text(value)
            with self.assertRaises(ValueError):
                self.run_item(0, "Go to bookmark 1")
        self.assertFalse(self.messages)

    def test_move_follow_and_wake(self):
        for item in self.actions(5):
            self.run_item(5, item)
        self.assertEqual(self.messages, [
            {"Face": {"MoveFocus": {"target": "6", "follow": False}}},
            {"Face": {"MoveFocus": {"target": "6", "follow": True}}},
            {"Face": {"Wake": "6"}},
        ])

    def test_left_click_dispatches_off_main_thread(self):
        with patch.object(panel, "private_socket", return_value=self.path):
            app = panel.Panel()
        app.clock = Mock()
        app.switch_face(None, 2)
        loop = panel.GLib.MainLoop()

        def check_done():
            if app.busy:
                return panel.GLib.SOURCE_CONTINUE
            loop.quit()
            return panel.GLib.SOURCE_REMOVE

        panel.GLib.timeout_add(5, check_done)
        deadline = panel.GLib.timeout_add_seconds(3, loop.quit)
        loop.run()
        self.assertFalse(app.busy)
        panel.GLib.source_remove(deadline)
        panel.GLib.source_remove(app.notice)
        app.clock.set_text.assert_called_once_with("Done")
        self.assertEqual(self.messages, [{"Face": {"Switch": "3"}}])

    def test_command_error(self):
        self.error = "no focused window"
        with self.assertRaisesRegex(ValueError, "no focused window"):
            self.run_item(1, "Move and follow")

    def test_snapshot_ignores_age_but_tracks_tier_and_outputs(self):
        face = dict(index=1, label="Code", windows=2, tier="warm", active_on=[])
        state = {"faces": [face], "active_face": 0}
        first = panel.face_snapshot(state)
        face["idle_seconds"] = 10
        self.assertEqual(first, panel.face_snapshot(state))
        face["tier"] = "quiet"
        second = panel.face_snapshot(state)
        self.assertNotEqual(first, second)
        face["active_on"].append("DP-1")
        self.assertNotEqual(second, panel.face_snapshot(state))
        self.assertEqual(panel.face_snapshot({}), ((), None))

    def test_private_runtime_only(self):
        with patch.dict(os.environ, {}, clear=True):
            with self.assertRaises(SystemExit):
                panel.private_socket()
            os.environ.update(XDG_RUNTIME_DIR="/tmp", WAYLAND_DISPLAY="wayland-1")
            with self.assertRaises(SystemExit):
                panel.private_socket()
            os.environ["XDG_RUNTIME_DIR"] = str(panel.SANDBOX / "runtime")
            self.assertEqual(panel.private_socket().name, "ipc-wayland-1.sock")
            os.environ["WAYLAND_DISPLAY"] = "/tmp/wayland-1"
            with self.assertRaises(SystemExit):
                panel.private_socket()


if __name__ == "__main__":
    unittest.main()
