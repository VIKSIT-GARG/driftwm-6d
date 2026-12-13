//! Cube faces (DriftWM-6D): six independent canvases on one stage.
//! Switching restores per-face camera + focus, windows on hidden faces
//! are invisible to hit-testing, moves carry focus correctly, idle
//! tiers/stretch are pure policy over the last-used clock, and the
//! session file round-trips face ownership (legacy files → face 0).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use driftwm::config::Action;
use driftwm::faces::{DEFAULT_LABELS, FaceId, ResourceTier};
use driftwm::session::{self, Origin, SessionEntry, SessionEnvelope};
use smithay::utils::{Logical, Point};

use super::client::ClientId;
use super::real::TempDir;
use super::{Fixture, config, map_window, park_view, server_surface, window_by_app_id};
use crate::ipc::dispatch;
use crate::ipc::protocol::{FaceOp, Request, Response};
use crate::state::faces::{ResourceController, ResourceOp};
use crate::state::{StageWindow, output_state};

fn faces_config() -> driftwm::config::Config {
    config("[faces]\nenabled = true\n")
}

fn active_face(f: &mut Fixture) -> FaceId {
    let output = f.state().active_output().expect("an output");
    f.state().active_face_of(&output)
}

fn focused_client(f: &mut Fixture) -> Option<smithay::desktop::Window> {
    f.state()
        .focused_element()
        .and_then(|e| e.client().cloned())
}

#[test]
fn switch_restores_per_face_camera_and_focus() {
    let mut f = Fixture::with_config(faces_config());
    f.add_output(1, (1920, 1080));

    let ca = f.add_client();
    map_window(&mut f, ca, "face-a", (400, 300));
    let win_a = window_by_app_id(&mut f, "face-a").expect("A mapped");
    assert_eq!(f.state().stage.face_of(&win_a), Some(FaceId::FRONT));
    assert_eq!(focused_client(&mut f), Some(win_a.clone()));
    park_view(&mut f, Point::from((100.0, 100.0)), 0.5);

    f.state().execute_action(&Action::GoToFace("2".into()));
    assert_eq!(active_face(&mut f), FaceId::RIGHT);

    let cb = f.add_client();
    map_window(&mut f, cb, "face-b", (400, 300));
    let win_b = window_by_app_id(&mut f, "face-b").expect("B mapped");
    assert_eq!(f.state().stage.face_of(&win_b), Some(FaceId::RIGHT));
    assert_eq!(focused_client(&mut f), Some(win_b.clone()));
    park_view(&mut f, Point::from((-500.0, 200.0)), 1.0);

    // Back by label: face 0's camera slot and focus come back.
    f.state().execute_action(&Action::GoToFace("Focus".into()));
    assert_eq!(active_face(&mut f), FaceId::FRONT);
    let output = f.state().active_output().unwrap();
    let os = output_state(&output);
    assert_eq!((os.camera.x, os.camera.y, os.zoom), (100.0, 100.0, 0.5));
    drop(os);
    assert_eq!(focused_client(&mut f), Some(win_a));

    // And forward again: face 1's slot and B's focus.
    f.state().execute_action(&Action::NextFace);
    assert_eq!(active_face(&mut f), FaceId::RIGHT);
    let output = f.state().active_output().unwrap();
    let os = output_state(&output);
    assert_eq!((os.camera.x, os.camera.y, os.zoom), (-500.0, 200.0, 1.0));
    drop(os);
    assert_eq!(focused_client(&mut f), Some(win_b));
}

