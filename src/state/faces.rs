//! Cube faces (DriftWM-6D): per-face runtime bookkeeping and the
//! switch/move/rotate policy. The stage owns per-window face membership;
//! this module owns the rest — last-used clocks, per-face focus memory,
//! labels, tier evaluation, and the process-resource controller seam.
//! Everything here is a no-op when `[faces] enabled = false`, which keeps
//! the stock single-canvas behavior bit-identical.

use std::collections::BTreeSet;
use std::time::Duration;

use smithay::backend::renderer::gles::GlesTexture;
use smithay::output::Output;
use smithay::utils::{Point, SERIAL_COUNTER};
use smithay::wayland::seat::WaylandFocus;

use driftwm::faces::{CubeDir, FACE_COUNT, FaceId, ResourceTier};
use driftwm::stage::StageElement;
use driftwm::window_ext::WindowExt;

use super::{DriftWm, FocusTarget, StageWindow, output_state};

/// Read-only AC/battery probe for `[faces.power] automatic`: any battery
/// reporting `Discharging` selects BatterySaver; anything unreadable or
/// on AC keeps the configured profile. Called at most every 30 s.
fn detect_power_profile(configured: driftwm::faces::PowerProfile) -> driftwm::faces::PowerProfile {
    use driftwm::faces::PowerProfile;
    let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") else {
        return configured;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let read = |name: &str| {
            std::fs::read_to_string(dir.join(name))
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        };
        if read("type") == "Battery" && read("status") == "Discharging" {
            return PowerProfile::BatterySaver;
        }
    }
    configured
}

/// Runtime per-face bookkeeping that must not live in the config (config
/// is only the seed) nor in the stage (it is not window state).
#[derive(Default)]
pub struct FaceState {
    /// Monotonic elapsed-at-last-use per face. "Use" is user intent only:
    /// face shown on an output, focus landing on it, a window mapping or
    /// being moved onto it. Client commits/damage never touch this.
    pub last_used: [Duration; FACE_COUNT],
    /// Last focused element per face, restored on switch-in.
    pub last_focused: [Option<StageWindow>; FACE_COUNT],
    /// Runtime renames (`msg face rename`), overlaying config labels the
    /// way runtime bookmarks overlay config seeds.
    pub label_overrides: [Option<String>; FACE_COUNT],
    /// Pids the resource controller currently holds frozen (bookkeeping
    /// for the real controller in M9; empty while process management is
    /// off, which is the default).
    pub frozen_pids: BTreeSet<u32>,
    /// AC/battery read cache: when the profile was last probed from
    /// `/sys/class/power_supply`, and what it found. Re-read at most
    /// every 30 s of compositor time — never a polling loop.
    pub power_checked_at: Duration,
    pub power_cached: Option<driftwm::faces::PowerProfile>,
    /// A face switch waiting for the render loop to capture the outgoing
    /// face before performing it (see `switch_face_on`).
    pub pending_cube: Option<PendingCube>,
    /// The in-flight cube transition being rendered by the render loop.
    pub cube_transition: Option<CubeTransition>,
    /// Cube overview selection while open (DriftWM-6D): the face the
    /// keyboard cursor sits on. `None` = overview closed.
    pub overview: Option<FaceId>,
}

/// A queued cube transition: `output` (by name) should rotate from `from`
/// to `to`. Set by `switch_face_on`, consumed by the render loop, which
/// captures the outgoing face, performs the switch, and captures the
/// incoming one — in that order, with a renderer in hand.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingCube {
    pub output: String,
    pub from: FaceId,
    pub to: FaceId,
}

/// An in-flight cube rotation: both faces' snapshots plus timing.
/// Rendered by `render::cube`; the underlying state already shows `to`.
pub struct CubeTransition {
    pub output: String,
    pub from: FaceId,
    pub to: FaceId,
    pub started: Duration,
    pub duration: Duration,
    pub from_tex: GlesTexture,
    pub to_tex: GlesTexture,
    /// Snapshot texture size in pixels (both snapshots share it).
    pub tex_w: i32,
    pub tex_h: i32,
    /// Gesture scrub override (M7): when set, progress comes from the
    /// gesture instead of the clock.
    pub progress_override: Option<f64>,
}

