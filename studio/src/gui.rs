//! The window: egui on OpenGL (glow). The model is CPU-projected and flat-shaded, with a small
//! software depth buffer for hidden edges and picking, so it runs on weak integrated GPUs.

use crate::model::{plane_of, Axis, Command, Doc, Feature, Op, PlaneSel, Shape2, MATERIALS};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use serde_json::{json, Value};

pub fn run(open: Option<String>) -> Result<(), String> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_min_inner_size([800.0, 500.0]).with_title("Cuba Studio"),
        ..Default::default()
    };
    eframe::run_native("Cuba Studio", opts, Box::new(move |cc| {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let mut app = App::new();
        if let Some(p) = open { app.exec(Command::Load { path: p }); app.fit(); }
        Ok(Box::new(app))
    })).map_err(|e| e.to_string())
}

#[derive(PartialEq, Clone, Copy)]
enum Tool { Select, Rect, Circle, Polygon, Slot, PickEdges(bool), PickFaces, Hole }

#[derive(PartialEq, Clone, Copy)]
enum Tab { Design, Simulate }

struct Cam { yaw: f32, pitch: f32, dist: f32, target: [f32; 3] }

struct Sim { analysis: usize, fix: usize, load: usize, force: [f64; 3], watts: f64, res: u32 }

struct App {
    doc: Doc,
    tab: Tab,
    tool: Tool,
    cam: Cam,
    sk_plane: PlaneSel,
    sk_off: f64,
    sk_shapes: Vec<Shape2>,
    poly_n: u32,
    drag: Option<([f64; 2], [f64; 2])>,
    picked: Vec<[f64; 3]>,
    selected: Option<usize>,
    hole_d: f64,
    error: String,
    sim: Sim,
    sim_tex: Option<egui::TextureHandle>,
    beginner: bool,
}

const REGIONS: [&str; 6] = ["xmin", "xmax", "ymin", "ymax", "zmin", "zmax"];

type V3 = [f32; 3];
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn norm(a: V3) -> V3 { let l = dot(a, a).sqrt().max(1e-12); [a[0] / l, a[1] / l, a[2] / l] }
fn f3(a: [f64; 3]) -> V3 { [a[0] as f32, a[1] as f32, a[2] as f32] }

struct View { eye: V3, r: V3, u: V3, f: V3, focal: f32, c: Pos2 }

impl View {
    fn new(cam: &Cam, rect: Rect) -> View {
        let (cp, sp) = (cam.pitch.cos(), cam.pitch.sin());
        let eye = [cam.target[0] + cam.dist * cp * cam.yaw.cos(), cam.target[1] + cam.dist * cp * cam.yaw.sin(), cam.target[2] + cam.dist * sp];
        let f = norm(sub(cam.target, eye));
        let up = if cp.abs() < 1e-3 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
        let r = norm(cross(f, up));
        View { eye, r, u: cross(r, f), f, focal: rect.height() / (2.0 * 0.4f32.tan()), c: rect.center() }
    }
    fn project(&self, p: V3) -> Option<(Pos2, f32)> {
        let d = sub(p, self.eye);
        let z = dot(d, self.f);
        (z > 1e-3).then(|| (Pos2::new(self.c.x + dot(d, self.r) / z * self.focal, self.c.y - dot(d, self.u) / z * self.focal), z))
    }
    fn ray(&self, s: Pos2) -> V3 {
        let (sx, sy) = ((s.x - self.c.x) / self.focal, (s.y - self.c.y) / self.focal);
        norm([self.f[0] + self.r[0] * sx - self.u[0] * sy, self.f[1] + self.r[1] * sx - self.u[1] * sy, self.f[2] + self.r[2] * sx - self.u[2] * sy])
    }
    /// Pixel → sketch-plane coordinates.
    fn on_plane(&self, s: Pos2, pl: PlaneSel, off: f64) -> Option<[f64; 2]> {
        let p = plane_of(pl, off);
        let (o, x, y) = ([p.origin.x as f32, p.origin.y as f32, p.origin.z as f32], [p.x.x as f32, p.x.y as f32, p.x.z as f32], [p.y.x as f32, p.y.y as f32, p.y.z as f32]);
        let n = cross(x, y);
        let d = self.ray(s);
        let dn = dot(d, n);
        if dn.abs() < 1e-6 { return None; }
        let t = dot(sub(o, self.eye), n) / dn;
        if t <= 0.0 { return None; }
        let h = sub([self.eye[0] + d[0] * t, self.eye[1] + d[1] * t, self.eye[2] + d[2] * t], o);
        Some([dot(h, x) as f64, dot(h, y) as f64])
    }
}

fn to3(pl: PlaneSel, off: f64, q: [f64; 2]) -> V3 {
    let p = plane_of(pl, off);
    [(p.origin.x + p.x.x * q[0] + p.y.x * q[1]) as f32, (p.origin.y + p.x.y * q[0] + p.y.y * q[1]) as f32, (p.origin.z + p.x.z * q[0] + p.y.z * q[1]) as f32]
}

fn snap(q: [f64; 2]) -> [f64; 2] { [q[0].round(), q[1].round()] }

/// Low-resolution depth buffer for hidden edges and picking.
struct ZBuf { w: usize, h: usize, s: f32, o: Pos2, z: Vec<f32>, id: Vec<u32> }

