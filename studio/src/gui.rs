//! The window: egui on OpenGL (glow), CPU-projected flat-shaded mesh, so it runs on weak iGPUs.

use crate::model::{Command, Doc, Feature};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};

pub fn run() -> Result<(), String> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 700.0]).with_title("Cuba Studio"),
        ..Default::default()
    };
    eframe::run_native("Cuba Studio", opts, Box::new(|_| Ok(Box::new(App::default())))).map_err(|e| e.to_string())
}

#[derive(PartialEq, Clone, Copy)]
enum Tool {
    Orbit,
    Rectangle,
}

struct Cam {
    yaw: f32,
    pitch: f32,
    dist: f32,
    target: [f32; 3],
}

struct App {
    doc: Doc,
    tool: Tool,
    cam: Cam,
    depth: f64,
    stl_path: String,
    drag_start: Option<[f64; 2]>,
    drag_now: Option<[f64; 2]>,
    error: String,
}

impl Default for App {
    fn default() -> Self {
        App {
            doc: Doc::default(),
            tool: Tool::Rectangle,
            cam: Cam { yaw: -0.8, pitch: 0.6, dist: 250.0, target: [0.0; 3] },
            depth: 20.0,
            stl_path: "part.stl".into(),
            drag_start: None,
            drag_now: None,
            error: String::new(),
        }
    }
}

type V3 = [f32; 3];
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn norm(a: V3) -> V3 { let l = dot(a, a).sqrt().max(1e-12); [a[0] / l, a[1] / l, a[2] / l] }

/// Camera frame for one frame of drawing.
struct View {
    eye: V3,
    r: V3,
    u: V3,
    f: V3,
    focal: f32,
    c: Pos2,
}

impl View {
    fn new(cam: &Cam, rect: Rect) -> View {
        let (cp, sp) = (cam.pitch.cos(), cam.pitch.sin());
        let eye = [
            cam.target[0] + cam.dist * cp * cam.yaw.cos(),
            cam.target[1] + cam.dist * cp * cam.yaw.sin(),
            cam.target[2] + cam.dist * sp,
        ];
        let f = norm(sub(cam.target, eye));
        let r = norm(cross(f, [0.0, 0.0, 1.0]));
        let u = cross(r, f);
        View { eye, r, u, f, focal: rect.height() / (2.0 * (0.4f32).tan()), c: rect.center() }
    }
    fn project(&self, p: V3) -> Option<(Pos2, f32)> {
        let d = sub(p, self.eye);
        let z = dot(d, self.f);
        if z < 1e-3 {
            return None;
        }
        Some((Pos2::new(self.c.x + dot(d, self.r) / z * self.focal, self.c.y - dot(d, self.u) / z * self.focal), z))
    }
    /// Where the pixel's ray meets the ground (XY) plane.
    fn ground(&self, s: Pos2) -> Option<[f64; 2]> {
        let (sx, sy) = ((s.x - self.c.x) / self.focal, (s.y - self.c.y) / self.focal);
        let d = norm([
            self.f[0] + self.r[0] * sx - self.u[0] * sy,
            self.f[1] + self.r[1] * sx - self.u[1] * sy,
            self.f[2] + self.r[2] * sx - self.u[2] * sy,
        ]);
        if d[2].abs() < 1e-6 {
            return None;
        }
        let t = -self.eye[2] / d[2];
        (t > 0.0).then(|| [(self.eye[0] + d[0] * t) as f64, (self.eye[1] + d[1] * t) as f64])
    }
}

fn snap(p: [f64; 2]) -> [f64; 2] { [(p[0] / 5.0).round() * 5.0, (p[1] / 5.0).round() * 5.0] }

impl App {
    fn exec(&mut self, c: Command) {
        self.error = match self.doc.run(c) { Ok(()) => String::new(), Err(e) => e };
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Cuba Studio");
        ui.label("Lightweight CAD");
        ui.separator();
        ui.label("1. Draw");
        ui.selectable_value(&mut self.tool, Tool::Rectangle, "▭  Rectangle")
            .on_hover_text("Drag on the grid to draw a rectangle (snaps to 5 mm)");
        ui.selectable_value(&mut self.tool, Tool::Orbit, "⟲  Orbit")
            .on_hover_text("Drag to rotate the view. Right-drag always orbits; scroll zooms.");
        ui.separator();
        ui.label("2. Push / pull");
        ui.add(egui::DragValue::new(&mut self.depth).suffix(" mm").speed(0.5));
        let can_extrude = self.doc.open_sketch().is_some();
        if ui.add_enabled(can_extrude, egui::Button::new("⬆  Extrude")).on_disabled_hover_text("Draw a rectangle first").clicked() {
            self.exec(Command::Add(Feature::Extrude { depth: self.depth }));
        }
        ui.separator();
        ui.label("3. Export");
        ui.text_edit_singleline(&mut self.stl_path);
        if ui.add_enabled(!self.doc.mesh.tris.is_empty(), egui::Button::new("💾  Export STL")).clicked() {
            let p = self.stl_path.clone();
            self.exec(Command::ExportStl(p));
        }
        ui.separator();
        if ui.add_enabled(!self.doc.history.is_empty(), egui::Button::new("↶  Undo")).clicked() {
            self.exec(Command::Undo);
        }
        ui.separator();
        ui.label("History");
        for (i, f) in self.doc.history.iter().enumerate() {
            ui.small(match f {
                Feature::Rect { x0, y0, x1, y1 } => format!("{}. Rectangle {:.0} × {:.0} mm", i + 1, (x1 - x0).abs(), (y1 - y0).abs()),
                Feature::Extrude { depth } => format!("{}. Extrude {depth:.1} mm", i + 1),
            });
        }
        ui.separator();
        if !self.error.is_empty() {
            ui.colored_label(Color32::from_rgb(220, 80, 60), &self.error);
        }
        ui.small(&self.doc.status);
    }