/// One instruction to the process-level resource controller. Deliberately
/// the only vocabulary the compositor side ever emits: no signals, no
/// priorities — how (or whether) a pid is acted on is the controller's
/// business, and the default controller does nothing at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceOp {
    FreezePid(u32),
    ThawPid(u32),
    WakeFace(FaceId),
}

/// Process-level resource control seam. `NoopController` (production
/// default) and `MockController` (tests) are the implementations in this
/// milestone; a cgroup-v2/systemd-scope controller for compositor-
/// launched apps is a later, opt-in addition — see docs/6d/decisions.md.
pub trait ResourceController {
    fn apply(&mut self, op: ResourceOp);
    fn name(&self) -> &'static str;
}

#[derive(Default)]
pub struct NoopController;

/// Real process-level control via a delegated cgroup v2 `driftwm-6d`
/// child cgroup (`cgroup.freeze`). Safety rails, all load-bearing:
///
/// - Only reachable when `[faces.idle] process_management = true` AND
///   `allow_freeze = true` (the reconcile gate enforces both).
/// - A pid is acted on only when its `/proc/<pid>/environ` carries this
///   compositor's own `XDG_RUNTIME_DIR` — during development that scopes
///   control to sandbox test clients; host-session processes (different
///   runtime dir) are untouchable.
/// - Any IO error disables the controller permanently (with one log
///   line) rather than retrying blindly; thaw is always attempted on
///   the way out via the pid bookkeeping in `FaceState`.
pub struct CgroupController {
    root: std::path::PathBuf,
    parent: std::path::PathBuf,
    runtime_dir: String,
    disabled: bool,
}

impl CgroupController {
    /// Discover this process's cgroup v2 path and nest under it.
    pub fn new() -> Self {
        let parent = std::fs::read_to_string("/proc/self/cgroup")
            .ok()
            .and_then(|text| {
                text.lines().find_map(|l| l.strip_prefix("0::")).map(|p| {
                    std::path::PathBuf::from("/sys/fs/cgroup").join(p.trim_start_matches('/'))
                })
            })
            .unwrap_or_else(|| std::path::PathBuf::from("/sys/fs/cgroup"));
        let root = parent.join("driftwm-6d");
        Self::with_root(
            root,
            parent,
            std::env::var("XDG_RUNTIME_DIR").unwrap_or_default(),
        )
    }

    pub fn with_root(
        root: std::path::PathBuf,
        parent: std::path::PathBuf,
        runtime_dir: String,
    ) -> Self {
        Self {
            root,
            parent,
            runtime_dir,
            disabled: false,
        }
    }

    fn guard(&self, pid: u32) -> bool {
        if self.disabled || self.runtime_dir.is_empty() {
            return false;
        }
        let Ok(environ) = std::fs::read_to_string(format!("/proc/{pid}/environ")) else {
            return false;
        };
        environ
            .split('\0')
            .any(|kv| kv == format!("XDG_RUNTIME_DIR={}", self.runtime_dir))
    }

    fn disable(&mut self, what: &str, err: &std::io::Error) {
        if !self.disabled {
            tracing::warn!(
                "cube cgroup controller disabled ({what}: {err}); falling back to no process control"
            );
        }
        self.disabled = true;
    }
}

impl Default for CgroupController {
    fn default() -> Self {
        Self::new()
    }
}

impl ResourceController for CgroupController {
    fn apply(&mut self, op: ResourceOp) {
        match op {
            ResourceOp::FreezePid(pid) => {
                if !self.guard(pid) {
                    return;
                }
                if let Err(e) = std::fs::create_dir_all(&self.root) {
                    self.disable("create cgroup", &e);
                    return;
                }
                if let Err(e) = std::fs::write(self.root.join("cgroup.procs"), format!("{pid}\n")) {
                    self.disable("move pid into cgroup", &e);
                    return;
                }
                if let Err(e) = std::fs::write(self.root.join("cgroup.freeze"), "1") {
                    self.disable("freeze cgroup", &e);
                    let _ = std::fs::write(self.parent.join("cgroup.procs"), format!("{pid}\n"));
                }
            }
            ResourceOp::ThawPid(pid) => {
                // Always attempted, even when disabled: a thaw that fails
                // silently strands a process, a thaw that errors loudly
                // at least shows in the log.
                match std::fs::write(self.root.join("cgroup.freeze"), "0") {
                    Ok(()) => {
                        let _ =
                            std::fs::write(self.parent.join("cgroup.procs"), format!("{pid}\n"));
                    }
                    Err(e) => self.disable("thaw cgroup", &e),
                }
            }
            ResourceOp::WakeFace(_) => {}
        }
    }