impl ZBuf {
    fn new(rect: Rect, s: f32) -> ZBuf {
        let (w, h) = ((rect.width() / s) as usize + 1, (rect.height() / s) as usize + 1);
        ZBuf { w, h, s, o: rect.min, z: vec![f32::MAX; w * h], id: vec![u32::MAX; w * h] }
    }
    fn tri(&mut self, p: [(Pos2, f32); 3], id: u32) {
        let q: Vec<(f32, f32)> = p.iter().map(|(a, _)| ((a.x - self.o.x) / self.s, (a.y - self.o.y) / self.s)).collect();
        let (x0, x1) = (q.iter().map(|a| a.0).fold(f32::MAX, f32::min).max(0.0) as usize, q.iter().map(|a| a.0).fold(f32::MIN, f32::max).min(self.w as f32 - 1.0).max(0.0) as usize);
        let (y0, y1) = (q.iter().map(|a| a.1).fold(f32::MAX, f32::min).max(0.0) as usize, q.iter().map(|a| a.1).fold(f32::MIN, f32::max).min(self.h as f32 - 1.0).max(0.0) as usize);
        let area = (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * (q[1].1 - q[0].1);
        if area.abs() < 1e-9 { return; }
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((q[1].0 - px) * (q[2].1 - py) - (q[2].0 - px) * (q[1].1 - py)) / area;
                let w1 = ((q[2].0 - px) * (q[0].1 - py) - (q[0].0 - px) * (q[2].1 - py)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -0.01 || w1 < -0.01 || w2 < -0.01 { continue; }
                let z = w0 * p[0].1 + w1 * p[1].1 + w2 * p[2].1;
                let k = y * self.w + x;
                if z < self.z[k] { self.z[k] = z; self.id[k] = id; }
            }
        }
    }
    fn at(&self, p: Pos2) -> Option<usize> {
        let (x, y) = ((p.x - self.o.x) / self.s, (p.y - self.o.y) / self.s);
        (x >= 0.0 && y >= 0.0 && (x as usize) < self.w && (y as usize) < self.h).then(|| y as usize * self.w + x as usize)
    }
    fn visible(&self, p: Pos2, z: f32) -> bool {
        let Some(k) = self.at(p) else { return true };
        let mut best = self.z[k];
        for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
            let (x, y) = (k % self.w, k / self.w);
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            if nx >= 0 && ny >= 0 && (nx as usize) < self.w && (ny as usize) < self.h { best = best.max(self.z[ny as usize * self.w + nx as usize]); }
        }
        z <= best * 1.002 + 0.05
    }
}

fn num(ui: &mut egui::Ui, label: &str, v: &mut f64) -> bool {
    ui.horizontal(|ui| { ui.label(label); ui.add(egui::DragValue::new(v).speed(0.5).max_decimals(3)).changed() }).inner
}
fn vec3(ui: &mut egui::Ui, label: &str, v: &mut [f64; 3]) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        let mut c = false;
        for x in v.iter_mut() { c |= ui.add(egui::DragValue::new(x).speed(0.5).max_decimals(3)).changed(); }
        c
    }).inner
}
fn op_ui(ui: &mut egui::Ui, op: &mut Op) -> bool {
    let before = *op;
    ui.horizontal(|ui| { for (o, n) in [(Op::Join, "Join"), (Op::Cut, "Cut"), (Op::Intersect, "Intersect")] { ui.selectable_value(op, o, n); } });
    before != *op
}
fn axis_ui(ui: &mut egui::Ui, a: &mut Axis) -> bool {
    let before = *a;
    ui.horizontal(|ui| { ui.label("Axis"); for (o, n) in [(Axis::X, "X"), (Axis::Y, "Y"), (Axis::Z, "Z")] { ui.selectable_value(a, o, n); } });
    before != *a
}
fn plane_ui(ui: &mut egui::Ui, p: &mut PlaneSel) -> bool {
    let before = *p;
    ui.horizontal(|ui| { ui.label("Plane"); for (o, n) in [(PlaneSel::XY, "XY"), (PlaneSel::XZ, "XZ"), (PlaneSel::YZ, "YZ")] { ui.selectable_value(p, o, n); } });
    before != *p
}

fn shape_ui(ui: &mut egui::Ui, s: &mut Shape2) -> bool {
    match s {
        Shape2::Rect { x0, y0, x1, y1 } => { let mut a = [*x0, *y0, 0.0]; let mut b = [*x1, *y1, 0.0]; let c = ui.label("Rectangle").clicked() | vec3(ui, "from", &mut a) | vec3(ui, "to", &mut b); *x0 = a[0]; *y0 = a[1]; *x1 = b[0]; *y1 = b[1]; c }
        Shape2::Circle { cx, cy, r } => { ui.label("Circle"); num(ui, "cx", cx) | num(ui, "cy", cy) | num(ui, "radius", r) }
        Shape2::Polygon { cx, cy, r, n } => { ui.label("Polygon"); let mut k = *n as f64; let c = num(ui, "cx", cx) | num(ui, "cy", cy) | num(ui, "radius", r) | num(ui, "sides", &mut k); *n = k.clamp(3.0, 64.0) as u32; c }
        Shape2::Slot { x0, y0, x1, y1, r } => { ui.label("Slot"); num(ui, "x0", x0) | num(ui, "y0", y0) | num(ui, "x1", x1) | num(ui, "y1", y1) | num(ui, "radius", r) }
    }
}

