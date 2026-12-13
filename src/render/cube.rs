//! Cube face transitions (DriftWM-6D): snapshot-based, perspective-
//! projected rotation between two faces.
//!
//! Smithay's GLES API exposes only axis-aligned quads (the custom
//! texture-shader path keeps smithay's fixed vertex shader), so the
//! projection is done in the fragment shader (`cube_warp.glsl`): every
//! pixel ray-casts a virtual cube and samples the snapshot texture of
//! the face it hits. Two fullscreen warp elements (outgoing +
//! incoming) cover the cube between them for the ~260 ms transition;
//! the live scene underneath is not drawn while a transition runs.
//!
//! Snapshots are offscreen renders of the composed face (the same
//! capture composition screenshots use), taken at switch time only —
//! never per frame, never cached beyond the transition, and never
//! taken while the session is locked (`switch_face_on` refuses to
//! queue a transition then, and the hook below re-checks).

use std::time::Duration;

use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::gles::{
    GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName, UniformType,
};
use smithay::output::Output;
use smithay::utils::{Logical, Point, Rectangle, Scale, Size};

use driftwm::canvas::CanvasLoc;
use driftwm::faces::{Orientation, ease_in_out_cubic, transition_progress};

use super::capture_background::CaptureBackground;
use super::elements::TileShaderElement;
use super::{OutputRenderElements, compose_capture_elements};
use crate::state::faces::CubeTransition;
use crate::state::{DriftWm, output_state};

const CUBE_WARP_SRC: &str = include_str!("../shaders/cube_warp.glsl");