    fn name(&self) -> &'static str {
        "cgroup"
    }
}

impl ResourceController for NoopController {
    fn apply(&mut self, _op: ResourceOp) {}
    fn name(&self) -> &'static str {
        "noop"
    }
}

/// Records every op instead of acting. Test-only: fixture tests swap a
/// recording controller into a live `DriftWm` through the same seam.
#[cfg(test)]
#[derive(Default)]
pub struct MockController {
    pub ops: Vec<ResourceOp>,
}

#[cfg(test)]
impl ResourceController for MockController {
    fn apply(&mut self, op: ResourceOp) {
        self.ops.push(op);
    }
    fn name(&self) -> &'static str {
        "mock"
    }
}

impl DriftWm {
    pub fn faces_enabled(&self) -> bool {
        self.config.faces.enabled
    }

    /// Effective label: runtime rename wins over the config seed.
    pub fn face_label(&self, face: FaceId) -> String {
        self.face_state.label_overrides[face.index()]
            .clone()
            .unwrap_or_else(|| self.config.faces.label(face).to_string())
    }

    /// Resolve a user-supplied face reference: `1`..`6` (1-based, like the
    /// default keybindings) or a label, case-insensitively.
    pub fn resolve_face(&self, name: &str) -> Option<FaceId> {
        let name = name.trim();
        if let Ok(n) = name.parse::<usize>() {
            if (1..=FACE_COUNT).contains(&n) {
                return FaceId::from_index(n - 1);
            }
            return None;
        }
        FaceId::ALL
            .into_iter()
            .find(|f| self.face_label(*f).eq_ignore_ascii_case(name))
    }

    pub fn active_face_of(&self, output: &Output) -> FaceId {
        let os = output_state(output);
        os.active_face
    }

    /// Face shown on the focused (pointer) output; the config default
    /// before any output exists.
    pub fn focused_face(&self) -> FaceId {
        if !self.faces_enabled() {
            return FaceId::FRONT;
        }
        match self.active_output() {
            Some(output) => self.active_face_of(&output),
            None => self.config.faces.default,
        }
    }

    /// Face a new window should be placed on: the focused output's face.
    pub fn placement_face(&self) -> FaceId {
        self.focused_face()
    }

    pub fn face_of_element<Q>(&self, element: &Q) -> FaceId
    where
        StageWindow: PartialEq<Q>,
    {
        self.stage.face_of(element).unwrap_or_default()
    }

    /// Whether `face` is currently shown on at least one output. Visible
    /// faces are always tier Active, whatever their age.
    pub fn face_visible(&self, face: FaceId) -> bool {
        if !self.faces_enabled() {
            return face == FaceId::FRONT;
        }
        // `let`, not a scrutinee: the guard must drop before `output_state`
        // is re-entered for the next output (see dev/docs/caveats.md).
        for output in self.space.outputs() {
            let os = output_state(output);
            if os.active_face == face {
                return true;
            }
        }
        false
    }

    pub fn face_age(&self, face: FaceId) -> Duration {
        self.start_time
            .elapsed()
            .saturating_sub(self.face_state.last_used[face.index()])
    }

    pub fn face_tier(&mut self, face: FaceId) -> ResourceTier {
        if !self.faces_enabled() {
            return ResourceTier::Active;
        }
        let visible = self.face_visible(face);
        let thresholds = self
            .effective_power_profile()
            .scale_thresholds(self.config.faces.idle.thresholds);
        ResourceTier::for_age(self.face_age(face), &thresholds, visible)
    }

    /// The power profile actually in force: the detected battery state
    /// when `[faces.power] automatic = true`, else the configured one.
    /// The `/sys` probe result is cached for 30 s of compositor time.
    pub fn effective_power_profile(&mut self) -> driftwm::faces::PowerProfile {
        let configured = self.config.faces.power.profile;
        if !self.config.faces.power.automatic || !self.faces_enabled() {
            return configured;
        }
        let now = self.start_time.elapsed();
        let stale = now.saturating_sub(self.face_state.power_checked_at) > Duration::from_secs(30);
        if stale || self.face_state.power_cached.is_none() {
            self.face_state.power_checked_at = now;
            self.face_state.power_cached = Some(detect_power_profile(configured));
        }
        self.face_state.power_cached.unwrap_or(configured)
    }