    fn viewport(&mut self, ui: &mut egui::Ui) {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, Color32::from_rgb(34, 38, 46));

        // Camera input.
        let orbit = resp.dragged_by(egui::PointerButton::Secondary) || (self.tool == Tool::Orbit && resp.dragged_by(egui::PointerButton::Primary));
        if orbit {
            let d = resp.drag_delta();
            self.cam.yaw -= d.x * 0.01;
            self.cam.pitch = (self.cam.pitch + d.y * 0.01).clamp(-1.5, 1.5);
        }
        if resp.hovered() {
            let s = ui.input(|i| i.smooth_scroll_delta.y);
            self.cam.dist = (self.cam.dist * (1.0 - s * 0.002)).clamp(10.0, 5000.0);
        }
        let v = View::new(&self.cam, rect);

        // Rectangle tool.
        if self.tool == Tool::Rectangle {
            if resp.drag_started_by(egui::PointerButton::Primary) {
                self.drag_start = resp.interact_pointer_pos().and_then(|s| v.ground(s)).map(snap);
            }
            if resp.dragged_by(egui::PointerButton::Primary) {
                self.drag_now = resp.interact_pointer_pos().and_then(|s| v.ground(s)).map(snap);
            }
            if resp.drag_stopped() {
                if let (Some(a), Some(b)) = (self.drag_start.take(), self.drag_now.take()) {
                    self.exec(Command::Add(Feature::Rect { x0: a[0], y0: a[1], x1: b[0], y1: b[1] }));
                }
            }
        }

        // Grid.
        let g = Stroke::new(1.0, Color32::from_rgb(52, 58, 70));
        for i in -10..=10 {
            let k = i as f32 * 10.0;
            for (a, b) in [([k, -100.0, 0.0], [k, 100.0, 0.0]), ([-100.0, k, 0.0], [100.0, k, 0.0])] {
                if let (Some((a, _)), Some((b, _))) = (v.project(a), v.project(b)) {
                    p.line_segment([a, b], if i == 0 { Stroke::new(1.5, Color32::from_rgb(80, 90, 110)) } else { g });
                }
            }
        }

        // Solid: flat shading, painter's algorithm (back to front).
        let m = &self.doc.mesh;
        let light = norm([0.4, -0.5, 0.8]);
        let mut tris: Vec<(f32, [Pos2; 3], Color32)> = Vec::with_capacity(m.tris.len());
        for t in &m.tris {
            let [a, b, c] = t.map(|i| m.pos[i as usize]);
            let n = norm(cross(sub(b, a), sub(c, a)));
            let mid = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0];
            if dot(n, sub(v.eye, mid)) <= 0.0 {
                continue; // back face
            }
            if let (Some((pa, za)), Some((pb, zb)), Some((pc, zc))) = (v.project(a), v.project(b), v.project(c)) {
                let k = 0.35 + 0.65 * dot(n, light).max(0.0);
                let col = Color32::from_rgb((90.0 * k + 40.0) as u8, (150.0 * k + 40.0) as u8, (220.0 * k + 30.0) as u8);
                tris.push(((za + zb + zc) / 3.0, [pa, pb, pc], col));
            }
        }
        tris.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut mesh = egui::Mesh::default();
        for (_, pts, col) in tris {
            let i = mesh.vertices.len() as u32;
            for q in pts {
                mesh.colored_vertex(q, col);
            }
            mesh.add_triangle(i, i + 1, i + 2);
        }
        p.add(Shape::mesh(mesh));

        // Sketch outline (pending rectangle or the one being dragged).
        let outline = match (self.drag_start, self.drag_now) {
            (Some(a), Some(b)) => Some([a[0], a[1], b[0], b[1]]),
            _ => self.doc.open_sketch(),
        };
        if let Some([x0, y0, x1, y1]) = outline {
            let c = [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
            let pts: Vec<Pos2> = c.iter().filter_map(|q| v.project([q[0] as f32, q[1] as f32, 0.0]).map(|x| x.0)).collect();
            p.add(Shape::line(pts, Stroke::new(2.0, Color32::from_rgb(255, 190, 60))));
            if let Some((lab, _)) = v.project([x1 as f32, y1 as f32, 0.0]) {
                p.text(lab + Vec2::new(8.0, -8.0), egui::Align2::LEFT_BOTTOM, format!("{:.0} × {:.0} mm", (x1 - x0).abs(), (y1 - y0).abs()), egui::FontId::proportional(14.0), Color32::WHITE);
            }
        }

        let hint = match (self.tool, self.doc.open_sketch().is_some()) {
            (Tool::Rectangle, false) => "Drag on the grid to draw a rectangle  ·  right-drag: orbit  ·  scroll: zoom",
            (Tool::Rectangle, true) => "Now press Extrude to turn the rectangle into a solid",
            (Tool::Orbit, _) => "Drag to orbit  ·  scroll to zoom",
        };
        p.text(rect.left_bottom() + Vec2::new(12.0, -12.0), egui::Align2::LEFT_BOTTOM, hint, egui::FontId::proportional(14.0), Color32::from_gray(200));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        egui::Panel::left("tools").exact_size(210.0).show(ui, |ui| self.side_panel(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.viewport(ui));
    }
}
