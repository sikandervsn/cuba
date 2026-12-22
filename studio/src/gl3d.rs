//! GPU viewport: shaded faces with a real depth buffer, smooth normals inside each face and
//! crisp edge lines, drawn through egui's OpenGL paint callback.

use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::sync::{Arc, Mutex};

/// Geometry ready for the GPU. `tris`: x y z nx ny nz r g b per corner; `lines`: x y z r g b per end.
#[derive(Default)]
pub struct Geometry { pub gen: u64, pub tris: Vec<f32>, pub lines: Vec<f32> }

/// Camera for one frame (same model as the CPU `View`).
#[derive(Clone, Copy)]
pub struct Cam3 { pub eye: [f32; 3], pub r: [f32; 3], pub u: [f32; 3], pub f: [f32; 3], pub sx: f32, pub sy: f32, pub near: f32, pub far: f32, /// section: keep points with dot(p, n) <= w
    pub clip: [f32; 4], pub ortho: bool,
    /// Surface analysis: [mode, x, y, z] (0 shaded, 1 zebra, 2 draft vs pull direction xyz, 3 curvature)
    /// and its setting (draft: smallest angle in degrees; curvature: radius in mm shown red).
    pub ana: [f32; 4], pub ana_k: f32 }

struct Gpu { prog: glow::Program, vao: glow::VertexArray, vbo: glow::Buffer, lvao: glow::VertexArray, lvbo: glow::Buffer, gen: u64, ntri: i32, nline: i32 }

#[derive(Default, Clone)]
pub struct Renderer { gpu: Arc<Mutex<Option<Gpu>>> }

const VS: &str = r#"
in vec3 a_pos; in vec3 a_nrm; in vec3 a_col;
uniform vec3 u_eye; uniform vec3 u_r; uniform vec3 u_u; uniform vec3 u_f;
uniform vec4 u_proj; // sx sy near far
uniform float u_ortho;
out vec3 v_nrm; out vec3 v_col; out vec3 v_view; out vec3 v_pos;
void main() {
    vec3 d = a_pos - u_eye;
    float x = dot(d, u_r); float y = dot(d, u_u); float z = dot(d, u_f);
    float n = u_proj.z; float f = u_proj.w;
    if (u_ortho > 0.5) gl_Position = vec4(x * u_proj.x, y * u_proj.y, 2.0 * (z - n) / (f - n) - 1.0, 1.0);
    else gl_Position = vec4(x * u_proj.x, y * u_proj.y, z * (f + n) / (f - n) - 2.0 * f * n / (f - n), z);
    v_nrm = a_nrm; v_col = a_col; v_view = -d; v_pos = a_pos;
}"#;

const FS: &str = r#"
uniform float u_lit; uniform vec3 u_light; uniform vec4 u_clip; uniform vec4 u_ana; uniform float u_ana_k; uniform vec3 u_up;
in vec3 v_nrm; in vec3 v_col; in vec3 v_view; in vec3 v_pos;
out vec4 o_col;
void main() {
    if (dot(v_pos, u_clip.xyz) > u_clip.w) discard; // section view
    if (u_lit < 0.5) { o_col = vec4(v_col, 1.0); return; }
    vec3 base = v_col;
    if (!gl_FrontFacing && u_clip.w < 1e29) base = vec3(0.80, 0.30, 0.26); // inside of a cut part
    vec3 n = normalize(v_nrm); vec3 vd = normalize(v_view);
    if (dot(n, vd) < 0.0) n = -n;
    int mode = int(u_ana.x + 0.5);
    if (mode == 1) {
        // Zebra: stripes reflected off the surface; smooth stripes = tangent (G1), stripes that
        // line up and bend smoothly across a seam = curvature-continuous (G2).
        vec3 r = reflect(-vd, n);
        float a = asin(clamp(dot(r, u_up), -1.0, 1.0));
        float sv = sin(a * 24.0); // 12 black and 12 white stripes over 180°
        float w = max(fwidth(sv), 1e-4);
        float t = smoothstep(-w, w, sv);
        vec3 zc = mix(vec3(0.05), vec3(0.97), clamp(t, 0.0, 1.0));
        o_col = vec4(zc * (0.75 + 0.25 * max(dot(n, vd), 0.0)), 1.0); return;
    }
    if (mode == 2) {
        // Draft: green = releases from the mould along the pull, red = against it,
        // yellow = steeper than the smallest draft angle (would drag).
        vec3 on = normalize(v_nrm);
        float d = dot(on, normalize(u_ana.yzw));
        float lim = sin(radians(u_ana_k));
        vec3 dc = d >= lim ? vec3(0.18, 0.72, 0.30) : (d <= -lim ? vec3(0.86, 0.22, 0.20) : vec3(0.95, 0.80, 0.15));
        base = dc;
    }
    if (mode == 3) {
        // Curvature map from how fast the normal turns per mm on screen: blue flat, red tight.
        float k = length(fwidth(n)) / max(length(fwidth(v_pos)), 1e-6);
        float t = clamp(k * u_ana_k, 0.0, 1.0);
        base = t < 0.5 ? mix(vec3(0.15, 0.35, 0.85), vec3(0.20, 0.80, 0.35), t * 2.0) : mix(vec3(0.20, 0.80, 0.35), vec3(0.90, 0.20, 0.15), t * 2.0 - 1.0);
    }
    float key = max(dot(n, u_light), 0.0);
    float head = max(dot(n, vd), 0.0);
    float spec = pow(max(dot(n, normalize(u_light + vd)), 0.0), 48.0);
    vec3 c = base * (0.30 + 0.45 * key + 0.35 * head) + vec3(0.16) * spec;
    o_col = vec4(min(c, vec3(1.0)), 1.0);
}"#;