#[test]
fn hidden_face_windows_are_invisible_to_hit_tests() {
    let mut f = Fixture::with_config(faces_config());
    f.add_output(1, (1920, 1080));

    let ca = f.add_client();
    map_window(&mut f, ca, "face-a", (400, 300));
    let win_a = window_by_app_id(&mut f, "face-a").expect("A mapped");
    let loc_a = f.state().stage.position_of(&win_a).unwrap();

    f.state().switch_face(FaceId::RIGHT);
    let cb = f.add_client();
    map_window(&mut f, cb, "face-b", (400, 300));
    let win_b = window_by_app_id(&mut f, "face-b").expect("B mapped");
    // Park B exactly on top of A's canvas rect — different face, same numbers.
    f.state()
        .stage
        .set_position(&StageWindow::Client(win_b.clone()), loc_a);
    f.dispatch();

    f.state().switch_face(FaceId::FRONT);
    let probe: Point<f64, Logical> = loc_a.to_f64() + Point::from((20.0, 20.0));
    let (target, _) = f
        .state()
        .surface_under(probe, None)
        .expect("A is under the probe on its face");
    assert_eq!(target.0, server_surface(&win_a));
    let (under, _) = f.state().element_under(probe).expect("A hit-tests");
    assert_eq!(*under, win_a);

    // On B's face the same probe finds B, never A.
    f.state().switch_face(FaceId::RIGHT);
    let (target, _) = f.state().surface_under(probe, None).expect("B hit-tests");
    assert_eq!(target.0, server_surface(&win_b));
}

#[test]
fn move_to_face_follow_keeps_focus_no_follow_drops_it() {
    let mut f = Fixture::with_config(faces_config());
    f.add_output(1, (1920, 1080));
    let ca = f.add_client();
    map_window(&mut f, ca, "face-a", (400, 300));
    let win_a = window_by_app_id(&mut f, "face-a").expect("A mapped");

    // Follow: view and keyboard travel with the window.
    f.state().execute_action(&Action::MoveToFace {
        target: "2".into(),
        follow: true,
    });
    assert_eq!(f.state().stage.face_of(&win_a), Some(FaceId::RIGHT));
    assert_eq!(active_face(&mut f), FaceId::RIGHT);
    assert_eq!(focused_client(&mut f), Some(win_a.clone()));

    // No follow: the window leaves, focus does not stay on it.
    f.state().execute_action(&Action::MoveToFace {
        target: "1".into(),
        follow: false,
    });
    assert_eq!(f.state().stage.face_of(&win_a), Some(FaceId::FRONT));
    assert_eq!(active_face(&mut f), FaceId::RIGHT);
    assert_ne!(focused_client(&mut f), Some(win_a.clone()));

    // Switching to the window's new face restores its focus there.
    f.state().execute_action(&Action::GoToFace("1".into()));
    assert_eq!(focused_client(&mut f), Some(win_a));
}

struct RecordingController(Rc<RefCell<Vec<ResourceOp>>>);

impl ResourceController for RecordingController {
    fn apply(&mut self, op: ResourceOp) {
        self.0.borrow_mut().push(op);
    }
    fn name(&self) -> &'static str {
        "recording"
    }
}

#[test]
fn deep_sleep_tier_and_own_pid_never_frozen() {
    let cfg = config(
        "[faces]\nenabled = true\n[faces.idle]\nprocess_management = true\nallow_freeze = true\n",
    );
    let mut f = Fixture::with_config(cfg);
    f.add_output(1, (1920, 1080));
    // Backdate the compositor clock so "1000 s ago" is representable:
    // ages are elapsed-since-start minus last-used, and a fresh fixture
    // has only been alive for milliseconds.
    f.state().start_time = std::time::Instant::now() - Duration::from_secs(1000);
    let ca = f.add_client();
    map_window(&mut f, ca, "face-a", (400, 300));

    f.state().switch_face(FaceId::RIGHT);
    let cb = f.add_client();
    map_window(&mut f, cb, "face-b", (400, 300));
    f.state().switch_face(FaceId::FRONT);

    // Age face 1 past every threshold without waiting for it.
    let aged = f
        .state()
        .start_time
        .elapsed()
        .saturating_sub(Duration::from_secs(1000));
    f.state().face_state.last_used[FaceId::RIGHT.index()] = aged;
    assert_eq!(f.state().face_tier(FaceId::RIGHT), ResourceTier::DeepSleep);
    assert_eq!(f.state().face_tier(FaceId::FRONT), ResourceTier::Active);

    // Fixture clients share this process's pid — the safeguard must keep
    // the mock controller from ever being told to freeze it.
    let log = Rc::new(RefCell::new(Vec::new()));
    f.state().resource_controller = Box::new(RecordingController(log.clone()));
    f.state().reconcile_resource_controller();
    assert!(
        !log.borrow()
            .iter()
            .any(|op| matches!(op, ResourceOp::FreezePid(_))),
        "own pid must never be frozen: {:?}",
        log.borrow()
    );
    assert_eq!(f.state().resource_controller.name(), "recording");

    // Wake: the idle clock resets (Warm while still hidden — Active is
    // reserved for faces an output actually shows).
    f.state().wake_face(FaceId::RIGHT);
    assert_eq!(f.state().face_tier(FaceId::RIGHT), ResourceTier::Warm);
    assert!(f.state().face_age(FaceId::RIGHT) < Duration::from_secs(1));
}