    pub fn effective_cube_mode(&mut self) -> driftwm::faces::CubeMode {
        self.effective_power_profile()
            .effective_mode(self.config.faces.cube.mode)
    }

    /// Record user intent on a face. The single writer of `last_used`
    /// outside initialization.
    pub fn touch_face(&mut self, face: FaceId) {
        if self.faces_enabled() {
            self.face_state.last_used[face.index()] = self.start_time.elapsed();
        }
    }

    /// Switch `output` to `face`, stashing the outgoing view/focus and
    /// restoring the incoming face's camera slot and last focus.
    pub fn switch_face_on(&mut self, output: &Output, face: FaceId) {
        if !self.faces_enabled() {
            return;
        }
        let current = self.active_face_of(output);
        if current == face {
            self.touch_face(face);
            return;
        }
        // Cube transitions need a renderer to snapshot both faces, and
        // the render loop owns it: queue the switch there instead of
        // performing it inline. The headless fixture (no backend) and a
        // locked screen always switch instantly.
        let is_focused_output = self.active_output().as_ref() == Some(output);
        if is_focused_output && self.cube_transition_eligible(output) {
            self.face_state.pending_cube = Some(PendingCube {
                output: output.name(),
                from: current,
                to: face,
            });
            self.mark_all_dirty();
            return;
        }
        self.perform_face_switch(output, face);
    }

    fn cube_transition_eligible(&self, output: &Output) -> bool {
        self.config.faces.cube.enabled
            && self.config.faces.effective_duration_ms() > 0
            && !self.config.faces.cube.reduced_motion
            && self.backend.is_some()
            && !self.lock_surfaces.contains_key(output)
            && self.face_state.cube_transition.is_none()
            && self.face_state.pending_cube.is_none()
    }

    /// Perform a face switch immediately: stash the outgoing camera/focus,
    /// restore the incoming face's slot and focus. The render loop calls
    /// this between the outgoing and incoming cube snapshots.
    pub(crate) fn perform_face_switch(&mut self, output: &Output, face: FaceId) {
        let current = self.active_face_of(output);
        if current == face {
            self.touch_face(face);
            return;
        }
        // A fullscreen picture belongs to the outgoing face's view; leave
        // it before the canvas swaps underneath it. (The action path
        // already exited fullscreen — this covers IPC/hostile callers.)
        if self.active_fullscreen_window().is_some() {
            self.exit_fullscreen();
        }
        let is_focused_output = self.active_output().as_ref() == Some(output);
        if is_focused_output {
            if let Some(el) = self.focused_element() {
                let old = current;
                self.face_state.last_focused[old.index()] = Some(el);
            }
            // A window being dragged follows the view it is being carried
            // to, mirroring bookmark jumps mid-drag.
            let grabbed: Vec<StageWindow> = self
                .interactive_move
                .iter()
                .filter_map(|m| m.resolve(&self.stage))
                .collect();
            for el in grabbed {
                self.stage.set_face(&el, face);
            }
        }
        {
            let mut os = output_state(output);
            os.face_cameras[current.index()] = Some((os.camera, os.zoom));
            os.previous_face = Some(current);
            os.active_face = face;
            if let Some((cam, zoom)) = os.face_cameras[face.index()] {
                os.camera = cam;
                os.zoom = zoom;
            }
            os.camera_target = None;
            os.zoom_target = None;
            os.zoom_animation_anchor = None;
            os.momentum.stop();
            os.active_bookmark = None;
        }
        self.touch_face(current);
        self.touch_face(face);
        self.update_output_from_camera();
        if is_focused_output {
            self.restore_face_focus(face);
            // If nothing on the incoming face took focus, the outgoing
            // window must not keep advertising itself as Activated while
            // hidden. (When a target was restored, its exclusive
            // activation already cleared every peer.)
            let outgoing = self.face_state.last_focused[current.index()].clone();
            if let Some(StageWindow::Client(w)) = outgoing
                && self.focused_element().as_ref() != Some(&StageWindow::Client(w.clone()))
            {
                w.set_activated(false);
            }
        }
        self.wake_face(face);
        self.active_bookmark_dirty = true;
        self.session_store_mark_dirty();
        self.mark_all_dirty();
    }