fn feature_ui(ui: &mut egui::Ui, f: &mut Feature) -> bool {
    match f {
        Feature::Sketch { plane, offset, shapes } => {
            let mut c = plane_ui(ui, plane) | num(ui, "Offset", offset);
            let mut del = None;
            for (i, s) in shapes.iter_mut().enumerate() {
                ui.separator();
                c |= shape_ui(ui, s);
                if ui.small_button("Remove shape").clicked() { del = Some(i); }
            }
            if let Some(i) = del { if shapes.len() > 1 { shapes.remove(i); c = true; } }
            c
        }
        Feature::Extrude { sketch, distance, symmetric, op } => {
            let mut k = *sketch as f64 + 1.0;
            let c = num(ui, "Sketch #", &mut k) | num(ui, "Distance", distance) | ui.checkbox(symmetric, "Symmetric").changed() | op_ui(ui, op);
            *sketch = (k.max(1.0) as usize) - 1;
            c
        }
        Feature::Revolve { sketch, axis_x, angle_deg, op } => {
            let mut k = *sketch as f64 + 1.0;
            let c = num(ui, "Sketch #", &mut k) | ui.checkbox(axis_x, "Around sketch X axis (else Y)").changed() | num(ui, "Angle °", angle_deg) | op_ui(ui, op);
            *sketch = (k.max(1.0) as usize) - 1;
            c
        }
        Feature::Box { corner, size, op } => vec3(ui, "Corner", corner) | vec3(ui, "Size", size) | op_ui(ui, op),
        Feature::Cylinder { base, axis, radius, height, op } => vec3(ui, "Base", base) | axis_ui(ui, axis) | num(ui, "Radius", radius) | num(ui, "Height", height) | op_ui(ui, op),
        Feature::Sphere { center, radius, op } => vec3(ui, "Center", center) | num(ui, "Radius", radius) | op_ui(ui, op),
        Feature::Torus { center, major, minor, op } => vec3(ui, "Center", center) | num(ui, "Major R", major) | num(ui, "Minor r", minor) | op_ui(ui, op),
        Feature::Hole { at, axis, diameter, depth } => vec3(ui, "Top point", at) | axis_ui(ui, axis) | num(ui, "Diameter", diameter) | num(ui, "Depth", depth),
        Feature::Fillet { radius, edges } => { ui.label(format!("{} edges (0 = all)", edges.len())); num(ui, "Radius", radius) }
        Feature::Chamfer { distance, edges } => { ui.label(format!("{} edges (0 = all)", edges.len())); num(ui, "Distance", distance) }
        Feature::Shell { thickness, open } => { ui.label(format!("{} open faces", open.len())); num(ui, "Thickness", thickness) }
        Feature::Pattern { count, step } => { let mut k = *count as f64; let c = num(ui, "Count", &mut k) | vec3(ui, "Step", step); *count = k.clamp(1.0, 100.0) as u32; c }
        Feature::CircularPattern { count, axis, angle_deg } => { let mut k = *count as f64; let c = num(ui, "Count", &mut k) | axis_ui(ui, axis) | num(ui, "Angle °", angle_deg); *count = k.clamp(1.0, 360.0) as u32; c }
        Feature::Mirror { plane } => plane_ui(ui, plane),
    }
}

/// Decode the simulator's PNG (zlib stored blocks, RGB, filter 0).
fn decode_png(path: &str) -> Option<([usize; 2], Vec<u8>)> {
    let d = std::fs::read(path).ok()?;
    let (mut i, mut w, mut h, mut z) = (8usize, 0usize, 0usize, Vec::new());
    while i + 8 <= d.len() {
        let len = u32::from_be_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize;
        let ty = d.get(i + 4..i + 8)?;
        let body = d.get(i + 8..i + 8 + len)?;
        if ty == b"IHDR" { w = u32::from_be_bytes(body.get(0..4)?.try_into().ok()?) as usize; h = u32::from_be_bytes(body.get(4..8)?.try_into().ok()?) as usize; }
        if ty == b"IDAT" { z.extend_from_slice(body); }
        i += 12 + len;
    }
    let (mut p, mut raw) = (2usize, Vec::new());
    loop {
        let last = *z.get(p)? & 1;
        let l = u16::from_le_bytes(z.get(p + 1..p + 3)?.try_into().ok()?) as usize;
        raw.extend_from_slice(z.get(p + 5..p + 5 + l)?);
        p += 5 + l;
        if last == 1 { break; }
    }
    let mut rgb = Vec::with_capacity(w * h * 3);
    for y in 0..h { rgb.extend_from_slice(raw.get(y * (1 + 3 * w) + 1..(y + 1) * (1 + 3 * w))?); }
    Some(([w, h], rgb))
}

impl App {
    fn new() -> App {
        let mut doc = Doc::new();
        doc.rebuild();
        App {
            doc, tab: Tab::Design, tool: Tool::Select, cam: Cam { yaw: -0.9, pitch: 0.55, dist: 220.0, target: [0.0; 3] },
            sk_plane: PlaneSel::XY, sk_off: 0.0, sk_shapes: vec![], poly_n: 6, drag: None, picked: vec![], selected: None, hole_d: 6.0,
            error: String::new(), sim: Sim { analysis: 0, fix: 0, load: 1, force: [0.0, 0.0, -100.0], watts: 10.0, res: 40 }, sim_tex: None, beginner: true,
        }
    }

    fn exec(&mut self, c: Command) {
        self.error = match self.doc.run(c) { Ok(_) => String::new(), Err(e) => e };
    }

    fn add(&mut self, f: Feature) {
        self.exec(Command::Add { feature: f });
        self.selected = Some(self.doc.items.len().saturating_sub(1));
    }

    fn last_sketch(&self) -> Option<usize> { self.doc.items.iter().rposition(|it| matches!(it.f, Feature::Sketch { .. })) }

    fn sketching(&self) -> bool { matches!(self.tool, Tool::Rect | Tool::Circle | Tool::Polygon | Tool::Slot) }

    fn finish_sketch(&mut self) {
        if !self.sk_shapes.is_empty() {
            let shapes = std::mem::take(&mut self.sk_shapes);
            self.add(Feature::Sketch { plane: self.sk_plane, offset: self.sk_off, shapes });
        }
        self.tool = Tool::Select;
    }