unsafe fn build(gl: &glow::Context) -> Result<Gpu, String> {
    let ver = egui_glow::ShaderVersion::get(gl);
    let head = format!("{}\n{}", ver.version_declaration(), if ver.is_embedded() { "precision highp float;" } else { "" });
    let prog = gl.create_program()?;
    let mut shaders = Vec::new();
    for (kind, src) in [(glow::VERTEX_SHADER, VS), (glow::FRAGMENT_SHADER, FS)] {
        let s = gl.create_shader(kind)?;
        gl.shader_source(s, &format!("{head}\n{src}"));
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) { return Err(gl.get_shader_info_log(s)); }
        gl.attach_shader(prog, s);
        shaders.push(s);
    }
    gl.link_program(prog);
    if !gl.get_program_link_status(prog) { return Err(gl.get_program_info_log(prog)); }
    for s in shaders { gl.detach_shader(prog, s); gl.delete_shader(s); }
    let mk = |stride: i32, attrs: &[(&str, i32, i32)]| -> Result<(glow::VertexArray, glow::Buffer), String> {
        let vao = gl.create_vertex_array()?;
        let vbo = gl.create_buffer()?;
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        for &(name, size, off) in attrs {
            if let Some(loc) = gl.get_attrib_location(prog, name) {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, size, glow::FLOAT, false, stride * 4, off * 4);
            }
        }
        gl.bind_vertex_array(None);
        Ok((vao, vbo))
    };
    let (vao, vbo) = mk(9, &[("a_pos", 3, 0), ("a_nrm", 3, 3), ("a_col", 3, 6)])?;
    let (lvao, lvbo) = mk(6, &[("a_pos", 3, 0), ("a_col", 3, 3)])?;
    Ok(Gpu { prog, vao, vbo, lvao, lvbo, gen: u64::MAX, ntri: 0, nline: 0 })
}