    /// Switch the focused output.
    pub fn switch_face(&mut self, face: FaceId) {
        if let Some(output) = self.active_output() {
            self.switch_face_on(&output, face);
        }
    }

    pub fn rotate_focused_face(&mut self, dir: CubeDir) {
        let face = self.focused_face().neighbor(dir);
        self.switch_face(face);
    }

    pub fn last_face(&mut self) {
        let Some(output) = self.active_output() else {
            return;
        };
        let os = output_state(&output);
        let prev = os.previous_face;
        drop(os);
        if let Some(prev) = prev {
            self.switch_face_on(&output, prev);
        }
    }

    /// Restore the focus this face last held (or none).
    fn restore_face_focus(&mut self, face: FaceId) {
        let serial = SERIAL_COUNTER.next_serial();
        let stashed = self.face_state.last_focused[face.index()].clone();
        match stashed {
            Some(StageWindow::Client(w))
                if self.stage.face_of(&w) == Some(face) && w.is_alive() =>
            {
                let target = w.wl_surface().map(|s| FocusTarget(s.into_owned()));
                self.set_window_focus(target, serial);
            }
            Some(StageWindow::Suspended(s))
                if self.stage.face_of(&StageWindow::Suspended(s.clone())) == Some(face) =>
            {
                self.focus_and_raise_suspended(s.id);
            }
            _ => {
                self.hover_follows_camera = false;
                self.set_window_focus(None, serial);
            }
        }
    }

    /// Move `element` and its snap-connected cluster on its current face
    /// to `face`. Coordinates ride along verbatim (each face is its own
    /// plane, so the numbers simply reinterpret). With `follow`, the
    /// focused output switches to the target face afterwards.
    pub fn move_element_to_face(&mut self, element: &StageWindow, face: FaceId, follow: bool) {
        if !self.faces_enabled() {
            return;
        }
        let from = self.face_of_element(element);
        if from == face {
            if follow {
                self.switch_face(face);
            }
            return;
        }
        // Keep the outgoing face's focus memory honest if the moved
        // element was the focused one.
        let was_focused = self.focused_element().as_ref() == Some(element);
        if was_focused {
            self.face_state.last_focused[from.index()] = Some(element.clone());
        }
        let members = self.snap_cluster_on_face(element, from);
        for member in &members {
            self.stage.set_face(member, face);
        }
        self.touch_face(from);
        self.touch_face(face);
        if follow {
            self.switch_face(face);
            // The switch stashed the moved window under the outgoing face
            // and restored that face's (empty) focus — put the keyboard
            // back on the window the user followed.
            match element {
                StageWindow::Client(w) if w.is_alive() => {
                    let serial = SERIAL_COUNTER.next_serial();
                    let target = w.wl_surface().map(|s| FocusTarget(s.into_owned()));
                    self.set_window_focus(target, serial);
                }
                StageWindow::Suspended(s) => self.focus_and_raise_suspended(s.id),
                _ => {}
            }
        } else if was_focused {
            // Keyboard focus cannot stay on a window that just left the
            // shown face; restore this face's previous focus instead.
            let shown = self.focused_face();
            if shown == from {
                self.restore_face_focus(shown);
            }
        }
        self.reconcile_resource_controller();
        self.session_store_mark_dirty();
        self.mark_all_dirty();
    }