    fn fit(&mut self) {
        let [lo, hi] = self.doc.bbox;
        let d = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt() as f32;
        if d > 1e-6 {
            self.cam.target = [((lo[0] + hi[0]) / 2.0) as f32, ((lo[1] + hi[1]) / 2.0) as f32, ((lo[2] + hi[2]) / 2.0) as f32];
            self.cam.dist = d * 1.6;
        }
    }

    fn file_dialog(&mut self, save: bool, ext: &str, desc: &str) -> Option<String> {
        let d = rfd::FileDialog::new().add_filter(desc, &[ext]);
        let p = if save { d.set_file_name(format!("part.{ext}")).save_file() } else { d.pick_file() };
        p.map(|p| p.to_string_lossy().into_owned())
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("◆ Cuba").strong().size(18.0).color(Color32::from_rgb(90, 170, 255)));
            ui.separator();
            if ui.button("New").clicked() { self.exec(Command::New); self.selected = None; }
            if ui.button("Open").clicked() { if let Some(p) = self.file_dialog(false, "cuba", "Cuba design") { self.exec(Command::Load { path: p }); self.fit(); } }
            if ui.button("Save").clicked() { if let Some(p) = self.file_dialog(true, "cuba", "Cuba design") { self.exec(Command::Save { path: p }); } }
            ui.menu_button("Export", |ui| {
                if ui.button("STL (3D printing)").clicked() { if let Some(p) = self.file_dialog(true, "stl", "STL") { self.exec(Command::ExportStl { path: p }); } ui.close(); }
                if ui.button("STEP (other CAD)").clicked() { if let Some(p) = self.file_dialog(true, "step", "STEP") { self.exec(Command::ExportStep { path: p }); } ui.close(); }
            });
            ui.separator();
            if ui.button("↶ Undo").clicked() { self.exec(Command::Undo); }
            if ui.button("↷ Redo").clicked() { self.exec(Command::Redo); }
            ui.separator();
            ui.selectable_value(&mut self.tab, Tab::Design, RichText::new("Design").strong());
            ui.selectable_value(&mut self.tab, Tab::Simulate, RichText::new("Simulate").strong());
            ui.separator();
            let mut m = self.doc.material.clone();
            egui::ComboBox::from_id_salt("mat").selected_text(format!("Material: {m}")).show_ui(ui, |ui| { for n in MATERIALS { ui.selectable_value(&mut m, n.to_string(), n); } });
            if m != self.doc.material { self.exec(Command::Material { name: m }); }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.checkbox(&mut self.beginner, "Beginner hints"); });
        });
        if self.tab == Tab::Design { ui.separator(); self.ribbon(ui); }
    }

    fn ribbon(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("SKETCH").small().weak());
            let mut p = self.sk_plane;
            egui::ComboBox::from_id_salt("skp").width(50.0).selected_text(format!("{p:?}")).show_ui(ui, |ui| { for o in [PlaneSel::XY, PlaneSel::XZ, PlaneSel::YZ] { ui.selectable_value(&mut p, o, format!("{o:?}")); } });
            if p != self.sk_plane { self.sk_plane = p; self.sk_shapes.clear(); }
            ui.add(egui::DragValue::new(&mut self.sk_off).prefix("offset ").suffix(" mm").speed(0.5));
            for (t, n, h) in [(Tool::Rect, "▭ Rectangle", "Drag corner to corner"), (Tool::Circle, "◯ Circle", "Drag from centre"), (Tool::Polygon, "⬡ Polygon", "Drag from centre"), (Tool::Slot, "⊂⊃ Slot", "Drag end to end")] {
                if ui.selectable_label(self.tool == t, n).on_hover_text(h).clicked() { self.tool = t; }
            }
            if self.tool == Tool::Polygon { let mut k = self.poly_n as f64; ui.add(egui::DragValue::new(&mut k).prefix("sides ").range(3.0..=64.0)); self.poly_n = k as u32; }
            if self.sketching() && ui.button(RichText::new("✔ Finish sketch").color(Color32::from_rgb(120, 220, 120))).clicked() { self.finish_sketch(); }
            ui.separator();
            ui.label(RichText::new("SOLID").small().weak());
            let ls = self.last_sketch();
            if ui.add_enabled(ls.is_some(), egui::Button::new("⬆ Extrude")).on_disabled_hover_text("Draw a sketch first").clicked() { self.finish_sketch(); if let Some(k) = self.last_sketch() { self.add(Feature::Extrude { sketch: k, distance: 10.0, symmetric: false, op: Op::Join }); } }
            if ui.add_enabled(ls.is_some(), egui::Button::new("⟳ Revolve")).on_hover_text("Revolves the last sketch about its Y axis").clicked() { self.finish_sketch(); if let Some(k) = self.last_sketch() { self.add(Feature::Revolve { sketch: k, axis_x: false, angle_deg: 360.0, op: Op::Join }); } }
            if ui.button("▣ Box").clicked() { self.add(Feature::Box { corner: [0.0; 3], size: [40.0, 30.0, 20.0], op: Op::Join }); }
            if ui.button("⛁ Cylinder").clicked() { self.add(Feature::Cylinder { base: [0.0; 3], axis: Axis::Z, radius: 10.0, height: 30.0, op: Op::Join }); }
            if ui.button("● Sphere").clicked() { self.add(Feature::Sphere { center: [0.0; 3], radius: 15.0, op: Op::Join }); }
            if ui.button("◎ Torus").clicked() { self.add(Feature::Torus { center: [0.0; 3], major: 20.0, minor: 5.0, op: Op::Join }); }
            if ui.selectable_label(self.tool == Tool::Hole, "⊙ Hole").on_hover_text("Click a face to drill a hole").clicked() { self.tool = Tool::Hole; }
            if self.tool == Tool::Hole { ui.add(egui::DragValue::new(&mut self.hole_d).prefix("Ø ").suffix(" mm").speed(0.2)); }
            ui.separator();
            ui.label(RichText::new("MODIFY").small().weak());
            for (t, n) in [(Tool::PickEdges(true), "◜ Fillet"), (Tool::PickEdges(false), "◸ Chamfer"), (Tool::PickFaces, "☐ Shell")] {
                if ui.selectable_label(self.tool == t, n).on_hover_text("Click edges/faces, then Apply (none = all edges / closed shell)").clicked() { self.tool = t; self.picked.clear(); }
            }
            if matches!(self.tool, Tool::PickEdges(_) | Tool::PickFaces) && ui.button(RichText::new(format!("Apply ({})", self.picked.len())).color(Color32::from_rgb(120, 220, 120))).clicked() {
                let e = std::mem::take(&mut self.picked);
                let f = match self.tool { Tool::PickEdges(true) => Feature::Fillet { radius: 2.0, edges: e }, Tool::PickEdges(false) => Feature::Chamfer { distance: 1.5, edges: e }, _ => Feature::Shell { thickness: 2.0, open: e } };
                self.tool = Tool::Select;
                self.add(f);
            }
            if ui.button("⋯ Pattern").clicked() { self.add(Feature::Pattern { count: 3, step: [50.0, 0.0, 0.0] }); }
            if ui.button("✲ Circular").clicked() { self.add(Feature::CircularPattern { count: 6, axis: Axis::Z, angle_deg: 360.0 }); }
            if ui.button("⇋ Mirror").clicked() { self.add(Feature::Mirror { plane: PlaneSel::YZ }); }
        });
    }

    fn timeline(&mut self, ui: &mut egui::Ui) {
        ui.heading("Timeline");
        let mut act = None;
        egui::ScrollArea::vertical().id_salt("tl").max_height(ui.available_height() * 0.45).show(ui, |ui| {
            for (i, it) in self.doc.items.iter().enumerate() {
                let failed = self.doc.fail.as_ref().is_some_and(|f| f.0 == i);
                ui.horizontal(|ui| {
                    let mut txt = RichText::new(format!("{}. {}", i + 1, it.f.name()));
                    if it.off { txt = txt.weak().strikethrough(); }
                    if failed { txt = txt.color(Color32::from_rgb(240, 90, 70)); }
                    if ui.selectable_label(self.selected == Some(i), txt).clicked() { self.selected = Some(i); }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("🗑").on_hover_text("Delete").clicked() { act = Some(Command::Delete { index: i }); }
                        if ui.small_button(if it.off { "○" } else { "●" }).on_hover_text("Suppress / enable").clicked() { act = Some(Command::Suppress { index: i, off: !it.off }); }
                    });
                });
            }
            if self.doc.items.is_empty() { ui.weak("Empty. Start with a sketch or a Box."); }
        });
        if let Some(c) = act { if matches!(c, Command::Delete { .. }) { self.selected = None; } self.exec(c); }
        ui.separator();
        if let Some(i) = self.selected.filter(|&i| i < self.doc.items.len()) {
            ui.heading(format!("{}. {}", i + 1, self.doc.items[i].f.name()));
            let mut f = self.doc.items[i].f.clone();
            let changed = egui::ScrollArea::vertical().id_salt("props").show(ui, |ui| feature_ui(ui, &mut f)).inner;
            if changed { self.exec(Command::Edit { index: i, feature: f }); }
            if let Some((k, e)) = &self.doc.fail { if *k == i { ui.colored_label(Color32::from_rgb(240, 90, 70), e); } }
        } else if self.beginner {
            ui.weak("Tip: pick a sketch tool, drag on the grid, then press Extrude. Click any timeline step to change its numbers. Everything stays editable.");
        }
    }

    fn sim_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Simulate");
        let s = &mut self.sim;
        egui::ComboBox::from_label("Analysis").selected_text(["Stress (static)", "Heat (thermal)", "Vibration (modal)"][s.analysis]).show_ui(ui, |ui| {
            for (i, n) in ["Stress (static)", "Heat (thermal)", "Vibration (modal)"].iter().enumerate() { ui.selectable_value(&mut s.analysis, i, *n); }
        });
        egui::ComboBox::from_label("Fixed side").selected_text(REGIONS[s.fix]).show_ui(ui, |ui| { for (i, n) in REGIONS.iter().enumerate() { ui.selectable_value(&mut s.fix, i, *n); } });
        if s.analysis != 2 { egui::ComboBox::from_label(if s.analysis == 0 { "Load side" } else { "Heated side" }).selected_text(REGIONS[s.load]).show_ui(ui, |ui| { for (i, n) in REGIONS.iter().enumerate() { ui.selectable_value(&mut s.load, i, *n); } }); }
        if s.analysis == 0 { vec3(ui, "Force N", &mut s.force); }
        if s.analysis == 1 { num(ui, "Heat W", &mut s.watts); }
        ui.add(egui::Slider::new(&mut s.res, 16..=96).text("detail"));
        if self.beginner { ui.weak("Fixed side is held still (bolted). Lower detail runs faster."); }
        if ui.button(RichText::new("▶ Run simulation").strong()).clicked() {
            let (fix, load) = (REGIONS[s.fix], REGIONS[s.load]);
            let spec = match s.analysis {
                0 => json!({"analysis": "static", "fix": [fix], "loads": [{"region": load, "force": s.force}], "resolution": s.res}),
                1 => json!({"analysis": "thermal", "temps": [{"region": fix, "t": 20.0}], "heat": [{"region": load, "watts": s.watts}], "resolution": s.res}),
                _ => json!({"analysis": "modal", "fix": [fix], "modes": 4, "resolution": s.res}),
            };
            self.exec(Command::Simulate { spec });
            self.sim_tex = self.doc.sim_png.as_deref().and_then(decode_png).map(|(sz, rgb)| ui.ctx().load_texture("sim", egui::ColorImage::from_rgb(sz, &rgb), Default::default()));
        }
        ui.separator();
        if let Some(Value::Object(m)) = &self.doc.sim {
            let pick = ["max_von_mises_away_from_supports_MPa", "safety_factor_away_from_supports", "max_displacement_mm", "max_temperature_C", "max_temp_C", "frequencies_Hz", "mass_kg", "time_ms"];
            egui::Grid::new("res").striped(true).show(ui, |ui| {
                for k in pick { if let Some(v) = m.get(k) { ui.label(k.replace('_', " ")); ui.label(RichText::new(v.to_string()).strong()); ui.end_row(); } }
            });
            if let Some(sf) = m.get("safety_factor_away_from_supports").and_then(Value::as_f64) {
                let (t, c) = if sf >= 2.0 { ("Safe ✔", Color32::from_rgb(110, 210, 110)) } else if sf >= 1.0 { ("Marginal ⚠", Color32::from_rgb(240, 190, 60)) } else { ("Will yield ✖", Color32::from_rgb(240, 90, 70)) };
                ui.label(RichText::new(t).size(18.0).color(c));
            }
            ui.collapsing("All results", |ui| { ui.monospace(serde_json::to_string_pretty(&self.doc.sim).unwrap_or_default()); });
        }
    }

    fn viewport(&mut self, ui: &mut egui::Ui) {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, Color32::from_rgb(30, 34, 42));

        if self.tab == Tab::Simulate {
            if let Some(t) = &self.sim_tex {
                let sz = t.size_vec2();
                let k = (rect.width() / sz.x).min(rect.height() / sz.y).min(2.0);
                let r = Rect::from_center_size(rect.center(), sz * k);
                p.image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                return;
            }
        }

        // Camera.
        let pick_tool = !matches!(self.tool, Tool::Select);
        let orbit = resp.dragged_by(egui::PointerButton::Secondary) || (!pick_tool && resp.dragged_by(egui::PointerButton::Primary));
        if orbit { let d = resp.drag_delta(); self.cam.yaw -= d.x * 0.008; self.cam.pitch = (self.cam.pitch + d.y * 0.008).clamp(-1.55, 1.55); }
        if resp.dragged_by(egui::PointerButton::Middle) {
            let v = View::new(&self.cam, rect);
            let d = resp.drag_delta() * (self.cam.dist / v.focal);
            for k in 0..3 { self.cam.target[k] += -v.r[k] * d.x + v.u[k] * d.y; }
        }
        if resp.hovered() { let s = ui.input(|i| i.smooth_scroll_delta.y); self.cam.dist = (self.cam.dist * (1.0 - s * 0.0015)).clamp(2.0, 20000.0); }
        if resp.double_clicked() && !self.sketching() { self.fit(); }
        let v = View::new(&self.cam, rect);
        let hover = resp.hover_pos();

        // Grid on the sketch plane.
        let (gp, go) = if self.sketching() { (self.sk_plane, self.sk_off) } else { (PlaneSel::XY, 0.0) };
        let step = 10f64.powf((self.cam.dist as f64 / 15.0).log10().floor()).max(1.0);
        for i in -20..=20 {
            let k = i as f64 * step;
            let e = 20.0 * step;
            for (a, b) in [([k, -e], [k, e]), ([-e, k], [e, k])] {
                if let (Some((a, _)), Some((b, _))) = (v.project(to3(gp, go, a)), v.project(to3(gp, go, b))) {
                    let c = if i == 0 { Color32::from_rgb(70, 80, 100) } else { Color32::from_rgb(42, 47, 58) };
                    p.line_segment([a, b], Stroke::new(1.0, c));
                }
            }
        }
        for (ax, c) in [([30.0, 0.0, 0.0], Color32::from_rgb(220, 80, 80)), ([0.0, 30.0, 0.0], Color32::from_rgb(80, 200, 90)), ([0.0, 0.0, 30.0], Color32::from_rgb(80, 130, 240))] {
            if let (Some((a, _)), Some((b, _))) = (v.project([0.0; 3]), v.project(ax)) { p.line_segment([a, b], Stroke::new(2.0, c)); }
        }

        // Solid.
        let m = &self.doc.mesh;
        let light = norm([0.35, -0.45, 0.85]);
        let mut zb = ZBuf::new(rect, 2.0);
        let mut tris: Vec<(f32, [Pos2; 3], Color32)> = Vec::with_capacity(m.tris.len());
        for (ti, t) in m.tris.iter().enumerate() {
            let [a, b, c] = t.map(|i| m.pos[i as usize]);
            let n = norm(cross(sub(b, a), sub(c, a)));
            if dot(n, sub(v.eye, a)) <= 0.0 { continue; }
            if let (Some(pa), Some(pb), Some(pc)) = (v.project(a), v.project(b), v.project(c)) {
                zb.tri([pa, pb, pc], ti as u32);
                let k = 0.3 + 0.55 * dot(n, light).max(0.0) + 0.15 * dot(n, norm(sub(v.eye, a))).max(0.0);
                let col = Color32::from_rgb((150.0 * k + 30.0) as u8, (175.0 * k + 30.0) as u8, (205.0 * k + 30.0) as u8);
                tris.push(((pa.1 + pb.1 + pc.1) / 3.0, [pa.0, pb.0, pc.0], col));
            }
        }
        tris.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut mesh = egui::Mesh::default();
        for (_, pts, col) in tris { let i = mesh.vertices.len() as u32; for q in pts { mesh.colored_vertex(q, col); } mesh.add_triangle(i, i + 1, i + 2); }
        p.add(Shape::mesh(mesh));

        // Edges (hidden ones removed), hover + picked highlight.
        let mut hover_edge: Option<(usize, f32)> = None;
        for (ei, e) in self.doc.edges.iter().enumerate() {
            let picked = self.picked.iter().any(|q| (q[0] - self.doc.edge_mids[ei][0]).abs() + (q[1] - self.doc.edge_mids[ei][1]).abs() + (q[2] - self.doc.edge_mids[ei][2]).abs() < 1e-6);
            for w in e.windows(2) {
                if let (Some((a, za)), Some((b, zb2))) = (v.project(w[0]), v.project(w[1])) {
                    let mid = a + (b - a) * 0.5;
                    if !zb.visible(mid, (za + zb2) / 2.0) { continue; }
                    let col = if picked { Color32::from_rgb(255, 170, 40) } else { Color32::from_rgb(15, 18, 24) };
                    p.line_segment([a, b], Stroke::new(if picked { 3.0 } else { 1.2 }, col));
                    if let (Tool::PickEdges(_), Some(h)) = (self.tool, hover) {
                        let ab = b - a;
                        let t = ((h - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
                        let dd = (a + ab * t - h).length();
                        if dd < 8.0 && hover_edge.is_none_or(|x| dd < x.1) { hover_edge = Some((ei, dd)); }
                    }
                }
            }
        }
        if let Some((ei, _)) = hover_edge {
            for w in self.doc.edges[ei].windows(2) { if let (Some((a, _)), Some((b, _))) = (v.project(w[0]), v.project(w[1])) { p.line_segment([a, b], Stroke::new(3.0, Color32::from_rgb(255, 220, 120))); } }
            if resp.clicked() {
                let mid = self.doc.edge_mids[ei];
                if let Some(k) = self.picked.iter().position(|q| *q == mid) { self.picked.remove(k); } else { self.picked.push(mid); }
            }
        }

        // Face picking (shell, hole).
        if matches!(self.tool, Tool::PickFaces | Tool::Hole) {
            if let Some(h) = hover {
                if let Some(k) = zb.at(h) {
                    if zb.id[k] != u32::MAX {
                        let ti = zb.id[k] as usize;
                        let face = m.tri_face.get(ti).copied().unwrap_or(0) as usize;
                        let mut hl = egui::Mesh::default();
                        for (tj, t) in m.tris.iter().enumerate() {
                            if m.tri_face.get(tj).copied().unwrap_or(u32::MAX) as usize != face { continue; }
                            if let (Some((a, _)), Some((b, _)), Some((c, _))) = (v.project(m.pos[t[0] as usize]), v.project(m.pos[t[1] as usize]), v.project(m.pos[t[2] as usize])) {
                                let i = hl.vertices.len() as u32;
                                for q in [a, b, c] { hl.colored_vertex(q, Color32::from_rgba_unmultiplied(255, 170, 40, 90)); }
                                hl.add_triangle(i, i + 1, i + 2);
                            }
                        }
                        p.add(Shape::mesh(hl));
                        if resp.clicked() {
                            if self.tool == Tool::PickFaces {
                                if let Some(c) = self.doc.face_pts.get(face) { self.picked.push(*c); }
                            } else {
                                // Hole: hit point on the face, drilled against the face normal's main axis.
                                let t = m.tris[ti];
                                let [a, b, c] = t.map(|i| m.pos[i as usize]);
                                let n = norm(cross(sub(b, a), sub(c, a)));
                                let d = v.ray(h);
                                let t = dot(sub(a, v.eye), n) / dot(d, n);
                                let hit = [(v.eye[0] + d[0] * t) as f64, (v.eye[1] + d[1] * t) as f64, (v.eye[2] + d[2] * t) as f64];
                                let ax = if n[0].abs() > n[1].abs() && n[0].abs() > n[2].abs() { Axis::X } else if n[1].abs() > n[2].abs() { Axis::Y } else { Axis::Z };
                                let sgn = match ax { Axis::X => n[0], Axis::Y => n[1], Axis::Z => n[2] };
                                let hit = hit.map(|x| (x * 10.0).round() / 10.0);
                                let size = (0..3).map(|k| self.doc.bbox[1][k] - self.doc.bbox[0][k]).fold(0.0, f64::max);
                                if sgn > 0.0 {
                                    self.add(Feature::Hole { at: hit, axis: ax, diameter: self.hole_d, depth: size });
                                } else {
                                    let a3 = match ax { Axis::X => [1.0, 0.0, 0.0], Axis::Y => [0.0, 1.0, 0.0], Axis::Z => [0.0, 0.0, 1.0] };
                                    let top = [hit[0] + a3[0] * size, hit[1] + a3[1] * size, hit[2] + a3[2] * size];
                                    self.add(Feature::Hole { at: top, axis: ax, diameter: self.hole_d, depth: size });
                                }
                                self.tool = Tool::Select;
                            }
                        }
                    }
                }
            }
            for c in &self.picked { if let Some((q, _)) = v.project(f3(*c)) { p.circle_filled(q, 5.0, Color32::from_rgb(255, 170, 40)); } }
        }

        // Sketching.
        if self.sketching() {
            let at = |s: Pos2| v.on_plane(s, self.sk_plane, self.sk_off).map(snap);
            if resp.drag_started_by(egui::PointerButton::Primary) { if let Some(a) = resp.interact_pointer_pos().and_then(at) { self.drag = Some((a, a)); } }
            if resp.dragged_by(egui::PointerButton::Primary) { if let (Some(d), Some(b)) = (self.drag.as_mut(), resp.interact_pointer_pos().and_then(at)) { d.1 = b; } }
            if resp.drag_stopped() {
                if let Some((a, b)) = self.drag.take() {
                    let r = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
                    let s = match self.tool {
                        Tool::Rect => Shape2::Rect { x0: a[0], y0: a[1], x1: b[0], y1: b[1] },
                        Tool::Circle => Shape2::Circle { cx: a[0], cy: a[1], r },
                        Tool::Polygon => Shape2::Polygon { cx: a[0], cy: a[1], r, n: self.poly_n },
                        _ => Shape2::Slot { x0: a[0], y0: a[1], x1: b[0], y1: b[1], r: 5.0 },
                    };
                    if r > 0.5 { self.sk_shapes.push(s); }
                }
            }
            if let Some(h) = hover.and_then(at) { if let Some((q, _)) = v.project(to3(self.sk_plane, self.sk_off, h)) { p.circle_stroke(q, 4.0, Stroke::new(1.5, Color32::WHITE)); p.text(q + Vec2::new(10.0, 10.0), egui::Align2::LEFT_TOP, format!("{:.0}, {:.0}", h[0], h[1]), egui::FontId::proportional(12.0), Color32::from_gray(200)); } }
        }
        let mut draw_shapes: Vec<(PlaneSel, f64, Shape2, Color32)> = self.sk_shapes.iter().map(|s| (self.sk_plane, self.sk_off, s.clone(), Color32::from_rgb(255, 190, 60))).collect();
        if let Some((a, b)) = self.drag {
            let r = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            let s = match self.tool { Tool::Rect => Shape2::Rect { x0: a[0], y0: a[1], x1: b[0], y1: b[1] }, Tool::Circle => Shape2::Circle { cx: a[0], cy: a[1], r }, Tool::Polygon => Shape2::Polygon { cx: a[0], cy: a[1], r, n: self.poly_n }, _ => Shape2::Slot { x0: a[0], y0: a[1], x1: b[0], y1: b[1], r: 5.0 } };
            let label = match &s { Shape2::Rect { .. } => format!("{:.0} × {:.0} mm", (b[0] - a[0]).abs(), (b[1] - a[1]).abs()), _ => format!("{r:.1} mm") };
            if let Some((q, _)) = v.project(to3(self.sk_plane, self.sk_off, b)) { p.text(q + Vec2::new(10.0, -10.0), egui::Align2::LEFT_BOTTOM, label, egui::FontId::proportional(14.0), Color32::WHITE); }
            draw_shapes.push((self.sk_plane, self.sk_off, s, Color32::WHITE));
        }
        if let Some(i) = self.selected { if let Some(Feature::Sketch { plane, offset, shapes }) = self.doc.items.get(i).map(|it| &it.f) { for s in shapes { draw_shapes.push((*plane, *offset, s.clone(), Color32::from_rgb(90, 200, 255))); } } }
        for (pl, off, s, c) in draw_shapes {
            let pts: Vec<Pos2> = s.points().iter().filter_map(|q| v.project(to3(pl, off, *q)).map(|x| x.0)).collect();
            p.add(Shape::line(pts, Stroke::new(2.0, c)));
        }

        // View cube-ish buttons and hint.
        let mut b = |label: &str, at: Vec2, yaw: f32, pitch: f32| {
            let r = Rect::from_min_size(rect.right_top() + at, Vec2::new(54.0, 22.0));
            let resp = ui.put(r, egui::Button::new(label).small());
            if resp.clicked() { self.cam.yaw = yaw; self.cam.pitch = pitch; }
        };
        b("Iso", Vec2::new(-120.0, 10.0), -0.9, 0.55);
        b("Top", Vec2::new(-62.0, 10.0), -std::f32::consts::FRAC_PI_2, 1.5499);
        b("Front", Vec2::new(-120.0, 36.0), -std::f32::consts::FRAC_PI_2, 0.0);
        b("Right", Vec2::new(-62.0, 36.0), 0.0, 0.0);
        if ui.put(Rect::from_min_size(rect.right_top() + Vec2::new(-120.0, 62.0), Vec2::new(112.0, 22.0)), egui::Button::new("Fit view").small()).clicked() { self.fit(); }

        if self.beginner {
            let hint = match self.tool {
                Tool::Select => "Left-drag: orbit · Middle-drag: pan · Scroll: zoom · Double-click: fit",
                Tool::Rect | Tool::Circle | Tool::Polygon | Tool::Slot => "Drag on the grid to draw (snaps to 1 mm). Shapes inside shapes become holes. Then Finish or Extrude.",
                Tool::PickEdges(_) => "Click edges to round/bevel them, then Apply. Apply with none picked = all edges.",
                Tool::PickFaces => "Click faces to leave open, then Apply. Right-drag orbits.",
                Tool::Hole => "Click a face to drill a hole through the part.",
            };
            p.text(rect.left_bottom() + Vec2::new(12.0, -10.0), egui::Align2::LEFT_BOTTOM, hint, egui::FontId::proportional(14.0), Color32::from_gray(190));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) { if self.sketching() { self.finish_sketch(); } self.tool = Tool::Select; self.picked.clear(); }
        if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) { self.exec(Command::Undo); }
        if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) { self.exec(Command::Redo); }
        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                let [lo, hi] = self.doc.bbox;
                ui.label(&self.doc.status);
                ui.separator();
                ui.label(format!("Size {:.1} × {:.1} × {:.1} mm", hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]));
                if !self.error.is_empty() { ui.separator(); ui.colored_label(Color32::from_rgb(240, 90, 70), &self.error); }
            });
        });
        egui::Panel::left("side").default_size(290.0).show(ui, |ui| if self.tab == Tab::Design { self.timeline(ui) } else { self.sim_panel(ui) });
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.viewport(ui));
    }
}
