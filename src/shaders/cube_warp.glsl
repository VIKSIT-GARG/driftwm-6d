//_DEFINES_
// Perspective cube warp for DriftWM-6D face transitions.
//
// Smithay's GLES API only exposes axis-aligned quads (fixed vertex
// shader), so the 3D projection happens here in the fragment shader:
// each screen pixel casts a ray through a virtual camera, intersects
// the unit cube, and samples the snapshot texture belonging to the hit
// face. Two fullscreen elements (outgoing + incoming snapshots) cover
// the cube between them; each discards pixels whose ray misses its face.
//
// Cube-local axes: +Z front (0), +X right (1), -Z back (2), -X left (3),
// +Y top (4), -Y bottom (5) — the FaceId numbering. u_quat rotates
// cube-local space into view space.
precision highp float;

uniform sampler2D tex;
uniform float alpha;
varying vec2 v_coords;

uniform vec4 u_quat;
uniform vec2 u_cam; // (aspect, tan(half_fov))
uniform float u_dist; // camera distance from cube center
uniform float u_face; // cube-local plane this element draws
uniform vec3 u_light; // normalized light direction, view space

vec3 qrot(vec4 q, vec3 v) {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

void main() {
    vec2 ndc = vec2(v_coords.x * 2.0 - 1.0, 1.0 - v_coords.y * 2.0);
    vec3 dir_view = normalize(vec3(ndc.x * u_cam.x * u_cam.y, ndc.y * u_cam.y, -1.0));
    vec4 qi = vec4(-u_quat.x, -u_quat.y, -u_quat.z, u_quat.w);
    vec3 origin = qrot(qi, vec3(0.0, 0.0, u_dist));
    vec3 dir = qrot(qi, dir_view);

    // Slab intersection with the unit cube [-1, 1]^3.
    vec3 inv = 1.0 / dir;
    vec3 ta = (-1.0 - origin) * inv;
    vec3 tb = (1.0 - origin) * inv;
    vec3 tmin_s = min(ta, tb);
    vec3 tmax_s = max(ta, tb);
    float tmin = max(max(tmin_s.x, tmin_s.y), tmin_s.z);
    float tmax = min(min(tmax_s.x, tmax_s.y), tmax_s.z);
    if (tmax < tmin || tmin < 0.0) {
        discard;
    }
    vec3 hit = origin + dir * tmin;

    // The entering face is the axis with the largest slab entry t; the
    // sign of travel on that axis says which side was entered.
    float face;
    vec3 nrm;
    vec2 tuv;
    if (tmin_s.x >= tmin_s.y && tmin_s.x >= tmin_s.z) {
        if (dir.x < 0.0) {
            face = 1.0;
            nrm = vec3(1.0, 0.0, 0.0);
            tuv = vec2(-hit.z, hit.y);
        } else {
            face = 3.0;
            nrm = vec3(-1.0, 0.0, 0.0);
            tuv = vec2(hit.z, hit.y);
        }
    } else if (tmin_s.y >= tmin_s.z) {
        if (dir.y < 0.0) {
            face = 4.0;
            nrm = vec3(0.0, 1.0, 0.0);
            tuv = vec2(hit.x, -hit.z);
        } else {
            face = 5.0;
            nrm = vec3(0.0, -1.0, 0.0);
            tuv = vec2(hit.x, hit.z);
        }
    } else {
        if (dir.z < 0.0) {
            face = 0.0;
            nrm = vec3(0.0, 0.0, 1.0);
            tuv = vec2(hit.x, hit.y);
        } else {
            face = 2.0;
            nrm = vec3(0.0, 0.0, -1.0);
            tuv = vec2(-hit.x, hit.y);
        }
    }
    if (abs(face - u_face) > 0.5) {
        discard;
    }

    vec2 uv = vec2(tuv.x * 0.5 + 0.5, 1.0 - (tuv.y * 0.5 + 0.5));
    vec3 n_view = normalize(qrot(u_quat, nrm));
    float diff = max(dot(n_view, normalize(u_light)), 0.0);
    float shade = 0.86 + 0.14 * diff;

    vec4 color = texture2D(tex, uv);
    gl_FragColor = vec4(color.rgb * shade, color.a) * alpha;
}