    /// The snap-connected component containing `element`, over canvas
    /// windows on `face`: rects expanded by the snap distance that touch
    /// chain together. Stand-ins participate through their frame size.
    fn snap_cluster_on_face(&self, element: &StageWindow, face: FaceId) -> Vec<StageWindow> {
        use driftwm::stage::StageElement;
        let gap = self.config.snap_distance.max(0.0) as i32;
        let rect_of = |el: &StageWindow| -> Option<(i32, i32, i32, i32)> {
            let loc = self.stage.position_of(el)?;
            let size = el.size();
            Some((loc.x() as i32, loc.y() as i32, size.w, size.h))
        };
        let mut members: Vec<StageWindow> = vec![element.clone()];
        let mut seen: Vec<StageWindow> = vec![element.clone()];
        let mut frontier: Vec<StageWindow> = vec![element.clone()];
        while let Some(cur) = frontier.pop() {
            let Some((cx, cy, cw, ch)) = rect_of(&cur) else {
                continue;
            };
            for cand in self.stage.windows_on_face(face) {
                if seen.contains(cand) || !self.is_canvas_window(cand) {
                    continue;
                }
                let Some((x, y, w, h)) = rect_of(cand) else {
                    continue;
                };
                let touches = x - gap <= cx + cw
                    && cx - gap <= x + w
                    && y - gap <= cy + ch
                    && cy - gap <= y + h;
                if touches {
                    seen.push(cand.clone());
                    members.push(cand.clone());
                    frontier.push(cand.clone());
                }
            }
        }
        members
    }

    /// Forget the focused output's remembered camera for `face`; if the
    /// face is shown, recenter it on the canvas origin at zoom 1.
    pub fn reset_face_camera(&mut self, face: FaceId) {
        if !self.faces_enabled() {
            return;
        }
        let Some(output) = self.active_output() else {
            return;
        };
        let logical = super::output_logical_size(&output);
        let shown = {
            let mut os = output_state(&output);
            os.face_cameras[face.index()] = None;
            if os.active_face == face {
                os.camera = Point::from((-(logical.w as f64) / 2.0, -(logical.h as f64) / 2.0));
                os.zoom = 1.0;
                os.camera_target = None;
                os.zoom_target = None;
                true
            } else {
                false
            }
        };
        if shown {
            self.update_output_from_camera();
        }
        self.session_store_mark_dirty();
        self.mark_all_dirty();
    }

    pub fn rename_face(&mut self, face: FaceId, label: &str) -> Result<(), String> {
        let label = label.trim();
        if label.is_empty() {
            return Err("face label must not be empty".into());
        }
        if label.chars().count() > 64 {
            return Err("face label is at most 64 characters".into());
        }
        for other in FaceId::ALL {
            if other != face && self.face_label(other).eq_ignore_ascii_case(label) {
                return Err(format!("a face is already labelled '{label}'"));
            }
        }
        self.face_state.label_overrides[face.index()] = Some(label.to_string());
        self.session_store_mark_dirty();
        self.mark_all_dirty();
        Ok(())
    }

    /// Whether an interactive cube scrub may start on this output:
    /// faces + cube on, a positive transition duration, a real backend
    /// (the transition needs its renderer), and nothing already turning.
    pub fn cube_scrub_available(&self) -> bool {
        self.faces_enabled()
            && self.config.faces.cube.enabled
            && self.config.faces.cube.interactive
            && self.config.faces.effective_duration_ms() > 0
            && self.backend.is_some()
    }

    /// Commit a gesture scrub at `progress`: hand the transition back to
    /// the clock, rewound to the scrub point so it settles from there.
    pub(crate) fn commit_cube_scrub(&mut self, output: &Output, progress: f64) {
        let elapsed = self.start_time.elapsed();
        if let Some(tr) = self.face_state.cube_transition.as_mut()
            && tr.output == output.name()
        {
            tr.progress_override = None;
            let spent =
                Duration::from_secs_f64(progress.clamp(0.0, 1.0) * tr.duration.as_secs_f64());
            tr.started = elapsed.saturating_sub(spent);
        }
        self.mark_all_dirty();
    }

    /// Cancel a gesture scrub: drop the transition (or the still-queued
    /// pending switch) and put the output back on the `from` face.
    pub(crate) fn cancel_cube_scrub(&mut self, output: &Output, from: FaceId) {
        let name = output.name();
        let had_transition = matches!(
            &self.face_state.cube_transition,
            Some(tr) if tr.output == name
        );
        if had_transition {
            self.face_state.cube_transition = None;
            self.perform_face_switch(output, from);
        } else if matches!(&self.face_state.pending_cube, Some(p) if p.output == name) {
            self.face_state.pending_cube = None;
        }
        self.mark_all_dirty();
    }

