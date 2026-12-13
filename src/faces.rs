//! The six cube faces (DriftWM-6D): pure, smithay-free model shared by the
//! stage (per-window ownership), the compositor state (per-output active
//! face), config, and IPC. No window or protocol types live here on purpose:
//! faces are a naming/ownership/policy layer over the existing canvas.

use std::time::Duration;

/// Number of faces on the cube. Fixed by the design: four around the
/// horizontal ring plus top and bottom.
pub const FACE_COUNT: usize = 6;

/// Compiled-in labels, used when `[faces] names` is absent or invalid.
pub const DEFAULT_LABELS: [&str; FACE_COUNT] = [
    "Focus",
    "Code",
    "Browser",
    "Media",
    "Communication",
    "Scratch",
];

/// One cube face. `0..=3` are the horizontal ring (front, right, back,
/// left), `4` is the top, `5` the bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FaceId(pub u8);

impl FaceId {
    pub const FRONT: Self = Self(0);
    pub const RIGHT: Self = Self(1);
    pub const BACK: Self = Self(2);
    pub const LEFT: Self = Self(3);
    pub const TOP: Self = Self(4);
    pub const BOTTOM: Self = Self(5);

    pub const ALL: [Self; FACE_COUNT] = [
        Self::FRONT,
        Self::RIGHT,
        Self::BACK,
        Self::LEFT,
        Self::TOP,
        Self::BOTTOM,
    ];

    pub fn from_index(index: usize) -> Option<Self> {
        (index < FACE_COUNT).then_some(Self(index as u8))
    }

    /// Any out-of-range value folds onto the front face rather than
    /// panicking: face ids arrive from config and session files, both of
    /// which must degrade, not crash (see the crate's robustness rules).
    pub fn clamped(index: u8) -> Self {
        if (index as usize) < FACE_COUNT {
            Self(index)
        } else {
            Self::FRONT
        }
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Why a configured label list was rejected, if it was. The count is the
/// only hard rule; blank and duplicate names are repaired in place by
/// [`sanitize_labels`].
pub fn labels_problem(raw: &[String]) -> Option<String> {
    if raw.len() == FACE_COUNT {
        None
    } else {
        Some(format!(
            "[faces] names must list exactly {FACE_COUNT} labels, got {} — using the defaults",
            raw.len()
        ))
    }
}

/// Repair a label list into exactly six unique, non-empty names: take the
/// first six, replace blanks with the compiled-in label for that slot, and
/// disambiguate duplicates with their slot index (`"Code 2"`). A list of
/// the wrong length pads from / truncates to the defaults.
pub fn sanitize_labels(raw: &[String]) -> [String; FACE_COUNT] {
    let mut out: [String; FACE_COUNT] = Default::default();
    for i in 0..FACE_COUNT {
        let want = raw
            .get(i)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_LABELS[i].to_string());
        // ext-workspace uses the label as the workspace id, so it must be
        // unique within the set.
        out[i] = if out[..i].contains(&want) {
            format!("{want} {}", i + 1)
        } else {
            want
        };
    }
    out
}

/// A quarter-turn direction on the cube. Yaw cycles the horizontal ring
/// (top/bottom stay put); pitch cycles front → top → back → bottom
/// (left/right, on the pitch axis, stay put).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CubeDir {
    YawRight,
    YawLeft,
    PitchUp,
    PitchDown,
}

impl FaceId {
    /// The face a quarter-turn in `dir` brings to the front, from `self`
    /// facing front. This is the adjacency table; [`Orientation`] is the
    /// continuous form of the same turns.
    pub fn neighbor(self, dir: CubeDir) -> Self {
        use CubeDir::*;
        match (self, dir) {
            (Self::TOP | Self::BOTTOM, YawRight | YawLeft) => self,
            (Self::LEFT | Self::RIGHT, PitchUp | PitchDown) => self,
            (f, YawRight) => Self(f.0.wrapping_add(1) % 4),
            (f, YawLeft) => Self(if f.0 == 0 { 3 } else { f.0 - 1 }),
            (Self::FRONT, PitchUp) => Self::TOP,
            (Self::TOP, PitchUp) => Self::BACK,
            (Self::BACK, PitchUp) => Self::BOTTOM,
            (Self::BOTTOM, PitchUp) => Self::FRONT,
            (Self::FRONT, PitchDown) => Self::BOTTOM,
            (Self::BOTTOM, PitchDown) => Self::BACK,
            (Self::BACK, PitchDown) => Self::TOP,
            (Self::TOP, PitchDown) => Self::FRONT,
            // Ring faces under pitch were handled by the axis arm above;
            // this arm is unreachable but keeps the match total.
            (f, PitchUp | PitchDown) => f,
        }
    }
}