#[test]
fn ipc_face_ops_switch_rename_and_list() {
    let mut f = Fixture::with_config(faces_config());
    f.add_output(1, (1920, 1080));
    let out_name = f.state().active_output().unwrap().name();

    let reply = dispatch(Request::Face(FaceOp::Switch("2".into())), f.state()).unwrap();
    let Response::Faces(faces) = reply else {
        panic!("expected Faces reply, got {reply:?}");
    };
    assert_eq!(faces.len(), 6);
    let code = &faces[FaceId::RIGHT.index()];
    assert_eq!(code.label, "Code");
    assert_eq!(code.active_on, vec![out_name.clone()]);
    assert_eq!(code.tier, "active");

    let reply = dispatch(
        Request::Face(FaceOp::Rename {
            face: "2".into(),
            label: "Studio".into(),
        }),
        f.state(),
    )
    .unwrap();
    let Response::Faces(faces) = reply else {
        panic!("expected Faces reply");
    };
    assert_eq!(faces[FaceId::RIGHT.index()].label, "Studio");
    assert_eq!(f.state().face_label(FaceId::RIGHT), "Studio");

    // Unknown faces and profiles are errors, not panics.
    assert!(dispatch(Request::Face(FaceOp::Switch("nope".into())), f.state()).is_err());
    assert!(dispatch(Request::Face(FaceOp::SetPower("warp".into())), f.state()).is_err());
    assert!(
        dispatch(
            Request::Face(FaceOp::SetPower("battery-saver".into())),
            f.state()
        )
        .is_ok()
    );
}

#[test]
fn ext_workspace_exports_the_six_faces_while_enabled() {
    let mut f = Fixture::with_config(faces_config());
    f.add_output(1, (1920, 1080));
    crate::render::refresh_ext_workspaces(f.state());

    let id = f.add_client();
    f.double_roundtrip(id);
    let names: Vec<String> = f
        .client(id)
        .state
        .ext_workspace
        .names()
        .into_iter()
        .collect();
    let mut want: Vec<String> = DEFAULT_LABELS.iter().map(|s| s.to_string()).collect();
    want.sort();
    let mut got = names.clone();
    got.sort();
    assert_eq!(got, want, "six labelled face-workspaces advertised");

    // Create is structural nonsense in faces mode and must not appear.
    let group = f.client(id).state.ext_workspace.group.clone().unwrap();
    group.create_workspace("New".into());
    f.roundtrip(id);
    let manager = f.client(id).state.ext_workspace.manager.clone().unwrap();
    manager.commit();
    f.double_roundtrip(id);
    assert!(
        !f.client(id)
            .state
            .ext_workspace
            .names()
            .contains(&"New".to_string())
    );

    // Switching the focused output's face moves the single active bit.
    f.state().switch_face(FaceId::RIGHT);
    crate::render::refresh_ext_workspaces(f.state());
    f.double_roundtrip(id);
    let _: ClientId = id;
    assert_eq!(f.client(id).state.ext_workspace.active(), Some("Code"));
}