    /// Toggle the cube overview: a face list in the error bar with
    /// keyboard selection (←/→, Enter, Esc — see `input/keyboard.rs`).
    pub fn toggle_cube_overview(&mut self) {
        if !self.faces_enabled() {
            return;
        }
        if self.face_state.overview.is_some() {
            self.close_cube_overview();
        } else {
            self.face_state.overview = Some(self.focused_face());
            self.refresh_overview_bar();
        }
    }

    pub fn close_cube_overview(&mut self) {
        if self.face_state.overview.take().is_some() {
            self.clear_error(super::ErrorSource::CubeOverview);
        }
    }

    /// Move the overview selection one face around the horizontal ring.
    pub fn overview_step(&mut self, dir: CubeDir) {
        let Some(selected) = self.face_state.overview else {
            return;
        };
        self.face_state.overview = Some(selected.neighbor(dir));
        self.refresh_overview_bar();
    }

    /// Confirm the overview: switch to the selection and close.
    pub fn overview_confirm(&mut self) {
        let Some(selected) = self.face_state.overview else {
            return;
        };
        self.close_cube_overview();
        self.switch_face(selected);
    }

    fn refresh_overview_bar(&mut self) {
        let Some(selected) = self.face_state.overview else {
            return;
        };
        let focused = self.focused_face();
        let mut parts: Vec<String> = Vec::with_capacity(FACE_COUNT);
        for face in FaceId::ALL {
            let marker = if face == selected {
                "▶"
            } else if face == focused {
                "•"
            } else {
                " "
            };
            parts.push(format!(
                "{marker}{} {} ({})",
                face.index() + 1,
                self.face_label(face),
                self.stage.count_on_face(face)
            ));
        }
        self.set_error(
            super::ErrorSource::CubeOverview,
            format!("CUBE {} · ←/→ + Enter", parts.join("  ")),
        );
    }

    /// Thaw anything frozen for `face` and tell the controller the face
    /// is awake. Called on every switch-in and on explicit wake.
    pub fn wake_face(&mut self, face: FaceId) {
        if !self.faces_enabled() {
            return;
        }
        self.touch_face(face);
        tracing::debug!(
            controller = self.resource_controller.name(),
            face = face.index(),
            "waking cube face"
        );
        self.resource_controller.apply(ResourceOp::WakeFace(face));
        self.reconcile_resource_controller();
    }

    fn window_pid(&self, w: &smithay::desktop::Window) -> Option<u32> {
        self.client_pid(w.wl_surface()?.as_ref())
    }

    /// Pids whose windows all live on `face` and which the compositor may
    /// act on: never its own pid, never a pid with a window on a visible
    /// face (a shared process inherits its most-visible window's policy).
    fn freeze_eligible_pids(&self, face: FaceId) -> Vec<u32> {
        let own = std::process::id();
        let mut pids: Vec<u32> = Vec::new();
        for el in self.stage.windows_on_face(face) {
            let StageWindow::Client(w) = el else {
                continue;
            };
            let Some(pid) = self.window_pid(w) else {
                continue;
            };
            if pid == own || pids.contains(&pid) {
                continue;
            }
            // The satellite serves every X11 window; freezing it would
            // freeze them all (and their selections) at once.
            if self.satellite.as_ref().is_some_and(|s| s.pid() == pid) {
                continue;
            }
            if self.config.faces.idle.no_freeze_apps.iter().any(|a| {
                w.app_id_or_class()
                    .is_some_and(|id| id.eq_ignore_ascii_case(a))
            }) {
                continue;
            }
            // A process whose windows span faces inherits the most
            // conservative reading: never touch shared processes.
            let mut faces_seen: Vec<FaceId> = Vec::new();
            for other in self.stage.windows() {
                let StageWindow::Client(ow) = other else {
                    continue;
                };
                if self.window_pid(ow) == Some(pid) {
                    let f = self.face_of_element(other);
                    if !faces_seen.contains(&f) {
                        faces_seen.push(f);
                    }
                }
            }
            if faces_seen.len() > 1 {
                continue;
            }
            let shared_with_visible = self.stage.windows().any(|other| {
                let StageWindow::Client(ow) = other else {
                    return false;
                };
                ow != w
                    && self.window_pid(ow) == Some(pid)
                    && self.face_visible(self.face_of_element(other))
            });
            if !shared_with_visible {
                pids.push(pid);
            }
        }
        pids
    }