const CUBE_WARP_UNIFORMS: &[UniformName<'static>] = &[
    UniformName {
        name: std::borrow::Cow::Borrowed("u_quat"),
        type_: UniformType::_4f,
    },
    UniformName {
        name: std::borrow::Cow::Borrowed("u_cam"),
        type_: UniformType::_2f,
    },
    UniformName {
        name: std::borrow::Cow::Borrowed("u_dist"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: std::borrow::Cow::Borrowed("u_face"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: std::borrow::Cow::Borrowed("u_light"),
        type_: UniformType::_3f,
    },
];

/// Virtual camera for the warp: tan(half vertical FOV) and distance
/// from the cube center. At the endpoints the front face fills most of
/// the frame with a margin for the incoming side face to swing into.
const TAN_HALF_FOV: f32 = 0.5;
const CAMERA_DIST: f32 = 2.6;

fn compile_cube_warp_shader(renderer: &mut GlesRenderer) -> Option<GlesTexProgram> {
    match renderer.compile_custom_texture_shader(CUBE_WARP_SRC, CUBE_WARP_UNIFORMS) {
        Ok(shader) => Some(shader),
        Err(e) => {
            tracing::error!("Failed to compile cube warp shader: {e}");
            None
        }
    }
}

/// Snapshot the output's currently shown face into a GPU texture at an
/// adaptive scale bounded by `[faces.cube] texture_budget_mb` for the
/// pair. No CPU readback: the texture stays on the GPU for the warp.
fn snapshot_face(
    state: &mut DriftWm,
    renderer: &mut GlesRenderer,
    output: &Output,
) -> Option<(GlesTexture, i32, i32)> {
    use smithay::backend::allocator::Fourcc;
    use smithay::backend::renderer::{Bind, Offscreen};

    let logical = crate::state::output_logical_size(output);
    let (camera, zoom) = {
        let os = output_state(output);
        (os.camera, os.zoom)
    };
    if !(zoom.is_finite() && zoom > 0.0) || logical.w <= 0 || logical.h <= 0 {
        return None;
    }
    let output_scale = output.current_scale().fractional_scale();
    let mode_scale = state.effective_cube_mode().texture_scale();
    let budget = (state.config.faces.cube.texture_budget_mb as u64) * 1024 * 1024;

    let mut scale = output_scale * zoom * mode_scale;
    let (w, h) = loop {
        let w = ((logical.w as f64 * scale).round() as i32).max(1);
        let h = ((logical.h as f64 * scale).round() as i32).max(1);
        let bytes = w as u64 * h as u64 * 4 * 2;
        if bytes <= budget || scale <= output_scale * zoom * 0.1 {
            break (w, h);
        }
        scale *= 0.5;
    };

    let region_size = Size::<i32, Logical>::from((
        ((logical.w as f64 / zoom).ceil() as i32).max(1),
        ((logical.h as f64 / zoom).ceil() as i32).max(1),
    ));
    let region = driftwm::canvas::CanvasRect::new(CanvasLoc::rounded(camera), region_size);
    let capture_bg = CaptureBackground::prepare(state, renderer, region, true);
    let elements =
        compose_capture_elements(state, renderer, camera, scale, logical, &capture_bg, None);
    let refs: Vec<&OutputRenderElements> = elements.iter().collect();

    let buffer_size = Size::<i32, smithay::utils::Physical>::from((w, h));
    let mut texture = Offscreen::<GlesTexture>::create_buffer(
        renderer,
        Fourcc::Abgr8888,
        buffer_size
            .to_logical(1)
            .to_buffer(1, smithay::utils::Transform::Normal),
    )
    .ok()?;
    {
        let mut target = renderer.bind(&mut texture).ok()?;
        let mut tracker = OutputDamageTracker::new(
            buffer_size,
            Scale::from(scale),
            smithay::utils::Transform::Normal,
        );
        tracker
            .render_output(renderer, &mut target, 0, &refs, [0.0, 0.0, 0.0, 1.0])
            .ok()?;
    }
    Some((texture, w, h))
}

#[allow(clippy::too_many_arguments)]
fn warp_element(
    shader: GlesTexProgram,
    texture: GlesTexture,
    tex_w: i32,
    tex_h: i32,
    area: Rectangle<i32, Logical>,
    orientation: Orientation,
    aspect: f32,
    face: u8,
) -> OutputRenderElements {
    let [qw, qx, qy, qz] = orientation.0;
    let uniforms = vec![
        Uniform::new("u_quat", (qx as f32, qy as f32, qz as f32, qw as f32)),
        Uniform::new("u_cam", (aspect, TAN_HALF_FOV)),
        Uniform::new("u_dist", CAMERA_DIST),
        Uniform::new("u_face", face as f32),
        Uniform::new("u_light", (-0.45f32, 0.75f32, 0.55f32)),
    ];
    let elem = TileShaderElement::new(
        shader,
        texture,
        tex_w,
        tex_h,
        area,
        None,
        1.0,
        uniforms,
        Kind::Unspecified,
    );
    // Same inner type as WallpaperBg (see the note on the enum): reusing
    // the variant keeps the render_elements! From-impls unambiguous.
    OutputRenderElements::WallpaperBg(elem)
}

/// Drive a queued / in-flight cube transition for `output` one frame.
/// `Some(elements)` replaces the live frame wholesale; `None` means
/// render normally (no transition, just finished, or aborted).
pub fn cube_frame_elements(
    state: &mut DriftWm,
    renderer: &mut GlesRenderer,
    output: &Output,
) -> Option<Vec<OutputRenderElements>> {
    let out_name = output.name();

    // Consume a queued switch: snapshot outgoing, perform, snapshot
    // incoming — all inside this one frame, before anything draws.
    let pending = state
        .face_state
        .pending_cube
        .clone()
        .filter(|p| p.output == out_name);
    if let Some(pending) = pending {
        state.face_state.pending_cube = None;
        if state.is_output_visually_fullscreen(output) || state.session_lock.renders_lock_frame() {
            state.perform_face_switch(output, pending.to);
            return None;
        }
        let outgoing = snapshot_face(state, renderer, output);
        state.perform_face_switch(output, pending.to);
        let incoming = snapshot_face(state, renderer, output);
        let (Some((from_tex, w, h)), Some((to_tex, _, _))) = (outgoing, incoming) else {
            tracing::debug!("cube transition aborted: snapshot failed");
            return None;
        };
        let duration_ms = (state.config.faces.cube.duration_ms as f64
            * state.effective_power_profile().duration_factor())
        .round()
        .max(0.0) as u64;
        if duration_ms == 0 {
            return None;
        }
        state.face_state.cube_transition = Some(CubeTransition {
            output: out_name.clone(),
            from: pending.from,
            to: pending.to,
            started: state.start_time.elapsed(),
            duration: Duration::from_millis(duration_ms),
            from_tex,
            to_tex,
            tex_w: w,
            tex_h: h,
            progress_override: None,
        });
    }

    let transition = state.face_state.cube_transition.as_ref()?;
    if transition.output != out_name {
        return None;
    }
    let raw = transition.progress_override.unwrap_or_else(|| {
        transition_progress(
            transition.started,
            state.start_time.elapsed(),
            transition.duration,
        )
    });
    if raw >= 1.0 && transition.progress_override.is_none() {
        state.face_state.cube_transition = None;
        return None;
    }

    if state.render.cube_warp_shader.is_none() {
        state.render.cube_warp_shader = compile_cube_warp_shader(renderer);
    }
    let Some(shader) = state.render.cube_warp_shader.clone() else {
        state.face_state.cube_transition = None;
        return None;
    };

    let t = ease_in_out_cubic(raw.clamp(0.0, 1.0));
    let orientation =
        Orientation::facing(transition.from).slerp(Orientation::facing(transition.to), t);
    let logical = crate::state::output_logical_size(output);
    let area = Rectangle::new(Point::from((0, 0)), logical);
    let aspect = (logical.w as f32 / logical.h.max(1) as f32).max(0.1);
    let elements = vec![
        warp_element(
            shader.clone(),
            transition.from_tex.clone(),
            transition.tex_w,
            transition.tex_h,
            area,
            orientation,
            aspect,
            transition.from.0,
        ),
        warp_element(
            shader,
            transition.to_tex.clone(),
            transition.tex_w,
            transition.tex_h,
            area,
            orientation,
            aspect,
            transition.to.0,
        ),
    ];
    // Keep frames coming until the turn lands (or a gesture drives it).
    state.redraws_needed.insert(output.clone());
    Some(elements)
}
