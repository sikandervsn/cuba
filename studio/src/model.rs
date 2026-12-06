//! Cuba's parametric document and command registry. GUI, CLI and MCP all call `Doc::run`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2, Vec3};
use solidcraft_kernel::{Body, BoolOp};
use std::f64::consts::{PI, TAU};
pub use crate::sketch::Con;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum PlaneSel { #[default] XY, XZ, YZ }

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Axis { X, Y, #[default] Z }

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Op { #[default] Join, Cut, Intersect }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape")]
pub enum Shape2 {
    Rect { x0: f64, y0: f64, x1: f64, y1: f64 },
    Circle { cx: f64, cy: f64, r: f64 },
    Polygon { cx: f64, cy: f64, r: f64, n: u32 },
    Slot { x0: f64, y0: f64, x1: f64, y1: f64, r: f64 },
    /// Polyline of lines and arcs (`bulge[j]` = tan(sweep/4) of side j, 0 = straight). Open ones
    /// are construction/trim leftovers and are not extruded.
    Poly { pts: Vec<[f64; 2]>, #[serde(default)] bulge: Vec<f64>, #[serde(default = "yes")] closed: bool },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Feature {
    Sketch { plane: PlaneSel, #[serde(default)] offset: f64, shapes: Vec<Shape2>, #[serde(default)] constraints: Vec<Con> },
    Extrude { sketch: usize, distance: f64, #[serde(default)] symmetric: bool, #[serde(default)] op: Op },
    Revolve { sketch: usize, #[serde(default)] axis_x: bool, angle_deg: f64, #[serde(default)] op: Op },
    /// Sweep a sketch's profile along a 3D polyline path (first point should lie on the profile).
    Sweep { sketch: usize, path: Vec<[f64; 3]>, #[serde(default)] twist_deg: f64, #[serde(default = "one")] scale: f64, #[serde(default)] op: Op },
    /// Loft through the profiles of two or more sketches, in order.
    Loft { sketches: Vec<usize>, #[serde(default)] op: Op },
    /// Sweep a sketch's profile along a helix (springs, threads).
    Coil { sketch: usize, #[serde(default)] origin: [f64; 3], #[serde(default)] axis: Axis, pitch: f64, turns: f64, #[serde(default)] op: Op },
    Box { corner: [f64; 3], size: [f64; 3], #[serde(default)] op: Op },
    Cylinder { base: [f64; 3], #[serde(default)] axis: Axis, radius: f64, height: f64, #[serde(default)] op: Op },
    Sphere { center: [f64; 3], radius: f64, #[serde(default)] op: Op },
    Torus { center: [f64; 3], major: f64, minor: f64, #[serde(default)] op: Op },
    Hole { at: [f64; 3], #[serde(default)] axis: Axis, diameter: f64, depth: f64 },
    Fillet { radius: f64, #[serde(default)] edges: Vec<[f64; 3]> },
    Chamfer { distance: f64, #[serde(default)] edges: Vec<[f64; 3]> },
    Shell { thickness: f64, #[serde(default)] open: Vec<[f64; 3]> },
    Pattern { count: u32, step: [f64; 3] },
    CircularPattern { count: u32, #[serde(default)] axis: Axis, #[serde(default = "full")] angle_deg: f64 },
    Mirror { plane: PlaneSel },
}
fn full() -> f64 { 360.0 }
fn one() -> f64 { 1.0 }
fn yes() -> bool { true }

impl Feature {
    pub fn name(&self) -> &'static str {
        match self {
            Feature::Sketch { .. } => "Sketch", Feature::Extrude { .. } => "Extrude", Feature::Revolve { .. } => "Revolve",
            Feature::Sweep { .. } => "Sweep", Feature::Loft { .. } => "Loft", Feature::Coil { .. } => "Coil",
            Feature::Box { .. } => "Box", Feature::Cylinder { .. } => "Cylinder", Feature::Sphere { .. } => "Sphere",
            Feature::Torus { .. } => "Torus", Feature::Hole { .. } => "Hole", Feature::Fillet { .. } => "Fillet",
            Feature::Chamfer { .. } => "Chamfer", Feature::Shell { .. } => "Shell", Feature::Pattern { .. } => "Linear pattern",
            Feature::CircularPattern { .. } => "Circular pattern", Feature::Mirror { .. } => "Mirror",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    #[serde(flatten)]
    pub f: Feature,
    #[serde(default)]
    pub off: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    Add { feature: Feature },
    Edit { index: usize, feature: Feature },
    Delete { index: usize },
    Suppress { index: usize, off: bool },
    Undo,
    Redo,
    New,
    Material { name: String },
    ExportStl { path: String },
    ExportStep { path: String },
    Save { path: String },
    Load { path: String },
    /// Spec as `cuba run` takes it, without `model`/`material` (filled in from the part).
    Simulate { spec: Value },
    Info,
}

#[derive(Clone, Debug, Default)]
pub struct TriMesh {
    pub pos: Vec<[f32; 3]>,
    pub tris: Vec<[u32; 3]>,
    pub tri_face: Vec<u32>,
}

#[derive(Default)]
pub struct Doc {
    pub items: Vec<Item>,
    pub material: String,
    pub body: Option<Body>,
    pub mesh: TriMesh,
    pub edges: Vec<Vec<[f32; 3]>>,
    pub edge_mids: Vec<[f64; 3]>,
    pub face_pts: Vec<[f64; 3]>,
    pub volume: f64,
    pub bbox: [[f64; 3]; 2],
    pub fail: Option<(usize, String)>,
    pub status: String,
    pub sim: Option<Value>,
    pub sim_png: Option<String>,
    undo: Vec<Vec<Item>>,
    redo: Vec<Vec<Item>>,
}

pub fn density(material: &str) -> f64 {
    match material {
        "aluminum" => 2700.0, "titanium" => 4430.0, "copper" => 8960.0, "stainless" => 8000.0,
        "pla" => 1240.0, "petg" => 1270.0, "abs" => 1050.0, "nylon" => 1140.0, _ => 7850.0,
    }
}
pub const MATERIALS: [&str; 9] = ["steel", "stainless", "aluminum", "titanium", "copper", "pla", "petg", "abs", "nylon"];

fn v3(a: [f64; 3]) -> Vec3 { Vec3::new(a[0], a[1], a[2]) }
fn axis_v(a: Axis) -> Vec3 { match a { Axis::X => Vec3::X, Axis::Y => Vec3::Y, Axis::Z => Vec3::Z } }
fn ke(e: impl std::fmt::Display) -> String { e.to_string() }

pub fn plane_of(p: PlaneSel, off: f64) -> Plane {
    let mut pl = match p { PlaneSel::XY => Plane::XY, PlaneSel::XZ => Plane::XZ, PlaneSel::YZ => Plane::YZ };
    let (x, y) = (pl.x, pl.y);
    let n = Vec3::new(x.y * y.z - x.z * y.y, x.z * y.x - x.x * y.z, x.x * y.y - x.y * y.x);
    pl.origin = Vec3::new(n.x * off, n.y * off, n.z * off);
    pl
}

impl Shape2 {
    pub fn bbox(&self) -> [f64; 4] {
        match *self {
            Shape2::Rect { x0, y0, x1, y1 } => [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)],
            Shape2::Circle { cx, cy, r } | Shape2::Polygon { cx, cy, r, .. } => [cx - r, cy - r, cx + r, cy + r],
            Shape2::Slot { x0, y0, x1, y1, r } => [x0.min(x1) - r, y0.min(y1) - r, x0.max(x1) + r, y0.max(y1) + r],
            Shape2::Poly { .. } => self.points().iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]),
        }
    }
    /// Counter-clockwise boundary.
    pub fn outline(&self) -> Result<Loop2, String> {
        let b = self.bbox();
        if b[2] - b[0] < 1e-6 || b[3] - b[1] < 1e-6 {
            return Err("sketch shape has zero size".into());
        }
        Ok(match *self {
            Shape2::Poly { ref pts, closed, .. } => {
                if !closed { return Err("open sketch line".into()); }
                let s = crate::geom2::segs(self);
                if pts.len() < 2 || (pts.len() == 2 && s.iter().all(|g| !g.is_arc())) { return Err("a closed sketch line needs at least 3 points".into()); }
                crate::geom2::to_loop(&s)
            }
            Shape2::Rect { .. } => Loop2::polygon(&[Vec2::new(b[0], b[1]), Vec2::new(b[2], b[1]), Vec2::new(b[2], b[3]), Vec2::new(b[0], b[3])]),
            Shape2::Circle { cx, cy, r } => Loop2::circle(Vec2::new(cx, cy), r),
            Shape2::Polygon { cx, cy, r, n } => {
                let n = n.clamp(3, 64);
                let pts: Vec<Vec2> = (0..n).map(|i| { let a = PI / 2.0 + TAU * i as f64 / n as f64; Vec2::new(cx + r * a.cos(), cy + r * a.sin()) }).collect();
                Loop2::polygon(&pts)
            }
            Shape2::Slot { x0, y0, x1, y1, r } => {
                let (dx, dy) = (x1 - x0, y1 - y0);
                let l = (dx * dx + dy * dy).sqrt();
                if l < 1e-9 { return Shape2::Circle { cx: x0, cy: y0, r }.outline(); }
                let (nx, ny) = (-dy / l * r, dx / l * r);
                let a = dy.atan2(dx);
                Loop2 { segs: vec![
                    Seg2::Line { a: Vec2::new(x0 - nx, y0 - ny), b: Vec2::new(x1 - nx, y1 - ny) },
                    Seg2::Arc { center: Vec2::new(x1, y1), radius: r, start: a - PI / 2.0, sweep: PI },
                    Seg2::Line { a: Vec2::new(x1 + nx, y1 + ny), b: Vec2::new(x0 + nx, y0 + ny) },
                    Seg2::Arc { center: Vec2::new(x0, y0), radius: r, start: a + PI / 2.0, sweep: PI },
                ] }
            }
        })
    }
    /// Points along the outline, for display.
    pub fn points(&self) -> Vec<[f64; 2]> {
        match *self {
            Shape2::Circle { cx, cy, r } => (0..=48).map(|i| { let a = TAU * i as f64 / 48.0; [cx + r * a.cos(), cy + r * a.sin()] }).collect(),
            Shape2::Slot { x0, y0, x1, y1, r } => {
                let a = (y1 - y0).atan2(x1 - x0);
                let mut v: Vec<[f64; 2]> = (0..=16).map(|i| { let t = a - PI / 2.0 + PI * i as f64 / 16.0; [x1 + r * t.cos(), y1 + r * t.sin()] }).collect();
                v.extend((0..=16).map(|i| { let t = a + PI / 2.0 + PI * i as f64 / 16.0; [x0 + r * t.cos(), y0 + r * t.sin()] }));
                v.push(v[0]);
                v
            }
            Shape2::Poly { .. } => crate::geom2::sample_path(&crate::geom2::segs(self)),
            _ => {
                let mut v: Vec<[f64; 2]> = self.outline().map(|l| l.segs.iter().filter_map(|s| match s { Seg2::Line { a, .. } => Some([a.x, a.y]), _ => None }).collect()).unwrap_or_default();
                if let Some(f) = v.first().copied() { v.push(f); }
                v
            }
        }
    }
}

fn reversed(l: &Loop2) -> Loop2 {
    Loop2 { segs: l.segs.iter().rev().map(|s| match s.clone() {
        Seg2::Line { a, b } => Seg2::Line { a: b, b: a },
        Seg2::Arc { center, radius, start, sweep } => Seg2::Arc { center, radius, start: start + sweep, sweep: -sweep },
        other => other,
    }).collect() }
}

/// Shapes inside another shape become its holes (one level deep).
pub fn regions(shapes: &[Shape2]) -> Result<Vec<Region2>, String> {
    let mut idx: Vec<usize> = (0..shapes.len()).collect();
    let area = |s: &Shape2| { let b = s.bbox(); (b[2] - b[0]) * (b[3] - b[1]) };
    idx.sort_by(|&a, &b| area(&shapes[b]).total_cmp(&area(&shapes[a])));
    let mut out: Vec<(Region2, [f64; 4])> = Vec::new();
    for i in idx {
        let s = &shapes[i];
        if matches!(s, Shape2::Poly { closed: false, .. }) { continue; }
        let b = s.bbox();
        let lp = s.outline()?;
        if let Some(r) = out.iter_mut().find(|(_, o)| b[0] > o[0] && b[1] > o[1] && b[2] < o[2] && b[3] < o[3]) {
            r.0.holes.push(reversed(&lp));
        } else {
            out.push((Region2 { outer: lp, holes: vec![] }, b));
        }
    }
    if out.is_empty() { return Err("sketch is empty".into()); }
    Ok(out.into_iter().map(|r| r.0).collect())
}

fn combine(cur: Option<Body>, tool: Body, op: Op) -> Result<Option<Body>, String> {
    match (cur, op) {
        (None, Op::Join) => Ok(Some(tool)),
        (None, _) => Err("nothing to cut or intersect yet".into()),
        (Some(c), op) => {
            let k = match op { Op::Join => BoolOp::Union, Op::Cut => BoolOp::Cut, Op::Intersect => BoolOp::Intersect };
            solidcraft_kernel::boolean(&c, &tool, k).map_err(ke)
        }
    }
}

fn join_all(v: Vec<Body>) -> Result<Body, String> {
    match v.len() {
        0 => Err("operation made no solid".into()),
        1 => v.into_iter().next().ok_or_else(|| "no solid".into()),
        _ => solidcraft_kernel::union_all(&v.iter().collect::<Vec<_>>()).map_err(ke),
    }
}

fn need(b: &Option<Body>) -> Result<&Body, String> { b.as_ref().ok_or_else(|| "needs a solid first".to_string()) }

fn apply(items: &[Item], i: usize, body: Option<Body>) -> Result<Option<Body>, String> {
    let sketch = |k: usize| -> Result<(Plane, Vec<Region2>), String> {
        match items.get(k).map(|it| &it.f) {
            Some(Feature::Sketch { plane, offset, shapes, .. }) if k < i => Ok((plane_of(*plane, *offset), regions(shapes)?)),
            _ => Err(format!("feature {} is not an earlier sketch", k + 1)),
        }
    };
    Ok(match &items[i].f {
        Feature::Sketch { shapes, .. } => { regions(shapes)?; body }
        Feature::Extrude { sketch: k, distance, symmetric, op } => {
            let (pl, rg) = sketch(*k)?;
            if distance.abs() < 1e-6 { return Err("distance is zero".into()); }
            let (s, e) = if *symmetric { (-distance.abs() / 2.0, distance.abs() / 2.0) } else if *distance > 0.0 { (0.0, *distance) } else { (*distance, 0.0) };
            combine(body, join_all(solidcraft_kernel::extrude(&pl, &rg, s, e).map_err(ke)?)?, *op)?
        }
        Feature::Revolve { sketch: k, axis_x, angle_deg, op } => {
            let (pl, rg) = sketch(*k)?;
            let dir = if *axis_x { Vec2::new(1.0, 0.0) } else { Vec2::new(0.0, 1.0) };
            combine(body, join_all(solidcraft_kernel::revolve(&pl, &rg, Vec2::new(0.0, 0.0), dir, angle_deg.to_radians()).map_err(ke)?)?, *op)?
        }
        Feature::Sweep { sketch: k, path, twist_deg, scale, op } => {
            let (pl, rg) = sketch(*k)?;
            if path.len() < 2 { return Err("sweep path needs at least 2 points".into()); }
            let segs: Vec<solidcraft_kernel::PathSeg> = path.windows(2).map(|w| solidcraft_kernel::PathSeg::Line { a: v3(w[0]), b: v3(w[1]) }).collect();
            let ctl = solidcraft_kernel::SweepControl { twist: twist_deg.to_radians(), scale: *scale, ..Default::default() };
            let bodies = rg.iter().map(|r| solidcraft_kernel::sweep_with(&pl, r, &segs, &ctl).map_err(ke)).collect::<Result<Vec<_>, _>>()?;
            combine(body, join_all(bodies)?, *op)?
        }
        Feature::Loft { sketches, op } => {
            if sketches.len() < 2 { return Err("loft needs at least 2 sketches".into()); }
            let mut secs = Vec::new();
            for k in sketches {
                let (pl, rg) = sketch(*k)?;
                secs.push((pl, rg.into_iter().next().ok_or("empty sketch")?));
            }
            combine(body, solidcraft_kernel::loft_regions(&secs).map_err(ke)?, *op)?
        }
        Feature::Coil { sketch: k, origin, axis, pitch, turns, op } => {
            let (pl, rg) = sketch(*k)?;
            let r = rg.into_iter().next().ok_or("empty sketch")?;
            combine(body, solidcraft_kernel::sweep_helix(&pl, &r, v3(*origin), axis_v(*axis), *pitch, *turns).map_err(ke)?, *op)?
        }
        Feature::Box { corner, size, op } => {
            let b = [corner[0] + size[0], corner[1] + size[1], corner[2] + size[2]];
            combine(body, solidcraft_kernel::box_solid(v3(*corner), v3(b)).map_err(ke)?, *op)?
        }
        Feature::Cylinder { base, axis, radius, height, op } => combine(body, solidcraft_kernel::cylinder(v3(*base), axis_v(*axis), *radius, *height).map_err(ke)?, *op)?,
        Feature::Sphere { center, radius, op } => combine(body, solidcraft_kernel::sphere(v3(*center), *radius).map_err(ke)?, *op)?,
        Feature::Torus { center, major, minor, op } => combine(body, solidcraft_kernel::torus(v3(*center), *major, *minor).map_err(ke)?, *op)?,
        Feature::Hole { at, axis, diameter, depth } => {
            let a = axis_v(*axis);
            let base = Vec3::new(at[0] - a.x * depth, at[1] - a.y * depth, at[2] - a.z * depth);
            combine(body, solidcraft_kernel::cylinder(base, a, diameter / 2.0, *depth + 1e-3).map_err(ke)?, Op::Cut)?
        }
        Feature::Fillet { radius, edges } | Feature::Chamfer { distance: radius, edges } => {
            let b = need(&body)?;
            let e: Vec<Vec3> = if edges.is_empty() { b.edges(0.05).map_err(ke)?.iter().map(|e| e.mid).collect() } else { edges.iter().map(|p| v3(*p)).collect() };
            Some(if matches!(items[i].f, Feature::Fillet { .. }) { solidcraft_kernel::fillet(b, &e, *radius) } else { solidcraft_kernel::chamfer(b, &e, *radius) }.map_err(ke)?)
        }
        Feature::Shell { thickness, open } => {
            let o: Vec<Vec3> = open.iter().map(|p| v3(*p)).collect();
            Some(solidcraft_kernel::shell(need(&body)?, &o, *thickness).map_err(ke)?)
        }
        Feature::Pattern { count, step } => {
            let b = need(&body)?;
            let mut v = vec![b.clone()];
            for k in 1..(*count).clamp(1, 100) {
                let t = Vec3::new(step[0] * k as f64, step[1] * k as f64, step[2] * k as f64);
                v.push(solidcraft_kernel::transform(b, t, Vec3::ZERO, Vec3::Z, 0.0).map_err(ke)?);
            }
            Some(join_all(v)?)
        }
        Feature::CircularPattern { count, axis, angle_deg } => {
            let b = need(&body)?;
            let n = (*count).clamp(1, 360);
            let step = if (angle_deg - 360.0).abs() < 1e-9 { TAU / n as f64 } else { angle_deg.to_radians() / (n.max(2) - 1) as f64 };
            let mut v = vec![b.clone()];
            for k in 1..n {
                v.push(solidcraft_kernel::transform(b, Vec3::ZERO, Vec3::ZERO, axis_v(*axis), step * k as f64).map_err(ke)?);
            }
            Some(join_all(v)?)
        }
        Feature::Mirror { plane } => {
            let b = need(&body)?;
            let d = match plane { PlaneSel::XY => [1.0, 1.0, -1.0], PlaneSel::XZ => [1.0, -1.0, 1.0], PlaneSel::YZ => [-1.0, 1.0, 1.0] };
            let m = [[d[0], 0.0, 0.0, 0.0], [0.0, d[1], 0.0, 0.0], [0.0, 0.0, d[2], 0.0], [0.0, 0.0, 0.0, 1.0]];
            let mirrored = solidcraft_kernel::transform_matrix(b, m).map_err(ke)?;
            Some(join_all(vec![b.clone(), mirrored])?)
        }
    })
}

impl Doc {
    pub fn new() -> Doc { Doc { material: "steel".into(), ..Default::default() } }

    fn snapshot(&mut self) {
        self.undo.push(self.items.clone());
        if self.undo.len() > 200 { self.undo.remove(0); }
        self.redo.clear();
    }

    pub fn run(&mut self, cmd: Command) -> Result<Value, String> {
        let cmd = match cmd {
            Command::Add { mut feature } => { solve_feature(&mut feature)?; Command::Add { feature } }
            Command::Edit { index, mut feature } => { solve_feature(&mut feature)?; Command::Edit { index, feature } }
            c => c,
        };
        match cmd {
            Command::Add { feature } => { self.snapshot(); self.items.push(Item { f: feature, off: false }); self.rebuild(); }
            Command::Edit { index, feature } => {
                let it = self.items.get_mut(index).ok_or("no such feature")?;
                if it.f != feature { let old = it.f.clone(); self.undo.push(self.items.clone()); self.items[index].f = feature; let _ = old; self.redo.clear(); self.rebuild(); }
            }
            Command::Delete { index } => {
                if index >= self.items.len() { return Err("no such feature".into()); }
                self.snapshot();
                self.items.remove(index);
                for it in &mut self.items {
                    match &mut it.f {
                        Feature::Extrude { sketch, .. } | Feature::Revolve { sketch, .. } | Feature::Sweep { sketch, .. } | Feature::Coil { sketch, .. } => {
                            if *sketch > index { *sketch -= 1; }
                        }
                        Feature::Loft { sketches, .. } => { for s in sketches.iter_mut() { if *s > index { *s -= 1; } } }
                        _ => {}
                    }
                }
                self.rebuild();
            }
            Command::Suppress { index, off } => { self.snapshot(); self.items.get_mut(index).ok_or("no such feature")?.off = off; self.rebuild(); }
            Command::Undo => { let p = self.undo.pop().ok_or("nothing to undo")?; self.redo.push(std::mem::replace(&mut self.items, p)); self.rebuild(); }
            Command::Redo => { let p = self.redo.pop().ok_or("nothing to redo")?; self.undo.push(std::mem::replace(&mut self.items, p)); self.rebuild(); }
            Command::New => { self.snapshot(); self.items.clear(); self.sim = None; self.rebuild(); }
            Command::Material { name } => { self.material = name; self.rebuild(); }
            Command::ExportStl { path } => {
                if self.mesh.tris.is_empty() { return Err("nothing to export".into()); }
                std::fs::write(&path, stl_binary(&self.mesh)).map_err(|e| format!("{path}: {e}"))?;
                self.status = format!("Saved STL: {path}");
            }
            Command::ExportStep { path } => {
                let b = need(&self.body)?;
                let s = solidcraft_kernel::step_export(&[b], "Cuba").map_err(ke)?;
                std::fs::write(&path, s).map_err(|e| format!("{path}: {e}"))?;
                self.status = format!("Saved STEP: {path}");
            }
            Command::Save { path } => {
                let v = json!({ "cuba": 1, "material": self.material, "features": self.items });
                std::fs::write(&path, serde_json::to_string_pretty(&v).map_err(ke)?).map_err(|e| format!("{path}: {e}"))?;
                self.status = format!("Saved {path}");
            }
            Command::Load { path } => {
                let t = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
                let v: Value = serde_json::from_str(&t).map_err(ke)?;
                let items: Vec<Item> = serde_json::from_value(v["features"].clone()).map_err(ke)?;
                self.snapshot();
                self.items = items;
                if let Some(m) = v["material"].as_str() { self.material = m.into(); }
                self.rebuild();
            }
            Command::Simulate { spec } => return self.simulate(spec),
            Command::Info => {}
        }
        Ok(self.info())
    }

    pub fn info(&self) -> Value {
        json!({
            "features": self.items.iter().enumerate().map(|(i, it)| {
                let dof = match &it.f { Feature::Sketch { shapes, constraints, .. } => crate::sketch::solve(&mut shapes.clone(), constraints).ok().map(|s| s.dof), _ => None };
                json!({"index": i, "feature": it, "dof": dof, "failed": self.fail.as_ref().filter(|f| f.0 == i).map(|f| f.1.clone())})
            }).collect::<Vec<_>>(),
            "material": self.material,
            "volume_mm3": (self.volume * 1000.0).round() / 1000.0,
            "mass_kg": (self.volume * 1e-9 * density(&self.material) * 1e6).round() / 1e6,
            "bbox_mm": self.bbox,
            "triangles": self.mesh.tris.len(),
            "error": self.fail.as_ref().map(|f| format!("feature {}: {}", f.0 + 1, f.1)),
            "status": self.status,
        })
    }

    /// Replay the history through the kernel; stop at the first failing feature.
    pub fn rebuild(&mut self) {
        self.fail = None;
        let mut body: Option<Body> = None;
        for i in 0..self.items.len() {
            if self.items[i].off { continue; }
            match apply(&self.items, i, body.clone()) {
                Ok(b) => body = b,
                Err(e) => { self.fail = Some((i, e)); break; }
            }
        }
        self.body = body;
        self.mesh = TriMesh::default();
        self.edges.clear();
        self.edge_mids.clear();
        self.face_pts.clear();
        self.volume = 0.0;
        self.bbox = [[0.0; 3]; 2];
        if let Some(b) = &self.body {
            if let Ok(m) = b.mesh(&solidcraft_kernel::MeshTolerance { chord: 0.05, angle: Some(0.2) }) {
                self.mesh.pos = m.positions.iter().map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect();
                self.mesh.tris = m.triangles.clone();
                self.mesh.tri_face = m.tri_face.clone();
            }
            if let Ok(es) = b.edges(0.05) {
                for e in es {
                    self.edges.push(e.points.iter().map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect());
                    self.edge_mids.push([e.mid.x, e.mid.y, e.mid.z]);
                }
            }
            if let Ok(fs) = b.faces(0.05) {
                let mut pts = vec![[0.0; 3]; fs.len()];
                for f in fs { if let Some(p) = pts.get_mut(f.index) { *p = [f.centroid.x, f.centroid.y, f.centroid.z]; } }
                self.face_pts = pts;
            }
            self.volume = b.volume_at(0.01).unwrap_or(0.0);
            let mut lo = [f64::MAX; 3];
            let mut hi = [f64::MIN; 3];
            for p in &self.mesh.pos { for k in 0..3 { lo[k] = lo[k].min(p[k] as f64); hi[k] = hi[k].max(p[k] as f64); } }
            if !self.mesh.pos.is_empty() { self.bbox = [lo, hi]; }
        }
        self.status = match &self.fail {
            Some((i, e)) => format!("Feature {} failed: {e}", i + 1),
            None => format!("{} features · {:.1} cm³ · {:.3} kg", self.items.len(), self.volume / 1000.0, self.volume * 1e-9 * density(&self.material)),
        };
    }

    fn simulate(&mut self, mut spec: Value) -> Result<Value, String> {
        if self.mesh.tris.is_empty() { return Err("model a part first".into()); }
        let dir = std::env::temp_dir();
        let stl = dir.join("cuba-sim.stl");
        let png = dir.join("cuba-sim.png");
        std::fs::write(&stl, stl_binary(&self.mesh)).map_err(ke)?;
        if !spec.is_object() { spec = json!({}); }
        spec["model"] = json!(stl.to_string_lossy());
        spec["png"] = json!(png.to_string_lossy());
        if spec.get("material").is_none() { spec["material"] = json!(self.material); }
        let out = std::process::Command::new(sim_exe()).arg("run").arg(spec.to_string()).output().map_err(|e| format!("simulator not found ({e}); put cuba.exe next to cuba-studio"))?;
        if !out.status.success() { return Err(String::from_utf8_lossy(&out.stderr).trim().to_string()); }
        let v: Value = serde_json::from_slice(&out.stdout).map_err(ke)?;
        self.sim = Some(v.clone());
        self.sim_png = png.exists().then(|| png.to_string_lossy().into_owned());
        self.status = "Simulation done".into();
        Ok(v)
    }
}

/// Solve a sketch's constraints in place; refuse a sketch whose constraints conflict.
pub fn solve_feature(f: &mut Feature) -> Result<(), String> {
    if let Feature::Sketch { shapes, constraints, .. } = f {
        if !constraints.is_empty() {
            let s = crate::sketch::solve(shapes, constraints)?;
            if !s.ok { return Err("sketch constraints conflict (over-constrained)".into()); }
        }
    }
    Ok(())
}

fn sim_exe() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("CUBA_SIM") { return p.into(); }
    if let Ok(me) = std::env::current_exe() {
        let d = me.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        for c in [d.join("cuba.exe"), d.join("cuba"), d.join("../../../target/release/cuba.exe"), d.join("../../../target/release/cuba")] {
            if c.exists() { return c; }
        }
    }
    "cuba".into()
}

pub fn stl_binary(m: &TriMesh) -> Vec<u8> {
    let mut b = vec![0u8; 80];
    b[..4].copy_from_slice(b"cuba");
    b.extend((m.tris.len() as u32).to_le_bytes());
    for t in &m.tris {
        let [a, c, d] = t.map(|i| m.pos[i as usize]);
        let u = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let v = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
        let mut n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-20);
        n.iter_mut().for_each(|x| *x /= l);
        for p in [n, a, c, d] { for x in p { b.extend(x.to_le_bytes()); } }
        b.extend([0, 0]);
    }
    b
}