#[test]
fn rapid_switching_preserves_stage_invariants() {
    let mut f = Fixture::with_config(faces_config());
    f.add_output(1, (1920, 1080));
    // One window per face.
    for (i, face) in FaceId::ALL.into_iter().enumerate() {
        f.state().switch_face(face);
        let c = f.add_client();
        map_window(&mut f, c, &format!("stress-{i}"), (200, 200));
    }
    assert_eq!(f.state().stage.windows().len(), 6);

    // 1,000 switches with a move mixed in every tenth: the stage must
    // partition identically afterwards and focus must stay on the shown face.
    for n in 0..1000 {
        let face = FaceId::ALL[n % 6];
        f.state().switch_face(face);
        if n % 10 == 0
            && let Some(el) = f.state().focused_element()
        {
            let target = FaceId::ALL[(n / 10) % 6];
            f.state().move_element_to_face(&el, target, false);
        }
        if n % 100 == 0 {
            f.state().verify_stage_invariants();
            let shown = active_face(&mut f);
            if let Some(el) = f.state().focused_element() {
                let el_face = f.state().stage.face_of(&el);
                assert!(
                    el_face == Some(shown) || f.state().stage.is_pinned(&el),
                    "focus on hidden face at step {n}: {el_face:?} vs shown {shown:?}"
                );
            }
        }
    }
    f.state().verify_stage_invariants();
    let total: usize = FaceId::ALL
        .into_iter()
        .map(|face| f.state().stage.count_on_face(face))
        .sum();
    assert_eq!(total, 6, "no window lost or duplicated across faces");
}

#[test]
fn overview_opens_steps_and_confirms() {
    let mut f = Fixture::with_config(faces_config());
    f.add_output(1, (1920, 1080));

    f.state().execute_action(&Action::CubeOverview);
    assert_eq!(f.state().face_state.overview, Some(FaceId::FRONT));
    let bar = f
        .state()
        .errors
        .get(&crate::state::ErrorSource::CubeOverview)
        .expect("overview bar shown");
    assert!(bar.contains("Focus"), "bar lists faces: {bar}");

    f.state().overview_step(driftwm::faces::CubeDir::YawRight);
    assert_eq!(f.state().face_state.overview, Some(FaceId::RIGHT));
    f.state().overview_step(driftwm::faces::CubeDir::YawRight);
    assert_eq!(f.state().face_state.overview, Some(FaceId::BACK));

    f.state().overview_confirm();
    assert_eq!(f.state().face_state.overview, None);
    assert_eq!(active_face(&mut f), FaceId::BACK);
    assert!(
        !f.state()
            .errors
            .contains_key(&crate::state::ErrorSource::CubeOverview)
    );

    // Esc closes without switching.
    f.state().toggle_cube_overview();
    assert!(f.state().face_state.overview.is_some());
    f.state().close_cube_overview();
    assert_eq!(f.state().face_state.overview, None);
    assert_eq!(active_face(&mut f), FaceId::BACK);
}

#[test]
fn cube_scrub_rotates_on_decisive_swipe() {
    use super::input_backend::{FakeDevice, swipe_end, swipe_update};
    use crate::input::gestures::GestureState;

    let mut f = Fixture::with_config(faces_config());
    f.add_output(1, (1920, 1080));
    let output = f.state().active_output().unwrap();
    let device = FakeDevice::touchpad();
    // Arm the scrub state directly: the begin intercept requires a real
    // backend (pending transitions need its renderer), which the fixture
    // does not have — in the fixture the switch lands instantly instead
    // of queueing, so this covers direction/progress/end logic only.
    f.state().gesture_state = Some(GestureState::CubeRotate {
        output: output.clone(),
        from: FaceId::FRONT,
        dir: None,
        to: None,
        cumulative: Point::from((0.0, 0.0)),
        last_ms: 0,
        progress: 0.0,
        prog_velocity: 0.0,
    });

    for _ in 0..3 {
        swipe_update(&mut f, &device, Point::from((-120.0, 0.0)));
    }
    assert_eq!(
        active_face(&mut f),
        FaceId::RIGHT,
        "swipe left rotates to the next face"
    );
    swipe_end(&mut f, &device);
    assert!(f.state().gesture_state.is_none());
}