/// A unit quaternion `(w, x, y, z)` — the continuous cube orientation.
/// Discrete face-to-face turns are 90° slerps between the orientations
/// below; interactive gestures scrub the same slerp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Orientation(pub [f64; 4]);

impl Orientation {
    pub const IDENTITY: Self = Self([1.0, 0.0, 0.0, 0.0]);

    /// Rotation of `degrees` about a principal axis (`axis`: 0=x, 1=y, 2=z).
    pub fn axis_angle(axis: usize, degrees: f64) -> Self {
        let half = degrees.to_radians() * 0.5;
        let (s, c) = half.sin_cos();
        let mut q = [c, 0.0, 0.0, 0.0];
        q[axis + 1] = s;
        Self(q).normalized()
    }

    /// One yaw step (about the vertical Y axis), signed.
    pub fn yaw(degrees: f64) -> Self {
        Self::axis_angle(1, degrees)
    }

    /// One pitch step (about the horizontal X axis), signed.
    pub fn pitch(degrees: f64) -> Self {
        Self::axis_angle(0, degrees)
    }

    pub fn normalized(self) -> Self {
        let n = (self.0.iter().map(|v| v * v).sum::<f64>()).sqrt();
        if n <= f64::EPSILON || !n.is_finite() {
            return Self::IDENTITY;
        }
        Self([self.0[0] / n, self.0[1] / n, self.0[2] / n, self.0[3] / n])
    }

    /// Hamilton product `self ∘ rhs` (apply `rhs` first, then `self`).
    pub fn compose(self, rhs: Self) -> Self {
        let [aw, ax, ay, az] = self.0;
        let [bw, bx, by, bz] = rhs.0;
        Self([
            aw * bw - ax * bx - ay * by - az * bz,
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
        ])
        .normalized()
    }

    pub fn inverse(self) -> Self {
        let q = self.normalized();
        Self([q.0[0], -q.0[1], -q.0[2], -q.0[3]])
    }

    /// Spherical interpolation along the short arc; `t` clamps to `0..=1`.
    pub fn slerp(self, other: Self, t: f64) -> Self {
        let t = t.clamp(0.0, 1.0);
        let a = self.normalized();
        let mut b = other.normalized();
        let dot: f64 = a.0.iter().zip(b.0).map(|(x, y)| x * y).sum();
        // Short arc: flip `b` when it is the antipodal representative.
        if dot < 0.0 {
            b = Self([-b.0[0], -b.0[1], -b.0[2], -b.0[3]]);
        }
        let dot = dot.abs().clamp(-1.0, 1.0);
        if dot > 0.9995 {
            // Nearly parallel: nlerp is indistinguishable and stable.
            return Self([
                a.0[0] + t * (b.0[0] - a.0[0]),
                a.0[1] + t * (b.0[1] - a.0[1]),
                a.0[2] + t * (b.0[2] - a.0[2]),
                a.0[3] + t * (b.0[3] - a.0[3]),
            ])
            .normalized();
        }
        let theta = dot.acos();
        let sin = theta.sin();
        let wa = ((1.0 - t) * theta).sin() / sin;
        let wb = (t * theta).sin() / sin;
        Self([
            wa * a.0[0] + wb * b.0[0],
            wa * a.0[1] + wb * b.0[1],
            wa * a.0[2] + wb * b.0[2],
            wa * a.0[3] + wb * b.0[3],
        ])
        .normalized()
    }

    /// The orientation with `face` facing the viewer: the inverse of the
    /// turn that would carry the front face to `face`'s slot.
    pub fn facing(face: FaceId) -> Self {
        match face {
            FaceId::FRONT => Self::IDENTITY,
            FaceId::RIGHT => Self::yaw(-90.0),
            FaceId::BACK => Self::yaw(180.0),
            FaceId::LEFT => Self::yaw(90.0),
            FaceId::TOP => Self::pitch(90.0),
            FaceId::BOTTOM => Self::pitch(-90.0),
            _ => Self::IDENTITY,
        }
    }

    /// Angle between two orientations, degrees (0 = same orientation,
    /// sign-blind so `q` and `-q` compare equal).
    pub fn angle_to(self, other: Self) -> f64 {
        let dot: f64 = self
            .normalized()
            .0
            .iter()
            .zip(other.normalized().0)
            .map(|(x, y)| x * y)
            .sum::<f64>()
            .abs()
            .clamp(0.0, 1.0);
        2.0 * dot.acos().to_degrees()
    }
}