impl Renderer {
    /// A paint callback that draws `geo` seen through `cam` into `rect`.
    pub fn callback(&self, rect: eframe::egui::Rect, geo: Arc<Geometry>, cam: Cam3, light: [f32; 3]) -> eframe::egui::PaintCallback {
        let gpu = self.gpu.clone();
        eframe::egui::PaintCallback {
            rect,
            callback: Arc::new(egui_glow::CallbackFn::new(move |_info, painter| unsafe {
                let gl = painter.gl();
                let mut slot = gpu.lock().unwrap_or_else(|e| e.into_inner());
                if slot.is_none() {
                    match build(gl) { Ok(g) => *slot = Some(g), Err(e) => { eprintln!("cuba: 3D view shader: {e}"); return; } }
                }
                let g = slot.as_mut().unwrap();
                if g.gen != geo.gen {
                    let bytes = |v: &[f32]| std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 4).to_vec();
                    gl.bind_buffer(glow::ARRAY_BUFFER, Some(g.vbo));
                    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes(&geo.tris), glow::STATIC_DRAW);
                    gl.bind_buffer(glow::ARRAY_BUFFER, Some(g.lvbo));
                    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes(&geo.lines), glow::STATIC_DRAW);
                    g.ntri = (geo.tris.len() / 9) as i32;
                    g.nline = (geo.lines.len() / 6) as i32;
                    g.gen = geo.gen;
                }
                gl.use_program(Some(g.prog));
                let u = |n: &str| gl.get_uniform_location(g.prog, n);
                gl.uniform_3_f32_slice(u("u_eye").as_ref(), &cam.eye);
                gl.uniform_3_f32_slice(u("u_r").as_ref(), &cam.r);
                gl.uniform_3_f32_slice(u("u_u").as_ref(), &cam.u);
                gl.uniform_3_f32_slice(u("u_f").as_ref(), &cam.f);
                gl.uniform_4_f32(u("u_proj").as_ref(), cam.sx, cam.sy, cam.near, cam.far);
                gl.uniform_1_f32(u("u_ortho").as_ref(), if cam.ortho { 1.0 } else { 0.0 });
                gl.uniform_3_f32_slice(u("u_light").as_ref(), &light);
                gl.uniform_4_f32_slice(u("u_clip").as_ref(), &cam.clip);
                gl.uniform_4_f32_slice(u("u_ana").as_ref(), &cam.ana);
                gl.uniform_1_f32(u("u_ana_k").as_ref(), cam.ana_k);
                gl.uniform_3_f32_slice(u("u_up").as_ref(), &cam.u);
                gl.enable(glow::DEPTH_TEST);
                gl.depth_func(glow::LEQUAL);
                gl.depth_mask(true);
                gl.clear_depth_f32(1.0);
                gl.clear(glow::DEPTH_BUFFER_BIT);
                gl.disable(glow::CULL_FACE);
                gl.disable(glow::BLEND);
                // Faces pushed back a little so edges on them always win the depth test.
                gl.enable(glow::POLYGON_OFFSET_FILL);
                gl.polygon_offset(1.0, 1.0);
                gl.uniform_1_f32(u("u_lit").as_ref(), 1.0);
                gl.bind_vertex_array(Some(g.vao));
                if cam.clip[3] < 1e29 {
                    // Section: where two parts touch, the inside of the cut part wins over the face it touches.
                    gl.enable(glow::CULL_FACE);
                    gl.cull_face(glow::FRONT);
                    gl.draw_arrays(glow::TRIANGLES, 0, g.ntri);
                    gl.cull_face(glow::BACK);
                    gl.polygon_offset(2.0, 4.0);
                }
                gl.draw_arrays(glow::TRIANGLES, 0, g.ntri);
                gl.disable(glow::CULL_FACE);
                gl.disable(glow::POLYGON_OFFSET_FILL);
                gl.uniform_1_f32(u("u_lit").as_ref(), 0.0);
                gl.bind_vertex_array(Some(g.lvao));
                gl.draw_arrays(glow::LINES, 0, g.nline);
                gl.bind_vertex_array(None);
                gl.disable(glow::DEPTH_TEST);
                gl.enable(glow::BLEND);
            })),
        }
    }
}

/// Corner normals: each corner averages the triangles around its vertex that face within ~35°
/// of its own triangle, so curved faces shade smoothly and sharp edges stay sharp.
pub fn corner_normals(pos: &[[f32; 3]], tris: &[[u32; 3]]) -> Vec<[f32; 3]> {
    let tn: Vec<[f32; 3]> = tris.iter().map(|t| {
        let [a, b, c] = t.map(|i| pos[i as usize]);
        cross(sub(b, a), sub(c, a)) // area-weighted
    }).collect();
    let mut around: Vec<Vec<u32>> = vec![Vec::new(); pos.len()];
    for (ti, t) in tris.iter().enumerate() { for &v in t { around[v as usize].push(ti as u32); } }
    let mut out = Vec::with_capacity(tris.len() * 3);
    for (ti, t) in tris.iter().enumerate() {
        let me = norm(tn[ti]);
        for &v in t {
            let mut s = [0.0f32; 3];
            for &o in &around[v as usize] {
                let n = tn[o as usize];
                if dot(norm(n), me) > 0.82 { for k in 0..3 { s[k] += n[k]; } }
            }
            let l = dot(s, s).sqrt();
            out.push(if l > 1e-12 { [s[0] / l, s[1] / l, s[2] / l] } else { me });
        }
    }
    out
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn norm(a: [f32; 3]) -> [f32; 3] { let l = dot(a, a).sqrt(); if l > 1e-20 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0, 0.0, 1.0] } }
