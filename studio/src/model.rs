//! Cuba's parametric document and command registry. GUI, CLI and MCP all call `Doc::run`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2, Vec3};
pub use solidcore_record::Plane as Plane3;
use solidcraft_kernel::{Body, BoolOp};
use std::f64::consts::{PI, TAU};
pub use crate::sketch::Con;
use crate::asm::{self, Mate, Part};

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
    /// Smooth curve through the points (exact cubic Béziers in the solid).
    Spline { pts: Vec<[f64; 2]>, #[serde(default = "yes")] closed: bool },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Feature {
    /// `frame`: a plane anywhere, at any angle (overrides `plane`; `offset` moves along its normal).
    /// `construction`: indices of shapes that only guide (centrelines, reference lines): kept for
    /// constraints, never made solid.
    Sketch { plane: PlaneSel, #[serde(default)] offset: f64, shapes: Vec<Shape2>, #[serde(default)] constraints: Vec<Con>,
        #[serde(default, skip_serializing_if = "Option::is_none")] frame: Option<Frame>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] construction: Vec<usize> },
    /// `taper_deg`: sides slope inward (+) or outward (−) like a moulded part. `through_all`: as far as
    /// the part goes (for cuts). `thin`: a wall of this thickness along the sketch lines instead of a
    /// filled profile (open lines work too).
    Extrude { sketch: usize, distance: f64, #[serde(default)] symmetric: bool, #[serde(default)] op: Op,
        #[serde(default, skip_serializing_if = "is_zero")] taper_deg: f64, #[serde(default, skip_serializing_if = "is_false")] through_all: bool, #[serde(default, skip_serializing_if = "is_zero")] thin: f64 },
    Revolve { sketch: usize, #[serde(default)] axis_x: bool, angle_deg: f64, #[serde(default)] op: Op },
    /// Sweep a sketch's profile along a 3D polyline path (first point should lie on the profile).
    /// `smooth`: the path is one smooth curve through its points (springs, cables, handles) instead of straight pieces.
    Sweep { sketch: usize, path: Vec<[f64; 3]>, #[serde(default)] bend: f64, #[serde(default)] twist_deg: f64, #[serde(default = "one")] scale: f64, #[serde(default)] op: Op, #[serde(default, skip_serializing_if = "is_false")] smooth: bool },
    /// Loft through the profiles of two or more sketches, in order.
    Loft { sketches: Vec<usize>, #[serde(default)] op: Op },
    /// Sweep a sketch's profile along a helix (springs, threads).
    Coil { sketch: usize, #[serde(default)] origin: [f64; 3], #[serde(default)] axis: Axis, pitch: f64, turns: f64, #[serde(default)] op: Op },
    /// Box from `corner` by `size`, then turned by `rot` (degrees about X, then Y, then Z) around `corner`.
    Box { corner: [f64; 3], size: [f64; 3], #[serde(default, skip_serializing_if = "zero3")] rot: [f64; 3], #[serde(default)] op: Op },
    /// Cylinder from `base` along `axis`, or along any direction `dir` when given.
    Cylinder { base: [f64; 3], #[serde(default)] axis: Axis, #[serde(default, skip_serializing_if = "Option::is_none")] dir: Option<[f64; 3]>, radius: f64, height: f64, #[serde(default)] op: Op },
    /// Move the whole part so far: turn by `rot` (degrees about X, then Y, then Z, around the origin), then shift by `at`.
    Move { #[serde(default)] at: [f64; 3], #[serde(default)] rot: [f64; 3] },
    Sphere { center: [f64; 3], radius: f64, #[serde(default)] op: Op },
    Torus { center: [f64; 3], major: f64, minor: f64, #[serde(default)] op: Op },
    /// Hole drilled from `at` against `axis`; `thread` (M2..M24) sets the tap drill size; `kind` adds a counterbore/countersink.
    /// `dir`: the hole axis at any angle (overrides `axis`); like `axis` it points out of the part, so the hole goes in from `at` the opposite way.
    Hole { at: [f64; 3], #[serde(default)] axis: Axis, diameter: f64, depth: f64, #[serde(default)] kind: HoleKind, #[serde(default)] thread: String,
        #[serde(default, skip_serializing_if = "Option::is_none")] dir: Option<[f64; 3]> },
    /// `names`: what each picked edge is, filled in when built (see names.rs); finds it again after edits.
    Fillet { radius: f64, #[serde(default)] edges: Vec<[f64; 3]>, #[serde(default, skip_serializing_if = "Vec::is_empty")] names: Vec<String> },
    /// `distance2`: a different setback on the second face (an unequal chamfer).
    Chamfer { distance: f64, #[serde(default)] edges: Vec<[f64; 3]>, #[serde(default, skip_serializing_if = "Vec::is_empty")] names: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] distance2: Option<f64> },
    /// A fillet whose radius changes along one straight edge: `radii` = [position 0..1 from the end
    /// nearest `start`, radius]; straight between them, or `smooth`. One end may be 0.
    VariableFillet { edge: [f64; 3], start: [f64; 3], radii: Vec<[f64; 2]>, #[serde(default)] smooth: bool },
    /// A thin shell lofted through the curves of two or more sketches (open or closed), thickened
    /// into a solid: canopies, ducts, hulls, shrouds.
    SurfaceLoft { sketches: Vec<usize>, thickness: f64, #[serde(default)] symmetric: bool, #[serde(default)] op: Op },
    Shell { thickness: f64, #[serde(default)] open: Vec<[f64; 3]>, #[serde(default, skip_serializing_if = "Vec::is_empty")] names: Vec<String> },
    /// `features`: the earlier steps to repeat (each copy applied with that step's own Join/Cut);
    /// empty = copy the whole part so far (files from 1.0).
    /// `count2`/`step2`: a second direction, for a grid (count × count2 copies in all).
    Pattern { count: u32, step: [f64; 3], #[serde(default, skip_serializing_if = "Vec::is_empty")] features: Vec<usize>,
        #[serde(default = "one_u", skip_serializing_if = "is_one")] count2: u32, #[serde(default, skip_serializing_if = "zero3")] step2: [f64; 3] },
    /// `center`: a point on the axis (a bolt circle round an off-centre bore); the origin by default.
    CircularPattern { count: u32, #[serde(default)] axis: Axis, #[serde(default = "full")] angle_deg: f64, #[serde(default, skip_serializing_if = "Vec::is_empty")] features: Vec<usize>,
        #[serde(default, skip_serializing_if = "zero3")] center: [f64; 3] },
    /// `offset`: the mirror plane moved along its normal (mirror across the part's middle, not the origin).
    Mirror { plane: PlaneSel, #[serde(default, skip_serializing_if = "Vec::is_empty")] features: Vec<usize>, #[serde(default, skip_serializing_if = "is_zero")] offset: f64 },
    /// Sheet metal part from an open line in a sketch (the sheet's middle): thickness, inside bend radius,
    /// width (extruded from the sketch plane) and K-factor for the flat length.
    /// Move faces (points on them) along their normals; the neighbours stretch to follow.
    PushPull { faces: Vec<[f64; 3]>, distance: f64, #[serde(default, skip_serializing_if = "Vec::is_empty")] names: Vec<String> },
    /// Tilt faces by an angle away from the pull direction, hinged on the neutral plane (moulding draft).
    Draft { faces: Vec<[f64; 3]>, angle_deg: f64, #[serde(default)] pull: Axis, #[serde(default)] neutral: f64, #[serde(default, skip_serializing_if = "Vec::is_empty")] names: Vec<String> },
    /// Delete faces and heal the gap by growing the neighbours (remove a hole, a fillet, a boss).
    DeleteFace { faces: Vec<[f64; 3]>, #[serde(default, skip_serializing_if = "Vec::is_empty")] names: Vec<String> },
    /// Cut the solid with a plane (perpendicular to the chosen plane's normal at offset) and keep one side.
    Split { plane: PlaneSel, #[serde(default)] offset: f64, #[serde(default)] flip: bool },
    /// Solids from a STEP (.step/.stp) or IGES (.igs/.iges) file made in other CAD.
    /// `body`: only that solid of the file (0-based); none = every solid, joined.
    Import { path: String, #[serde(default)] op: Op, #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<usize> },
    SheetMetal { sketch: usize, thickness: f64, #[serde(default)] bend_radius: f64, width: f64, #[serde(default = "kfac")] k_factor: f64, #[serde(default)] op: Op },
    /// A real modelled ISO metric thread (60° flanks, flat crest and root). `at`: centre of the
    /// cylinder's end where the thread starts; `dir`: along the cylinder into the part. External: cut
    /// into a shaft of the thread's size. `internal`: cut into the wall of a hole (drill it at the tap
    /// size first, e.g. a Hole with `thread`). `thread` M2..M24 (coarse pitch), or `diameter` + `pitch`.
    Thread { at: [f64; 3], dir: [f64; 3], #[serde(default)] thread: String, #[serde(default)] diameter: f64, #[serde(default)] pitch: f64, length: f64, #[serde(default)] internal: bool },
    /// Raise a flat or curved face into a smooth dome of `height` (negative = dish).
    Dome { face: [f64; 3], height: f64, #[serde(default)] spherical: bool, #[serde(default, skip_serializing_if = "Option::is_none")] names: Option<String> },
    /// Copies along a path of points, evenly spaced from the first point to the last; `align` turns
    /// each copy with the path. `features` as in Pattern.
    PathPattern { path: Vec<[f64; 3]>, count: u32, #[serde(default)] align: bool, #[serde(default, skip_serializing_if = "Vec::is_empty")] features: Vec<usize> },
    /// Scale the part so far about `center` (per axis when the three factors differ).
    Scale { factor: [f64; 3], #[serde(default)] center: [f64; 3] },
    /// A screw boss for plastic parts: a post from `at` (its top centre) down `height` along −`axis`
    /// (or `dir`) to the floor, with a screw hole, moulding draft and optional gusset ribs around it.
    Boss { at: [f64; 3], #[serde(default)] axis: Axis, #[serde(default, skip_serializing_if = "Option::is_none")] dir: Option<[f64; 3]>, height: f64, outer_d: f64, hole_d: f64,
        #[serde(default)] hole_depth: f64, #[serde(default)] draft_deg: f64, #[serde(default)] ribs: u32, #[serde(default)] rib_thickness: f64 },
    /// A stiffening rib from an open line in a sketch: a wall of `thickness` grown from the sketch plane
    /// into the part (`flip` = the other way) until it meets the part's outer box, joined to the part.
    Rib { sketch: usize, thickness: f64, #[serde(default)] flip: bool },
}
fn kfac() -> f64 { 0.44 }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "style")]
pub enum HoleKind { #[default] Simple, Counterbore { head_d: f64, head_depth: f64 }, Countersink { head_d: f64, #[serde(default = "ninety")] angle_deg: f64 } }
fn ninety() -> f64 { 90.0 }

/// ISO metric coarse thread: (name, tap drill mm).
pub const THREADS: [(&str, f64); 12] = [("M2", 1.6), ("M2.5", 2.05), ("M3", 2.5), ("M4", 3.3), ("M5", 4.2), ("M6", 5.0), ("M8", 6.8), ("M10", 8.5), ("M12", 10.2), ("M16", 14.0), ("M20", 17.5), ("M24", 21.0)];


fn full() -> f64 { 360.0 }
fn one_u() -> u32 { 1 }
fn is_one(n: &u32) -> bool { *n == 1 }
fn one() -> f64 { 1.0 }
fn is_false(b: &bool) -> bool { !*b }
fn is_zero(x: &f64) -> bool { *x == 0.0 }
fn yes() -> bool { true }

impl Feature {
    pub fn name(&self) -> &'static str {
        match self {
            Feature::Sketch { .. } => "Sketch", Feature::Extrude { .. } => "Extrude", Feature::Revolve { .. } => "Revolve",
            Feature::Sweep { .. } => "Sweep", Feature::Loft { .. } => "Loft", Feature::Coil { .. } => "Coil",
            Feature::Box { .. } => "Box", Feature::Cylinder { .. } => "Cylinder", Feature::Sphere { .. } => "Sphere",
            Feature::Torus { .. } => "Torus", Feature::Hole { .. } => "Hole", Feature::Fillet { .. } => "Fillet",
            Feature::Chamfer { .. } => "Chamfer", Feature::VariableFillet { .. } => "Variable fillet", Feature::SurfaceLoft { .. } => "Surface loft", Feature::Thread { .. } => "Thread", Feature::Dome { .. } => "Dome", Feature::PathPattern { .. } => "Path pattern", Feature::Scale { .. } => "Scale", Feature::Boss { .. } => "Screw boss", Feature::Rib { .. } => "Rib", Feature::Shell { .. } => "Shell", Feature::Pattern { .. } => "Linear pattern",
            Feature::CircularPattern { .. } => "Circular pattern", Feature::Mirror { .. } => "Mirror", Feature::SheetMetal { .. } => "Sheet metal", Feature::Import { .. } => "Import", Feature::PushPull { .. } => "Push/pull", Feature::Draft { .. } => "Draft", Feature::DeleteFace { .. } => "Delete face", Feature::Split { .. } => "Split", Feature::Move { .. } => "Move",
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
    /// Move a step to another place in the history (sketch references follow it).
    Reorder { index: usize, to: usize },
    Undo,
    Redo,
    New,
    Material { name: String },
    ExportStl { path: String },
    ExportStep { path: String },
    /// 3MF for 3D printing slicers: one object per visible part, with its name.
    Export3mf { path: String },
    /// A4 SVG drawing: front, top, right and iso views with hidden lines and overall sizes.
    ExportDrawing { path: String },
    Save { path: String },
    /// PNG picture of every visible part (so an agent can look at its work).
    Render { path: String, #[serde(default)] view: String, #[serde(default = "px800")] size: u32 },
    Load { path: String },
    /// Spec as `cuba run` takes it, without `model`/`material` (filled in from the part).
    Info,
    /// Assembly: a new empty part, which becomes the one being edited.
    AddPart { #[serde(default)] name: Option<String> },
    /// Edit another part (the feature commands work on this one).
    SelectPart { index: usize },
    /// Change a part's name, placement (at mm, rot degrees about X then Y then Z), grounding or visibility.
    SetPart { index: usize, #[serde(default)] name: Option<String>, #[serde(default)] at: Option<[f64; 3]>, #[serde(default)] rot: Option<[f64; 3]>, #[serde(default)] fixed: Option<bool>, #[serde(default)] hidden: Option<bool> },
    CopyPart { index: usize },
    DeletePart { index: usize },
    /// Bring the parts of another .cuba file into this assembly.
    ImportPart { path: String },
    AddMate { mate: Mate },
    EditMate { index: usize, mate: Mate },
    DeleteMate { index: usize },
    /// Overlap volume between every pair of visible parts.
    Interference,
}

#[derive(Clone, Debug, Default)]
pub struct TriMesh {
    pub pos: Vec<[f32; 3]>,
    pub tris: Vec<[u32; 3]>,
    pub tri_face: Vec<u32>,
}

/// A part other than the one being edited, built once from its features.
#[derive(Default, Clone)]
pub struct PartCache {
    pub key: Option<(Vec<Item>, String)>,
    pub body: Option<Body>,
    pub mesh: TriMesh,
    pub edges: Vec<Vec<[f32; 3]>>,
    pub volume: f64,
    pub fail: Option<(usize, String)>,
}

#[derive(Clone)]
struct Snap { parts: Vec<Part>, active: usize, mates: Vec<Mate> }

/// Where a build shows its progress: (part, its solid so far as triangles, final or not).
pub type Live = std::sync::Arc<dyn Fn(usize, TriMesh, bool) + Send + Sync>;

#[derive(Default)]
pub struct Doc {
    /// Assembly parts; `parts[active]` is the one in `items`/`material` (kept in step by `sync`).
    pub parts: Vec<Part>,
    pub active: usize,
    pub mates: Vec<Mate>,
    pub cache: Vec<PartCache>,
    pub asm: asm::Report,
    pub asm_err: Option<String>,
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
    undo: Vec<Snap>,
    redo: Vec<Snap>,
    /// Set by the window while one number field is typed in or dragged: an Edit of the same step as
    /// the last command joins that command's undo step instead of making one per keystroke.
    pub merge_edit: bool,
    last_edit: Option<usize>,
    /// How many undo steps deep the history is (not capped like the undo list): the window marks it
    /// to go back exactly to a point.
    pub depth: u64,
    /// Solid after each feature of the edited part, keyed by a hash of the history up to it:
    /// an edit replays only from the first changed feature.
    steps: Vec<(u64, Option<Body>, bool)>,
    /// The step cache's key of the solid `body` is (the last step that made it), when known.
    body_key: Option<u128>,
    /// Face names of each step's solid (names.rs), and a warning per step when a pick fell back.
    step_names: Vec<Option<std::sync::Arc<Vec<String>>>>,
    step_warn: Vec<Option<String>>,
    /// Batch mode (scripts): skip meshing and measuring between commands; `refresh` catches up.
    pub defer: bool,
    /// Batched booleans allowed (switched off for a replay after a failure, so results never get worse).
    no_batch: bool,
    stale: bool,
    /// Counts the edits that made the model out of date: a build started at one count is current
    /// only if no edit came after it.
    gen: u64,
    /// Shows the solid while it is being built (cuba play): a rough mesh now and then, made on a
    /// thread of its own so the build never waits for it.
    pub live: Option<Live>,
    live_part: usize,
    live_busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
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

const SWEEP_HELP: &str = "the sweep could not be made: the profile has open, crossing or overlapping curves, or the path bends tighter than the profile. Sweep one clean closed shape, or give the path a larger bend radius";
/// A kernel message meant for its developers (internal names, stages) is replaced by `help`.
fn plain(m: String, help: &str) -> String {
    if ["SmApi", "solidcore", "manifold_boolean", "SMLib", ":p4:", "boolean:merge"].iter().any(|k| m.contains(k)) { help.to_string() } else { m }
}

/// A sketch plane anywhere: through `origin`, facing `normal`; its x axis along `x` (projected
/// onto the plane), or level (horizontal) when not given.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame { #[serde(default)] pub origin: [f64; 3], #[serde(default = "up")] pub normal: [f64; 3], #[serde(default, skip_serializing_if = "Option::is_none")] pub x: Option<[f64; 3]>,
    /// A plane through three points instead: origin at the first, X toward the second.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub through: Option<[[f64; 3]; 3]> }
fn up() -> [f64; 3] { [0.0, 0.0, 1.0] }

/// The plane a sketch is drawn on.
pub fn sketch_plane(p: PlaneSel, off: f64, frame: Option<&Frame>) -> Plane {
    let Some(f) = frame else { return plane_of(p, off) };
    let f = &match f.through {
        Some([a, b, c]) => {
            let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
            Frame { origin: a, normal: [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]], x: Some(u), through: None }
        }
        None => f.clone(),
    };
    let unit = |a: [f64; 3]| { let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-12); [a[0] / l, a[1] / l, a[2] / l] };
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let n = unit(f.normal);
    let x = match f.x {
        Some(x) if (dot(unit(x), n)).abs() < 0.999 => { let d = dot(x, n); unit([x[0] - n[0] * d, x[1] - n[1] * d, x[2] - n[2] * d]) }
        _ if n[2].abs() < 0.999 => unit(cross([0.0, 0.0, 1.0], n)),
        _ => [1.0, 0.0, 0.0],
    };
    let y = cross(n, x);
    let o = [f.origin[0] + n[0] * off, f.origin[1] + n[1] * off, f.origin[2] + n[2] * off];
    let mut pl = Plane::XY;
    pl.origin = Vec3::new(o[0], o[1], o[2]);
    pl.x = Vec3::new(x[0], x[1], x[2]);
    pl.y = Vec3::new(y[0], y[1], y[2]);
    pl
}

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
            Shape2::Poly { .. } | Shape2::Spline { .. } => self.points().iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]),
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
            Shape2::Spline { ref pts, closed } => {
                if !closed { return Err("open sketch curve".into()); }
                if pts.len() < 3 { return Err("a closed spline needs at least 3 points".into()); }
                let bz = crate::geom2::spline_bez(pts, true);
                let s = self.points();
                let area: f64 = (0..s.len()).map(|i| { let (a, b) = (s[i], s[(i + 1) % s.len()]); a[0] * b[1] - b[0] * a[1] }).sum();
                let v = |p: [f64; 2]| Vec2::new(p[0], p[1]);
                let segs: Vec<Seg2> = if area >= 0.0 { bz.iter().map(|b| Seg2::Cubic { p0: v(b[0]), p1: v(b[1]), p2: v(b[2]), p3: v(b[3]) }).collect() }
                    else { bz.iter().rev().map(|b| Seg2::Cubic { p0: v(b[3]), p1: v(b[2]), p2: v(b[1]), p3: v(b[0]) }).collect() };
                Loop2 { segs }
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
            Shape2::Spline { ref pts, closed } => crate::geom2::spline_points(pts, closed),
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

/// Walls of thickness `t` along each shape: a closed shape becomes a ring (half inside, half
/// outside its line), an open line a strip centred on it.
fn thin_regions(shapes: &[Shape2], t: f64) -> Result<Vec<Region2>, String> {
    let mut out = Vec::new();
    for s in shapes {
        let open = matches!(s, Shape2::Poly { closed: false, .. } | Shape2::Spline { closed: false, .. });
        if open {
            match s {
                Shape2::Spline { pts, .. } => out.push(Region2 { outer: thin_spline(pts, t)?, holes: vec![] }),
                _ => out.extend(regions(&[crate::geom2::thin_line(s, t)?])?),
            }
        } else {
            let outer = crate::geom2::offset(s, t / 2.0)?.outline()?;
            let inner = crate::geom2::offset(s, -t / 2.0)?.outline()?;
            out.push(Region2 { outer, holes: vec![reversed(&inner)] });
        }
    }
    if out.is_empty() { return Err("the sketch has nothing to thicken".into()); }
    Ok(out)
}

/// The outline of a wall `t` thick along an open spline: a smooth curve on each side, square ends.
fn thin_spline(pts: &[[f64; 2]], t: f64) -> Result<Loop2, String> {
    let v = |p: [f64; 2]| Vec2::new(p[0], p[1]);
    let side = |h: f64| -> Result<Vec<[[f64; 2]; 4]>, String> {
        let mut out = Vec::new();
        for b in crate::geom2::spline_bez(pts, false) {
            // The curve moved sideways by `h` at parameter `u`, and its derivative there.
            let at = |u: f64| -> Result<([f64; 2], [f64; 2]), String> {
                let w = 1.0 - u;
                let p = [0, 1].map(|k| w * w * w * b[0][k] + 3.0 * w * w * u * b[1][k] + 3.0 * w * u * u * b[2][k] + u * u * u * b[3][k]);
                let d = [0, 1].map(|k| 3.0 * (w * w * (b[1][k] - b[0][k]) + 2.0 * w * u * (b[2][k] - b[1][k]) + u * u * (b[3][k] - b[2][k])));
                let e = [0, 1].map(|k| 6.0 * (w * (b[2][k] - 2.0 * b[1][k] + b[0][k]) + u * (b[3][k] - 2.0 * b[2][k] + b[1][k])));
                let l = d[0].hypot(d[1]);
                if l < 1e-9 { return Err("two points of the curve are at the same place".into()); }
                let f = 1.0 - h * (d[0] * e[1] - d[1] * e[0]) / (l * l * l);
                if f <= 1e-3 { return Err("the curve bends too tightly for this wall: make the wall thinner".into()); }
                Ok(([p[0] - h * d[1] / l, p[1] + h * d[0] / l], [d[0] * f, d[1] * f]))
            };
            // As few pieces as keep within 2 microns of the true curve: every piece is a face.
            let mut n = 1;
            loop {
                let k = 1.0 / n as f64;
                let (mut c, mut off) = (Vec::new(), 0.0f64);
                for i in 0..n {
                    let ((p, dp), (q, dq)) = (at(i as f64 * k)?, at((i + 1) as f64 * k)?);
                    let b = [p, [p[0] + dp[0] * k / 3.0, p[1] + dp[1] * k / 3.0], [q[0] - dq[0] * k / 3.0, q[1] - dq[1] * k / 3.0], q];
                    for u in [0.25, 0.5, 0.75] {
                        let (w, (r, d)) = (1.0 - u, at((i as f64 + u) * k)?);
                        let g = [0, 1].map(|j| w * w * w * b[0][j] + 3.0 * w * w * u * b[1][j] + 3.0 * w * u * u * b[2][j] + u * u * u * b[3][j] - r[j]);
                        off = off.max((g[0] * d[1] - g[1] * d[0]).abs() / d[0].hypot(d[1]).max(1e-12));
                    }
                    c.push(b);
                }
                if off < 0.002 || n >= 16 { out.extend(c); break; }
                n += 1;
            }
        }
        Ok(out)
    };
    let (right, left) = (side(-t / 2.0)?, side(t / 2.0)?);
    let (Some(r0), Some(r1), Some(l0), Some(l1)) = (right.first(), right.last(), left.first(), left.last()) else { return Err("the curve needs at least 2 points".into()) };
    let (from, to) = (Seg2::Line { a: v(l0[0]), b: v(r0[0]) }, Seg2::Line { a: v(r1[3]), b: v(l1[3]) });
    let mut segs: Vec<Seg2> = right.iter().map(|c| Seg2::Cubic { p0: v(c[0]), p1: v(c[1]), p2: v(c[2]), p3: v(c[3]) }).collect();
    segs.push(to);
    segs.extend(left.iter().rev().map(|c| Seg2::Cubic { p0: v(c[3]), p1: v(c[2]), p2: v(c[1]), p3: v(c[0]) }));
    segs.push(from);
    Ok(Loop2 { segs })
}

/// A shape as a chain of sketch segments, open or closed (for surfaces).
fn chain(s: &Shape2) -> Result<Vec<Seg2>, String> {
    let v = |p: [f64; 2]| Vec2::new(p[0], p[1]);
    Ok(match s {
        Shape2::Poly { closed: false, .. } => crate::geom2::to_loop(&crate::geom2::segs(s)).segs,
        Shape2::Spline { pts, closed: false } => crate::geom2::spline_bez(pts, false).iter().map(|b| Seg2::Cubic { p0: v(b[0]), p1: v(b[1]), p2: v(b[2]), p3: v(b[3]) }).collect(),
        _ => s.outline()?.segs,
    })
}

/// A sketch's shapes without its construction geometry.
pub fn solid_shapes(shapes: &[Shape2], construction: &[usize]) -> Vec<Shape2> {
    shapes.iter().enumerate().filter(|(k, _)| !construction.contains(k)).map(|(_, s)| s.clone()).collect()
}

/// Shapes inside another shape become its holes (one level deep).
pub fn regions(shapes: &[Shape2]) -> Result<Vec<Region2>, String> {
    let mut idx: Vec<usize> = (0..shapes.len()).collect();
    let area = |s: &Shape2| { let b = s.bbox(); (b[2] - b[0]) * (b[3] - b[1]) };
    idx.sort_by(|&a, &b| area(&shapes[b]).total_cmp(&area(&shapes[a])));
    let mut out: Vec<(Region2, [f64; 4])> = Vec::new();
    for i in idx {
        let s = &shapes[i];
        if matches!(s, Shape2::Poly { closed: false, .. } | Shape2::Spline { closed: false, .. }) { continue; }
        let b = s.bbox();
        let lp = s.outline()?;
        if let Some(r) = out.iter_mut().find(|(_, o)| b[0] > o[0] && b[1] > o[1] && b[2] < o[2] && b[3] < o[3]) {
            r.0.holes.push(reversed(&lp));
        } else {
            out.push((Region2 { outer: lp, holes: vec![] }, b));
        }
    }
    if out.is_empty() { return Err(if shapes.is_empty() { "sketch is empty" } else { "the lines are open: close the outline, or give Extrude a thin wall" }.into()); }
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

/// Extrude sketch regions. A region with many holes (a perforated plate) is the outline's prism
/// minus all hole prisms in one boolean, built on every core: the kernel's extrude of one face
/// with hundreds of inner loops is far slower (400 holes: 22 s against about 1 s).
fn extrude_regions(pl: &Plane, rg: &[Region2], s: f64, e: f64) -> Result<Body, String> {
    const MANY: usize = 12;
    if std::env::var_os("CUBA_OLD_EXTRUDE").is_some() || rg.iter().all(|r| r.holes.len() < MANY) {
        return join_all(solidcraft_kernel::extrude(pl, rg, s, e).map_err(ke)?);
    }
    let mut solids = Vec::new();
    for r in rg {
        if r.holes.len() < MANY { solids.extend(solidcraft_kernel::extrude(pl, std::slice::from_ref(r), s, e).map_err(ke)?); continue; }
        let outer = join_all(solidcraft_kernel::extrude(pl, &[Region2 { outer: r.outer.clone(), holes: vec![] }], s, e).map_err(ke)?)?;
        // Hole prisms a little longer than the plate, so the cut leaves no skin.
        let (hs, he) = (s - 0.01 * (e - s).abs().max(1.0), e + 0.01 * (e - s).abs().max(1.0));
        let holes: Vec<Region2> = r.holes.iter().map(|h| Region2 { outer: reversed(h), holes: vec![] }).collect();
        let threads = crate::plat::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 16);
        let chunk = holes.len().div_ceil(threads).max(1);
        let parts: Vec<Result<Body, String>> = crate::plat::thread::scope(|sc| {
            let hs_: Vec<_> = holes.chunks(chunk).map(|c| sc.spawn(move || join_all(solidcraft_kernel::extrude(pl, c, hs, he).map_err(ke)?))).collect();
            hs_.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("hole thread failed".into()))).collect()
        });
        let tool = join_all(parts.into_iter().collect::<Result<Vec<_>, _>>()?)?;
        solids.push(combine(Some(outer), tool, Op::Cut)?.ok_or("the holes took the whole plate")?);
    }
    join_all(solids)
}

/// One smooth curve through the points (Catmull–Rom, as cubic Bézier spans): one span per point
/// gap, so a helix of 48 points is swept as one tangent-continuous path.
fn smooth_path(p: &[[f64; 3]]) -> Result<Vec<solidcraft_kernel::PathSeg>, String> {
    let n = p.len();
    let at = |i: isize| p[i.clamp(0, n as isize - 1) as usize];
    let mut out = Vec::with_capacity(n - 1);
    for i in 0..n as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        let c1 = [b[0] + (c[0] - a[0]) / 6.0, b[1] + (c[1] - a[1]) / 6.0, b[2] + (c[2] - a[2]) / 6.0];
        let c2 = [c[0] - (d[0] - b[0]) / 6.0, c[1] - (d[1] - b[1]) / 6.0, c[2] - (d[2] - b[2]) / 6.0];
        let z = solidcraft_kernel::SpaceBezier::cubic([v3(b), v3(c1), v3(c2), v3(c)]).ok_or_else(|| format!("sweep path points {} and {} are the same", i + 1, i + 2))?;
        out.push(solidcraft_kernel::PathSeg::Bezier(z));
    }
    Ok(out)
}

/// A 3D polyline with every inner corner rounded to radius `r` (0 = sharp), as kernel path pieces.
fn bent_path(p: &[[f64; 3]], r: f64) -> Result<Vec<solidcraft_kernel::PathSeg>, String> {
    use solidcraft_kernel::PathSeg;
    let d = |a: [f64; 3], b: [f64; 3]| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = |a: [f64; 3]| (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let u = |a: [f64; 3]| { let n = l(a).max(1e-12); a.map(|x| x / n) };
    let at = |p: [f64; 3], v: [f64; 3], t: f64| [p[0] + v[0] * t, p[1] + v[1] * t, p[2] + v[2] * t];
    let mut out = Vec::new();
    let mut cur = p[0];
    for i in 1..p.len() {
        let next = p[i];
        if r > 0.0 && i + 1 < p.len() {
            let (a, w) = (u(d(p[i - 1], next)), u(d(next, p[i + 1])));
            let cos = (a[0] * w[0] + a[1] * w[1] + a[2] * w[2]).clamp(-1.0, 1.0);
            let th = cos.acos();
            if th > 1e-6 {
                if th > std::f64::consts::PI - 1e-6 { return Err(format!("sweep path turns back on itself at point {}", i + 1)); }
                let t = r * (th / 2.0).tan();
                if t > l(d(cur, next)) + 1e-9 || t > l(d(next, p[i + 1])) / if i + 2 < p.len() { 2.0 } else { 1.0 } + 1e-9 {
                    return Err(format!("bend radius too big for the path at point {}", i + 1));
                }
                let (s, e) = (at(next, a, -t), at(next, w, t));
                if l(d(cur, s)) > 1e-9 { out.push(PathSeg::Line { a: v3(cur), b: v3(s) }); }
                let bis = u(d(a, w));
                let c = at(next, bis, r / (th / 2.0).cos());
                let ax = u([a[1] * w[2] - a[2] * w[1], a[2] * w[0] - a[0] * w[2], a[0] * w[1] - a[1] * w[0]]);
                out.push(PathSeg::Arc { a: v3(s), center: v3(c), axis: v3(ax), angle: th });
                cur = e;
                continue;
            }
        }
        if l(d(cur, next)) > 1e-9 { out.push(PathSeg::Line { a: v3(cur), b: v3(next) }); }
        cur = next;
    }
    Ok(out)
}

/// The cross-section and flat length of sheet metal feature `i`.
fn sheet_of(items: &[Item], i: usize) -> Result<(Plane, Shape2, f64), String> {
    let Feature::SheetMetal { sketch, thickness, bend_radius, k_factor, .. } = &items[i].f else { return Err("not sheet metal".into()) };
    let Some(Feature::Sketch { plane, offset, shapes, frame, .. }) = items.get(*sketch).filter(|_| *sketch < i).map(|it| &it.f) else { return Err(format!("feature {} is not an earlier sketch", sketch + 1)) };
    let line = shapes.iter().find(|s| matches!(s, Shape2::Poly { closed: false, .. })).ok_or("sheet metal needs an open line in its sketch (Line tool, Enter to finish)")?;
    let (prof, flat) = crate::geom2::sheet_profile(line, *thickness, *bend_radius, *k_factor)?;
    Ok((sketch_plane(*plane, *offset, frame.as_ref()), prof, flat))
}

/// The solid a hole removes (drill, plus counterbore or countersink head).
fn hole_tool(f: &Feature) -> Result<Body, String> {
    let Feature::Hole { at, axis, diameter, depth, kind, thread, dir } = f else { return Err("not a hole".into()) };
    let a = match dir {
        Some(d) => { let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(); if l < 1e-12 { return Err("hole dir is zero".into()); } Vec3::new(d[0] / l, d[1] / l, d[2] / l) }
        None => axis_v(*axis),
    };
    let d = if thread.is_empty() { *diameter } else { tap_drill(thread)? };
    let along = |t: f64| Vec3::new(at[0] - a.x * t, at[1] - a.y * t, at[2] - a.z * t);
    let mut cutters = vec![solidcraft_kernel::cylinder(along(*depth), a, d / 2.0, *depth + 1e-3).map_err(ke)?];
    match kind {
        HoleKind::Simple => {}
        HoleKind::Counterbore { head_d, head_depth } => {
            if *head_d <= d || *head_depth <= 0.0 { return Err("counterbore must be wider than the hole and have depth".into()); }
            cutters.push(solidcraft_kernel::cylinder(along(*head_depth), a, head_d / 2.0, head_depth + 1e-3).map_err(ke)?);
        }
        HoleKind::Countersink { head_d, angle_deg } => {
            if *head_d <= d || *angle_deg <= 1.0 || *angle_deg >= 179.0 { return Err("countersink must be wider than the hole, angle 1..179".into()); }
            let tn = (angle_deg.to_radians() / 2.0).tan();
            let h = (head_d - d) / 2.0 / tn;
            let (e, base) = (0.01, sketch_plane(PlaneSel::XY, 0.0, Some(&Frame { origin: [0.0; 3], normal: [a.x, a.y, a.z], x: None, through: None })));
            // Loft between parallel circles = the cone (planes oriented so their normal points along the axis).
            let mut top = base;
            let n = Vec3::new(top.x.y * top.y.z - top.x.z * top.y.y, top.x.z * top.y.x - top.x.x * top.y.z, top.x.x * top.y.y - top.x.y * top.y.x);
            if n.x * a.x + n.y * a.y + n.z * a.z < 0.0 { top.y = Vec3::new(-top.y.x, -top.y.y, -top.y.z); }
            let mut bot = top;
            top.origin = along(-e);
            bot.origin = along(h);
            let circ = |r: f64| Region2 { outer: Loop2::circle(Vec2::new(0.0, 0.0), r), holes: vec![] };
            let cone = solidcraft_kernel::loft_regions(&[(bot, circ(d / 2.0)), (top, circ(head_d / 2.0 + e * tn))]).map_err(ke)?;
            cutters.push(cone);
        }
    }
    join_all(cutters)
}

/// A pattern or mirror: with no `features`, the whole part so far plus its copies; otherwise each
/// listed earlier step's own tool solid, copied, and applied with that step's Join/Cut/Intersect.
fn repeat(items: &[Item], i: usize, features: &[usize], body: Option<Body>, copies: &dyn Fn(&Body) -> Result<Vec<Body>, String>) -> Result<Option<Body>, String> {
    if features.is_empty() {
        let b = need(&body)?;
        let mut v = vec![b.clone()];
        v.extend(copies(b)?);
        return Ok(Some(join_all(v)?));
    }
    let mut body = body;
    // In the order they were made, whatever order they were listed in: a hole listed before the
    // boss it goes through would be filled again by the next boss.
    let mut order = features.to_vec();
    order.sort_unstable();
    order.dedup();
    for j in order {
        if j >= i { return Err(format!("a pattern can only repeat earlier steps (step {} is not before it)", j + 1)); }
        if items[j].off { continue; }
        // Already part of a listed pattern of it: copying it again would only double the work.
        if features.iter().any(|&k| k != j && k < i && repeats(items, k, j)) { continue; }
        for (tools, op) in tool_bodies(items, j)? {
        let mut cs = Vec::new();
        for t in &tools { cs.extend(copies(t)?); }
        if cs.is_empty() { continue; }
        body = match (body, op) {
            // Joined copies: the part and every copy in one union (each piece in about log2(n)
            // unions), not the copies first and then the part with all of them.
            (Some(b), Op::Join) if std::env::var_os("CUBA_OLD_PATTERN").is_none() => {
                let mut all = vec![b];
                all.extend(cs);
                Some(join_all(all)?)
            }
            (body, op) => combine(body, join_all(cs)?, op)?,
        };
        }
    }
    Ok(body)
}

/// The steps a pattern or mirror repeats (none for any other step, or when it repeats the whole part).
fn pattern_of(f: &Feature) -> Option<&[usize]> {
    match f {
        Feature::Pattern { features, .. } | Feature::CircularPattern { features, .. } | Feature::Mirror { features, .. } | Feature::PathPattern { features, .. } if !features.is_empty() => Some(features),
        _ => None,
    }
}
/// Whether pattern step `k` repeats step `j`, itself or through another pattern.
fn repeats(items: &[Item], k: usize, j: usize) -> bool {
    items.get(k).filter(|it| !it.off).and_then(|it| pattern_of(&it.f)).is_some_and(|v| v.iter().any(|&q| q < k && (q == j || repeats(items, q, j))))
}

/// Everything step `j` adds or removes. A pattern or mirror stands for its steps and all their copies,
/// so a ring of holes can be mirrored to the other flange, or a row of slots turned round a hub.
fn tool_bodies(items: &[Item], j: usize) -> Result<Vec<(Vec<Body>, Op)>, String> {
    let Some(src) = pattern_of(&items[j].f) else { return tool_body(items, j).map(|(b, op)| vec![(vec![b], op)]) };
    let copies = copier(&items[j].f)?;
    let mut src = src.to_vec();
    src.sort_unstable();
    src.dedup();
    let mut out = Vec::new();
    for k in src {
        if k >= j { return Err(format!("a pattern can only repeat earlier steps (step {} is not before it)", k + 1)); }
        if items[k].off { continue; }
        for (mut v, op) in tool_bodies(items, k)? {
            let mut more = Vec::new();
            for b in &v { more.extend(copies(b)?); }
            v.extend(more);
            if v.len() > 2000 { return Err(format!("step {} already makes {} copies: too many to repeat again", j + 1, v.len())); }
            out.push((v, op));
        }
    }
    Ok(out)
}

/// How a pattern or mirror step places its copies of a solid (the original is not one of them).
fn copier(f: &Feature) -> Result<Box<dyn Fn(&Body) -> Result<Vec<Body>, String> + '_>, String> {
    Ok(match f {
        Feature::Pattern { count, step, count2, step2, .. } => {
            if !(1..=100).contains(count) { return Err(format!("pattern count {count} must be 1..100")); }
            if !(1..=100).contains(count2) { return Err(format!("pattern count2 {count2} must be 1..100")); }
            let (n1, n2) = (*count, *count2);
            let copies = move |b: &Body| (1..n1 * n2).map(|q| {
                let (k, j) = ((q % n1) as f64, (q / n1) as f64);
                let t = Vec3::new(step[0] * k + step2[0] * j, step[1] * k + step2[1] * j, step[2] * k + step2[2] * j);
                solidcraft_kernel::transform(b, t, Vec3::ZERO, Vec3::Z, 0.0).map_err(ke)
            }).collect::<Result<Vec<_>, _>>();
            Box::new(copies)
        }
        Feature::CircularPattern { count, axis, angle_deg, center, .. } => {
            if !(1..=360).contains(count) { return Err(format!("pattern count {count} must be 1..360")); }
            let n = *count;
            let step = if (angle_deg - 360.0).abs() < 1e-9 { TAU / n as f64 } else { angle_deg.to_radians() / (n.max(2) - 1) as f64 };
            let copies = move |b: &Body| (1..n).map(|k| solidcraft_kernel::transform(b, Vec3::ZERO, v3(*center), axis_v(*axis), step * k as f64).map_err(ke)).collect::<Result<Vec<_>, _>>();
            Box::new(copies)
        }
        Feature::PathPattern { path, count, align, .. } => {
            if path.len() < 2 { return Err("a path needs at least 2 points".into()); }
            if !(2..=200).contains(count) { return Err(format!("path pattern count {count} must be 2..200")); }
            let total: f64 = path.windows(2).map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2) + (w[1][2] - w[0][2]).powi(2)).sqrt()).sum();
            if total < 1e-9 { return Err("the path has no length".into()); }
            let (p0, t0) = along_path(path, 0.0);
            let n = *count;
            let copies = move |b: &Body| (1..n).map(|k| {
                let (pk, tk) = along_path(path, total * k as f64 / (n - 1) as f64);
                let r = if *align { turn_between(t0, tk) } else { [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
                // x' = R (x - p0) + pk
                let rp = [r[0][0] * p0.x + r[0][1] * p0.y + r[0][2] * p0.z, r[1][0] * p0.x + r[1][1] * p0.y + r[1][2] * p0.z, r[2][0] * p0.x + r[2][1] * p0.y + r[2][2] * p0.z];
                let m = [[r[0][0], r[0][1], r[0][2], pk.x - rp[0]], [r[1][0], r[1][1], r[1][2], pk.y - rp[1]], [r[2][0], r[2][1], r[2][2], pk.z - rp[2]]];
                solidcraft_kernel::transform_matrix(b, asm::kernel(&m)).map_err(ke)
            }).collect::<Result<Vec<_>, _>>();
            Box::new(copies)
        }
        Feature::Mirror { plane, offset, .. } => {
            let d = match plane { PlaneSel::XY => [1.0, 1.0, -1.0], PlaneSel::XZ => [1.0, -1.0, 1.0], PlaneSel::YZ => [-1.0, 1.0, 1.0] };
            // x' = d·x + t, with t = 2·offset on the mirrored axis (column-major for the kernel).
            let t = d.map(|k| if k < 0.0 { 2.0 * offset } else { 0.0 });
            let m = [[d[0], 0.0, 0.0, 0.0], [0.0, d[1], 0.0, 0.0], [0.0, 0.0, d[2], 0.0], [t[0], t[1], t[2], 1.0]];
            let copies = move |b: &Body| Ok(vec![solidcraft_kernel::transform_matrix(b, m).map_err(ke)?]);
            Box::new(copies)
        }
        _ => return Err(format!("{} does not make copies", f.name())),
    })
}

/// The steps a pattern or mirror can repeat (holes and shapes).
pub fn repeatable(items: &[Item]) -> Vec<usize> {
    items.iter().enumerate().filter(|(_, it)| !it.off && (tool_op(&it.f).is_some() || matches!(it.f, Feature::Hole { .. } | Feature::Thread { .. }) || pattern_of(&it.f).is_some())).map(|(i, _)| i).collect()
}
/// The last step a new pattern repeats by default (the last hole or shape step), or none: the whole part.
pub fn last_repeatable(items: &[Item]) -> Vec<usize> { repeatable(items).pop().filter(|&j| j > 0).into_iter().collect() }

/// Where the upright axis of a round part is (its first solid was turned, or is a cylinder or a round
/// plate): a circular pattern goes around that, not around the middle of whatever was added since.
pub fn round_axis(items: &[Item]) -> Option<[f64; 2]> {
    let it = items.iter().find(|it| !it.off && tool_op(&it.f).is_some())?;
    let sketch = |k: usize| match &items.get(k)?.f { Feature::Sketch { plane, shapes, frame: None, construction, .. } => Some((*plane, solid_shapes(shapes, construction))), _ => None };
    match &it.f {
        Feature::Cylinder { base, axis: Axis::Z, dir: None, .. } => Some([base[0], base[1]]),
        Feature::Revolve { sketch: k, axis_x: false, .. } => (sketch(*k)?.0 != PlaneSel::XY).then(|| match &items[*k].f { Feature::Sketch { plane: PlaneSel::XZ, offset, .. } => [0.0, *offset], Feature::Sketch { offset, .. } => [*offset, 0.0], _ => [0.0; 2] }),
        Feature::Extrude { sketch: k, .. } => {
            let (PlaneSel::XY, sh) = sketch(*k)? else { return None };
            let size = |s: &Shape2| { let b = s.bbox(); b[2] - b[0] };
            match sh.iter().max_by(|a, b| size(a).total_cmp(&size(b)))? { Shape2::Circle { cx, cy, .. } => Some([*cx, *cy]), _ => None }
        }
        _ => None,
    }
}

/// The straight axis a step is made around, and a point on it: a cylinder, hole, turned or round extruded shape.
fn axis_of(items: &[Item], j: usize) -> Option<(Axis, [f64; 3])> {
    let sketch = |k: usize| match &items.get(k)?.f { Feature::Sketch { plane, offset, shapes, frame: None, construction, .. } => Some((*plane, *offset, solid_shapes(shapes, construction))), _ => None };
    match &items[j].f {
        Feature::Cylinder { base, axis, dir: None, .. } => Some((*axis, *base)),
        Feature::Hole { at, axis, dir: None, .. } => Some((*axis, *at)),
        Feature::Revolve { sketch: k, axis_x, .. } => {
            let (p, o, _) = sketch(*k)?;
            Some((match (p, axis_x) { (PlaneSel::YZ, true) | (PlaneSel::XY, false) => Axis::Y, (_, true) => Axis::X, _ => Axis::Z }, match p { PlaneSel::XY => [0.0, 0.0, o], PlaneSel::XZ => [0.0, o, 0.0], PlaneSel::YZ => [o, 0.0, 0.0] }))
        }
        Feature::Extrude { sketch: k, .. } => {
            let (p, _, sh) = sketch(*k)?;
            let size = |s: &Shape2| { let b = s.bbox(); b[2] - b[0] };
            let Shape2::Circle { cx, cy, .. } = sh.iter().max_by(|a, b| size(a).total_cmp(&size(b)))? else { return None };
            Some(match p { PlaneSel::XY => (Axis::Z, [*cx, *cy, 0.0]), PlaneSel::XZ => (Axis::Y, [*cx, 0.0, -*cy]), PlaneSel::YZ => (Axis::X, [0.0, *cx, *cy]) })
        }
        _ => None,
    }
}
/// The level axis a new circular pattern of step `j` goes around: that of a round body the step runs
/// alongside (bolt holes in a pipe flange). None: around the upright axis, as for a radial hole in a hub.
pub fn level_axis(items: &[Item], j: usize) -> Option<(Axis, [f64; 3])> {
    let (a, p) = axis_of(items, j)?;
    let n = match a { Axis::X => 0, Axis::Y => 1, Axis::Z => return None };
    (0..j).filter(|&k| !items[k].off && tool_op(&items[k].f) == Some(Op::Join)).filter_map(|k| axis_of(items, k)).find(|(b, q)| *b == a && (0..3).any(|c| c != n && (p[c] - q[c]).abs() > 1e-6)).map(|(_, mut q)| { q[n] = 0.0; (a, q) })
}

/// The stand-alone solid step `j` adds or removes, and how it is applied.
fn tool_body(items: &[Item], j: usize) -> Result<(Body, Op), String> {
    let f = &items[j].f;
    if matches!(f, Feature::Hole { .. }) { return Ok((hole_tool(f)?, Op::Cut)); }
    if matches!(f, Feature::Thread { .. }) { return Ok((thread_tool(f)?, Op::Cut)); }
    let op = tool_op(f).ok_or_else(|| format!("step {} ({}) is not a shape a pattern can repeat: pick an extrude, revolve, hole, box, cylinder or similar", j + 1, f.name()))?;
    let mut tmp = items[..=j].to_vec();
    set_op(&mut tmp[j].f, Op::Join);
    let t = apply(&tmp, j, None)?.ok_or("the step made no solid")?;
    Ok((t, op))
}

fn unit3(d: [f64; 3], what: &str) -> Result<Vec3, String> {
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if !(l > 1e-12) { return Err(format!("{what} direction is zero")); }
    Ok(Vec3::new(d[0] / l, d[1] / l, d[2] / l))
}

/// A plane through `o` with X along `x` and Y along `y` (both unit, at right angles).
fn plane_xy(o: Vec3, x: Vec3, y: Vec3) -> Plane { let mut p = Plane::XY; p.origin = o; p.x = x; p.y = y; p }

/// Any unit vector at right angles to `a`.
fn across(a: Vec3) -> Vec3 {
    let t = if a.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let c = Vec3::new(a.y * t.z - a.z * t.y, a.z * t.x - a.x * t.z, a.x * t.y - a.y * t.x);
    let l = (c.x * c.x + c.y * c.y + c.z * c.z).sqrt();
    Vec3::new(c.x / l, c.y / l, c.z / l)
}

/// The thread a Thread feature names, as the thread catalogue spells it: a standard designation
/// of any series ("M10", "M8x1", "1/4-20 UNC", "G 1/2", "Tr20x4", "M16xPh3P1.5"), or a custom
/// 60° V from `diameter` and `pitch`.
fn thread_designation(thread: &str, diameter: f64, pitch: f64) -> Result<String, String> {
    if !thread.trim().is_empty() { return Ok(thread.trim().to_string()); }
    if !(diameter > 0.0 && pitch > 0.0) { return Err("give a thread (M10, 1/4-20 UNC, G 1/2, Tr20x4…) or a diameter and pitch".into()); }
    if pitch > diameter / 4.0 { return Err(format!("pitch {pitch} mm is too coarse for {diameter} mm")); }
    Ok(format!("Custom {diameter}x{pitch}x60"))
}

/// The tap drill for a tapped hole of any catalogue thread, mm.
pub fn tap_drill(thread: &str) -> Result<f64, String> {
    if let Some(t) = THREADS.iter().find(|t| t.0.eq_ignore_ascii_case(thread)) { return Ok(t.1); }
    solidcraft_kernel::threads::default_tap_drill(thread).map_err(|e| format!("thread {thread}: {e:?}"))
}

/// The helical groove of a modelled thread, ready to cut: the catalogue's groove for the
/// thread's series and side, swept along the screw once per start.
fn thread_tool(f: &Feature) -> Result<Body, String> {
    use solidcraft_kernel::threads as th;
    let Feature::Thread { at, dir, thread, diameter, pitch, length, internal } = f else { return Err("not a thread".into()) };
    let des = thread_designation(thread, *diameter, *pitch)?;
    let cat = th::find(&des).map_err(|e| format!("thread {des}: {e:?}"))?;
    if cat.left_hand { return Err("left-hand threads are not supported yet".into()); }
    let side = if *internal { th::ThreadSide::Internal } else { th::ThreadSide::External };
    let g = th::modelled_groove(&des, side, None).map_err(|e| format!("thread {des}: {e:?}"))?;
    if g.taper.is_some() { return Err(format!("{des} is a taper thread: not supported yet (parallel threads only)")); }
    if *length <= 0.0 { return Err("thread length must be more than 0".into()); }
    let p = cat.dimensions_mm.pitch;
    let starts = cat.starts.max(1);
    let lead = p * starts as f64;
    let (pts, _) = th::groove_section(&g, g.crest_r);
    if pts.len() < 3 { return Err(format!("thread {des}: no groove section")); }
    let a = unit3(*dir, "thread")?;
    let x = across(a);
    let profile = Region2 { outer: Loop2::polygon(&pts.iter().map(|q| Vec2::new(q[0], q[1])).collect::<Vec<_>>()), holes: vec![] };
    // Start a lead before the face so the groove runs out cleanly; end at `length`.
    let turns = (length + lead) / lead;
    let mut grooves = Vec::new();
    for k in 0..starts {
        let back = lead - p * k as f64;
        let o = Vec3::new(at[0] - a.x * back, at[1] - a.y * back, at[2] - a.z * back);
        grooves.push(solidcraft_kernel::sweep_helix(&plane_xy(o, x, a), &profile, o, a, lead, turns).map_err(|e| format!("thread: {}", ke(e)))?);
    }
    join_all(grooves)
}

/// A plastic screw boss with its hole, draft and gussets: (post and gussets to join, hole to cut).
fn boss_tools(f: &Feature) -> Result<(Body, Option<Body>), String> {
    let Feature::Boss { at, axis, dir, height, outer_d, hole_d, hole_depth, draft_deg, ribs, rib_thickness } = f else { return Err("not a boss".into()) };
    if !(*height > 0.0 && *outer_d > 0.0) { return Err("boss height and outer diameter must be more than 0".into()); }
    if *hole_d >= *outer_d { return Err("the screw hole must be narrower than the boss".into()); }
    if draft_deg.abs() >= 30.0 { return Err("boss draft must be under 30°".into()); }
    let a = match dir { Some(d) => unit3(*d, "boss")?, None => axis_v(*axis) };
    let x = across(a);
    let y = Vec3::new(a.y * x.z - a.z * x.y, a.z * x.x - a.x * x.z, a.x * x.y - a.y * x.x);
    let top = v3(*at);
    let circle = |r: f64| Region2 { outer: Loop2::circle(Vec2::new(0.0, 0.0), r), holes: vec![] };
    let pl = plane_xy(top, x, y);
    // Grown down from the top, widening by the draft so it pulls out of the mould.
    let post = if draft_deg.abs() > 1e-9 {
        solidcraft_kernel::extrude_tapered(&pl, &circle(outer_d / 2.0), *height, -1.0, draft_deg.to_radians(), Default::default()).map_err(ke)?
    } else {
        solidcraft_kernel::cylinder(Vec3::new(top.x - a.x * height, top.y - a.y * height, top.z - a.z * height), a, outer_d / 2.0, *height).map_err(ke)?
    };
    let mut parts = vec![post];
    if *ribs > 0 {
        if *ribs > 12 { return Err("at most 12 gussets".into()); }
        let t = if *rib_thickness > 0.0 { *rib_thickness } else { (outer_d - hole_d) / 4.0 };
        let (reach, rise) = (outer_d * 0.5 + outer_d * 0.6, height * 0.7);
        for k in 0..*ribs {
            let ang = TAU * k as f64 / *ribs as f64;
            let rd = Vec3::new(x.x * ang.cos() + y.x * ang.sin(), x.y * ang.cos() + y.y * ang.sin(), x.z * ang.cos() + y.z * ang.sin());
            let side = Vec3::new(a.y * rd.z - a.z * rd.y, a.z * rd.x - a.x * rd.z, a.x * rd.y - a.y * rd.x);
            // Triangle in the plane of the axis and this direction, from inside the post out to `reach` at the floor.
            let floor = Vec3::new(top.x - a.x * height, top.y - a.y * height, top.z - a.z * height);
            let gp = plane_xy(Vec3::new(floor.x - side.x * t / 2.0, floor.y - side.y * t / 2.0, floor.z - side.z * t / 2.0), rd, a);
            let inner = outer_d * 0.25;
            let tri = Region2 { outer: Loop2::polygon(&[Vec2::new(inner, 0.0), Vec2::new(reach, 0.0), Vec2::new(inner, rise)]), holes: vec![] };
            parts.push(extrude_regions(&gp, &[tri], 0.0, t)?);
        }
    }
    let solid = join_all(parts)?;
    let hole = if *hole_d > 0.0 {
        let depth = if *hole_depth > 0.0 { hole_depth.min(*height) } else { *height };
        Some(solidcraft_kernel::cylinder(Vec3::new(top.x - a.x * depth, top.y - a.y * depth, top.z - a.z * depth), a, hole_d / 2.0, depth + 1e-3).map_err(ke)?)
    } else { None };
    Ok((solid, hole))
}

/// Point and unit direction at arc length `s` along a polyline.
fn along_path(path: &[[f64; 3]], s: f64) -> (Vec3, Vec3) {
    let mut left = s;
    for w in path.windows(2) {
        let d = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if l < 1e-12 { continue; }
        let u = Vec3::new(d[0] / l, d[1] / l, d[2] / l);
        if left <= l + 1e-9 { return (Vec3::new(w[0][0] + u.x * left, w[0][1] + u.y * left, w[0][2] + u.z * left), u); }
        left -= l;
    }
    let (a, b) = (path[path.len() - 2], path[path.len() - 1]);
    (v3(b), unit3([b[0] - a[0], b[1] - a[1], b[2] - a[2]], "path").unwrap_or(Vec3::X))
}

/// Rotation taking unit `f` to unit `t` (Rodrigues), as rows.
fn turn_between(f: Vec3, t: Vec3) -> [[f64; 3]; 3] {
    let c = f.x * t.x + f.y * t.y + f.z * t.z;
    let k = Vec3::new(f.y * t.z - f.z * t.y, f.z * t.x - f.x * t.z, f.x * t.y - f.y * t.x);
    let s = (k.x * k.x + k.y * k.y + k.z * k.z).sqrt();
    if s < 1e-12 {
        if c > 0.0 { return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]; }
        let q = across(f); // half turn about any axis across f
        return [[2.0 * q.x * q.x - 1.0, 2.0 * q.x * q.y, 2.0 * q.x * q.z], [2.0 * q.y * q.x, 2.0 * q.y * q.y - 1.0, 2.0 * q.y * q.z], [2.0 * q.z * q.x, 2.0 * q.z * q.y, 2.0 * q.z * q.z - 1.0]];
    }
    let (x, y, z) = (k.x / s, k.y / s, k.z / s);
    let v = 1.0 - c;
    [[c + x * x * v, x * y * v - z * s, x * z * v + y * s], [y * x * v + z * s, c + y * y * v, y * z * v - x * s], [z * x * v - y * s, z * y * v + x * s, c + z * z * v]]
}

fn need(b: &Option<Body>) -> Result<&Body, String> { b.as_ref().ok_or_else(|| "needs a solid first".to_string()) }

/// Imported meshes become real solids the first time a feature needs to change them.
fn apply(items: &[Item], i: usize, body: Option<Body>) -> Result<Option<Body>, String> {
    let body = match body {
        Some(b) if b.is_mesh() && !matches!(items[i].f, Feature::Sketch { .. } | Feature::Move { .. }) => Some(crate::meshio::solidify(&b).ok_or(MESH_ONLY)?),
        b => b,
    };
    let t0 = crate::plat::Instant::now();
    let out = apply_feature(items, i, body)?;
    if prof() { eprintln!("[prof]   build #{i:<3} {:<16} {:>8.1} ms", items[i].f.name(), t0.elapsed().as_secs_f64() * 1e3); }
    // Edits that rebuild faces in place can come back as a shell that is no longer a solid
    // (where faces only touch along a line, say): refuse it rather than show a broken part.
    if matches!(items[i].f, Feature::Fillet { .. } | Feature::Chamfer { .. } | Feature::VariableFillet { .. } | Feature::SurfaceLoft { .. } | Feature::Shell { .. } | Feature::PushPull { .. } | Feature::Draft { .. } | Feature::DeleteFace { .. }) {
        if let Some(b) = &out {
            let bad = b.validity();
            if !bad.is_empty() { return Err(format!("{} made a broken solid ({}): check for faces that only touch along a line or a point", items[i].f.name(), bad.join("; "))); }
            // The check just measured the volume: keep it, so nothing measures this solid again.
            if let Some(v) = b.volume_at(0.01) { crate::mass::remember(b, v); }
        }
    }
    Ok(out)
}

const MESH_ONLY: &str = "this imported mesh is not one clean closed solid (open edges, or parts touching), so it can be viewed, moved, measured and exported but not edited";

fn apply_feature(items: &[Item], i: usize, body: Option<Body>) -> Result<Option<Body>, String> {
    let sketch = |k: usize| -> Result<(Plane, Vec<Region2>), String> {
        match items.get(k).map(|it| &it.f) {
            Some(Feature::Sketch { plane, offset, shapes, frame, construction, .. }) if k < i => Ok((sketch_plane(*plane, *offset, frame.as_ref()), regions(&solid_shapes(shapes, construction))?)),
            _ => Err(format!("feature {} is not an earlier sketch", k + 1)),
        }
    };
    Ok(match &items[i].f {
        Feature::Sketch { shapes, construction, .. } => { let sh = solid_shapes(shapes, construction); if sh.iter().any(|s| !matches!(s, Shape2::Poly { closed: false, .. } | Shape2::Spline { closed: false, .. })) { regions(&sh)?; } body }
        Feature::Extrude { sketch: k, distance, symmetric, op, taper_deg, through_all, thin } => {
            let mut distance = *distance;
            if *through_all {
                // Far enough to leave the part on that side: the part's whole size past the plane.
                let b = need(&body).map_err(|_| "through all needs a part to go through".to_string())?;
                let m = b.mesh(&solidcraft_kernel::MeshTolerance { chord: 0.5, angle: None }).map_err(ke)?;
                let (pl, _) = sketch(*k)?;
                let n = Vec3::new(pl.x.y * pl.y.z - pl.x.z * pl.y.y, pl.x.z * pl.y.x - pl.x.x * pl.y.z, pl.x.x * pl.y.y - pl.x.y * pl.y.x);
                let reach = m.positions.iter().map(|p| ((p.x - pl.origin.x) * n.x + (p.y - pl.origin.y) * n.y + (p.z - pl.origin.z) * n.z).abs()).fold(0.0, f64::max);
                distance = (reach + 1.0) * if *symmetric { 2.0 } else if distance < 0.0 { -1.0 } else { 1.0 };
            }
            if distance.abs() < 1e-6 { return Err("distance is zero".into()); }
            let (s, e) = if *symmetric { (-distance.abs() / 2.0, distance.abs() / 2.0) } else if distance > 0.0 { (0.0, distance) } else { (distance, 0.0) };
            let tool = if *thin > 0.0 {
                let Some(Feature::Sketch { plane, offset, shapes, frame, construction, .. }) = items.get(*k).filter(|_| *k < i).map(|it| &it.f) else { return Err(format!("feature {} is not an earlier sketch", k + 1)) };
                let pl = sketch_plane(*plane, *offset, frame.as_ref());
                let walls = thin_regions(&solid_shapes(shapes, construction), *thin)?;
                extrude_regions(&pl, &walls, s, e)?
            } else if taper_deg.abs() > 1e-9 {
                if *symmetric { return Err("a tapered extrude goes one way: turn off symmetric".into()); }
                if taper_deg.abs() >= 89.0 { return Err("taper must be under 89°".into()); }
                let (pl, rg) = sketch(*k)?;
                let sign = if distance > 0.0 { 1.0 } else { -1.0 };
                join_all(rg.iter().map(|r| solidcraft_kernel::extrude_tapered(&pl, r, distance.abs(), sign, -taper_deg.to_radians(), Default::default()).map_err(ke)).collect::<Result<Vec<_>, _>>()?)?
            } else {
                let (pl, rg) = sketch(*k)?;
                extrude_regions(&pl, &rg, s, e)?
            };
            combine(body, tool, *op)?
        }
        Feature::Revolve { sketch: k, axis_x, angle_deg, op } => {
            let (pl, rg) = sketch(*k)?;
            let dir = if *axis_x { Vec2::new(1.0, 0.0) } else { Vec2::new(0.0, 1.0) };
            combine(body, join_all(solidcraft_kernel::revolve(&pl, &rg, Vec2::new(0.0, 0.0), dir, angle_deg.to_radians()).map_err(ke)?)?, *op)?
        }
        Feature::Sweep { sketch: k, path, bend, twist_deg, scale, op, smooth } => {
            let (pl, rg) = sketch(*k)?;
            if path.len() < 2 { return Err("sweep path needs at least 2 points".into()); }
            let segs = if *smooth { smooth_path(path)? } else { bent_path(path, *bend)? };
            let ctl = solidcraft_kernel::SweepControl { twist: twist_deg.to_radians(), scale: *scale, ..Default::default() };
            let bodies = rg.iter().map(|r| solidcraft_kernel::sweep_with(&pl, r, &segs, &ctl).map_err(|e| plain(ke(e), SWEEP_HELP))).collect::<Result<Vec<_>, _>>()?;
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
        Feature::Box { corner, size, rot, op } => {
            let s = solidcraft_kernel::box_solid(Vec3::new(0.0, 0.0, 0.0), v3(*size)).map_err(ke)?;
            let s = solidcraft_kernel::transform_matrix(&s, asm::kernel(&asm::matrix(*corner, rot.map(f64::to_radians)))).map_err(ke)?;
            combine(body, s, *op)?
        }
        Feature::Cylinder { base, axis, dir, radius, height, op } => {
            let d = match dir { Some(d) => { let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(); if l < 1e-12 { return Err("cylinder dir is zero".into()); } Vec3::new(d[0] / l, d[1] / l, d[2] / l) } None => axis_v(*axis) };
            combine(body, solidcraft_kernel::cylinder(v3(*base), d, *radius, *height).map_err(ke)?, *op)?
        }
        Feature::Move { at, rot } => Some(solidcraft_kernel::transform_matrix(need(&body)?, asm::kernel(&asm::matrix(*at, rot.map(f64::to_radians)))).map_err(ke)?),
        Feature::Sphere { center, radius, op } => combine(body, solidcraft_kernel::sphere(v3(*center), *radius).map_err(ke)?, *op)?,
        Feature::Torus { center, major, minor, op } => combine(body, solidcraft_kernel::torus(v3(*center), *major, *minor).map_err(ke)?, *op)?,
        Feature::Hole { .. } => combine(body, hole_tool(&items[i].f)?, Op::Cut)?,
        Feature::VariableFillet { edge, start, radii, smooth } => {
            if radii.len() < 2 { return Err("give at least two [position, radius] points (ends 0 and 1)".into()); }
            let pts: Vec<(f64, f64)> = radii.iter().map(|r| (r[0], r[1])).collect();
            Some(solidcraft_kernel::fillet_variable_points(need(&body)?, v3(*edge), v3(*start), &pts, *smooth).map_err(ke)?)
        }
        Feature::SurfaceLoft { sketches, thickness, symmetric, op } => {
            if sketches.len() < 2 { return Err("a surface loft needs at least 2 sketches".into()); }
            if *thickness <= 0.0 { return Err("thickness must be more than 0".into()); }
            let (mut secs, mut closed) = (Vec::new(), true);
            for &k in sketches {
                let Some(Feature::Sketch { plane, offset, shapes, frame, construction, .. }) = items.get(k).filter(|_| k < i).map(|it| &it.f) else { return Err(format!("feature {} is not an earlier sketch", k + 1)) };
                let sh = solid_shapes(shapes, construction);
                let s0 = sh.first().ok_or_else(|| format!("sketch {} is empty", k + 1))?;
                secs.push((sketch_plane(*plane, *offset, frame.as_ref()), chain(s0)?));
                closed &= !matches!(s0, Shape2::Poly { closed: false, .. } | Shape2::Spline { closed: false, .. });
            }
            let help = "the skin could not be made: its curves cross or lie on the same plane, or bend tighter than the thickness. Move one sketch away with its offset, or make the skin thinner";
            let sheet = solidcraft_kernel::loft_sheet(&secs).map_err(|e| plain(ke(e), help))?;
            let solid = solidcraft_kernel::thicken(&sheet, *thickness, *symmetric).map_err(|e| if closed {
                format!("could not thicken this closed loft ({}). For a duct between different shapes, use Loft, then Shell with both ends open", plain(ke(e), "its walls would cross or bend tighter than the thickness"))
            } else { plain(ke(e), help) })?;
            combine(body, solid, *op)?
        }
        Feature::Fillet { radius, edges, .. } | Feature::Chamfer { distance: radius, edges, .. } => {
            let b = need(&body)?;
            let e: Vec<Vec3> = if edges.is_empty() {
                // "All edges" means all sharp edges: seams and tangent joins have nothing to round.
                let all: Vec<Vec3> = b.edges(0.05).map_err(ke)?.iter().map(|e| e.mid).collect();
                let smooth = solidcraft_kernel::smooth_picks(b, &all).map_err(ke)?;
                if std::env::var_os("CUBA_EDGES").is_some() { for (p, s) in all.iter().zip(&smooth) { eprintln!("[edge] ({:.3}, {:.3}, {:.3}) smooth={s}", p.x, p.y, p.z); } }
                // A seam (one face on both sides, as a sphere or a cylinder closes on itself) has no
                // corner either; some engine versions don't count it as smooth, so check it here too.
                let idx = solidcraft_kernel::blend_edges(b, &all).map_err(ke)?;
                let topo = b.topology();
                let seam: Vec<bool> = idx.iter().map(|&e| { let f = topo.edge_faces(e); f.len() < 2 || f[0] == f[1] }).collect();
                let sharp: Vec<Vec3> = all.into_iter().zip(smooth).zip(seam).filter(|((_, s), m)| !s && !m).map(|((p, _), _)| p).collect();
                if sharp.is_empty() { return Err("the part has no sharp edges to round".into()); }
                sharp
            } else { edges.iter().map(|p| v3(*p)).collect() };
            Some(match &items[i].f {
                Feature::Fillet { .. } => solidcraft_kernel::fillet(b, &e, *radius),
                Feature::Chamfer { distance2: Some(d2), .. } => solidcraft_kernel::chamfer_sides(b, &e, *radius, solidcraft_kernel::ChamferSide::Distance(*d2), false),
                _ => solidcraft_kernel::chamfer(b, &e, *radius),
            }.map_err(ke)?)
        }
        Feature::Shell { thickness, open, .. } => {
            let o: Vec<Vec3> = open.iter().map(|p| v3(*p)).collect();
            Some(solidcraft_kernel::shell(need(&body)?, &o, *thickness).map_err(ke)?)
        }
        Feature::Pattern { features, .. } | Feature::CircularPattern { features, .. } | Feature::Mirror { features, .. } | Feature::PathPattern { features, .. } => {
            let copies = copier(&items[i].f)?;
            repeat(items, i, features, body, &*copies)?
        }
        Feature::Thread { .. } => {
            let before = crate::mass::volume(need(&body)?);
            let out = combine(body, thread_tool(&items[i].f)?, Op::Cut)?;
            // A groove that cuts nothing is a thread in the wrong place or the wrong size: say so.
            if let (Some(v0), Some(v1)) = (before, out.as_ref().and_then(crate::mass::volume)) {
                if (v0 - v1).abs() < 1e-6 * v0.max(1.0) { return Err("the thread's groove misses the part: check its start point, direction and size (an external thread needs a shaft of its major diameter, an internal one a hole of its tap size)".into()); }
            }
            out
        }
        Feature::Dome { face, height, spherical, .. } => {
            let b = need(&body)?;
            let fi = b.face_at(v3(*face), 0.5).ok_or("no face at the dome point")?;
            let shape = if *spherical { solidcraft_kernel::DomeShape::Spherical } else { solidcraft_kernel::DomeShape::Elliptical };
            Some(solidcraft_kernel::dome(b, fi, height.abs(), shape, *height < 0.0).map_err(ke)?)
        }
        Feature::Scale { factor, center } => {
            if factor.iter().any(|f| !(*f > 1e-6 && *f < 1e6)) { return Err("scale factors must be more than 0".into()); }
            let c = center;
            let m = [[factor[0], 0.0, 0.0, c[0] * (1.0 - factor[0])], [0.0, factor[1], 0.0, c[1] * (1.0 - factor[1])], [0.0, 0.0, factor[2], c[2] * (1.0 - factor[2])]];
            Some(solidcraft_kernel::transform_matrix(need(&body)?, asm::kernel(&m)).map_err(|e| if factor[0] != factor[1] || factor[1] != factor[2] { format!("{} (uneven scaling can't stretch round faces; use the same factor on all three axes)", ke(e)) } else { ke(e) })?)
        }
        Feature::Boss { .. } => {
            let (solid, hole) = boss_tools(&items[i].f)?;
            let b = combine(body, solid, Op::Join)?;
            match hole { Some(h) => combine(b, h, Op::Cut)?, None => b }
        }
        Feature::Rib { sketch: k, thickness, flip } => {
            let b = need(&body)?;
            if *thickness <= 0.0 { return Err("rib thickness must be more than 0".into()); }
            let Some(Feature::Sketch { plane, offset, shapes, frame, construction, .. }) = items.get(*k).filter(|_| *k < i).map(|it| &it.f) else { return Err(format!("feature {} is not an earlier sketch", k + 1)) };
            let sh = solid_shapes(shapes, construction);
            if !sh.iter().all(|s| matches!(s, Shape2::Poly { closed: false, .. })) { return Err("a rib is drawn as an open line (Line tool, Enter)".into()); }
            let pl = sketch_plane(*plane, *offset, frame.as_ref());
            let m = b.mesh(&solidcraft_kernel::MeshTolerance { chord: 0.5, angle: None }).map_err(ke)?;
            let n = Vec3::new(pl.x.y * pl.y.z - pl.x.z * pl.y.y, pl.x.z * pl.y.x - pl.x.x * pl.y.z, pl.x.x * pl.y.y - pl.x.y * pl.y.x);
            let reach = m.positions.iter().map(|p| ((p.x - pl.origin.x) * n.x + (p.y - pl.origin.y) * n.y + (p.z - pl.origin.z) * n.z).abs()).fold(0.0, f64::max) + 1.0;
            let wall = extrude_regions(&pl, &thin_regions(&sh, *thickness)?, if *flip { 0.0 } else { -reach }, if *flip { reach } else { 0.0 })?;
            let (lo, hi) = (m.positions.iter().fold([f64::MAX; 3], |a, p| [a[0].min(p.x), a[1].min(p.y), a[2].min(p.z)]), m.positions.iter().fold([f64::MIN; 3], |a, p| [a[0].max(p.x), a[1].max(p.y), a[2].max(p.z)]));
            let boxs = solidcraft_kernel::box_solid(Vec3::new(lo[0], lo[1], lo[2]), Vec3::new(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2])).map_err(ke)?;
            let clipped = solidcraft_kernel::boolean(&wall, &boxs, BoolOp::Intersect).map_err(ke)?.ok_or("the rib line misses the part")?;
            combine(body, clipped, Op::Join)?
        }
        Feature::PushPull { faces, distance, .. } => {
            if faces.is_empty() { return Err("pick faces to move".into()); }
            Some(solidcraft_kernel::offset_faces(need(&body)?, &faces.iter().map(|p| v3(*p)).collect::<Vec<_>>(), *distance).map_err(ke)?)
        }
        Feature::Draft { faces, angle_deg, pull, neutral, .. } => {
            if faces.is_empty() { return Err("pick faces to draft".into()); }
            let pl = plane_of(match pull { Axis::Z => PlaneSel::XY, Axis::Y => PlaneSel::XZ, Axis::X => PlaneSel::YZ }, *neutral);
            Some(solidcraft_kernel::draft(need(&body)?, &faces.iter().map(|p| v3(*p)).collect::<Vec<_>>(), &pl, axis_v(*pull), angle_deg.to_radians()).map_err(|e| { let m = ke(e); if m.contains("cavity") { "draft: at this angle the face cuts through the wall somewhere (often at a rounded corner). Use a smaller angle, or draft before rounding or shelling".into() } else { m } })?)
        }
        Feature::DeleteFace { faces, .. } => {
            let b = need(&body)?;
            let m = b.mesh(&solidcraft_kernel::MeshTolerance { chord: 0.05, angle: Some(0.2) }).map_err(ke)?;
            let tm = TriMesh { pos: m.positions.iter().map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect(), tris: m.triangles.clone(), tri_face: m.tri_face.clone() };
            let mut idx: Vec<usize> = faces.iter().filter_map(|p| asm::face_at(&tm, *p)).map(|f| f as usize).collect();
            idx.sort();
            idx.dedup();
            if idx.is_empty() { return Err("pick faces to delete".into()); }
            Some(solidcraft_kernel::delete_faces(b, &idx).map_err(ke)?)
        }
        Feature::Split { plane, offset, flip } => {
            let pl = plane_of(*plane, *offset);
            let n = Vec3::new(pl.x.y * pl.y.z - pl.x.z * pl.y.y, pl.x.z * pl.y.x - pl.x.x * pl.y.z, pl.x.x * pl.y.y - pl.x.y * pl.y.x);
            let side = |b: &Body| b.mesh(&solidcraft_kernel::MeshTolerance { chord: 0.5, angle: None }).map(|m| { let k = m.positions.len().max(1) as f64; m.positions.iter().map(|p| (p.x - pl.origin.x) * n.x + (p.y - pl.origin.y) * n.y + (p.z - pl.origin.z) * n.z).sum::<f64>() / k }).unwrap_or(0.0);
            let parts = solidcraft_kernel::split_by_plane(need(&body)?, &pl).map_err(ke)?;
            let keep: Vec<Body> = parts.into_iter().filter(|b| (side(b) > 0.0) != *flip).collect();
            Some(join_all(keep).map_err(|_| "the plane does not cut the part (nothing on that side)".to_string())?)
        }
        Feature::Import { path, op, body: pick } => {
            let low = path.to_ascii_lowercase();
            let bodies: Vec<Body> = if low.ends_with(".stl") || low.ends_with(".3mf") {
                let m = crate::meshio::body(&crate::meshio::read_triangles(path)?)?;
                vec![if body.is_some() { crate::meshio::solidify(&m).ok_or(MESH_ONLY)? } else { m }]
            } else {
                let all = file_solids(path)?;
                match pick {
                    Some(k) => vec![all.get(*k).ok_or(format!("{path} has {} solids, not {}", all.len(), k + 1))?.1.clone()],
                    None => all.iter().map(|b| b.1.clone()).collect(),
                }
            };
            if bodies.is_empty() { return Err(format!("no solids in {path}")); }
            let several = bodies.len();
            let all = join_all(bodies).map_err(|e| if several > 1 { format!("the {several} solids in this file do not merge into one part: bring each in as its own part instead (import_part, or Import in the window)") } else { e })?;
            combine(body, all, *op)?
        }
        Feature::SheetMetal { width, op, .. } => {
            let (pl, prof, _) = sheet_of(items, i)?;
            if width.abs() < 1e-6 { return Err("width is zero".into()); }
            let (s, e) = if *width > 0.0 { (0.0, *width) } else { (*width, 0.0) };
            combine(body, join_all(solidcraft_kernel::extrude(&pl, &regions(&[prof])?, s, e).map_err(ke)?)?, *op)?
        }
    })
}

impl Command {
    /// Changes the features or parts (and nothing else): the model can be built afterwards,
    /// in one go, on another thread. Everything else reads the model and needs it built first.
    pub fn is_modelling(&self) -> bool {
        matches!(self, Command::Add { .. } | Command::Edit { .. } | Command::Delete { .. } | Command::Suppress { .. } | Command::Reorder { .. } | Command::Material { .. }
            | Command::AddPart { .. } | Command::SelectPart { .. } | Command::SetPart { .. } | Command::CopyPart { .. } | Command::DeletePart { .. } | Command::Undo | Command::Redo | Command::New)
    }
}

impl Doc {
    pub fn new() -> Doc { Doc { material: "steel".into(), parts: vec![first_part()], ..Default::default() } }

    fn sync(&mut self) {
        if self.parts.is_empty() { self.parts.push(first_part()); }
        self.active = self.active.min(self.parts.len() - 1);
        let p = &mut self.parts[self.active];
        p.features = self.items.clone();
        p.material = self.material.clone();
    }
    fn snap(&mut self) -> Snap { self.sync(); Snap { parts: self.parts.clone(), active: self.active, mates: self.mates.clone() } }
    fn restore(&mut self, s: Snap) {
        self.parts = s.parts;
        self.mates = s.mates;
        self.active = s.active.min(self.parts.len().saturating_sub(1));
        self.items = self.parts.get(self.active).map(|p| p.features.clone()).unwrap_or_default();
        self.material = self.parts.get(self.active).map(|p| p.material.clone()).unwrap_or_else(|| "steel".into());
    }
    /// A design just opened starts here: undo never goes back to what was before it.
    pub fn forget_undo(&mut self) { self.undo.clear(); self.redo.clear(); self.depth = 0; self.last_edit = None; }
    fn snapshot(&mut self) {
        self.last_edit = None;
        let s = self.snap();
        self.undo.push(s);
        self.depth += 1;
        if self.undo.len() > 200 { self.undo.remove(0); }
        self.redo.clear();
    }
    /// Make `i` the part being edited; the one left keeps its built solid in the cache.
    fn switch(&mut self, i: usize) {
        self.sync();
        if i == self.active || i >= self.parts.len() { return; }
        let old = self.active;
        self.cache.resize_with(self.parts.len(), Default::default);
        if self.defer && self.stale {
            // Batch mode: leave the part unbuilt; `refresh` builds every waiting part at once, on all cores.
            self.cache[old] = PartCache::default();
            self.body = None; self.mesh = TriMesh::default(); self.edges.clear(); self.fail = None;
        } else {
            self.refresh();
            self.cache[old] = PartCache {
                key: Some((self.items.clone(), self.material.clone())), body: self.body.take(), mesh: std::mem::take(&mut self.mesh),
                edges: std::mem::take(&mut self.edges), volume: self.volume, fail: self.fail.take(),
            };
        }
        self.active = i;
        self.items = self.parts[i].features.clone();
        self.material = self.parts[i].material.clone();
        self.stale = true;
    }
    /// What is built of part i: nothing yet for one just added (it is built right after).
    fn built(&self, i: usize) -> &PartCache {
        static NONE: std::sync::OnceLock<PartCache> = std::sync::OnceLock::new();
        self.cache.get(i).unwrap_or_else(|| NONE.get_or_init(PartCache::default))
    }
    /// Part i's triangles in its own coordinates.
    pub fn part_mesh(&self, i: usize) -> &TriMesh { if i == self.active { &self.mesh } else { &self.built(i).mesh } }
    pub fn part_edges(&self, i: usize) -> &[Vec<[f32; 3]>] { if i == self.active { &self.edges } else { &self.built(i).edges } }
    pub fn part_body(&self, i: usize) -> Option<&Body> { if i == self.active { self.body.as_ref() } else { self.built(i).body.as_ref() } }
    pub fn part_volume(&self, i: usize) -> f64 { if i == self.active { self.volume } else { self.built(i).volume } }
    /// The warning step `i` of the edited part gave on its last build (a pick that fell back).
    pub fn warning(&self, i: usize) -> Option<String> { self.step_warn.get(i).cloned().flatten() }
    pub fn part_fail(&self, i: usize) -> Option<&(usize, String)> { if i == self.active { self.fail.as_ref() } else { self.built(i).fail.as_ref() } }
    pub fn assembly(&self) -> bool { self.parts.len() > 1 }
    /// Bounding box of every visible part, placed.
    pub fn asm_bbox(&self) -> [[f64; 3]; 2] { self.bbox_from(0).unwrap_or([[0.0; 3]; 2]) }
    /// The same for the parts from `first` on; None when there is nothing to see.
    fn bbox_from(&self, first: usize) -> Option<[[f64; 3]; 2]> {
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for (i, p) in self.parts.iter().enumerate().skip(first) {
            if p.hidden { continue; }
            let m = p.matrix();
            for q in &self.part_mesh(i).pos { let w = asm::apply(&m, q.map(|x| x as f64)); for k in 0..3 { lo[k] = lo[k].min(w[k]); hi[k] = hi[k].max(w[k]); } }
        }
        (lo[0] <= hi[0]).then_some([lo, hi])
    }
    /// All visible parts placed and merged into one mesh (STL export).
    fn asm_mesh(&self) -> TriMesh {
        let mut out = TriMesh::default();
        for (i, p) in self.parts.iter().enumerate() {
            if p.hidden { continue; }
            let m = p.matrix();
            let pm = self.part_mesh(i);
            let base = out.pos.len() as u32;
            out.pos.extend(pm.pos.iter().map(|q| asm::apply(&m, q.map(|x| x as f64)).map(|x| x as f32)));
            out.tris.extend(pm.tris.iter().map(|t| t.map(|k| k + base)));
        }
        out
    }
    /// Move a part while dragging: no rebuild, the mates pull it back where they must.
    pub fn drag_part(&mut self, i: usize, at: [f64; 3]) {
        if let Some(p) = self.parts.get_mut(i) { p.at = at; }
        if let Ok(r) = self.solve_mates(Some(i)) { self.asm = r; }
    }
    fn solve_mates(&mut self, hold: Option<usize>) -> Result<asm::Report, String> {
        let meshes: Vec<asm::Solid> = (0..self.parts.len()).map(|i| if i == self.active { (&self.mesh, self.body.as_ref()) } else { (&self.cache[i].mesh, self.cache[i].body.as_ref()) }).collect();
        asm::solve(&mut self.parts, &self.mates, &meshes, hold)
    }
    /// Apply a mate change; on conflict put everything back and report.
    fn try_mates(&mut self, hold: Option<usize>, f: impl FnOnce(&mut Vec<Mate>)) -> Result<(), String> {
        self.snapshot();
        f(&mut self.mates);
        match self.solve_mates(hold) {
            Ok(r) if r.ok => {
                let meshes: Vec<asm::Solid> = (0..self.parts.len()).map(|i| if i == self.active { (&self.mesh, self.body.as_ref()) } else { (&self.cache[i].mesh, self.cache[i].body.as_ref()) }).collect();
                asm::pin_dirs(&mut self.mates, &meshes);
                self.rebuild();
                Ok(())
            }
            r => {
                let s = self.undo.pop().ok_or("undo")?;
                self.restore(s);
                self.rebuild();
                Err(r.err().unwrap_or_else(|| "mates conflict (over-constrained or impossible)".into()))
            }
        }
    }

    pub fn run(&mut self, cmd: Command) -> Result<Value, String> {
        if !matches!(cmd, Command::Edit { .. }) { self.last_edit = None; }
        // A command that reads the model never sees one out of date.
        if !cmd.is_modelling() && !matches!(cmd, Command::Save { .. } | Command::Load { .. }) && self.stale && !self.defer { self.refresh(); }
        let cmd = match cmd {
            Command::Add { mut feature } => { solve_feature(&mut feature)?; Command::Add { feature } }
            Command::Edit { index, mut feature } => { solve_feature(&mut feature)?; Command::Edit { index, feature } }
            c => c,
        };
        match cmd {
            Command::Add { feature } => { self.snapshot(); self.items.push(Item { f: feature, off: false }); self.rebuild(); }
            Command::Edit { index, feature } => {
                let it = self.items.get_mut(index).ok_or("no such feature")?;
                if it.f != feature {
                    let merge = self.merge_edit && self.last_edit == Some(index) && !self.undo.is_empty();
                    if merge { self.redo.clear(); } else { self.snapshot(); }
                    self.last_edit = Some(index);
                    self.items[index].f = feature;
                    self.rebuild();
                }
            }
            Command::Delete { index } => {
                if index >= self.items.len() { return Err("no such feature".into()); }
                // Never silently rewire a step to another sketch: its users must go first.
                if let Some((j, it)) = self.items.iter().enumerate().find(|(_, it)| refs(&it.f).contains(&index)) {
                    return Err(format!("step {} ({}) is built from step {}: delete or change it first", j + 1, it.f.name(), index + 1));
                }
                self.snapshot();
                self.items.remove(index);
                for it in &mut self.items { for r in refs_mut(&mut it.f) { if *r > index { *r -= 1; } } }
                self.rebuild();
            }
            Command::Reorder { index, to } => {
                let n = self.items.len();
                if index >= n || to >= n { return Err("no such feature".into()); }
                if index == to { return Ok(self.info()); }
                let mut items = self.items.clone();
                let mut i = index;
                while i != to {
                    let (a, b) = if to > i { (i, i + 1) } else { (i - 1, i) };
                    if refs(&items[b].f).contains(&a) { return Err(format!("step {} is built from step {}, so it has to stay after it", b + 1, a + 1)); }
                    items.swap(a, b);
                    for it in &mut items { for r in refs_mut(&mut it.f) { if *r == a { *r = b; } else if *r == b { *r = a; } } }
                    i = if to > i { i + 1 } else { i - 1 };
                }
                self.snapshot();
                self.items = items;
                self.rebuild();
            }
            Command::Suppress { index, off } => {
                if index >= self.items.len() { return Err("no such feature".into()); }
                if self.items[index].off != off { self.snapshot(); self.items[index].off = off; self.rebuild(); }
            }
            Command::Undo => { let p = self.undo.pop().ok_or("nothing to undo")?; self.depth = self.depth.saturating_sub(1); let c = self.snap(); self.redo.push(c); self.restore(p); self.rebuild(); }
            Command::Redo => { let p = self.redo.pop().ok_or("nothing to redo")?; self.depth += 1; let c = self.snap(); self.undo.push(c); self.restore(p); self.rebuild(); }
            Command::New => { self.snapshot(); self.cache.clear(); self.restore(Snap { parts: vec![first_part()], active: 0, mates: vec![] }); self.rebuild(); }
            Command::AddPart { name } => {
                self.snapshot();
                let n = name.unwrap_or_else(|| format!("Part {}", self.parts.len() + 1));
                self.parts.push(Part::new(n));
                self.switch(self.parts.len() - 1);
                self.rebuild();
            }
            Command::SelectPart { index } => { if index >= self.parts.len() { return Err("no such part".into()); } self.switch(index); self.rebuild(); }
            Command::SetPart { index, name, at, rot, fixed, hidden } => {
                if index >= self.parts.len() { return Err("no such part".into()); }
                self.snapshot();
                let p = &mut self.parts[index];
                if let Some(v) = name { p.name = v; }
                if let Some(v) = at { p.at = v; }
                if let Some(v) = rot { p.rot = v; }
                if let Some(v) = fixed { p.fixed = v; }
                if let Some(v) = hidden { p.hidden = v; }
                self.rebuild();
            }
            Command::CopyPart { index } => {
                if index >= self.parts.len() { return Err("no such part".into()); }
                self.snapshot();
                let mut p = self.parts[index].clone();
                let b = self.asm_bbox();
                p.name = format!("{} copy", p.name);
                p.at[0] += (b[1][0] - b[0][0]).max(10.0) + 10.0;
                p.fixed = false;
                self.parts.push(p);
                self.rebuild();
            }
            Command::DeletePart { index } => {
                if index >= self.parts.len() { return Err("no such part".into()); }
                if self.parts.len() == 1 { return Err("an assembly keeps at least one part".into()); }
                self.snapshot();
                let mut s = self.snap();
                s.parts.remove(index);
                s.mates.retain(|m| { let (a, b) = m.parts(); a != index && b != index });
                for m in &mut s.mates { let (a, b) = m.parts_mut(); if *a > index { *a -= 1; } if *b > index { *b -= 1; } }
                s.active = if s.active > index { s.active - 1 } else { s.active.min(s.parts.len() - 1) };
                self.cache.clear();
                self.restore(s);
                self.rebuild();
            }
            Command::ImportPart { path } => {
                let (parts, mates) = read_file(&path)?;
                self.snapshot();
                let base = self.parts.len();
                let had = self.bbox_from(0);
                for mut p in parts { p.fixed = false; self.parts.push(p); }
                for mut m in mates { let (a, b) = m.parts_mut(); *a += base; *b += base; self.mates.push(m); }
                self.rebuild();
                // Beside what is there, wherever the new parts were drawn: their size is known once built.
                if let (Some(old), Some(new)) = (had, self.bbox_from(base)) {
                    for p in &mut self.parts[base..] { p.at[0] += old[1][0] + 20.0 - new[0][0]; }
                    self.rebuild();
                }
            }
            Command::AddMate { mate } => self.try_mates(Some(mate.parts().0), |m| m.push(mate))?,
            Command::EditMate { index, mate } => {
                if index >= self.mates.len() { return Err("no such mate".into()); }
                self.try_mates(Some(mate.parts().0), |m| m[index] = mate)?;
            }
            Command::DeleteMate { index } => { if index >= self.mates.len() { return Err("no such mate".into()); } self.snapshot(); self.mates.remove(index); self.rebuild(); }
            Command::Interference => return self.interference(),
            Command::Material { name } => {
                let name = name.trim().to_ascii_lowercase();
                let name = if name == "aluminium" { "aluminum".to_string() } else { name };
                if !MATERIALS.contains(&name.as_str()) { return Err(format!("unknown material {name}: use {}", MATERIALS.join(", "))); }
                // Undoable like any other change (it used to undo the step before it instead).
                if name != self.material { self.snapshot(); self.material = name; self.rebuild(); }
            }
            Command::ExportStl { path } => {
                let m = self.asm_mesh();
                if m.tris.is_empty() { return Err("nothing to export".into()); }
                crate::plat::fs::write(&path, stl_binary(&m)).map_err(|e| format!("{path}: {e}"))?;
                self.status = format!("Saved STL: {path}");
            }
            Command::ExportStep { path } => {
                // One product per part, named as in Cuba, placed in an assembly named after the file
                // (a single part is written on its own); the header says Cuba wrote it.
                let shown: Vec<usize> = (0..self.parts.len()).filter(|&i| !self.parts[i].hidden && self.part_body(i).is_some()).collect();
                if shown.is_empty() { return Err("needs a solid first".into()); }
                let file = std::path::Path::new(&path);
                let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "design".into());
                let mut products: Vec<solidcraft_kernel::ExportProduct> = shown.iter().map(|&i| {
                    let b = self.part_body(i).expect("shown parts have a solid");
                    solidcraft_kernel::ExportProduct { name: self.parts[i].name.clone(), bodies: vec![solidcraft_kernel::ExportBody { name: self.parts[i].name.clone(), body: b, color: b.color() }], children: vec![] }
                }).collect();
                let root = if shown.len() == 1 && self.parts[shown[0]].at == [0.0; 3] && self.parts[shown[0]].rot == [0.0; 3] { 0 } else {
                    let children = shown.iter().enumerate().map(|(k, &i)| (k, asm::kernel(&self.parts[i].matrix()), self.parts[i].name.clone())).collect();
                    products.push(solidcraft_kernel::ExportProduct { name: stem.clone(), bodies: vec![], children });
                    products.len() - 1
                };
                let header = solidcraft_kernel::StepHeader { file_name: file.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), organization: String::new(), description: format!("Cuba design {stem}"), ..Default::default() };
                let s = solidcraft_kernel::step_export_products(&products, root, &header).map_err(ke)?;
                // The kernel names its own program in the header: this file was written by Cuba.
                let s = match s.find("ENDSEC;") { Some(e) => s[..e].replace("'SolidCraft'", concat!("'Cuba ", env!("CARGO_PKG_VERSION"), "'")) + &s[e..], None => s };
                crate::plat::fs::write(&path, s).map_err(|e| format!("{path}: {e}"))?;
                self.status = format!("Saved STEP: {path}");
            }
            Command::Export3mf { path } => {
                let mut objs = String::new();
                let mut items = String::new();
                for (i, p) in self.parts.iter().enumerate() {
                    if p.hidden || self.part_mesh(i).tris.is_empty() { continue; }
                    let m = p.matrix();
                    let pm = self.part_mesh(i);
                    let id = i + 1;
                    objs += &format!("<object id=\"{id}\" name=\"{}\" type=\"model\"><mesh><vertices>", xml(&p.name));
                    for q in &pm.pos { let w = asm::apply(&m, q.map(|x| x as f64)); objs += &format!("<vertex x=\"{:.4}\" y=\"{:.4}\" z=\"{:.4}\"/>", w[0], w[1], w[2]); }
                    objs += "</vertices><triangles>";
                    for t in &pm.tris { objs += &format!("<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>", t[0], t[1], t[2]); }
                    objs += "</triangles></mesh></object>";
                    items += &format!("<item objectid=\"{id}\"/>");
                }
                if items.is_empty() { return Err("nothing to export".into()); }
                let model = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><model unit=\"millimeter\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"><resources>{objs}</resources><build>{items}</build></model>");
                let files: [(&str, &[u8]); 3] = [
                    ("[Content_Types].xml", br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>"#),
                    ("_rels/.rels", br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>"#),
                    ("3D/3dmodel.model", model.as_bytes()),
                ];
                crate::plat::fs::write(&path, zip_store(&files)).map_err(|e| format!("{path}: {e}"))?;
                self.status = format!("Saved 3MF: {path}");
            }
            Command::ExportDrawing { path } => {
                let mut parts = Vec::new();
                for (i, p) in self.parts.iter().enumerate() {
                    if p.hidden { continue; }
                    let m = p.matrix();
                    let mut mesh = self.part_mesh(i).clone();
                    for q in &mut mesh.pos { *q = asm::apply(&m, q.map(|x| x as f64)).map(|x| x as f32); }
                    let edges = self.part_edges(i).iter().map(|e| e.iter().map(|q| asm::apply(&m, q.map(|x| x as f64))).collect()).collect();
                    parts.push((mesh, edges));
                }
                let title = if self.assembly() { "Assembly".to_string() } else { std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() };
                let info = format!("{} part(s) · {} · {:.3} kg", self.parts.iter().filter(|p| !p.hidden).count(), self.material, self.total_mass());
                let s = crate::drawing::svg(&parts, &title, &info)?;
                crate::plat::fs::write(&path, s).map_err(|e| format!("{path}: {e}"))?;
                self.status = format!("Saved drawing: {path}");
            }
            Command::Render { path, view, size } => {
                self.sync();
                let m = self.asm_mesh();
                let png = render_png(&m, &view, size)?;
                crate::plat::fs::write(&path, png).map_err(|e| format!("{path}: {e}"))?;
                self.status = format!("Saved picture: {path}");
            }
            Command::Save { path } => {
                self.sync();
                let v = json!({ "cuba": FILE_FORMAT, "parts": self.parts, "mates": self.mates });
                crate::plat::fs::replace(&path, serde_json::to_string_pretty(&v).map_err(ke)?.as_bytes()).map_err(|e| format!("{path}: {e}"))?;
                self.status = format!("Saved {path}");
            }
            Command::Load { path } => {
                let (parts, mates) = read_file(&path)?;
                self.snapshot();
                self.cache.clear();
                self.restore(Snap { parts, active: 0, mates });
                self.rebuild();
            }
            Command::Info => {}
        }
        Ok(self.info())
    }

    pub fn info(&self) -> Value {
        let (area, com) = mass_props(&self.mesh);
        json!({
            "features": self.items.iter().enumerate().map(|(i, it)| {
                let dof = match &it.f { Feature::Sketch { shapes, constraints, .. } => crate::sketch::solve(&mut shapes.clone(), constraints).ok().map(|s| s.dof), _ => None };
                let flat = matches!(it.f, Feature::SheetMetal { .. }).then(|| sheet_of(&self.items, i).ok().map(|x| (x.2 * 1000.0).round() / 1000.0)).flatten();
                json!({"index": i, "feature": it, "dof": dof, "flat_length_mm": flat, "failed": self.fail.as_ref().filter(|f| f.0 == i).map(|f| f.1.clone()), "warning": self.warning(i)})
            }).collect::<Vec<_>>(),
            "material": self.material,
            "volume_mm3": (self.volume * 1000.0).round() / 1000.0,
            "bodies": pieces(&self.mesh),
            "mass_kg": (self.volume * 1e-9 * density(&self.material) * 1e6).round() / 1e6,
            "bbox_mm": self.bbox,
            "area_mm2": (area * 1000.0).round() / 1000.0,
            "center_of_mass_mm": com.map(|x| (x * 1000.0).round() / 1000.0),
            "triangles": self.mesh.tris.len(),
            "error": self.fail.as_ref().map(|f| format!("feature {}: {}", f.0 + 1, f.1)),
            "status": self.status,
            "active_part": self.active,
            "parts": self.parts.iter().enumerate().map(|(i, p)| json!({"index": i, "name": p.name, "material": if i == self.active { &self.material } else { &p.material },
                "at": p.at, "rot": p.rot, "fixed": p.fixed, "hidden": p.hidden,
                "volume_mm3": (self.part_volume(i) * 1000.0).round() / 1000.0,
                "error": self.part_fail(i).map(|f| format!("feature {}: {}", f.0 + 1, f.1))})).collect::<Vec<_>>(),
            "mates": self.mates,
            "mates_ok": self.asm.ok, "assembly_dof": self.asm.dof, "mate_error": self.asm_err,
            "assembly_mass_kg": (self.total_mass() * 1e6).round() / 1e6,
            "assembly_bbox_mm": self.asm_bbox(),
        })
    }

    pub fn total_mass(&self) -> f64 {
        (0..self.parts.len()).map(|i| self.part_volume(i) * 1e-9 * density(if i == self.active { &self.material } else { &self.parts[i].material })).sum()
    }

    fn placed_bodies(&self) -> Result<Vec<(usize, Body)>, String> {
        let mut v = Vec::new();
        for (i, p) in self.parts.iter().enumerate() {
            if p.hidden { continue; }
            let Some(b) = self.part_body(i) else { continue };
            let m = p.matrix();
            v.push((i, if p.at == [0.0; 3] && p.rot == [0.0; 3] { b.clone() } else { solidcraft_kernel::transform_matrix(b, asm::kernel(&m)).map_err(ke)? }));
        }
        Ok(v)
    }

    fn interference(&mut self) -> Result<Value, String> {
        let placed = self.placed_bodies()?;
        let meshes: Vec<Placed> = placed.iter().map(|(i, _)| {
            let (m, t) = (self.parts[*i].matrix(), self.part_mesh(*i));
            (t.pos.iter().map(|q| asm::apply(&m, q.map(|x| x as f64))).collect(), t.tris.clone())
        }).collect();
        // Every pair whose boxes touch, worked out on all processor cores.
        let pairs: Vec<(usize, usize, [f64; 3], [f64; 3])> = (0..placed.len()).flat_map(|x| (x + 1..placed.len()).map(move |y| (x, y)))
            .filter_map(|(x, y)| common_box(&meshes[x], &meshes[y]).map(|(lo, hi)| (x, y, lo, hi))).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let work = || {
            let mut got = Vec::new();
            while let Some(&(x, y, lo, hi)) = pairs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                let (ma, mb) = (&meshes[x], &meshes[y]);
                let exact = match solidcraft_kernel::boolean(&placed[x].1, &placed[y].1, BoolOp::Intersect) {
                    Ok(Some(b)) => crate::mass::volume(&b),
                    Ok(None) => Some(0.0),
                    Err(_) => None,
                };
                // A failed or empty intersection is checked against the meshes: an overlap must never
                // be passed over in silence.
                let rough = if exact.is_none_or(|v| v <= 1e-3) { mesh_overlap(ma, mb, lo, hi) } else { 0.0 };
                got.push((x, y, exact, rough));
            }
            got
        };
        let threads = crate::plat::thread::available_parallelism().map_or(4, |n| n.get()).min(pairs.len());
        let mut found: Vec<(usize, usize, Option<f64>, f64)> = crate::plat::thread::scope(|s| {
            let hs: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
            hs.into_iter().map(|h| h.join().map_err(|_| "the interference check stopped unexpectedly".to_string())).collect::<Result<Vec<_>, _>>()
        })?.into_iter().flatten().collect();
        found.sort_by_key(|f| (f.0, f.1));
        let mut hits = Vec::new();
        for (x, y, exact, rough) in found {
                let small = self.part_volume(placed[x].0).min(self.part_volume(placed[y].0));
                let (vol, approx) = if rough > (small * 0.002).max(0.5) { (rough, true) } else { (exact.unwrap_or(0.0), false) };
                if vol > 1e-3 { hits.push(json!({"a": placed[x].0, "b": placed[y].0, "names": [&self.parts[placed[x].0].name, &self.parts[placed[y].0].name], "overlap_mm3": if approx { vol.round() } else { (vol * 1000.0).round() / 1000.0 }, "approx": approx})); }
        }
        self.status = if hits.is_empty() { "No interference: parts do not overlap".into() } else { format!("{} overlapping pair(s)", hits.len()) };
        let mut v = self.info();
        v["interference"] = json!(hits);
        Ok(v)
    }

    /// Rebuild the edited part, any other part whose features changed, then re-solve the mates.
    pub fn rebuild(&mut self) {
        self.stale = true;
        self.gen += 1;
        self.cache.resize_with(self.parts.len(), Default::default);
        if self.defer { self.status = format!("{} feature{}", self.items.len(), if self.items.len() == 1 { "" } else { "s" }); return; }
        self.refresh();
    }

    /// Send the solid so far to `live`, at most every 0.1 s and never two at once (a rough mesh,
    /// made on its own thread).
    fn live_show(&self, body: &Option<Body>, last: &mut crate::plat::Instant) {
        use std::sync::atomic::Ordering;
        let (Some(l), Some(b)) = (&self.live, body) else { return };
        if last.elapsed().as_millis() < 100 || self.live_busy.swap(true, Ordering::SeqCst) { return; }
        *last = crate::plat::Instant::now();
        let (l, b, busy, part) = (l.clone(), b.clone(), self.live_busy.clone(), self.live_part);
        crate::plat::thread::spawn(move || {
            if let Ok(m) = b.mesh(&solidcraft_kernel::MeshTolerance { chord: 0.6, angle: Some(0.5) }) {
                l(part, TriMesh { pos: m.positions.iter().map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect(), tris: m.triangles, tri_face: m.tri_face }, false);
            }
            busy.store(false, Ordering::SeqCst);
        });
    }

    /// The model needs building (an edit since the last build).
    pub fn is_stale(&self) -> bool { self.stale }
    /// Goes up with every change to the model (the window's unsaved mark is worked out again then).
    pub fn edit_count(&self) -> u64 { self.gen }
    /// Forget what Redo would bring back (a refused step must not come back with Ctrl+Y).
    pub fn drop_redo(&mut self) { self.redo.clear(); }
    /// Fold every undo step made since `mark` into the one before it: one Ctrl+Z then undoes them all.
    pub fn squash(&mut self, mark: u64) { while self.depth > mark && self.undo.pop().is_some() { self.depth -= 1; } self.last_edit = None; }

    /// What a build on another thread needs, and nothing else (no undo history): the parts, the
    /// mates and every cache, cheap to copy (solids are shared, not copied).
    pub fn fork_build(&self) -> Doc {
        Doc {
            parts: self.parts.clone(), active: self.active, mates: self.mates.clone(), cache: self.cache.clone(),
            items: self.items.clone(), material: self.material.clone(), body: self.body.clone(),
            steps: self.steps.clone(), body_key: self.body_key, step_names: self.step_names.clone(), step_warn: self.step_warn.clone(),
            stale: true, gen: self.gen, live: self.live.clone(), ..Default::default()
        }
    }

    /// Take back a build made from [`Doc::fork_build`]. Its caches are kept whatever happened
    /// since (each is keyed by the steps it came from, so it can only be reused where it fits);
    /// its model replaces this one only if no edit came after the build started.
    pub fn adopt(&mut self, b: Doc) {
        let current = b.gen == self.gen;
        self.steps = b.steps;
        self.step_names = b.step_names;
        self.step_warn = b.step_warn;
        if b.cache.len() == self.cache.len() || current { self.cache = b.cache; }
        if !current { return; }
        self.parts = b.parts; self.items = b.items; self.material = b.material;
        self.asm = b.asm; self.asm_err = b.asm_err;
        self.body = b.body; self.body_key = b.body_key; self.mesh = b.mesh; self.edges = b.edges;
        self.edge_mids = b.edge_mids; self.face_pts = b.face_pts; self.volume = b.volume; self.bbox = b.bbox;
        self.fail = b.fail; self.status = b.status;
        self.stale = false;
    }

    /// Bring everything up to date: the edited part, every other part whose features changed
    /// (all built side by side), then the mates. Nothing to do if nothing changed.
    pub fn refresh(&mut self) {
        if !self.stale { return; }
        self.stale = false;
        self.sync();
        self.cache.resize_with(self.parts.len(), Default::default);
        let mut jobs: Vec<(usize, (Vec<Item>, String))> = (0..self.parts.len())
            .filter(|&i| i != self.active)
            .map(|i| (i, (self.parts[i].features.clone(), self.parts[i].material.clone())))
            .filter(|(i, key)| self.cache[*i].key.as_ref() != Some(key))
            .collect();
        // A few at a time, the longest first: all at once took a thread and the memory of a build for
        // every part, 150 of them in a design of 150 parts.
        jobs.sort_by_key(|(_, k)| k.0.len());
        let threads = (crate::plat::thread::available_parallelism().map_or(4, |n| n.get()) * 2).min(jobs.len());
        let (jobs, done) = (std::sync::Mutex::new(jobs), std::sync::Mutex::new(Vec::<(usize, PartCache)>::new()));
        crate::plat::thread::scope(|s| {
            let live = self.live.clone();
            let (jobs, done) = (&jobs, &done);
            let hs: Vec<_> = (0..threads).map(|_| { let live = live.clone(); s.spawn(move || loop {
                let Some((i, key)) = jobs.lock().ok().and_then(|mut j| j.pop()) else { return };
                let live = live.clone();
                let mut d = Doc { items: key.0.clone(), material: key.1.clone(), live, live_part: i, ..Default::default() };
                d.replay();
                d.derive();
                if let Some(l) = &d.live { l(i, d.mesh.clone(), true); }
                if prof() { eprintln!("[prof] part {i} ready at {:>8.1} ms", since_start()); }
                let c = PartCache { key: Some(key), body: d.body, mesh: d.mesh, edges: d.edges, volume: d.volume, fail: d.fail };
                if let Ok(mut v) = done.lock() { v.push((i, c)); }
            }) }).collect();
            self.live_part = self.active;
            self.replay();
            self.derive();
            if let Some(l) = &self.live { l(self.active, self.mesh.clone(), true); }
            if prof() { eprintln!("[prof] part {} ready at {:>8.1} ms", self.active, since_start()); }
            for h in hs { let _ = h.join(); }
        });
        for (i, c) in done.into_inner().unwrap_or_default() { self.cache[i] = c; }
        self.asm_err = None;
        match self.solve_mates(None) { Ok(r) => self.asm = r, Err(e) => { self.asm = asm::Report::default(); self.asm_err = Some(e); } }
        if self.assembly() {
            let ok = if self.mates.is_empty() { String::new() } else if self.asm.ok { format!(" · {} mate{} ok, {} DOF free", self.mates.len(), if self.mates.len() == 1 { "" } else { "s" }, self.asm.dof) } else { " · mates conflict".into() };
            self.status = format!("{} · assembly of {} parts, {:.3} kg{ok}", self.status, self.parts.len(), self.total_mass());
        }
    }

    /// Apply the history to the kernel, reusing the stored solid of the unchanged prefix.
    fn replay(&mut self) {
        self.fail = None;
        let hs = hashes(&self.items);
        let mut keep = self.steps.iter().zip(&hs).take_while(|(st, h)| st.0 == **h).count();
        while keep > 0 && !self.steps[keep - 1].2 { keep -= 1; } // resume only from a stored solid
        self.steps.truncate(keep);
        self.step_names.resize(self.steps.len(), None);
        self.step_warn.resize(self.steps.len(), None);
        let mut body: Option<Body> = if keep > 0 { self.steps[keep - 1].1.clone() } else { None };
        let mut names: Option<std::sync::Arc<Vec<String>>> = if keep > 0 { self.step_names[keep - 1].clone() } else { None };
        let mut updates: Vec<(usize, Feature)> = Vec::new();
        let n = self.items.len();
        let mut i = keep;
        // Steps this machine built before (any run, any design): resume from the deepest one.
        let disk = crate::stepcache::enabled();
        let keys0 = if disk { crate::stepcache::keys(&self.items) } else { Vec::new() };
        let mut resumed = 0;
        if disk && keep < n {
            for k in (keep..n).rev() {
                let t = crate::plat::Instant::now();
                let Some((b, nm, upd)) = crate::stepcache::load(keys0[k]) else { continue };
                // What the picks of those steps were found as when they were built.
                updates.extend(upd.into_iter().filter(|(j, _)| *j <= k && *j < n));
                if prof() { eprintln!("[prof] resumed at #{k} from the step cache in {:.1} ms", t.elapsed().as_secs_f64() * 1e3); }
                for j in keep..k { self.steps.push((hs[j], None, false)); self.step_names.push(None); self.step_warn.push(None); }
                names = nm.map(std::sync::Arc::new);
                self.steps.push((hs[k], Some(b.clone()), true));
                self.step_names.push(names.clone());
                self.step_warn.push(None);
                body = Some(b);
                i = k + 1;
                resumed = i;
                break;
            }
        }
        let mut took: Vec<(usize, f64)> = Vec::new();
        let mut batched = false;
        let mut shown = crate::plat::Instant::now();
        while i < n {
            self.live_show(&body, &mut shown);
            let t0 = crate::plat::Instant::now();
            // A run of independent cuts (or joins) is one boolean: body − (t1 ∪ t2 ∪ …) is body − t1 − t2 − …,
            // but the complex body is processed once instead of once per tool.
            let before = body.clone();
            if let Some(end) = body.as_ref().and_then(|b| self.group(i, b)).map(|(end, b)| { body = Some(b); end }) {
                if prof() { eprintln!("[prof] group #{i}..#{} {:>8.1} ms", end - 1, t0.elapsed().as_secs_f64() * 1e3); }
                took.push((end - 1, t0.elapsed().as_secs_f64() * 1e3));
                batched = true;
                let n = match (&before, &names, &body) {
                    (Some(pb), Some(pn), Some(nb)) => crate::names::step_names(i, &self.items[i].f, Some((pb, pn.as_slice())), nb).map(std::sync::Arc::new),
                    _ => None,
                };
                for k in i..end {
                    self.steps.push((hs[k], if k + 1 == end { body.clone() } else { None }, k + 1 == end));
                    self.step_names.push(if k + 1 == end { n.clone() } else { None });
                    self.step_warn.push(None);
                }
                names = n;
                i = end;
                continue;
            }
            let mut warn = None;
            if !self.items[i].off && disk && !self.no_batch {
                if let Some(e) = crate::stepcache::load_fail(keys0[i]) {
                    if prof() { eprintln!("[prof] #{i} failed before with the same inputs: not built again"); }
                    self.fail = Some((i, e));
                    break;
                }
            }
            if !self.items[i].off {
                // Picked edges and faces: find them again by name on today's solid.
                let resolved = match &body { Some(b) => crate::names::resolve(&self.items, i, b, names.as_deref().map(|v| v.as_slice())), None => Ok(None) };
                let res = match resolved {
                    Err(e) => Err(e),
                    Ok(None) => apply(&self.items, i, body.clone()),
                    Ok(Some((f, w))) => {
                        let mut tmp = self.items.clone();
                        tmp[i].f = f.clone();
                        warn = w;
                        let r = apply(&tmp, i, body.clone());
                        if r.is_ok() { updates.push((i, f)); }
                        r
                    }
                };
                if prof() { eprintln!("[prof] apply #{i:<3} {:<16} {:>8.1} ms", self.items[i].f.name(), t0.elapsed().as_secs_f64() * 1e3); }
                if std::env::var_os("CUBA_HIST").is_some() {
                    if let Ok(Some(b)) = &res {
                        match b.history() {
                            Some(h) => { let o: Vec<String> = h.faces.iter().take(8).map(|f| format!("{:?}{:?}", f.change, f.origins)).collect(); eprintln!("[hist] #{i} {} ops={} faces={} edges={} :: {}", self.items[i].f.name(), h.operands, h.faces.len(), h.edges.len(), o.join(" ")); }
                            None => eprintln!("[hist] #{i} {} NONE (faces {})", self.items[i].f.name(), b.face_count()),
                        }
                    }
                }
                match res {
                    Ok(b) => {
                        names = match (&b, matches!(self.items[i].f, Feature::Sketch { .. })) {
                            (_, true) => names,
                            (None, _) => None,
                            (Some(nb), _) => match (&before, &names) {
                                (None, _) => crate::names::step_names(i, &self.items[i].f, None, nb).map(std::sync::Arc::new),
                                (Some(pb), Some(pn)) => crate::names::step_names(i, &self.items[i].f, Some((pb, pn.as_slice())), nb).map(std::sync::Arc::new),
                                (Some(_), None) => None,
                            },
                        };
                        body = b;
                        // Allowed (a later step may add to it), but an empty view with no word looks like a fault.
                        if before.is_some() && body.as_ref().is_none_or(|b| b.face_count() == 0) { warn = Some("nothing is left of the part after this step".into()); }
                    }
                    Err(e) => {
                        if disk && !self.no_batch && t0.elapsed().as_secs_f64() * 1e3 >= crate::stepcache::KEEP_MS { crate::stepcache::store_fail(keys0[i], &e); }
                        self.fail = Some((i, e));
                        break;
                    }
                }
            }
            self.steps.push((hs[i], body.clone(), true));
            self.step_names.push(names.clone());
            self.step_warn.push(warn);
            took.push((i, t0.elapsed().as_secs_f64() * 1e3));
            i += 1;
        }
        self.body = body;
        // Keep the result, and every step that was slow to build, for next time: under the keys
        // this run started from (a script run again) and the ones after picks were renamed (the design saved).
        if disk {
            let last = self.steps.iter().rposition(|st| st.2 && st.1.is_some());
            let mut items_after = self.items.clone();
            for (k, f) in &updates { items_after[*k].f = f.clone(); }
            let keys1 = crate::stepcache::keys(&items_after);
            for (k, ms) in took.iter().copied().chain(last.map(|l| (l, f64::INFINITY))) {
                if k < resumed || ms < crate::stepcache::KEEP_MS || self.fail.as_ref().is_some_and(|f| k >= f.0) { continue; }
                let (Some((_, Some(b), true)), Some(nm)) = (self.steps.get(k), self.step_names.get(k)) else { continue };
                let upd: Vec<(usize, Feature)> = updates.iter().filter(|(j, _)| *j <= k).cloned().collect();
                crate::stepcache::store(keys0[k], b, nm.as_deref().map(|v| v.as_slice()), upd.clone());
                if keys1[k] != keys0[k] { crate::stepcache::store(keys1[k], b, nm.as_deref().map(|v| v.as_slice()), upd); }
            }
            self.body_key = last.map(|l| keys1[l]);
        } else {
            self.body_key = None;
        }
        // Store what the picks were found as (moved points, names), keeping the cached steps valid.
        if !updates.is_empty() {
            for (k, f) in updates { self.items[k].f = f; }
            let hs = hashes(&self.items);
            for (st, h) in self.steps.iter_mut().zip(hs) { st.0 = h; }
        }
        if self.fail.is_some() && !self.no_batch && batched {
            // Something failed after a batched step: replay this part one feature at a time.
            self.no_batch = true;
            self.steps.clear();
            self.replay();
            self.no_batch = false;
        }
    }

    /// Features i.. that form one batched boolean (two or more tools with the same Join/Cut, sketches in between):
    /// the end index and the result. None = not batchable here, or it failed (replay one by one for the exact error).
    fn group(&self, i: usize, body: &Body) -> Option<(usize, Body)> {
        if self.no_batch { return None; }
        let op = tool_op(&self.items[i].f).filter(|o| *o == Op::Cut)?;
        if self.items[i].off { return None; }
        let mut members = Vec::new();
        let mut j = i;
        while j < self.items.len() {
            let it = &self.items[j];
            if it.off || matches!(it.f, Feature::Sketch { .. }) { j += 1; continue; }
            if tool_op(&it.f) != Some(op) { break; }
            members.push(j);
            j += 1;
        }
        if members.len() < 2 { return None; }
        let end = members[members.len() - 1] + 1;
        for k in i..end { if matches!(self.items[k].f, Feature::Sketch { .. }) && !self.items[k].off && apply(&self.items, k, None).is_err() { return None; } }
        let mut tmp = self.items.clone();
        for &m in &members { set_op(&mut tmp[m].f, Op::Join); }
        let t0 = crate::plat::Instant::now();
        // The tools do not depend on each other: build them, and union them in chunks, on every core.
        let threads = crate::plat::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 16);
        let chunk = members.len().div_ceil(threads).max(2);
        let tmp = &tmp;
        let parts: Vec<Result<Body, String>> = crate::plat::thread::scope(|s| {
            let hs: Vec<_> = members.chunks(chunk).map(|ms| s.spawn(move || {
                let mut tools = Vec::with_capacity(ms.len());
                for &m in ms {
                    match apply(tmp, m, None) { Ok(Some(t)) => tools.push(t), r => return Err(format!("tool #{m} {:?}", r.err())) }
                }
                join_all(tools)
            })).collect();
            hs.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("tool thread failed".into()))).collect()
        });
        let parts = match parts.into_iter().collect::<Result<Vec<_>, _>>() { Ok(p) => p, Err(e) => { if prof() { eprintln!("[prof] group #{i}: {e}"); } return None; } };
        let tool = match join_all(parts) { Ok(t) => t, Err(e) => { if prof() { eprintln!("[prof] group #{i}: union {e}"); } return None; } };
        if prof() { eprintln!("[prof] group #{i}: {} tools built and joined {:>8.1} ms", members.len(), t0.elapsed().as_secs_f64() * 1e3); }
        match combine(Some(body.clone()), tool, op) { Ok(Some(b)) => Some((end, b)), r => { if prof() { eprintln!("[prof] group #{i}: boolean {:?}", r.err()); } None } }
    }


    fn derive(&mut self) {
        // CUBA_DUMP_RECORD=file.json: the solid's exact record, as data (for checking builders).
        if let (Some(path), Some(b)) = (std::env::var_os("CUBA_DUMP_RECORD"), &self.body) {
            if let Ok(j) = serde_json::to_string_pretty(b.record()) { let _ = crate::plat::fs::write(path, j); }
        }
        let t0 = crate::plat::Instant::now();
        let lap = |what: &str, t: &mut crate::plat::Instant| { if prof() { eprintln!("[prof] derive {what:<8} {:>8.1} ms", t.elapsed().as_secs_f64() * 1e3); } *t = crate::plat::Instant::now(); };
        let mut t = t0;
        self.mesh = TriMesh::default();
        self.edges.clear();
        self.edge_mids.clear();
        self.face_pts.clear();
        self.volume = 0.0;
        self.bbox = [[0.0; 3]; 2];
        let view = self.body.as_ref().and(self.body_key).and_then(crate::stepcache::load_view);
        if let Some(v) = view {
            // Shown before: the same solid looks the same.
            self.mesh = TriMesh { pos: v.pos, tris: v.tris, tri_face: v.tri_face };
            self.edges = v.edges;
            self.edge_mids = v.edge_mids;
            self.face_pts = v.face_pts;
            self.volume = v.volume;
            if let Some(b) = &self.body { crate::mass::remember(b, v.volume); }
            lap("from cache", &mut t);
            let mut lo = [f64::MAX; 3];
            let mut hi = [f64::MIN; 3];
            for p in &self.mesh.pos { for k in 0..3 { lo[k] = lo[k].min(p[k] as f64); hi[k] = hi[k].max(p[k] as f64); } }
            if !self.mesh.pos.is_empty() { self.bbox = [lo, hi]; }
        } else if let Some(b) = &self.body {
            lap("start", &mut t);
            // Volume, mesh, edges and faces are independent queries on the same solid: run them side by side.
            let (vol, mesh, edges, faces) = crate::plat::thread::scope(|s| {
                let timed = &|what: &'static str, t: crate::plat::Instant| if prof() { eprintln!("[prof] derive   {what:<8} {:>8.1} ms", t.elapsed().as_secs_f64() * 1e3); };
                let vol = s.spawn(move || { let t = crate::plat::Instant::now(); let v = crate::mass::volume(b).unwrap_or(0.0); timed("volume", t); v });
                let edges = s.spawn(move || { let t = crate::plat::Instant::now(); let v = b.edges(0.05).ok(); timed("edges", t); v });
                let faces = s.spawn(move || { let t = crate::plat::Instant::now(); let v = b.faces(0.05).ok(); timed("faces", t); v });
                let tm = crate::plat::Instant::now();
                let mesh = b.mesh(&solidcraft_kernel::MeshTolerance { chord: 0.05, angle: Some(0.2) }).ok();
                timed("mesh", tm);
                (vol.join().unwrap_or(0.0), mesh, edges.join().ok().flatten(), faces.join().ok().flatten())
            });
            if let Some(m) = mesh {
                self.mesh.pos = m.positions.iter().map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect();
                self.mesh.tris = m.triangles;
                self.mesh.tri_face = m.tri_face;
            }
            if let Some(es) = edges {
                for e in es {
                    self.edges.push(e.points.iter().map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect());
                    self.edge_mids.push([e.mid.x, e.mid.y, e.mid.z]);
                }
            }
            if let Some(fs) = faces {
                let mut pts = vec![[0.0; 3]; fs.len()];
                for f in fs { if let Some(p) = pts.get_mut(f.index) { *p = [f.centroid.x, f.centroid.y, f.centroid.z]; } }
                self.face_pts = pts;
            }
            self.volume = vol;
            if let Some(key) = self.body_key.filter(|_| t.elapsed().as_secs_f64() * 1e3 >= 30.0 && crate::stepcache::enabled()) {
                crate::stepcache::store_view(key, &crate::stepcache::View { pos: self.mesh.pos.clone(), tris: self.mesh.tris.clone(), tri_face: self.mesh.tri_face.clone(), edges: self.edges.clone(), edge_mids: self.edge_mids.clone(), face_pts: self.face_pts.clone(), volume: vol });
            }
            lap("all", &mut t);
            let mut lo = [f64::MAX; 3];
            let mut hi = [f64::MIN; 3];
            for p in &self.mesh.pos { for k in 0..3 { lo[k] = lo[k].min(p[k] as f64); hi[k] = hi[k].max(p[k] as f64); } }
            if !self.mesh.pos.is_empty() { self.bbox = [lo, hi]; }
        }
        self.status = match &self.fail {
            Some((i, e)) => format!("Feature {} failed: {e}", i + 1),
            None => format!("{} feature{} · {:.1} cm³ · {:.3} kg", self.items.len(), if self.items.len() == 1 { "" } else { "s" }, self.volume / 1000.0, self.volume * 1e-9 * density(&self.material)),
        };
    }


}

/// Number of separate pieces in a mesh (triangles joined by shared vertex positions).
fn pieces(m: &TriMesh) -> usize {
    let mut id = std::collections::HashMap::new();
    let key = |p: [f32; 3]| p.map(|x| (x * 1000.0).round() as i64);
    let vk: Vec<usize> = m.pos.iter().map(|&p| { let n = id.len(); *id.entry(key(p)).or_insert(n) }).collect();
    let mut par: Vec<usize> = (0..id.len()).collect();
    fn root(p: &mut Vec<usize>, mut x: usize) -> usize { while p[x] != x { p[x] = p[p[x]]; x = p[x]; } x }
    for t in &m.tris {
        let a = root(&mut par, vk[t[0] as usize]);
        for &i in &t[1..] { let b = root(&mut par, vk[i as usize]); par[b] = a; }
    }
    let used: std::collections::HashSet<usize> = m.tris.iter().flat_map(|t| t.iter().map(|&i| vk[i as usize])).collect();
    let mut roots = std::collections::HashSet::new();
    for u in used { roots.insert(root(&mut par, u)); }
    roots.len()
}

/// Each step's key: a hash of the history up to and including it.
fn hashes(items: &[Item]) -> Vec<u64> {
    use std::hash::{Hash, Hasher};
    let mut h = 0u64;
    items.iter().map(|it| {
        let mut s = std::collections::hash_map::DefaultHasher::new();
        h.hash(&mut s);
        serde_json::to_string(it).unwrap_or_default().hash(&mut s);
        h = s.finish();
        h
    }).collect()
}

/// Earlier steps a feature builds on (sketch indices).
pub fn refs(f: &Feature) -> Vec<usize> {
    match f {
        Feature::Extrude { sketch, .. } | Feature::Revolve { sketch, .. } | Feature::Sweep { sketch, .. } | Feature::Coil { sketch, .. } | Feature::SheetMetal { sketch, .. } => vec![*sketch],
        Feature::Loft { sketches, .. } | Feature::SurfaceLoft { sketches, .. } => sketches.clone(),
        Feature::Pattern { features, .. } | Feature::CircularPattern { features, .. } | Feature::Mirror { features, .. } | Feature::PathPattern { features, .. } => features.clone(),
        Feature::Rib { sketch, .. } => vec![*sketch],
        _ => vec![],
    }
}
fn refs_mut(f: &mut Feature) -> Vec<&mut usize> {
    match f {
        Feature::Extrude { sketch, .. } | Feature::Revolve { sketch, .. } | Feature::Sweep { sketch, .. } | Feature::Coil { sketch, .. } | Feature::SheetMetal { sketch, .. } => vec![sketch],
        Feature::Loft { sketches, .. } | Feature::SurfaceLoft { sketches, .. } => sketches.iter_mut().collect(),
        Feature::Pattern { features, .. } | Feature::CircularPattern { features, .. } | Feature::Mirror { features, .. } | Feature::PathPattern { features, .. } => features.iter_mut().collect(),
        Feature::Rib { sketch, .. } => vec![sketch],
        _ => vec![],
    }
}

/// A part's mesh in assembly coordinates: points and triangles.
type Placed = (Vec<[f64; 3]>, Vec<[u32; 3]>);

/// The box two meshes share, if they share one.
fn common_box(a: &Placed, b: &Placed) -> Option<([f64; 3], [f64; 3])> {
    let bb = |m: &Placed| m.0.iter().fold(([f64::MAX; 3], [f64::MIN; 3]), |(lo, hi), q| ([0, 1, 2].map(|k| lo[k].min(q[k])), [0, 1, 2].map(|k| hi[k].max(q[k]))));
    let ((al, ah), (bl, bh)) = (bb(a), bb(b));
    let (lo, hi) = ([0, 1, 2].map(|k| al[k].max(bl[k])), [0, 1, 2].map(|k| ah[k].min(bh[k])));
    (0..3).all(|k| hi[k] - lo[k] > 1e-6).then_some((lo, hi))
}

/// Volume two closed meshes share, near enough to tell an overlap: a grid of vertical lines through
/// their common box, and on each the length inside both.
fn mesh_overlap(a: &Placed, b: &Placed, lo: [f64; 3], hi: [f64; 3]) -> f64 {
    const N: usize = 96;
    let s = [(hi[0] - lo[0]) / N as f64, (hi[1] - lo[1]) / N as f64];
    // Off the middle of each cell by an odd fraction, so lines do not run along edges of the mesh.
    let c = [lo[0] + s[0] * 0.4871, lo[1] + s[1] * 0.5137];
    let cross = |m: &Placed| {
        let mut col: Vec<Vec<f64>> = vec![Vec::new(); N * N];
        for t in &m.1 {
            let [p, q, r] = t.map(|i| m.0[i as usize]);
            let d = (q[0] - p[0]) * (r[1] - p[1]) - (r[0] - p[0]) * (q[1] - p[1]);
            if d.abs() < 1e-14 { continue; }
            let rng = |k: usize| {
                let (l, h) = (p[k].min(q[k]).min(r[k]), p[k].max(q[k]).max(r[k]));
                (((l - c[k]) / s[k]).ceil().max(0.0) as usize, ((h - c[k]) / s[k]).floor().min(N as f64 - 1.0))
            };
            let ((x0, x1), (y0, y1)) = (rng(0), rng(1));
            if x1 < 0.0 || y1 < 0.0 { continue; }
            for i in x0..=x1 as usize {
                for j in y0..=y1 as usize {
                    let (x, y) = (c[0] + s[0] * i as f64, c[1] + s[1] * j as f64);
                    let u = ((x - p[0]) * (r[1] - p[1]) - (r[0] - p[0]) * (y - p[1])) / d;
                    let v = ((q[0] - p[0]) * (y - p[1]) - (x - p[0]) * (q[1] - p[1])) / d;
                    if u >= 0.0 && v >= 0.0 && u + v < 1.0 { col[i * N + j].push(p[2] + u * (q[2] - p[2]) + v * (r[2] - p[2])); }
                }
            }
        }
        for z in &mut col { z.sort_by(f64::total_cmp); }
        col
    };
    let (ca, cb) = (cross(a), cross(b));
    let mut len = 0.0;
    for (za, zb) in ca.iter().zip(&cb) {
        // A line that grazed an edge counts an odd number of walls: leave it out.
        if za.len() % 2 == 1 || zb.len() % 2 == 1 { continue; }
        for p in za.chunks(2) { for q in zb.chunks(2) { len += (p[1].min(q[1]) - p[0].max(q[0])).max(0.0); } }
    }
    len * s[0] * s[1]
}

/// Surface area (mm²) and centre of mass (mm, uniform density) of a closed mesh.
pub fn mass_props(m: &TriMesh) -> (f64, [f64; 3]) {
    let (mut area, mut vol, mut c) = (0.0, 0.0, [0.0f64; 3]);
    for t in &m.tris {
        let [a, b, d] = t.map(|i| m.pos[i as usize].map(|x| x as f64));
        let (u, w) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [d[0] - a[0], d[1] - a[1], d[2] - a[2]]);
        let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        area += (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.0;
        // Signed tetrahedron (origin, a, b, d).
        let v = (a[0] * (b[1] * d[2] - b[2] * d[1]) - a[1] * (b[0] * d[2] - b[2] * d[0]) + a[2] * (b[0] * d[1] - b[1] * d[0])) / 6.0;
        vol += v;
        for k in 0..3 { c[k] += v * (a[k] + b[k] + d[k]) / 4.0; }
    }
    if vol.abs() < 1e-12 { return (area, [0.0; 3]); }
    (area, c.map(|x| x / vol))
}

/// The design as .cuba JSON (what Save writes).
impl Doc {
    pub fn design_json(&mut self) -> String {
        self.sync();
        serde_json::to_string_pretty(&json!({ "cuba": FILE_FORMAT, "parts": self.parts, "mates": self.mates })).unwrap_or_default()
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

/// The Join/Cut/Intersect of a feature that adds a stand-alone tool shape (not one made from the body).
fn tool_op(f: &Feature) -> Option<Op> {
    match f {
        Feature::Extrude { op, .. } | Feature::Revolve { op, .. } | Feature::Sweep { op, .. } | Feature::Loft { op, .. } | Feature::Coil { op, .. }
        | Feature::Box { op, .. } | Feature::Cylinder { op, .. } | Feature::Sphere { op, .. } | Feature::Torus { op, .. } | Feature::Import { op, .. } | Feature::SheetMetal { op, .. } | Feature::SurfaceLoft { op, .. } => Some(*op),
        _ => None,
    }
}
fn set_op(f: &mut Feature, o: Op) {
    match f {
        Feature::Extrude { op, .. } | Feature::Revolve { op, .. } | Feature::Sweep { op, .. } | Feature::Loft { op, .. } | Feature::Coil { op, .. }
        | Feature::Box { op, .. } | Feature::Cylinder { op, .. } | Feature::Sphere { op, .. } | Feature::Torus { op, .. } | Feature::Import { op, .. } | Feature::SheetMetal { op, .. } | Feature::SurfaceLoft { op, .. } => *op = o,
        _ => {}
    }
}

/// Milliseconds since the program started (for profiling timelines).
fn since_start() -> f64 { START.get_or_init(crate::plat::Instant::now).elapsed().as_secs_f64() * 1e3 }
pub static START: std::sync::OnceLock<crate::plat::Instant> = std::sync::OnceLock::new();
fn prof() -> bool { static P: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *P.get_or_init(|| std::env::var_os("CUBA_PROFILE").is_some()) }

fn zero3(v: &[f64; 3]) -> bool { *v == [0.0; 3] }

/// The names of the solids in a STEP file (the part each sits in), to import them as separate parts;
/// empty when it is not a STEP file or cannot be read.
pub fn step_solids(path: &str) -> Vec<String> {
    let low = path.to_ascii_lowercase();
    if !(low.ends_with(".step") || low.ends_with(".stp")) { return vec![]; }
    file_solids(path).map(|v| v.iter().map(|b| b.0.clone()).collect()).unwrap_or_default()
}

type Solids = Result<std::sync::Arc<Vec<(String, Body)>>, String>;
/// The solids of a STEP or IGES file and their names. The last file read is kept, so the parts of
/// an assembly, which are built side by side from one file, read it once and not once each.
fn file_solids(path: &str) -> Solids {
    static LAST: std::sync::Mutex<Option<(String, Solids)>> = std::sync::Mutex::new(None);
    let m = crate::plat::fs::metadata(path).map_err(|e| format!("{path}: {e}"))?;
    let stamp = format!("{}|{}|{:?}", std::path::absolute(path).unwrap_or_else(|_| path.into()).display(), m.len(), m.modified().ok());
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((s, r)) = &*last { if *s == stamp { return r.clone(); } }
    let low = path.to_ascii_lowercase();
    let read = || -> Solids {
        // Older programs write names with accents in one byte each (Latin-1).
        let text = String::from_utf8(crate::plat::fs::read(path).map_err(|e| format!("{path}: {e}"))?)
            .unwrap_or_else(|e| e.into_bytes().iter().map(|&b| b as char).collect());
        let imp = if low.ends_with(".igs") || low.ends_with(".iges") { solidcraft_kernel::iges_import(&text) } else { solidcraft_kernel::step_import(&text) }.map_err(ke)?;
        Ok(std::sync::Arc::new(imp.bodies.into_iter().enumerate().map(|(k, b)| {
            let n = b.path.last().filter(|s| !s.trim().is_empty()).cloned().unwrap_or(b.name);
            (if n.trim().is_empty() { format!("Body {}", k + 1) } else { n }, b.body)
        }).collect()))
    };
    let r = read();
    *last = Some((stamp, r.clone()));
    r
}

fn first_part() -> Part { Part { fixed: true, ..Part::new("Part 1".into()) } }

/// Parts and mates of a .cuba file (version 1 files are one part).
/// The .cuba format this version writes. 3: sketches may sit on any plane (`frame`), which Cuba 1.0
/// (format 2) does not know and would silently put back on XY. A file newer than this is refused,
/// never built half-understood.
pub const FILE_FORMAT: u64 = 3;

fn read_file(path: &str) -> Result<(Vec<Part>, Vec<Mate>), String> {
    // Another CAD's file: each solid in it is a part.
    if [".step", ".stp", ".igs", ".iges", ".stl", ".3mf"].iter().any(|e| path.to_ascii_lowercase().ends_with(e)) {
        crate::plat::fs::metadata(path).map_err(|e| format!("{path}: {e}"))?;
        let part = |name: String, body: Option<usize>| Part { features: vec![Item { f: Feature::Import { path: path.into(), op: Op::Join, body }, off: false }], ..Part::new(name) };
        let names = step_solids(path);
        if names.len() > 1 { return Ok((names.into_iter().enumerate().map(|(k, n)| part(n, Some(k))).collect(), vec![])); }
        let name = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Part 1".into());
        return Ok((vec![part(name, None)], vec![]));
    }
    let t = crate::plat::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    if t.is_empty() { return Err(format!("{path} is empty")); }
    let bad = |e: String| format!("{path} is not a Cuba design, or it is damaged ({e})");
    let t = String::from_utf8(t).map_err(|_| bad("it is not text".into()))?;
    let v: Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| bad(e.to_string()))?;
    if let Some(f) = v.get("cuba").and_then(|f| f.as_u64()).filter(|f| *f > FILE_FORMAT) {
        return Err(format!("{path} was saved by a newer version of Cuba (file format {f}; this version reads up to {FILE_FORMAT}). Update Cuba to open it."));
    }
    if v.get("parts").is_some() {
        let parts: Vec<Part> = serde_json::from_value(v["parts"].clone()).map_err(ke)?;
        let mates: Vec<Mate> = serde_json::from_value(v.get("mates").cloned().unwrap_or(json!([]))).map_err(ke)?;
        if parts.is_empty() { return Err("file has no parts".into()); }
        return Ok((parts, mates));
    }
    if v.get("features").is_none() { return Err(format!("{path} is not a Cuba design (no parts or features)")); }
    let features: Vec<Item> = serde_json::from_value(v["features"].clone()).map_err(ke)?;
    let name = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Part 1".into());
    Ok((vec![Part { features, material: v["material"].as_str().unwrap_or("steel").into(), fixed: true, ..Part::new(name) }], vec![]))
}

fn xml(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

fn px800() -> u32 { 800 }

/// Software-rendered picture of a mesh: shaded faces, dark outlines where faces meet, fitted to the frame.
/// view: iso (default), top, bottom, front, back, right, left.
pub fn render_png(m: &TriMesh, view: &str, size: u32) -> Result<Vec<u8>, String> {
    if m.tris.is_empty() { return Err("nothing to render yet".into()); }
    let out = size.clamp(64, 1024) as usize;
    let n = out * 2; // 2x supersampling
    let nz = |v: [f64; 3]| { let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12); [v[0] / l, v[1] / l, v[2] / l] };
    let cr = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let dt = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (yaw, pitch) = (-0.9f64, 0.55f64);
    let (f, up) = match view.to_ascii_lowercase().as_str() {
        "top" => ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
        "bottom" => ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        "front" => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        "back" => ([0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
        "right" => ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        "left" => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        "" | "iso" => (nz([-(pitch.cos() * yaw.cos()), -(pitch.cos() * yaw.sin()), -pitch.sin()]), [0.0, 0.0, 1.0]),
        v => return Err(format!("unknown view {v}: use iso, top, bottom, front, back, right or left")),
    };
    let r = nz(cr(f, up));
    let u = cr(r, f);
    let light = nz([-f[0] + u[0] * 0.6 - r[0] * 0.4, -f[1] + u[1] * 0.6 - r[1] * 0.4, -f[2] + u[2] * 0.6 - r[2] * 0.4]);
    let pts: Vec<[f64; 3]> = m.pos.iter().map(|p| { let p = p.map(|x| x as f64); [dt(p, r), dt(p, u), dt(p, f)] }).collect();
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in &pts { for k in 0..2 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } }
    let span = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-9);
    let sc = n as f64 * 0.86 / span;
    let (cx, cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
    let scr: Vec<[f64; 3]> = pts.iter().map(|p| [(p[0] - cx) * sc + n as f64 / 2.0, n as f64 / 2.0 - (p[1] - cy) * sc, p[2]]).collect();
    let mut depth = vec![f64::MAX; n * n];
    let mut id = vec![u32::MAX; n * n];
    let mut col = vec![0f32; n * n];
    let mut nrm = vec![[0f32; 3]; n * n];
    for (ti, t) in m.tris.iter().enumerate() {
        let [a, b, c] = t.map(|i| scr[i as usize]);
        let [a3, b3, c3] = t.map(|i| m.pos[i as usize].map(|x| x as f64));
        let mut nn = nz(cr([b3[0] - a3[0], b3[1] - a3[1], b3[2] - a3[2]], [c3[0] - a3[0], c3[1] - a3[1], c3[2] - a3[2]]));
        if dt(nn, f) > 0.0 { nn = nn.map(|x| -x); }
        let shade = (0.42 + 0.58 * dt(nn, light).max(0.0)) as f32;
        let n32 = nn.map(|x| x as f32);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-12 { continue; }
        let x0 = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
        let x1 = (a[0].max(b[0]).max(c[0]).ceil() as usize).min(n - 1);
        let y0 = a[1].min(b[1]).min(c[1]).floor().max(0.0) as usize;
        let y1 = (a[1].max(b[1]).max(c[1]).ceil() as usize).min(n - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let w0 = ((b[0] - px) * (c[1] - py) - (b[1] - py) * (c[0] - px)) / area;
                let w1 = ((c[0] - px) * (a[1] - py) - (c[1] - py) * (a[0] - px)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 { continue; }
                let z = w0 * a[2] + w1 * b[2] + w2 * c[2];
                let k = y * n + x;
                if z < depth[k] { depth[k] = z; id[k] = ti as u32; col[k] = shade; nrm[k] = n32; }
            }
        }
    }
    // Outlines where the surface folds (normals differ by more than ~30°), at silhouettes and at depth jumps.
    let jump = span * 0.015;
    let base = [150.0f32, 175.0, 205.0];
    let bg = [30u8, 34, 42];
    let mut rgb = vec![0u8; out * out * 3];
    for oy in 0..out {
        for ox in 0..out {
            let mut acc = [0f32; 3];
            for (sx, sy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (x, y) = (ox * 2 + sx, oy * 2 + sy);
                let k = y * n + x;
                let c = if id[k] == u32::MAX { bg.map(|v| v as f32) } else {
                    let edge = [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                        let (xx, yy) = (x as i64 + dx, y as i64 + dy);
                        if xx < 0 || yy < 0 || xx >= n as i64 || yy >= n as i64 { return true; }
                        let j = yy as usize * n + xx as usize;
                        if id[j] == u32::MAX { return true; }
                        let (a, b) = (nrm[k], nrm[j]);
                        a[0] * b[0] + a[1] * b[1] + a[2] * b[2] < 0.87 || (depth[j] - depth[k]).abs() > jump
                    });
                    if edge { [18.0, 21.0, 28.0] } else { base.map(|v| v * col[k]) }
                };
                for j in 0..3 { acc[j] += c[j] / 4.0; }
            }
            let o = (oy * out + ox) * 3;
            for j in 0..3 { rgb[o + j] = acc[j].round().clamp(0.0, 255.0) as u8; }
        }
    }
    let mut raw = Vec::with_capacity(out * (out * 3 + 1));
    for y in 0..out { raw.push(0); raw.extend_from_slice(&rgb[y * out * 3..(y + 1) * out * 3]); }
    let chunk = |t: &[u8], d: &[u8]| -> Vec<u8> {
        let mut v = (d.len() as u32).to_be_bytes().to_vec();
        let mut td = t.to_vec(); td.extend_from_slice(d);
        v.extend_from_slice(&td);
        v.extend_from_slice(&crc32(&td).to_be_bytes());
        v
    };
    let mut ih = Vec::new();
    ih.extend_from_slice(&(out as u32).to_be_bytes()); ih.extend_from_slice(&(out as u32).to_be_bytes());
    ih.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
    png.extend(chunk(b"IHDR", &ih));
    png.extend(chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6)));
    png.extend(chunk(b"IEND", &[]));
    Ok(png)
}

fn crc32(d: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in d { c ^= b as u32; for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; } }
    !c
}

/// Uncompressed zip archive (enough for 3MF packages).
fn zip_store(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut dir) = (Vec::new(), Vec::new());
    let le16 = |v: &mut Vec<u8>, x: u16| v.extend(x.to_le_bytes());
    let le32 = |v: &mut Vec<u8>, x: u32| v.extend(x.to_le_bytes());
    for (name, data) in files {
        let (off, crc, n) = (out.len() as u32, crc32(data), data.len() as u32);
        le32(&mut out, 0x0403_4b50); le16(&mut out, 20); le16(&mut out, 0); le16(&mut out, 0); le16(&mut out, 0); le16(&mut out, 0x21);
        le32(&mut out, crc); le32(&mut out, n); le32(&mut out, n); le16(&mut out, name.len() as u16); le16(&mut out, 0);
        out.extend(name.as_bytes()); out.extend(*data);
        le32(&mut dir, 0x0201_4b50); le16(&mut dir, 20); le16(&mut dir, 20); le16(&mut dir, 0); le16(&mut dir, 0); le16(&mut dir, 0); le16(&mut dir, 0x21);
        le32(&mut dir, crc); le32(&mut dir, n); le32(&mut dir, n); le16(&mut dir, name.len() as u16);
        for _ in 0..4 { le16(&mut dir, 0); } le32(&mut dir, 0); le32(&mut dir, off); dir.extend(name.as_bytes());
    }
    let (start, size) = (out.len() as u32, dir.len() as u32);
    out.extend(dir);
    le32(&mut out, 0x0605_4b50); le32(&mut out, 0); le16(&mut out, files.len() as u16); le16(&mut out, files.len() as u16);
    le32(&mut out, size); le32(&mut out, start); le16(&mut out, 0);
    out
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

#[cfg(test)]
mod overlap {
    use super::*;
    fn run(v: Value) -> Doc { let mut d = Doc::default(); for c in v.as_array().unwrap() { d.run(serde_json::from_value(c.clone()).unwrap()).unwrap(); } d }

    #[test]
    fn meshes_agree_with_the_exact_overlap_and_touching_parts_do_not_count() {
        for (x, want) in [(20.0, 6000.0), (40.0, 0.0), (90.0, 0.0)] {
            let mut d = run(json!([
                {"cmd": "add", "feature": {"type": "Box", "corner": [0, 0, 0], "size": [40, 30, 10], "rot": [0, 0, 0], "op": "Join"}},
                {"cmd": "add_part"},
                {"cmd": "add", "feature": {"type": "Box", "corner": [x, 0, 0], "size": [40, 30, 10], "rot": [0, 0, 0], "op": "Join"}}]));
            let v = d.run(Command::Interference).unwrap();
            let got = v["interference"].as_array().unwrap().iter().map(|h| h["overlap_mm3"].as_f64().unwrap()).sum::<f64>();
            assert!((got - want).abs() < 1.0, "at {x}: {got}, not {want}");
            let m: Vec<Placed> = (0..2).map(|i| (d.part_mesh(i).pos.iter().map(|q| q.map(|x| x as f64)).collect(), d.part_mesh(i).tris.clone())).collect();
            let rough = common_box(&m[0], &m[1]).map_or(0.0, |(lo, hi)| mesh_overlap(&m[0], &m[1], lo, hi));
            assert!((rough - want).abs() < want * 0.03 + 0.5, "mesh at {x}: {rough}, not {want}");
        }
    }
}

#[cfg(test)]
mod file_version {
    use super::*;

    fn write(name: &str, text: &str) -> String {
        let p = std::env::temp_dir().join(name);
        std::fs::write(&p, text).unwrap();
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn a_file_from_a_newer_cuba_is_refused_not_built_wrong() {
        let p = write("cuba_from_the_future.cuba", r#"{"cuba": 99, "parts": [{"name": "P", "features": []}], "mates": []}"#);
        let e = read_file(&p).unwrap_err();
        assert!(e.contains("newer version of Cuba"), "{e}");
    }

    #[test]
    fn saved_files_carry_the_current_format() {
        let mut d = Doc::default();
        let v: Value = serde_json::from_str(&d.design_json()).unwrap();
        assert_eq!(v["cuba"], json!(FILE_FORMAT));
        assert!(FILE_FORMAT >= 3, "sketches on any plane need format 3: 1.0 wrote 2 and ignores their planes");
    }

    #[test]
    fn files_of_this_format_and_older_still_open() {
        for n in [2, FILE_FORMAT] {
            let p = write(&format!("cuba_format_{n}.cuba"), &format!(r#"{{"cuba": {n}, "parts": [{{"name": "P", "features": []}}], "mates": []}}"#));
            assert!(read_file(&p).is_ok(), "format {n}");
        }
    }
}

#[cfg(test)]
mod pattern_and_wall {
    use super::*;
    fn cmd(v: Value) -> Command { serde_json::from_value(v).unwrap() }
    fn run(cs: Value) -> Doc { let mut d = Doc::default(); for c in cs.as_array().unwrap() { d.run(cmd(c.clone())).unwrap(); } assert!(d.fail.is_none(), "{:?}", d.fail); d }
    fn vol(d: &Doc) -> f64 { d.info()["volume_mm3"].as_f64().unwrap() }
    #[test]
    fn a_pattern_repeats_steps_in_the_order_they_were_made() {
        let with = |f: Value| run(json!([{"cmd":"add","feature":{"type":"Cylinder","base":[0,0,0],"radius":30,"height":5}},
            {"cmd":"add","feature":{"type":"Cylinder","base":[24,0,0],"radius":4,"height":15}},
            {"cmd":"add","feature":{"type":"Hole","at":[24,0,15],"axis":"Z","diameter":3,"depth":15,"thread":"","kind":{"style":"Simple"}}},
            {"cmd":"add","feature":{"type":"CircularPattern","count":4,"axis":"Z","angle_deg":360,"features":f}}]));
        let want = PI * (900.0 * 5.0 + 4.0 * (16.0 * 10.0 - 2.25 * 15.0));
        for f in [json!([1, 2]), json!([2, 1]), json!([2, 1, 2])] { let v = vol(&with(f)); assert!((v - want).abs() < 1.0, "{v} vs {want}"); }
    }
    #[test]
    fn thin_wall_along_open_curves() {
        let wall = |shape: Value, t: f64| vol(&run(json!([{"cmd":"add","feature":{"type":"Sketch","plane":"XY","offset":0,"constraints":[],"shapes":[shape]}},
            {"cmd":"add","feature":{"type":"Extrude","sketch":0,"distance":10,"thin":t}}])));
        // A wall centred on a curve holds length x thickness x height, however it bends.
        let pts = [[11.0, 0.0], [22.0, -4.0], [34.0, -14.0], [42.0, -20.0]];
        let len: f64 = crate::geom2::spline_bez(&pts, false).iter().map(|b| {
            let p = |u: f64| { let w = 1.0 - u; [0, 1].map(|k| w * w * w * b[0][k] + 3.0 * w * w * u * b[1][k] + 3.0 * w * u * u * b[2][k] + u * u * u * b[3][k]) };
            (0..2000).map(|i| { let (a, c) = (p(i as f64 / 2000.0), p((i + 1) as f64 / 2000.0)); (c[0] - a[0]).hypot(c[1] - a[1]) }).sum::<f64>()
        }).sum();
        let v = wall(json!({"shape":"Spline","pts":pts,"closed":false}), 2.5);
        assert!((v - len * 25.0).abs() < 0.002 * v, "{v} vs {}", len * 25.0);
        // A line running into a tangent half circle.
        let v = wall(json!({"shape":"Poly","pts":[[0,0],[20,0],[20,16]],"bulge":[0,1],"closed":false}), 2.0);
        let want = (20.0 + PI * 8.0) * 20.0;
        assert!((v - want).abs() < 0.5, "{v} vs {want}");
    }
    #[test]
    fn round_parts_know_their_axis() {
        let d = run(json!([{"cmd":"add","feature":{"type":"Cylinder","base":[7,-3,0],"radius":10,"height":5}},{"cmd":"add","feature":{"type":"Box","corner":[7,-3,0],"size":[40,5,5]}}]));
        assert_eq!(round_axis(&d.items), Some([7.0, -3.0]));
        let d = run(json!([{"cmd":"add","feature":{"type":"Box","corner":[0,0,0],"size":[40,5,5]}}]));
        assert_eq!(round_axis(&d.items), None);
    }
}

#[cfg(test)]
mod mates_on_exact_faces {
    use super::*;
    fn doc() -> Doc {
        let mut d = Doc::default();
        for c in json!([{"cmd":"add","feature":{"type":"Cylinder","base":[0,0,0],"radius":4.9,"height":60}},{"cmd":"add_part"},
            {"cmd":"add","feature":{"type":"Cylinder","base":[0,0,0],"radius":40,"height":4}},{"cmd":"add","feature":{"type":"Cylinder","base":[0,0,0],"radius":12,"height":24}},
            {"cmd":"add","feature":{"type":"Sketch","plane":"XY","offset":4,"constraints":[],"shapes":[{"shape":"Spline","pts":[[11,0],[22,-4],[30,-12],[36,-16]],"closed":false}]}},
            {"cmd":"add","feature":{"type":"Extrude","sketch":2,"distance":14,"thin":2}},{"cmd":"add","feature":{"type":"CircularPattern","count":6,"axis":"Z","angle_deg":360,"features":[3]}},
            {"cmd":"set_part","index":1,"at":[70,20,9]}]).as_array().unwrap() { d.run(serde_json::from_value(c.clone()).unwrap()).unwrap(); }
        d
    }
    fn mate(d: &mut Doc, fb: [f64; 3]) { d.run(serde_json::from_value(json!({"cmd":"add_mate","mate":{"mate":"Concentric","a":0,"fa":[4.9,0,30],"b":1,"fb":fb}})).unwrap()).unwrap(); }
    #[test]
    fn a_concentric_mate_is_exact_and_never_takes_a_free_curve_for_round() {
        // On the hub between two blades, on the flat top of the hub, on a blade's side and on a blade's end.
        for fb in [[12.0 * 0.5f64.cos(), 12.0 * 0.5f64.sin(), 15.0], [-6.0, -6.0, 24.0], [22.0, -3.0, 10.0], [36.0, -16.0, 10.0]] {
            let mut d = doc();
            mate(&mut d, fb);
            let p = &d.parts[1];
            assert!(p.at[0].abs() < 1e-6 && p.at[1].abs() < 1e-6, "{fb:?}: {:?}", p.at);
            assert!(p.rot[0].abs() < 1e-6 && p.rot[1].abs() < 1e-6, "{fb:?}: {:?}", p.rot);
            d.rebuild();
            assert!(d.asm_err.is_none() && d.asm.ok, "{fb:?}: {:?}", d.asm_err);
        }
    }
}

#[cfg(test)]
mod part_edits {
    use super::*;
    /// The window runs a command first and builds after it: nothing may read a part that is not built yet.
    #[test]
    fn copying_and_deleting_parts_never_reads_an_unbuilt_one() {
        let run = |d: &mut Doc, v: serde_json::Value| {
            d.defer = true;
            d.run(serde_json::from_value(v).unwrap()).unwrap();
            d.defer = false;
            for i in 0..d.parts.len() { d.part_mesh(i); d.part_edges(i); d.part_body(i); d.part_volume(i); d.part_fail(i); }
            d.asm_bbox(); d.total_mass(); d.info();
        };
        let mut d = Doc::new();
        run(&mut d, json!({"cmd": "add", "feature": {"type": "Box", "corner": [0, 0, 0], "size": [10, 10, 10], "op": "Join"}}));
        run(&mut d, json!({"cmd": "copy_part", "index": 0}));
        run(&mut d, json!({"cmd": "copy_part", "index": 1}));
        d.refresh();
        assert_eq!((0..3).map(|i| d.part_volume(i).round()).sum::<f64>(), 3000.0);
        run(&mut d, json!({"cmd": "delete_part", "index": 0}));
        run(&mut d, json!({"cmd": "undo"}));
        run(&mut d, json!({"cmd": "undo"}));
        run(&mut d, json!({"cmd": "redo"}));
        d.refresh();
        assert_eq!((0..3).map(|i| d.part_volume(i).round()).sum::<f64>(), 3000.0);
    }
}

#[cfg(test)]
mod patterns_of_patterns {
    use super::*;
    fn doc(steps: serde_json::Value) -> Doc {
        let mut d = Doc::new();
        for f in steps.as_array().unwrap() { d.run(serde_json::from_value(json!({"cmd": "add", "feature": f})).unwrap()).unwrap(); }
        d.rebuild();
        d
    }
    /// A ring of four holes on one end of a plate, mirrored to the other end, then the plate and all eight again.
    #[test]
    fn a_ring_of_holes_can_be_mirrored_and_repeated() {
        let hole = std::f64::consts::PI * 9.0 * 10.0;
        let plate = |last: serde_json::Value| json!([
            {"type": "Box", "corner": [0, 0, 0], "size": [100, 40, 10], "op": "Join"},
            {"type": "Cylinder", "base": [20, 10, -1], "axis": "Z", "radius": 3, "height": 12, "op": "Cut"},
            {"type": "CircularPattern", "count": 4, "axis": "Z", "angle_deg": 360, "center": [20, 20, 0], "features": [1]},
            last]);
        // The ring alone, or with its own first hole listed too: the same eight holes.
        for list in [json!([2]), json!([1, 2])] {
            let d = doc(plate(json!({"type": "Mirror", "plane": "YZ", "offset": 50, "features": list})));
            assert!(d.fail.is_none(), "{:?}", d.fail);
            assert!((d.part_volume(0) - (40000.0 - 8.0 * hole)).abs() < 1e-3, "{}", d.part_volume(0));
        }
        let mut v = plate(json!({"type": "Mirror", "plane": "YZ", "offset": 50, "features": [2]}));
        v.as_array_mut().unwrap().push(json!({"type": "Pattern", "count": 3, "step": [0, 60, 0], "features": [0, 3]}));
        let d = doc(v);
        assert!(d.fail.is_none(), "{:?}", d.fail);
        assert!((d.part_volume(0) - 3.0 * (40000.0 - 8.0 * hole)).abs() < 1e-3, "{}", d.part_volume(0));
        assert_eq!(repeatable(&d.items), vec![0, 1, 2, 3, 4]);
        // A pattern of the whole part has no steps of its own to copy.
        let d = doc(json!([{"type": "Box", "corner": [0, 0, 0], "size": [5, 5, 5], "op": "Join"}, {"type": "Pattern", "count": 2, "step": [9, 0, 0]}, {"type": "Mirror", "plane": "XY", "features": [1]}]));
        assert!(d.fail.is_some());
    }
    /// Bolt holes along a pipe turn about the pipe; a radial hole in an upright hub turns about the hub.
    #[test]
    fn a_new_circular_pattern_goes_around_the_right_axis() {
        let pipe = doc(json!([{"type": "Cylinder", "base": [0, 5, 7], "axis": "X", "radius": 40, "height": 10, "op": "Join"}, {"type": "Cylinder", "base": [-1, 5, 37], "axis": "X", "radius": 4, "height": 20, "op": "Cut"}]));
        assert_eq!(level_axis(&pipe.items, 1), Some((Axis::X, [0.0, 5.0, 7.0])));
        let hub = doc(json!([{"type": "Cylinder", "base": [0, 0, 0], "axis": "Z", "radius": 40, "height": 20, "op": "Join"}, {"type": "Cylinder", "base": [0, 0, 10], "axis": "X", "radius": 4, "height": 50, "op": "Cut"}]));
        assert_eq!(level_axis(&hub.items, 1), None);
    }
}

#[cfg(test)]
mod mates_move_no_more_than_needed {
    use super::*;
    fn cmd(d: &mut Doc, v: serde_json::Value) { d.run(serde_json::from_value(v).unwrap()).unwrap(); }
    fn cyl(d: &mut Doc, base: [f64; 3], r: f64, h: f64, op: &str) { cmd(d, json!({"cmd": "add", "feature": {"type": "Cylinder", "base": base, "axis": "Z", "radius": r, "height": h, "op": op}})); }
    /// A stem and a handwheel, both upright and free, far apart: flush tops slide the wheel, nothing tilts.
    #[test]
    fn level_faces_slide_and_never_tilt() {
        for flip in [true, false] {
            let mut d = Doc::new();
            cyl(&mut d, [0.0; 3], 5.0, 110.0, "Join");
            cmd(&mut d, json!({"cmd": "set_part", "index": 0, "fixed": false, "at": [110, 80, 0]}));
            cmd(&mut d, json!({"cmd": "add_part", "name": "wheel"}));
            cyl(&mut d, [0.0, 0.0, -8.0], 10.0, 16.0, "Join");
            cmd(&mut d, json!({"cmd": "set_part", "index": 1, "at": [0, 120, 60]}));
            // Flush: top to top. Touching: the stem's top to the wheel's underside.
            let fb = if flip { [6, 0, 8] } else { [6, 0, -8] };
            cmd(&mut d, json!({"cmd": "add_mate", "mate": {"mate": "Planar", "a": 0, "fa": [0, 0, 110], "b": 1, "fb": fb, "offset": 0, "flip": flip}}));
            assert!(d.asm.ok);
            assert_eq!(d.parts[0].at, [110.0, 80.0, 0.0]);
            assert_eq!((d.parts[0].rot, d.parts[1].rot), ([0.0; 3], [0.0; 3]));
            assert_eq!(d.parts[1].at, [0.0, 120.0, if flip { 102.0 } else { 118.0 }]);
            // Dragging either one takes the other along.
            d.drag_part(1, [0.0, 0.0, 200.0]);
            assert_eq!(d.parts[1].at, [0.0, 0.0, 200.0]);
            assert!((d.parts[0].at[2] - if flip { 98.0 } else { 82.0 }).abs() < 1e-6 && d.parts[0].rot == [0.0; 3]);
        }
    }
    /// Two links pinned to a base and to each other: here the links do have to turn.
    #[test]
    fn a_linkage_still_turns_its_links() {
        let mut d = Doc::new();
        cmd(&mut d, json!({"cmd": "add", "feature": {"type": "Box", "corner": [-10, -10, -5], "size": [80, 20, 5], "op": "Join"}}));
        cyl(&mut d, [0.0; 3], 3.0, 10.0, "Join");
        cyl(&mut d, [60.0, 0.0, 0.0], 3.0, 10.0, "Join");
        for (k, z) in [(1, 0.0), (2, 5.0)] {
            cmd(&mut d, json!({"cmd": "add_part", "name": "link"}));
            cmd(&mut d, json!({"cmd": "add", "feature": {"type": "Box", "corner": [-6, -6, 0], "size": [62, 12, 5], "op": "Join"}}));
            cyl(&mut d, [0.0, 0.0, -1.0], 3.0, 7.0, "Cut");
            cyl(&mut d, [50.0, 0.0, -1.0], 3.0, 7.0, "Cut");
            cmd(&mut d, json!({"cmd": "set_part", "index": k, "at": [if k == 1 { 0 } else { 60 }, 0, z], "rot": [0, 0, if k == 1 { 40 } else { 120 }]}));
        }
        let con = |a: usize, fa: [f64; 3], b: usize, fb: [f64; 3]| json!({"cmd": "add_mate", "mate": {"mate": "Concentric", "a": a, "fa": fa, "b": b, "fb": fb}});
        cmd(&mut d, con(0, [3.0, 0.0, 2.0], 1, [3.0, 0.0, 2.0]));
        cmd(&mut d, con(0, [63.0, 0.0, 2.0], 2, [3.0, 0.0, 2.0]));
        cmd(&mut d, con(1, [53.0, 0.0, 2.0], 2, [53.0, 0.0, 2.0]));
        assert!(d.asm.ok);
        let tip = |p: &Part| asm::apply(&p.matrix(), [50.0, 0.0, 0.0]);
        let (a, b) = (tip(&d.parts[1]), tip(&d.parts[2]));
        assert!((a[0] - 30.0).abs() < 1e-4 && (a[1].abs() - 40.0).abs() < 1e-4 && (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4, "{a:?} {b:?}");
    }
}