/// Cubic ease-in-out over `0..=1` for cube transitions: slow at both
/// ends, fastest mid-turn. Inputs clamp.
pub fn ease_in_out_cubic(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        let u = -2.0 * t + 2.0;
        1.0 - (u * u * u) / 2.0
    }
}

/// Raw (uneased) transition progress from monotonic timestamps. A
/// zero/negative duration is instantly complete. The result may exceed
/// 1.0 for overdue frames; callers clamp via [`ease_in_out_cubic`] and
/// treat `>= 1.0` as finished.
pub fn transition_progress(started: Duration, now: Duration, duration: Duration) -> f64 {
    if duration.is_zero() {
        return 1.0;
    }
    now.saturating_sub(started).as_secs_f64() / duration.as_secs_f64()
}

/// How long a face may stay hidden before its resource tier drops.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IdleThresholds {
    pub quiet: Duration,
    pub sleep: Duration,
    pub deep_sleep: Duration,
}

impl Default for IdleThresholds {
    fn default() -> Self {
        Self {
            quiet: Duration::from_secs(60),
            sleep: Duration::from_secs(300),
            deep_sleep: Duration::from_secs(900),
        }
    }
}

/// Resource tier of one face. `Active` is structural (visible on some
/// output), the rest are pure functions of hidden age.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResourceTier {
    Active,
    Warm,
    Quiet,
    Sleep,
    DeepSleep,
}

impl ResourceTier {
    pub fn for_age(age: Duration, thresholds: &IdleThresholds, visible: bool) -> Self {
        if visible {
            return Self::Active;
        }
        if age >= thresholds.deep_sleep {
            Self::DeepSleep
        } else if age >= thresholds.sleep {
            Self::Sleep
        } else if age >= thresholds.quiet {
            Self::Quiet
        } else {
            Self::Warm
        }
    }

    /// Frame-callback heartbeat floor for windows on a face in this tier.
    /// Never zero: clients starved of callbacks stall or disconnect (the
    /// compositor's existing 995 ms off-screen heartbeat exists for that
    /// reason), so throttling stretches the floor, it does not remove it.
    pub fn frame_throttle(self) -> Duration {
        match self {
            Self::Active | Self::Warm => Duration::from_millis(995),
            Self::Quiet => Duration::from_secs(5),
            Self::Sleep => Duration::from_secs(15),
            Self::DeepSleep => Duration::from_secs(30),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Warm => "warm",
            Self::Quiet => "quiet",
            Self::Sleep => "sleep",
            Self::DeepSleep => "deep-sleep",
        }
    }
}

/// Cube transition rendering quality.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CubeMode {
    Quality,
    #[default]
    Balanced,
    PowerSaver,
}

impl CubeMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "quality" => Some(Self::Quality),
            "balanced" => Some(Self::Balanced),
            "power-saver" | "powersaver" | "power_saver" => Some(Self::PowerSaver),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Quality => "quality",
            Self::Balanced => "balanced",
            Self::PowerSaver => "power-saver",
        }
    }

    /// Snapshot texture scale relative to the output, per mode. Bounded by
    /// the texture budget at capture time; this is the quality dial.
    pub fn texture_scale(self) -> f64 {
        match self {
            Self::Quality => 1.0,
            Self::Balanced => 0.75,
            Self::PowerSaver => 0.5,
        }
    }
}

/// Laptop power profile: adjusts cube mode, transition length and idle
/// thresholds together. Economy profiles never loosen throttling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PowerProfile {
    Performance,
    #[default]
    Balanced,
    BatterySaver,
    ExtremeSaver,
}