    /// Bring the controller's freeze set in line with current tiers.
    /// Idempotent: only diffs emit ops, so calling this per frame is
    /// safe but pointless work — callers invoke it on tier-relevant
    /// events (switch, move, wake) and the per-frame lifecycle refresh.
    pub fn reconcile_resource_controller(&mut self) {
        if !self.faces_enabled()
            || !self.config.faces.idle.enabled
            || !self.config.faces.idle.process_management
            || !self.config.faces.idle.allow_freeze
        {
            // Off means off: thaw whatever a previous policy froze so a
            // config flip never strands a process.
            if !self.face_state.frozen_pids.is_empty() {
                let frozen: Vec<u32> = std::mem::take(&mut self.face_state.frozen_pids)
                    .into_iter()
                    .collect();
                for pid in frozen {
                    self.resource_controller.apply(ResourceOp::ThawPid(pid));
                }
            }
            return;
        }
        // Thaw anything that gained a visible window.
        let thaw: Vec<u32> = self
            .face_state
            .frozen_pids
            .iter()
            .copied()
            .filter(|pid| {
                self.stage.windows().any(|el| {
                    matches!(el, StageWindow::Client(w) if self.window_pid(w) == Some(*pid))
                        && self.face_visible(self.face_of_element(el))
                })
            })
            .collect();
        for pid in thaw {
            self.face_state.frozen_pids.remove(&pid);
            self.resource_controller.apply(ResourceOp::ThawPid(pid));
        }
        // Freeze the DeepSleep faces' eligible pids.
        for face in FaceId::ALL {
            if self.face_tier(face) != ResourceTier::DeepSleep {
                continue;
            }
            for pid in self.freeze_eligible_pids(face) {
                if self.face_state.frozen_pids.insert(pid) {
                    self.resource_controller.apply(ResourceOp::FreezePid(pid));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_controller_records_ops_and_names_itself() {
        let mut mock = MockController::default();
        mock.apply(ResourceOp::FreezePid(42));
        mock.apply(ResourceOp::WakeFace(FaceId::TOP));
        assert_eq!(mock.name(), "mock");
        assert_eq!(
            mock.ops,
            vec![ResourceOp::FreezePid(42), ResourceOp::WakeFace(FaceId::TOP)]
        );
        let mut noop = NoopController;
        noop.apply(ResourceOp::ThawPid(1));
        assert_eq!(noop.name(), "noop");
    }

    #[test]
    fn cgroup_controller_freezes_and_thaws_only_guarded_pids() {
        use std::process::{Command, Stdio};

        let tmp =
            std::env::temp_dir().join(format!("driftwm6d-cgroup-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let root = tmp.join("driftwm-6d");
        let parent = tmp.clone();
        let runtime = tmp.to_str().unwrap().to_owned();
        // /proc reports the process's initial environment. Give the child its
        // own runtime marker and keep it alive until its stdin is closed.
        let mut client = Command::new("sh")
            .args(["-c", "read -r line || :"])
            .env_clear()
            .env("XDG_RUNTIME_DIR", &runtime)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let pid = client.id();
        let mut ctl = CgroupController::with_root(root.clone(), parent.clone(), runtime);

        ctl.apply(ResourceOp::FreezePid(std::process::id()));
        let rejected_untagged_pid = !root.exists();

        ctl.apply(ResourceOp::FreezePid(pid));
        let frozen_procs = std::fs::read_to_string(root.join("cgroup.procs"));
        let freeze = std::fs::read_to_string(root.join("cgroup.freeze"));
        ctl.apply(ResourceOp::ThawPid(pid));
        let thaw = std::fs::read_to_string(root.join("cgroup.freeze"));
        let restored_procs = std::fs::read_to_string(parent.join("cgroup.procs"));

        let exited = client.wait();
        let _ = std::fs::remove_dir_all(&tmp);

        assert!(exited.unwrap().success());
        assert_eq!(ctl.name(), "cgroup");
        assert!(rejected_untagged_pid);
        assert_eq!(frozen_procs.unwrap(), format!("{pid}\n"));
        assert_eq!(freeze.unwrap(), "1");
        assert_eq!(thaw.unwrap(), "0");
        assert_eq!(restored_procs.unwrap(), format!("{pid}\n"));
    }
}