#[test]
fn go_to_face_numbers_land_on_the_matching_faces() {
    let mut f = Fixture::with_config(faces_config());
    f.add_output(1, (1920, 1080));
    // 1-based user numbering maps onto 0-based FaceIds: Super+1 is the
    // first face (Focus), Super+6 the last (Scratch).
    for n in 1..=6u32 {
        f.state().execute_action(&Action::GoToFace(n.to_string()));
        assert_eq!(
            active_face(&mut f),
            FaceId::from_index((n - 1) as usize).unwrap(),
            "Super+{n} landed on the wrong face"
        );
    }
}

#[test]
fn go_to_current_face_is_a_noop() {
    let mut f = Fixture::with_config(faces_config());
    f.add_output(1, (1920, 1080));
    f.state().switch_face(FaceId::RIGHT);
    park_view(&mut f, Point::from((777.0, 555.0)), 0.75);

    f.state().execute_action(&Action::GoToFace("2".into()));
    assert_eq!(active_face(&mut f), FaceId::RIGHT);
    let output = f.state().active_output().unwrap();
    let os = output_state(&output);
    assert_eq!((os.camera.x, os.camera.y, os.zoom), (777.0, 555.0, 0.75));
    drop(os);
    assert!(
        f.state().face_state.pending_cube.is_none(),
        "selecting the current face must not queue a transition"
    );
    assert!(f.state().face_state.cube_transition.is_none());
}

#[test]
fn super_digit_keys_switch_faces_through_the_keyboard_path() {
    use super::input_backend::{key_press, key_release};

    const KEY_LEFTMETA: u32 = 125;
    // evdev codes: KEY_1..KEY_6 = 2..7.
    let mut f = Fixture::with_config(faces_config());
    f.add_output(1, (1920, 1080));

    let super_digit = |f: &mut Fixture, evdev: u32| {
        key_press(f, KEY_LEFTMETA);
        key_press(f, evdev);
        key_release(f, evdev);
        key_release(f, KEY_LEFTMETA);
        f.dispatch();
    };

    super_digit(&mut f, 3); // Super+2
    assert_eq!(active_face(&mut f), FaceId::RIGHT);
    super_digit(&mut f, 7); // Super+6
    assert_eq!(active_face(&mut f), FaceId::BOTTOM);
    super_digit(&mut f, 2); // Super+1
    assert_eq!(active_face(&mut f), FaceId::FRONT);
}

#[test]
fn session_round_trips_face_and_legacy_defaults_to_front() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let entry = SessionEntry {
        id: 7,
        app_id: "face-app".into(),
        desktop_id: "face-app.desktop".into(),
        display_name: "Face App".into(),
        position: [0, 0],
        size: [400, 300],
        origin: Origin::Explicit,
        csd: false,
        focused: false,
        relaunch_command: None,
        relaunch_label: None,
        face: FaceId::BACK.0,
    };
    let envelope = SessionEnvelope {
        version: session::VERSION,
        saved_at: 0,
        entries: vec![entry],
        outputs: BTreeMap::new(),
        bookmarks: BTreeMap::new(),
        face_views: Vec::new(),
        active_faces: BTreeMap::new(),
        face_labels: Vec::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(faces_config());
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();
    f.dispatch();
    let standin = f
        .state()
        .stage
        .windows()
        .next()
        .cloned()
        .expect("stand-in materialized");
    assert_eq!(
        f.state().stage.face_of(&standin),
        Some(FaceId::BACK),
        "restored stand-in keeps its saved face"
    );

    // A pre-6D file (no face field anywhere) reads back as face 0.
    let legacy = tmp.path().join("legacy.json");
    std::fs::write(
        &legacy,
        r#"{"version":2,"saved_at":0,"outputs":{},"entries":[
            {"id":1,"app_id":"a","desktop_id":"a","display_name":"A",
             "position":[0,0],"size":[400,300],"origin":"explicit"}]}"#,
    )
    .unwrap();
    let read_back = session::read(&legacy);
    assert_eq!(read_back.entries[0].face, 0);
    assert!(read_back.face_views.is_empty() && read_back.active_faces.is_empty());

    // The restored stand-in legitimately remains on the stage at teardown.
    f.skip_baseline_check();
}