impl PowerProfile {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "performance" => Some(Self::Performance),
            "balanced" => Some(Self::Balanced),
            "battery-saver" | "batterysaver" | "battery_saver" => Some(Self::BatterySaver),
            "extreme-saver" | "extremesaver" | "extreme_saver" | "extreme" => {
                Some(Self::ExtremeSaver)
            }
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Performance => "performance",
            Self::Balanced => "balanced",
            Self::BatterySaver => "battery-saver",
            Self::ExtremeSaver => "extreme-saver",
        }
    }

    /// The cube mode this profile effectively runs (economy profiles cap
    /// quality; performance never raises it above the configured mode).
    pub fn effective_mode(self, configured: CubeMode) -> CubeMode {
        match self {
            Self::Performance | Self::Balanced => configured,
            Self::BatterySaver => match configured {
                CubeMode::Quality => CubeMode::Balanced,
                other => other,
            },
            Self::ExtremeSaver => CubeMode::PowerSaver,
        }
    }

    /// Transition duration multiplier (extreme saver = instant switches).
    pub fn duration_factor(self) -> f64 {
        match self {
            Self::Performance => 1.0,
            Self::Balanced => 1.0,
            Self::BatterySaver => 0.6,
            Self::ExtremeSaver => 0.0,
        }
    }

    /// Idle thresholds scaled earlier for economy profiles (never later).
    pub fn scale_thresholds(self, base: IdleThresholds) -> IdleThresholds {
        let f = match self {
            Self::Performance | Self::Balanced => 1.0,
            Self::BatterySaver => 0.5,
            Self::ExtremeSaver => 0.25,
        };
        let scale = |d: Duration| Duration::from_secs_f64(d.as_secs_f64() * f);
        IdleThresholds {
            quiet: scale(base.quiet),
            sleep: scale(base.sleep),
            deep_sleep: scale(base.deep_sleep),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_pads_truncates_and_repairs() {
        let short = sanitize_labels(&["Only".into()]);
        assert_eq!(short[0], "Only");
        assert_eq!(short[1], "Code");
        let blank = sanitize_labels(&["".into(), "  ".into()]);
        assert_eq!(blank[0], "Focus");
        assert_eq!(blank[1], "Code");
        let dup = sanitize_labels(&vec!["Code".to_string(); 6]);
        assert_eq!(dup[0], "Code");
        assert_eq!(dup[3], "Code 4");
        assert!(labels_problem(&["a".into()]).is_some());
        assert!(labels_problem(&vec!["a".to_string(); 6]).is_none());
    }

    #[test]
    fn yaw_cycles_the_ring_and_leaves_poles() {
        let mut f = FaceId::FRONT;
        for _ in 0..4 {
            f = f.neighbor(CubeDir::YawRight);
        }
        assert_eq!(f, FaceId::FRONT);
        assert_eq!(FaceId::TOP.neighbor(CubeDir::YawRight), FaceId::TOP);
        assert_eq!(FaceId::BOTTOM.neighbor(CubeDir::YawLeft), FaceId::BOTTOM);
        assert_eq!(FaceId::FRONT.neighbor(CubeDir::YawLeft), FaceId::LEFT);
    }

    #[test]
    fn pitch_cycles_front_top_back_bottom() {
        let mut f = FaceId::FRONT;
        let seen = [f];
        for _ in 0..4 {
            f = f.neighbor(CubeDir::PitchUp);
            assert!(!seen.contains(&f) || f == FaceId::FRONT);
        }
        assert_eq!(f, FaceId::FRONT);
        assert_eq!(FaceId::LEFT.neighbor(CubeDir::PitchUp), FaceId::LEFT);
        assert_eq!(FaceId::RIGHT.neighbor(CubeDir::PitchDown), FaceId::RIGHT);
    }

    #[test]
    fn four_yaw_steps_return_to_identity() {
        let step = Orientation::yaw(90.0);
        let acc = step.compose(step).compose(step).compose(step);
        assert!(acc.angle_to(Orientation::IDENTITY) < 1e-6, "{acc:?}");
        let back = step.compose(Orientation::yaw(-90.0));
        assert!(back.angle_to(Orientation::IDENTITY) < 1e-9);
    }

    #[test]
    fn slerp_endpoints_and_midpoint() {
        let a = Orientation::IDENTITY;
        let b = Orientation::yaw(90.0);
        assert!(a.slerp(b, 0.0).angle_to(a) < 1e-9);
        assert!(a.slerp(b, 1.0).angle_to(b) < 1e-9);
        let mid = a.slerp(b, 0.5);
        assert!((mid.angle_to(a) - 45.0).abs() < 1e-6);
        assert!((mid.angle_to(b) - 45.0).abs() < 1e-6);
    }

    #[test]
    fn facing_each_face_is_a_quarter_turn_from_front() {
        for face in FaceId::ALL {
            let q = Orientation::facing(face);
            let want = match face {
                FaceId::FRONT => 0.0,
                FaceId::BACK => 180.0,
                _ => 90.0,
            };
            assert!(
                (q.angle_to(Orientation::IDENTITY) - want).abs() < 1e-9,
                "{face:?}"
            );
        }
    }

    #[test]
    fn tier_boundaries_and_visibility() {
        let th = IdleThresholds::default();
        let t = |s: u64, vis: bool| ResourceTier::for_age(Duration::from_secs(s), &th, vis);
        assert_eq!(t(0, true), ResourceTier::Active);
        assert_eq!(t(100_000, true), ResourceTier::Active);
        assert_eq!(t(0, false), ResourceTier::Warm);
        assert_eq!(t(59, false), ResourceTier::Warm);
        assert_eq!(t(60, false), ResourceTier::Quiet);
        assert_eq!(t(300, false), ResourceTier::Sleep);
        assert_eq!(t(900, false), ResourceTier::DeepSleep);
    }

    #[test]
    fn ease_and_progress_endpoints() {
        assert_eq!(ease_in_out_cubic(0.0), 0.0);
        assert_eq!(ease_in_out_cubic(1.0), 1.0);
        assert!((ease_in_out_cubic(0.5) - 0.5).abs() < 1e-12);
        assert!((ease_in_out_cubic(-1.0)).abs() < 1e-12);
        assert!((ease_in_out_cubic(2.0) - 1.0).abs() < 1e-12);
        // Monotone on [0,1].
        let mut prev = 0.0;
        for i in 1..=100 {
            let v = ease_in_out_cubic(i as f64 / 100.0);
            assert!(v >= prev);
            prev = v;
        }
        let t = transition_progress(
            Duration::from_secs(10),
            Duration::from_secs(11),
            Duration::from_secs(2),
        );
        assert!((t - 0.5).abs() < 1e-12);
        assert_eq!(
            transition_progress(Duration::ZERO, Duration::ZERO, Duration::ZERO),
            1.0
        );
        // Clock going backwards (fixture time travel) saturates to 0.
        assert_eq!(
            transition_progress(
                Duration::from_secs(10),
                Duration::from_secs(5),
                Duration::from_secs(2)
            ),
            0.0
        );
    }

    #[test]
    fn economy_profiles_only_tighten() {
        let base = IdleThresholds::default();
        for p in [PowerProfile::BatterySaver, PowerProfile::ExtremeSaver] {
            let scaled = p.scale_thresholds(base);
            assert!(scaled.quiet <= base.quiet);
            assert!(scaled.sleep <= base.sleep);
            assert!(scaled.deep_sleep <= base.deep_sleep);
            assert!(p.effective_mode(CubeMode::Quality) != CubeMode::Quality);
        }
        let bal = PowerProfile::Balanced.scale_thresholds(base);
        assert_eq!(bal, base);
    }

    mod property_tests {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn neighbors_stay_on_cube(face in 0usize..FACE_COUNT, dir in 0u8..4) {
                let f = FaceId::from_index(face).unwrap();
                let d = [CubeDir::YawRight, CubeDir::YawLeft, CubeDir::PitchUp, CubeDir::PitchDown][dir as usize];
                prop_assert!(f.neighbor(d).index() < FACE_COUNT);
            }

            #[test]
            fn dir_and_inverse_cancel(face in 0usize..FACE_COUNT) {
                let f = FaceId::from_index(face).unwrap();
                for (a, b) in [
                    (CubeDir::YawRight, CubeDir::YawLeft),
                    (CubeDir::PitchUp, CubeDir::PitchDown),
                ] {
                    prop_assert_eq!(f.neighbor(a).neighbor(b), f);
                    prop_assert_eq!(f.neighbor(b).neighbor(a), f);
                }
            }

            #[test]
            fn tiers_are_monotone_in_age(age_a in 0u64..2000, age_b in 0u64..2000) {
                let th = IdleThresholds::default();
                let ta = ResourceTier::for_age(Duration::from_secs(age_a), &th, false);
                let tb = ResourceTier::for_age(Duration::from_secs(age_b), &th, false);
                if age_a <= age_b {
                    prop_assert!(ta <= tb);
                }
            }

            #[test]
            fn sanitize_always_yields_six_unique_names(raw in proptest::collection::vec(any::<String>(), 0..10)) {
                let out = sanitize_labels(&raw);
                let mut seen = std::collections::BTreeSet::new();
                for name in &out {
                    prop_assert!(!name.is_empty());
                    prop_assert!(seen.insert(name.clone()), "duplicate label {name}");
                }
            }

            #[test]
            fn slerp_stays_unit_and_between_endpoints(deg in -360.0f64..360.0, t in 0.0f64..1.0) {
                let a = Orientation::IDENTITY;
                let b = Orientation::yaw(deg);
                let m = a.slerp(b, t);
                let norm: f64 = m.0.iter().map(|v| v * v).sum::<f64>().sqrt();
                prop_assert!((norm - 1.0).abs() < 1e-9);
                let da = m.angle_to(a);
                let db = m.angle_to(b);
                prop_assert!(da + db <= b.angle_to(a) + 1e-6);
            }
        }
    }
}
