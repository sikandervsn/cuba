//! The window: egui on OpenGL (glow). The model is CPU-projected and flat-shaded, with a small
//! software depth buffer for hidden edges and picking, so it runs on weak integrated GPUs.

use crate::model::{plane_of, HoleKind, Axis, Command, Doc, Feature, Op, PlaneSel, Shape2, TriMesh, MATERIALS};
use crate::sketch::{self as sk, Con};
use crate::geom2;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use serde_json::{json, Value};

/// A command script shown being built: one command at a time, each one's model on screen before the next.
pub struct Play { pub name: String, pub cmds: std::collections::VecDeque<Command> }

#[cfg(not(target_arch = "wasm32"))]
pub fn run(open: Option<String>) -> Result<(), String> { run_with(open, None) }

#[cfg(not(target_arch = "wasm32"))]
pub fn run_with(open: Option<String>, play: Option<Play>) -> Result<(), String> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_min_inner_size([800.0, 500.0]).with_title("Cuba").with_app_id("cuba").with_icon(std::sync::Arc::new(egui::IconData { rgba: include_bytes!("../assets/icon-64.rgba").to_vec(), width: 64, height: 64 })).with_maximized(true),
        depth_buffer: 24,
        multisampling: 4,
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    if ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"].iter().all(|v| std::env::var_os(v).is_none_or(|x| x.is_empty())) {
        return Err("there is no desktop here to open a window on. To build a design without one: cuba run design.json".into());
    }
    eframe::run_native("Cuba", opts, Box::new(move |cc| Ok(start(cc, open, play)))).map_err(|e| e.to_string())
}

/// Set the look up and make the app, the same on a PC and in a browser.
pub fn start(cc: &eframe::CreationContext<'_>, open: Option<String>, play: Option<Play>) -> Box<dyn eframe::App> {
        cc.egui_ctx.set_visuals(theme());
        // A double-click on a number selects all of it. egui selects one word, the 80 of "80.0", so
        // typing 62.5 made "62.5.0" and the size quietly became 62.
        cc.egui_ctx.on_end_pass("select whole value", std::sync::Arc::new(|ui| {
            let ctx = ui.ctx().clone();
            if !ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)) { return; }
            let Some(id) = ctx.memory(|m| m.focused()) else { return };
            let Some(mut st) = egui::text_edit::TextEditState::load(&ctx, id) else { return };
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(4096))));
            st.store(&ctx, id);
        }));
        system_fonts(&cc.egui_ctx);
        cc.egui_ctx.all_styles_mut(|s| { s.spacing.item_spacing = Vec2::new(6.0, 5.0); s.spacing.button_padding = Vec2::new(8.0, 3.0); });
        let mut app = App::new();
        app.upd_rx = crate::update::check(&cc.egui_ctx, false);
        #[cfg(not(any(windows, target_arch = "wasm32")))]
        { app.parent = rfd::FileDialog::new().set_parent(cc); }
        #[cfg(target_os = "linux")]
        { app.drops = Some(crate::waydrop::listen(cc.egui_ctx.clone())); }
        if let Some(p) = open { app.open(p, &cc.egui_ctx); }
        if let Some(p) = play {
            if p.cmds.iter().any(|c| matches!(c, Command::AddPart { .. })) { app.set_rib(Rib::Assemble); }
            let total = p.cmds.len();
            app.play = Some(Playing { p, total, t0: None, finished: None, rx: None, fin: Vec::new(), goal: None });
        }
        Box::new(app)
}

#[derive(PartialEq, Clone, Copy)]
enum Tool { Select, Spline, Rect, Circle, Polygon, Slot, Line, SkSelect, Trim, PickEdges(bool), PickFaces, Hole, Mate(u8), Move, Measure, SketchFace }

const PALETTE: [[f32; 3]; 8] = [[150.0, 175.0, 205.0], [215.0, 160.0, 90.0], [130.0, 200.0, 140.0], [200.0, 130.0, 190.0], [220.0, 200.0, 110.0], [110.0, 190.0, 210.0], [210.0, 120.0, 110.0], [170.0, 160.0, 220.0]];
const MATES: [(&str, &str); 3] = [("⊟ Planar", "Click a flat face on one part, then a flat face on another: they touch face to face"), ("⊞ Flush", "Click two flat faces: they line up facing the same way"), ("◎ Concentric", "Click a round face (pin, hole) on one part, then on another: they share an axis")];

/// A picked sketch entity: point, line or circle.
#[derive(PartialEq, Clone, Copy, Debug)]
/// O, AX, AY: the sketch's origin and its X / Y axes (to dimension to; never moved or deleted).
enum Ent { P([usize; 2]), L([usize; 2]), C(usize), O, AX, AY }
impl Ent {
    /// The shape this entity belongs to (none for the origin and axes).
    fn shape(&self) -> Option<usize> { match self { Ent::P(p) | Ent::L(p) => Some(p[0]), Ent::C(c) => Some(*c), _ => None } }
}

#[derive(PartialEq, Clone, Copy)]
enum Tab { Design, Assembly }

#[derive(PartialEq, Clone, Copy)]
enum Rib { Sketch, Solid, Modify, Inspect, Assemble }

const ACCENT: Color32 = Color32::from_rgb(38, 120, 220);

#[cfg(target_arch = "wasm32")]
mod phone;
mod pick;

/// A small button in a list; full finger size in the phone layout.
fn sbtn<'a>(ui: &egui::Ui, t: &'a str) -> egui::Button<'a> {
    let b = egui::Button::new(t);
    if ui.spacing().interact_size.y > 30.0 { b.min_size(Vec2::splat(36.0)) } else { b.small() }
}

/// Ribbon tool button: big icon over a short label (like other CAD ribbons). True when clicked.
fn tbtn(ui: &mut egui::Ui, on: bool, enabled: bool, icon: &str, label: &str, hint: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(66.0, 56.0), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let fill = if on { ACCENT } else if resp.hovered() && enabled { Color32::from_rgb(62, 68, 80) } else { Color32::TRANSPARENT };
    p.rect_filled(rect, 5.0, fill);
    let txt = if !enabled { Color32::from_gray(95) } else if on { Color32::WHITE } else { Color32::from_gray(222) };
    let ic = if !enabled { Color32::from_gray(95) } else if on { Color32::WHITE } else { Color32::from_rgb(125, 190, 255) };
    p.text(rect.center_top() + Vec2::new(0.0, 20.0), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(22.0), ic);
    p.text(rect.center_bottom() - Vec2::new(0.0, 11.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.5), txt);
    let resp = if enabled { resp.on_hover_text(hint) } else { resp.on_hover_text(format!("{hint}\n(not available yet)")) };
    enabled && resp.clicked()
}

/// A coloured action button (Finish, Apply, Run).
fn big_btn(ui: &mut egui::Ui, enabled: bool, icon: &str, label: &str, fill: Color32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(92.0, 56.0), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let f = if !enabled { Color32::from_rgb(52, 56, 64) } else if resp.hovered() { fill.gamma_multiply(1.25) } else { fill };
    p.rect_filled(rect, 6.0, f);
    let c = if enabled { Color32::WHITE } else { Color32::from_gray(110) };
    p.text(rect.center_top() + Vec2::new(0.0, 20.0), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(20.0), c);
    p.text(rect.center_bottom() - Vec2::new(0.0, 11.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(12.0), c);
    ui.add_space(4.0);
    enabled && resp.clicked()
}

/// Ribbon group: tools in a row, caption underneath, separator after.
fn group(ui: &mut egui::Ui, title: &str, f: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 2.0; f(ui) });
        ui.label(RichText::new(title).size(10.0).color(Color32::from_gray(135)));
    });
    ui.add(egui::Separator::default().vertical().spacing(12.0));
}

/// "1 edge", "2 edges".
fn count(n: usize, what: &str) -> String { format!("{n} {what}{}", if n == 1 { "" } else { "s" }) }

fn ficon(f: &Feature) -> &'static str {
    match f {
        Feature::Sketch { .. } => "✏", Feature::Extrude { .. } => "⬆", Feature::Revolve { .. } => "⟳", Feature::Sweep { .. } => "〰", Feature::Loft { .. } => "⏢",
        Feature::Coil { .. } => "➰", Feature::Box { .. } => "▣", Feature::Cylinder { .. } => "⛁", Feature::Sphere { .. } => "●", Feature::Torus { .. } => "◎",
        Feature::Hole { .. } => "⊙", Feature::Fillet { .. } => "◜", Feature::Chamfer { .. } => "◸", Feature::VariableFillet { .. } => "◝", Feature::SurfaceLoft { .. } => "⌒", Feature::Thread { .. } => "⩘", Feature::Dome { .. } => "◠", Feature::PathPattern { .. } => "⋰", Feature::Scale { .. } => "⤢", Feature::Boss { .. } => "⊚", Feature::Rib { .. } => "▥", Feature::Shell { .. } => "☐", Feature::Pattern { .. } => "⋯",
        Feature::CircularPattern { .. } => "✲", Feature::Mirror { .. } => "⇋", Feature::SheetMetal { .. } => "⌐", Feature::Import { .. } => "⇪",
        Feature::PushPull { .. } => "⇕", Feature::Draft { .. } => "⟋", Feature::DeleteFace { .. } => "⌫", Feature::Split { .. } => "✂", Feature::Move { .. } => "✥",
    }
}

/// Use the OS UI font and its symbol/emoji fonts (no bytes added to the exe); egui's own font stays as fallback.
fn system_fonts(ctx: &egui::Context) {
    // Linux: the system's own font first (as narrow as Segoe UI), DejaVu if there is no other: it is
    // 14% wider, so labels wrapped and panels grew. Paths of Ubuntu, Debian, Fedora and Arch.
    const LINUX: [&str; 11] = ["/usr/share/fonts/truetype/ubuntu/UbuntuSans[wdth,wght].ttf", "/usr/share/fonts/truetype/ubuntu/Ubuntu[wdth,wght].ttf", "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", "/usr/share/fonts/google-noto/NotoSans-Regular.ttf", "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf", "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf", "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf", "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf", "/usr/share/fonts/liberation/LiberationSans-Regular.ttf"];
    const DEJAVU: [&str; 3] = ["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf", "/usr/share/fonts/TTF/DejaVuSans.ttf"];
    use egui::epaint::text::{FontData, FontInsert, FontPriority, InsertFontFamily};
    let ui: Vec<&str> = ["C:/Windows/Fonts/segoeui.ttf", "/System/Library/Fonts/SFNS.ttf"].into_iter().chain(LINUX).chain(DEJAVU).collect();
    let fonts: [(&str, bool, &[&str]); 3] = [
        ("ui", true, &ui),
        ("sym", false, &["C:/Windows/Fonts/seguisym.ttf", "/System/Library/Fonts/Apple Symbols.ttf", DEJAVU[0], DEJAVU[1], DEJAVU[2]]),
        ("emoji", false, &["C:/Windows/Fonts/seguiemj.ttf", "/usr/share/fonts/truetype/noto/NotoEmoji-Regular.ttf"]),
    ];
    for (name, main, paths) in fonts {
        if let Some(b) = paths.iter().find_map(|p| crate::plat::fs::read(p).ok()) {
            let pr = if main { FontPriority::Highest } else { FontPriority::Lowest };
            ctx.add_font(FontInsert::new(name, FontData::from_owned(b), vec![InsertFontFamily { family: egui::FontFamily::Proportional, priority: pr }]));
        }
    }
    // Linux systems differ in the symbol fonts they have: bring the few symbols Cuba uses (assets/linux).
    #[cfg(target_os = "linux")]
    for (name, b) in [("symbols-1", &include_bytes!("../assets/linux/symbols-1.ttf")[..]), ("symbols-2", include_bytes!("../assets/linux/symbols-2.ttf")),
        ("symbols-3", include_bytes!("../assets/linux/symbols-3.ttf")), ("symbols-4", include_bytes!("../assets/linux/symbols-4.ttf")), ("symbols-5", include_bytes!("../assets/linux/symbols-5.ttf"))] {
        let families = [egui::FontFamily::Proportional, egui::FontFamily::Monospace].map(|family| InsertFontFamily { family, priority: FontPriority::Lowest });
        ctx.add_font(FontInsert::new(name, FontData::from_static(b), families.to_vec()));
    }
}

/// Keep the part of a segment on the kept side of the section plane.
fn clip_seg(a: V3, b: V3, sec: Option<(usize, f32, bool)>) -> Option<(V3, V3)> {
    let Some((k, o, flip)) = sec else { return Some((a, b)) };
    let sg = if flip { -1.0 } else { 1.0 };
    let (da, db) = ((a[k] - o) * sg, (b[k] - o) * sg);
    if da > 0.0 && db > 0.0 { return None; }
    if da <= 0.0 && db <= 0.0 { return Some((a, b)); }
    let s = da / (da - db);
    let m = [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s, a[2] + (b[2] - a[2]) * s];
    Some(if da <= 0.0 { (a, m) } else { (m, b) })
}

/// Keep the part of a triangle on the kept side of the section plane (0, 1 or 2 triangles).
fn clip_tri(t: [V3; 3], sec: Option<(usize, f32, bool)>) -> Vec<[V3; 3]> {
    let Some((k, o, flip)) = sec else { return vec![t] };
    let d = |q: V3| (q[k] - o) * if flip { -1.0 } else { 1.0 };
    let mut poly: Vec<V3> = Vec::with_capacity(4);
    for i in 0..3 {
        let (p, q) = (t[i], t[(i + 1) % 3]);
        let (dp, dq) = (d(p), d(q));
        if dp <= 0.0 { poly.push(p); }
        if (dp <= 0.0) != (dq <= 0.0) {
            let s = dp / (dp - dq);
            poly.push([p[0] + (q[0] - p[0]) * s, p[1] + (q[1] - p[1]) * s, p[2] + (q[2] - p[2]) * s]);
        }
    }
    (1..poly.len().saturating_sub(1)).map(|i| [poly[0], poly[i], poly[i + 1]]).collect()
}

fn theme() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_rgb(38, 41, 49);
    v.window_fill = Color32::from_rgb(40, 44, 52);
    v.extreme_bg_color = Color32::from_rgb(28, 30, 36);
    v.faint_bg_color = Color32::from_rgb(44, 48, 56);
    v.selection.bg_fill = ACCENT;
    v.hyperlink_color = Color32::from_rgb(120, 185, 255);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(54, 59, 70);
    v.widgets.inactive.bg_fill = Color32::from_rgb(54, 59, 70);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(66, 72, 86);
    // Pressed or keyboard-focused: an outline, so it never looks like a selected toggle (filled blue).
    v.widgets.active.weak_bg_fill = Color32::from_rgb(70, 78, 94);
    v.widgets.active.bg_stroke = Stroke::new(1.5, Color32::from_rgb(120, 185, 255));
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] { w.corner_radius = 4.into(); }
    v.window_corner_radius = 6.into();
    v.menu_corner_radius = 6.into();
    v
}

struct Cam { yaw: f32, pitch: f32, dist: f32, target: [f32; 3], ortho: bool }

struct App {
    logo: Option<egui::TextureHandle>,
    r3d: crate::gl3d::Renderer,
    geo: std::sync::Arc<crate::gl3d::Geometry>,
    doc: Doc,
    tab: Tab,
    tool: Tool,
    cam: Cam,
    sk_plane: PlaneSel,
    sk_off: f64,
    /// The sketch's own plane when it is at an angle (on an angled face, or set in JSON).
    sk_frame: Option<crate::model::Frame>,
    /// Shapes of the sketch being edited that are construction geometry (never solid).
    sk_constr: Vec<usize>,
    sk_shapes: Vec<Shape2>,
    sk_cons: Vec<Con>,
    sk_info: Option<sk::Solved>,
    editing: Option<usize>,
    poly_pts: Vec<[f64; 2]>,
    poly_bulge: Vec<f64>,
    arc_mode: bool,
    round_r: f64,
    sel: Vec<Ent>,
    drag_pt: Option<[usize; 2]>,
    poly_n: u32,
    drag: Option<([f64; 2], [f64; 2])>,
    /// Click-click drawing: the first click, the shape it would make with the pointer, and "the second click came".
    click_a: Option<[f64; 2]>,
    click_preview: Option<([f64; 2], [f64; 2])>,
    drag_done: bool,
    /// Sketch undo: earlier states of the sketch being edited (Ctrl+Z), the ones undone (Ctrl+Y), the last seen.
    sk_undo: Vec<(Vec<Shape2>, Vec<Con>)>,
    sk_redo: Vec<(Vec<Shape2>, Vec<Con>)>,
    sk_seen: (Vec<Shape2>, Vec<Con>),
    sk_on: bool,
    /// Number-field edits merged into one undo step: the step and the field being typed in or dragged.
    edit_group: Option<(usize, egui::Id)>,
    /// A step just added that is taken back if its build fails (see `add`).
    pending_add: Option<usize>,
    /// Automatic update: the background check, a checked installer waiting for Cuba to close, and a
    /// line for the status bar (after an update, or the answer to "Check for updates now").
    upd_rx: Option<std::sync::mpsc::Receiver<crate::update::Found>>,
    upd_ready: Option<crate::update::Ready>,
    upd_msg: Option<String>,
    upd_forced: bool,
    /// Starting point of every file window: attached to Cuba's own window where that has to be said.
    #[cfg(not(target_arch = "wasm32"))]
    parent: rfd::FileDialog,
    /// Files dropped onto the window on Wayland.
    #[cfg(target_os = "linux")]
    drops: Option<std::sync::mpsc::Receiver<std::path::PathBuf>>,
    /// Still to see how big the screen is (then None).
    #[cfg(target_os = "linux")]
    fit_screen: Option<()>,
    /// Where the last file was chosen: Linux file windows open in the home folder otherwise.
    #[cfg(not(any(windows, target_arch = "wasm32")))]
    folder: Option<std::path::PathBuf>,
    #[cfg(not(any(windows, target_arch = "wasm32")))]
    waiting: Option<(std::sync::mpsc::Receiver<Result<Option<std::path::PathBuf>, ()>>, Then)>,
    /// A ribbon button pressed from the command palette (Ctrl+K), taken by that button when drawn.
    press: Option<String>,
    /// Fit the view once the part just switched to is built (its size is not known before).
    fit_after_build: bool,
    /// A menu command that opens a file dialog, run two frames later so the menu is gone first.
    later: Option<(&'static str, u8)>,
    /// Phone layout (browser only, see gui/phone.rs), and how far from a point a click still takes it.
    phone: bool,
    reach: f32,
    /// Two fingers are on the view: they zoom and move it, and nothing else, until both lift.
    fingers: bool,
    #[cfg(target_arch = "wasm32")]
    num_keys: bool,
    #[cfg(target_arch = "wasm32")]
    typing: bool,
    /// Fit the view when the running build is done.
    #[cfg(target_arch = "wasm32")]
    fit_built: bool,
    #[cfg(target_arch = "wasm32")]
    sheet_tool: Tool,
    #[cfg(target_arch = "wasm32")]
    sheet: phone::Sheet,
    #[cfg(target_arch = "wasm32")]
    sheet_sel: Option<usize>,
    /// Commands that need the finished model, held back until it is built (browser only).
    #[cfg(target_arch = "wasm32")]
    waiting: std::collections::VecDeque<Command>,
    #[cfg(target_arch = "wasm32")]
    checking: Option<std::sync::mpsc::Receiver<Result<(Option<Value>, String), String>>>,
    /// Edit count the window title was last worked out at, and its unsaved mark.
    title_gen: (u64, bool),
    picked: Vec<[f64; 3]>,
    /// Faces, edges and vertices selected on the part (gui/pick.rs).
    gsel: pick::GeoSel,
    selected: Option<usize>,
    hole_d: f64,
    error: String,
    beginner: bool,
    asm_sel: usize,
    mate_a: Option<(usize, [f64; 3])>,
    move_part: Option<usize>,
    offset_d: f64,
    meas: Vec<[f64; 3]>,
    loading: Option<(std::sync::mpsc::Receiver<(Doc, Result<Option<String>, String>)>, String, crate::plat::Instant)>,
    /// A script being played (cuba play).
    play: Option<Playing>,
    /// The build running on another thread, and when it started.
    build: Option<(std::sync::mpsc::Receiver<Doc>, crate::plat::Instant)>,
    rib: Rib,
    path: Option<String>,
    face_op: u8,
    section: Option<(usize, f32, bool)>,
    /// Surface analysis shown on the part: 0 none, 1 zebra, 2 draft, 3 curvature; pull axis; setting.
    analysis: (u8, usize, f32),
    hole_kind: HoleKind,
    hole_thread: String,
    /// Last autosave (time, hash of the design) and a crash-recovery file found at start.
    autosave: (crate::plat::Instant, u64),
    recover: Option<std::path::PathBuf>,
    show_mass: bool,
    /// Command palette (Ctrl+K): open, query text, highlighted row.
    palette: Option<(String, usize)>,
    recent: Vec<String>,
    zcache: ZCache,
    /// A number being set on the canvas right after a tool (extrude distance, fillet radius…).
    live: Option<Live>,
    /// The shortcut sheet (F1 or ?).
    show_keys: bool,
    /// Blender-style mouse: middle-drag orbits, Shift+middle-drag pans (Fusion style is the reverse).
    blender_nav: bool,
    /// A selection being dragged: 0 window (box), 1 freeform (lasso), 2 paint; the pointer path.
    sel_drag: Option<(u8, Vec<Pos2>)>,
    /// A text or number box had the keys last frame: egui drops its focus on Esc or Enter before
    /// the shortcuts run, and that key is still the box's.
    box_keys: bool,
    /// Hash of the design when it was last opened or saved (unsaved-changes check).
    saved: u64,
    /// What to do once the "Save changes?" question is answered.
    ask: Option<Pending>,
    /// The window may close now (changes saved or dropped on purpose).
    closing: bool,
    interf: Option<Value>,
    /// Dimension labels on screen (constraint index, box), the constraint whose value box should take
    /// the keyboard next, the sketch as it was when its editing began, and whether the view was in
    /// perspective before the sketch turned it square-on.
    dim_boxes: Vec<(usize, Rect)>,
    focus_con: Option<(usize, u8)>,
    /// The text box with the keyboard, and whether anything was typed in it yet.
    typed: (Option<egui::Id>, bool),
    edit_from: (Vec<Shape2>, Vec<Con>, Vec<usize>),
    persp_back: bool,
}


type V3 = [f32; 3];
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn norm(a: V3) -> V3 { let l = dot(a, a).sqrt().max(1e-12); [a[0] / l, a[1] / l, a[2] / l] }
fn f3(a: [f64; 3]) -> V3 { [a[0] as f32, a[1] as f32, a[2] as f32] }

/// ortho: pixels per mm when the view is orthographic (parallel lines stay parallel), else 0.
struct View { eye: V3, r: V3, u: V3, f: V3, focal: f32, c: Pos2, ortho: f32 }

impl View {
    /// `href`: the height the scale is set from. It follows the window, not the 3D area, so a ribbon,
    /// panel or message changing size never zooms the view (the next click lands where you aimed).
    fn new(cam: &Cam, rect: Rect, href: f32) -> View {
        let (cp, sp) = (cam.pitch.cos(), cam.pitch.sin());
        let eye = [cam.target[0] + cam.dist * cp * cam.yaw.cos(), cam.target[1] + cam.dist * cp * cam.yaw.sin(), cam.target[2] + cam.dist * sp];
        let f = norm(sub(cam.target, eye));
        let up = if cp.abs() < 1e-3 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
        let r = norm(cross(f, up));
        let focal = href / (2.0 * 0.4f32.tan());
        if cam.ortho {
            // Same scale as perspective at the target, camera pulled far back so nothing is clipped.
            let back = cam.dist + 20000.0;
            let eye = [cam.target[0] - f[0] * back, cam.target[1] - f[1] * back, cam.target[2] - f[2] * back];
            return View { eye, r, u: cross(r, f), f, focal, c: rect.center(), ortho: focal / cam.dist };
        }
        View { eye, r, u: cross(r, f), f, focal, c: rect.center(), ortho: 0.0 }
    }
    /// Where the pick ray for a screen point starts (the eye, or a point on the eye plane in orthographic view).
    fn org(&self, s: Pos2) -> V3 {
        if self.ortho <= 0.0 { return self.eye; }
        let (sx, sy) = ((s.x - self.c.x) / self.ortho, (s.y - self.c.y) / self.ortho);
        [self.eye[0] + self.r[0] * sx - self.u[0] * sy, self.eye[1] + self.r[1] * sx - self.u[1] * sy, self.eye[2] + self.r[2] * sx - self.u[2] * sy]
    }
    fn project(&self, p: V3) -> Option<(Pos2, f32)> {
        let d = sub(p, self.eye);
        let z = dot(d, self.f);
        if self.ortho > 0.0 { return (z > 1e-3).then(|| (Pos2::new(self.c.x + dot(d, self.r) * self.ortho, self.c.y - dot(d, self.u) * self.ortho), z)); }
        (z > 1e-3).then(|| (Pos2::new(self.c.x + dot(d, self.r) / z * self.focal, self.c.y - dot(d, self.u) / z * self.focal), z))
    }
    fn ray(&self, s: Pos2) -> V3 {
        if self.ortho > 0.0 { return self.f; }
        let (sx, sy) = ((s.x - self.c.x) / self.focal, (s.y - self.c.y) / self.focal);
        norm([self.f[0] + self.r[0] * sx - self.u[0] * sy, self.f[1] + self.r[1] * sx - self.u[1] * sy, self.f[2] + self.r[2] * sx - self.u[2] * sy])
    }
    /// Pixel → sketch-plane coordinates.
    fn on_plane(&self, s: Pos2, p: &crate::model::Plane3) -> Option<[f64; 2]> {
        let (o, x, y) = ([p.origin.x as f32, p.origin.y as f32, p.origin.z as f32], [p.x.x as f32, p.x.y as f32, p.x.z as f32], [p.y.x as f32, p.y.y as f32, p.y.z as f32]);
        let n = cross(x, y);
        let d = self.ray(s);
        let e = self.org(s);
        let dn = dot(d, n);
        if dn.abs() < 1e-6 { return None; }
        let t = dot(sub(o, e), n) / dn;
        if t <= 0.0 { return None; }
        let h = sub([e[0] + d[0] * t, e[1] + d[1] * t, e[2] + d[2] * t], o);
        Some([dot(h, x) as f64, dot(h, y) as f64])
    }
}

fn to3(p: &crate::model::Plane3, q: [f64; 2]) -> V3 {
    [(p.origin.x + p.x.x * q[0] + p.y.x * q[1]) as f32, (p.origin.y + p.x.y * q[0] + p.y.y * q[1]) as f32, (p.origin.z + p.x.z * q[0] + p.y.z * q[1]) as f32]
}

fn snap(q: [f64; 2]) -> [f64; 2] { [q[0].round(), q[1].round()] }

/// Text on a dark plate, readable over a light part.
fn plate_text(p: &egui::Painter, at: Pos2, al: egui::Align2, t: String, font: egui::FontId, c: Color32) {
    let g = p.layout_no_wrap(t, font, c);
    let r = al.anchor_size(at, g.size());
    p.rect_filled(r.expand2(Vec2::new(3.0, 1.0)), 3.0, Color32::from_black_alpha(170));
    p.galley(r.min, g, c);
}

/// Low-resolution depth buffer for hidden edges and picking.
struct ZBuf { w: usize, h: usize, s: f32, o: Pos2, z: Vec<f32>, id: Vec<u32> }

/// Picking buffer kept from the last frame, with the key of what it shows.
#[derive(Default)]
struct ZCache(Option<(u64, ZBuf)>);

impl ZBuf {
    fn new(rect: Rect, s: f32) -> ZBuf {
        let (w, h) = ((rect.width() / s) as usize + 1, (rect.height() / s) as usize + 1);
        ZBuf { w, h, s, o: rect.min, z: vec![f32::MAX; w * h], id: vec![u32::MAX; w * h] }
    }
    /// No picking this frame: every lookup misses, every edge counts as visible.
    fn empty(rect: Rect) -> ZBuf { ZBuf { w: 0, h: 0, s: 1.0, o: rect.min, z: vec![], id: vec![] } }
    fn tri(&mut self, p: [(Pos2, f32); 3], id: u32) {
        let q: [(f32, f32); 3] = p.map(|(a, _)| ((a.x - self.o.x) / self.s, (a.y - self.o.y) / self.s));
        // Wholly off screen: nothing to draw.
        if q.iter().all(|a| a.0 < 0.0) || q.iter().all(|a| a.1 < 0.0) || q.iter().all(|a| a.0 >= self.w as f32) || q.iter().all(|a| a.1 >= self.h as f32) { return; }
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

/// A number field that also takes arithmetic and units: 25.4*2, (40-6)/2, 1.5in, sqrt(2)*10.
/// A number box that stays as wide while it is edited (its label is hidden then), so what is next
/// to it never slides under the pointer and takes the second click of a double-click.
fn wide(ui: &mut egui::Ui, w: f32, v: egui::DragValue) -> egui::Response {
    ui.scope(|ui| { ui.spacing_mut().interact_size.x = w; ui.add(v) }).inner
}
/// In the phone layout a finger that scrolls past a number must not change it: numbers are typed.
static TYPED_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn per_px(v: f64) -> f64 { if TYPED_ONLY.load(std::sync::atomic::Ordering::Relaxed) { 0.0 } else { v } }
fn dv<N: egui::emath::Numeric>(v: &mut N) -> egui::DragValue<'_> {
    let d = egui::DragValue::new(v).custom_parser(calc);
    if TYPED_ONLY.load(std::sync::atomic::Ordering::Relaxed) { d.speed(0.0).custom_formatter(|x, _| format!("{}", (x * 1e4).round() / 1e4)) } else { d }
}

pub fn calc(src: &str) -> Option<f64> {
    struct P<'a> { s: &'a [u8], i: usize }
    impl P<'_> {
        fn ws(&mut self) { while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() { self.i += 1; } }
        fn eat(&mut self, c: u8) -> bool { self.ws(); if self.s.get(self.i) == Some(&c) { self.i += 1; true } else { false } }
        fn expr(&mut self) -> Option<f64> {
            let mut v = self.term()?;
            loop { if self.eat(b'+') { v += self.term()?; } else if self.eat(b'-') { v -= self.term()?; } else { return Some(v); } }
        }
        fn term(&mut self) -> Option<f64> {
            let mut v = self.pow()?;
            loop { if self.eat(b'*') || self.eat(b'x') { v *= self.pow()?; } else if self.eat(b'/') { let d = self.pow()?; if d == 0.0 { return None; } v /= d; } else { return Some(v); } }
        }
        fn pow(&mut self) -> Option<f64> { let b = self.unary()?; if self.eat(b'^') { Some(b.powf(self.pow()?)) } else { Some(b) } }
        fn unary(&mut self) -> Option<f64> { if self.eat(b'-') { Some(-self.unary()?) } else if self.eat(b'+') { self.unary() } else { self.atom() } }
        fn atom(&mut self) -> Option<f64> {
            self.ws();
            let v = if self.eat(b'(') { let v = self.expr()?; if !self.eat(b')') { return None; } v }
            else {
                let st = self.i;
                while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'.') { self.i += 1; }
                let w = std::str::from_utf8(&self.s[st..self.i]).ok()?.to_ascii_lowercase();
                match w.as_str() {
                    "pi" => std::f64::consts::PI,
                    "sqrt" | "sin" | "cos" | "tan" => {
                        if !self.eat(b'(') { return None; }
                        let a = self.expr()?; if !self.eat(b')') { return None; }
                        match w.as_str() { "sqrt" => a.sqrt(), "sin" => a.to_radians().sin(), "cos" => a.to_radians().cos(), _ => a.to_radians().tan() }
                    }
                    _ => {
                        let n = w.trim_end_matches(|c: char| c.is_ascii_alphabetic());
                        let unit = &w[n.len()..];
                        let x: f64 = n.parse().ok()?;
                        match unit { "" | "mm" => x, "cm" => x * 10.0, "m" => x * 1000.0, "in" => x * 25.4, "ft" => x * 304.8, "deg" => x, _ => return None }
                    }
                }
            };
            Some(v)
        }
    }
    let mut p = P { s: src.trim().as_bytes(), i: 0 };
    let v = p.expr()?;
    p.ws();
    (p.i == p.s.len() && v.is_finite()).then_some(v)
}

/// Show new work from another thread. A browser's page is only woken by itself: see web_tick.
fn wake(ctx: &egui::Context) { if !cfg!(target_arch = "wasm32") { ctx.request_repaint(); } }

fn recent_path() -> Option<std::path::PathBuf> { autosave_path().map(|p| p.with_file_name("recent.txt")) }
fn load_recent() -> Vec<String> {
    recent_path().and_then(|p| crate::plat::fs::read_to_string(p).ok()).map(|t| t.lines().filter(|l| !l.trim().is_empty()).map(String::from).take(8).collect()).unwrap_or_default()
}

/// Everything the command palette (Ctrl+K) can run: name, shortcut, what it does.
const ACTIONS: &[(&str, &str, &str)] = &[
    ("New design", "Ctrl+N", "Start an empty design"), ("Open…", "Ctrl+O", "Open a design, script, STL, 3MF, STEP or IGES"), ("Save", "Ctrl+S", "Save the design"), ("Save as…", "Ctrl+Shift+S", "Save under a new name"),
    ("Undo", "Ctrl+Z", "Undo the last change"), ("Redo", "Ctrl+Y", "Redo"),
    ("Line", "L", "Sketch lines and arcs"), ("Rectangle", "R", "Sketch a rectangle"), ("Circle", "C", "Sketch a circle"), ("Polygon", "P", "Sketch a regular polygon"),
    ("Slot", "", "Sketch a slot"), ("Spline", "", "Sketch a smooth curve"), ("Trim", "T", "Trim sketch curves"), ("Constrain", "D", "Select sketch items to constrain"),
    ("Sketch on face", "", "Click a flat face to sketch on it"), ("Finish sketch", "Esc Esc", "Esc stops the tool, a second Esc closes the sketch"),
    ("Extrude", "E", "Pull the last sketch into a solid"), ("Revolve", "", "Spin the last sketch into a solid"),
    ("Sweep", "", "Sweep the last sketch along a path"), ("Loft", "", "Blend between the last two sketches"), ("Coil", "", "Sweep the last sketch along a helix: springs"),
    ("Sheet metal", "", "Bend an open line into a sheet"), ("Shell", "", "Hollow the part: pick faces to leave open"), ("Draft", "", "Tilt side faces for moulding"),
    ("Delete face", "", "Remove a feature by deleting its faces"), ("Split", "", "Cut the part with a plane, keep one side"),
    ("Linear pattern", "", "Repeat the last step in a row or grid"), ("Circular pattern", "", "Repeat the last step around an axis"), ("Mirror", "", "Mirror the last step across a plane"),
    ("Select all kinds", "", "Clicks take faces, edges and vertices"), ("Select faces", "", "Clicks take only faces"), ("Select edges", "", "Clicks take only edges"), ("Select vertices", "", "Clicks take only vertices (corners)"),
    ("Section", "", "Cut the view open to see inside"), ("Import STEP / IGES", "", "Bring in solids from other CAD"), ("Interference", "", "Find parts that overlap"),
    ("Box", "", "Add a box"), ("Cylinder", "", "Add a cylinder"), ("Hole", "H", "Click a face to drill: plain, thread (tapped), counterbore, countersink"),
    ("Fillet", "F", "Round edges"), ("Chamfer", "", "Bevel edges"), ("Push/pull", "Q", "Move faces in or out"),
    ("Measure", "I", "Distance between points, face area"), ("Move", "M", "Move or turn the whole part so far"), ("Delete step", "Del", "Delete the selected step"), ("Keyboard shortcuts", "F1", "Every shortcut on one sheet"), ("Joint", "J", "Join two parts with a mate (Assembly)"), ("Offset", "O", "Copy the selected sketch shape at a distance"), ("Show / hide part", "V", "Hide or show the selected part (Assembly)"), ("Mass properties", "", "Volume, area, mass, centre of mass"),
    ("View iso", "0", "Look from the corner"), ("View front", "1", "Look from the front"), ("View right", "3", "Look from the right"), ("View top", "7", "Look from above"),
    ("View back", "Ctrl+1", "Look from behind"), ("View left", "Ctrl+3", "Look from the left"), ("View bottom", "Ctrl+7", "Look from below"),
    ("Fit view", "Home", "Fit everything in view (or double-click)"), ("Orthographic / perspective", "5", "Toggle true-scale view"),
    ("Export STEP", "", "For other CAD"), ("Export STL", "", "For 3D printing"), ("Export 3MF", "", "For slicers, keeps parts"), ("Export drawing", "", "A4 SVG with four views"),
];

/// A phone may close the page at any moment, so a browser saves more often.
const AUTOSAVE_SECS: u64 = if cfg!(target_arch = "wasm32") { 10 } else { 60 };
fn autosave_path() -> Option<std::path::PathBuf> {
    crate::plat::data_dir().map(|d| d.join("autosave.cuba"))
}

fn num(ui: &mut egui::Ui, label: &str, v: &mut f64) -> bool {
    ui.horizontal(|ui| { ui.label(label); ui.add(dv(v).speed(per_px(0.5)).max_decimals(3)).changed() }).inner
}
/// A whole-number field (counts, step numbers): no decimals shown.
fn int(ui: &mut egui::Ui, label: &str, v: &mut f64) -> bool {
    ui.horizontal(|ui| { ui.label(label); ui.add(dv(v).speed(per_px(0.1)).max_decimals(0)).changed() }).inner
}
fn vec3(ui: &mut egui::Ui, label: &str, v: &mut [f64; 3]) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        let mut c = false;
        for x in v.iter_mut() { c |= ui.add(dv(x).speed(per_px(0.5)).max_decimals(3)).changed(); }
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
        Shape2::Polygon { cx, cy, r, n } => { ui.label("Polygon"); let mut k = *n as f64; let c = num(ui, "cx", cx) | num(ui, "cy", cy) | num(ui, "radius", r) | int(ui, "sides", &mut k); *n = k.clamp(3.0, 64.0) as u32; c }
        Shape2::Spline { pts, closed } => { ui.label(format!("{} spline, {} points (edit with ✎ Edit sketch)", if *closed { "Closed" } else { "Open" }, pts.len())); false }
        Shape2::Poly { pts, closed, .. } => { ui.label(format!("{} line,", if *closed { "Closed" } else { "Open" }) + &format!(" {} points (edit with ✎ Edit sketch)", pts.len())); false }
        Shape2::Slot { x0, y0, x1, y1, r } => { ui.label("Slot"); num(ui, "x0", x0) | num(ui, "y0", y0) | num(ui, "x1", x1) | num(ui, "y1", y1) | num(ui, "radius", r) }
    }
}

fn thread_ui(ui: &mut egui::Ui, t: &mut String) -> bool {
    let before = t.clone();
    egui::ComboBox::from_id_salt(ui.next_auto_id()).selected_text(if t.is_empty() { "Plain hole".to_string() } else { format!("Tapped {t}") }).show_ui(ui, |ui| {
        ui.selectable_value(t, String::new(), "Plain hole");
        for (n, d) in crate::model::THREADS { ui.selectable_value(t, n.to_string(), format!("{n} (drill {d})")); }
        for n in ["M8x1", "M10x1.25", "#10-32 UNF", "1/4-20 UNC", "5/16-18 UNC", "3/8-16 UNC", "1/2-13 UNC", "G 1/8", "G 1/4", "G 1/2", "Tr12x3", "Tr20x4"] { ui.selectable_value(t, n.to_string(), n); }
    });
    // Typed text is only used when you leave the box (or press Enter): half a name is never tried.
    let id = ui.scope_id().with("thread_text");
    let mut buf = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| t.clone());
    let r = ui.add(egui::TextEdit::singleline(&mut buf).hint_text("or type any thread: 1/4-20 UNC, G 3/4, Tr20x4").desired_width(150.0))
        .on_hover_text("Any thread the catalogue knows: ISO metric (M8, M8x1), UNC/UNF, BSP (G), trapezoidal (Tr), ACME, Whitworth, multi-start (M16xPh3P1.5). Used when you press Enter or leave the box.");
    if r.has_focus() { ui.data_mut(|d| d.insert_temp(id, buf)); }
    else {
        if r.lost_focus() { *t = buf.trim().to_string(); }
        ui.data_mut(|d| d.remove::<String>(id));
    }
    *t != before
}

/// The size a hole's head is based on: a tapped hole's nominal size (M8 → 8), else its diameter.
fn head_base(thread: &str, d: f64) -> f64 {
    if thread.is_empty() { return d; }
    let t = thread.trim().trim_start_matches(['M', 'm']);
    let n: String = t.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    n.parse::<f64>().ok().filter(|x| *x > 0.5).or_else(|| crate::model::tap_drill(thread).ok()).unwrap_or(d)
}

/// Counterbore / countersink head sized for a hole of diameter `d` (about ISO 4762 / 10642 proportions).
fn head_for(sel: usize, d: f64) -> HoleKind {
    let r = |x: f64| (x * 2.0).round() / 2.0;
    match sel {
        1 => HoleKind::Counterbore { head_d: r(d * 1.65).max(d + 2.0), head_depth: r(d).max(1.0) },
        2 => HoleKind::Countersink { head_d: r(d * 2.0).max(d + 2.0), angle_deg: 90.0 },
        _ => HoleKind::Simple,
    }
}
/// The ribbon's head choice, resized for the hole actually being drilled (the ribbon keeps the last values).
fn sized_head(k: &HoleKind, d: f64) -> HoleKind {
    match k {
        HoleKind::Counterbore { head_d, .. } | HoleKind::Countersink { head_d, .. } if *head_d > d => k.clone(),
        HoleKind::Counterbore { .. } => head_for(1, d),
        HoleKind::Countersink { .. } => head_for(2, d),
        HoleKind::Simple => HoleKind::Simple,
    }
}

fn hole_kind_ui(ui: &mut egui::Ui, k: &mut HoleKind, d: f64) -> bool {
    let before = k.clone();
    let names = ["Simple", "Counterbore", "Countersink"];
    let cur = match k { HoleKind::Simple => 0, HoleKind::Counterbore { .. } => 1, HoleKind::Countersink { .. } => 2 };
    let mut sel = cur;
    egui::ComboBox::from_id_salt(ui.next_auto_id()).selected_text(names[cur]).show_ui(ui, |ui| { for (i, n) in names.iter().enumerate() { ui.selectable_value(&mut sel, i, *n); } });
    if sel != cur { *k = head_for(sel, d); }
    match k {
        HoleKind::Counterbore { head_d, head_depth } => { num(ui, "Head Ø", head_d); num(ui, "Head depth", head_depth); }
        HoleKind::Countersink { head_d, angle_deg } => { num(ui, "Head Ø", head_d); num(ui, "Angle °", angle_deg); }
        HoleKind::Simple => {}
    }
    *k != before
}

/// `can`: the earlier steps a pattern or mirror can repeat.
fn feature_ui(ui: &mut egui::Ui, f: &mut Feature, can: &[usize]) -> bool {
    match f {
        Feature::Sketch { plane, offset, shapes, .. } => {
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
        Feature::Extrude { sketch, distance, symmetric, op, taper_deg, through_all, thin } => {
            let mut k = *sketch as f64 + 1.0;
            let c = int(ui, "Sketch #", &mut k) | num(ui, "Distance", distance) | ui.checkbox(symmetric, "Symmetric").changed()
                | ui.checkbox(through_all, "Through all").on_hover_text("As far as the part goes (cuts right through)").changed()
                | num(ui, "Taper °", taper_deg) | num(ui, "Thin wall mm (0 = solid)", thin) | op_ui(ui, op);
            *sketch = (k.max(1.0) as usize) - 1;
            c
        }
        Feature::Revolve { sketch, axis_x, angle_deg, op } => {
            let mut k = *sketch as f64 + 1.0;
            let c = int(ui, "Sketch #", &mut k) | ui.checkbox(axis_x, "Around sketch X axis (else Y)").changed() | num(ui, "Angle °", angle_deg) | op_ui(ui, op);
            *sketch = (k.max(1.0) as usize) - 1;
            c
        }
        Feature::Sweep { sketch, path, bend, twist_deg, scale, op, smooth } => {
            let mut k = *sketch as f64 + 1.0;
            let mut c = int(ui, "Sketch #", &mut k);
            c |= num(ui, "Bend radius mm (0 = sharp)", bend);
            *sketch = (k.max(1.0) as usize) - 1;
            ui.label("Path points (start on the profile)");
            let mut del = None;
            for (i, p) in path.iter_mut().enumerate() {
                ui.horizontal(|ui| { c |= vec3(ui, &format!("{}", i + 1), p); if ui.small_button("✖").clicked() { del = Some(i); } });
            }
            if let Some(i) = del { if path.len() > 2 { path.remove(i); c = true; } }
            if ui.small_button("+ Add point").clicked() {
                let l = path[path.len() - 1];
                let d = if path.len() >= 2 { let p = path[path.len() - 2]; [l[0] - p[0], l[1] - p[1], l[2] - p[2]] } else { [0.0, 0.0, 20.0] };
                path.push([l[0] + d[0], l[1] + d[1], l[2] + d[2]]);
                c = true;
            }
            c | ui.checkbox(smooth, "Smooth curve through the points").on_hover_text("One smooth path (springs, cables, handles) instead of straight pieces with bends").changed() | num(ui, "Twist °", twist_deg) | num(ui, "End scale", scale) | op_ui(ui, op)
        }
        Feature::Loft { sketches, op } => {
            ui.label("Sketches, in order");
            let mut c = false;
            let mut del = None;
            for (i, s) in sketches.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let mut k = *s as f64 + 1.0;
                    c |= int(ui, "Sketch #", &mut k);
                    *s = (k.max(1.0) as usize) - 1;
                    if ui.small_button("✖").clicked() { del = Some(i); }
                });
            }
            if let Some(i) = del { if sketches.len() > 2 { sketches.remove(i); c = true; } }
            if ui.small_button("+ Add sketch").clicked() { let l = sketches[sketches.len() - 1]; sketches.push(l + 1); c = true; }
            c | op_ui(ui, op)
        }
        Feature::Coil { sketch, origin, axis, pitch, turns, op } => {
            let mut k = *sketch as f64 + 1.0;
            let c = int(ui, "Sketch #", &mut k) | vec3(ui, "Axis origin", origin) | axis_ui(ui, axis) | num(ui, "Pitch", pitch) | num(ui, "Turns", turns) | op_ui(ui, op);
            *sketch = (k.max(1.0) as usize) - 1;
            c
        }
        Feature::Box { corner, size, rot, op } => vec3(ui, "Corner", corner) | vec3(ui, "Size", size) | vec3(ui, "Turn °", rot) | op_ui(ui, op),
        Feature::Cylinder { base, axis, dir, radius, height, op } => vec3(ui, "Base", base) | (if let Some(d) = dir { vec3(ui, "Direction", d) } else { axis_ui(ui, axis) }) | num(ui, "Radius", radius) | num(ui, "Height", height) | op_ui(ui, op),
        Feature::Move { at, rot } => vec3(ui, "Shift mm", at) | vec3(ui, "Turn °", rot),
        Feature::Sphere { center, radius, op } => vec3(ui, "Center", center) | num(ui, "Radius", radius) | op_ui(ui, op),
        Feature::Torus { center, major, minor, op } => vec3(ui, "Center", center) | num(ui, "Major R", major) | num(ui, "Minor r", minor) | op_ui(ui, op),
        Feature::Hole { at, axis, diameter, depth, kind, thread, dir } => {
            let mut c = vec3(ui, "Top point", at) | (if let Some(d) = dir { vec3(ui, "Direction (out of the part)", d) } else { axis_ui(ui, axis) });
            if ui.button("⇅ Flip direction").on_hover_text("Drill the other way from the top point").clicked() {
                let a = match axis { Axis::X => [1.0, 0.0, 0.0], Axis::Y => [0.0, 1.0, 0.0], Axis::Z => [0.0, 0.0, 1.0] };
                *dir = Some(dir.unwrap_or(a).map(|x| if x == 0.0 { 0.0 } else { -x }));
                c = true;
            }
            c |= thread_ui(ui, thread);
            if thread.is_empty() { c |= num(ui, "Diameter", diameter); }
            let d = head_base(thread, *diameter);
            c | num(ui, "Depth", depth) | hole_kind_ui(ui, kind, d)
        }
        Feature::Fillet { radius, edges, .. } => { ui.label(if edges.is_empty() { "All sharp edges".into() } else { count(edges.len(), "edge") }); num(ui, "Radius", radius) }
        Feature::Chamfer { distance, edges, distance2, .. } => {
            ui.label(if edges.is_empty() { "All sharp edges".into() } else { count(edges.len(), "edge") });
            let mut c = num(ui, "Distance", distance);
            let mut two = distance2.is_some();
            if ui.checkbox(&mut two, "Two distances").changed() { *distance2 = if two { Some(*distance) } else { None }; c = true; }
            if let Some(d2) = distance2 { c |= num(ui, "Distance 2", d2); }
            c
        }
        Feature::VariableFillet { edge, start, radii, smooth } => {
            let mut c = vec3(ui, "Edge point", edge) | vec3(ui, "Start end", start);
            ui.label("Radius along the edge [position 0..1, radius]");
            let mut del = None;
            for (i, r) in radii.iter_mut().enumerate() {
                ui.horizontal(|ui| { c |= num(ui, "at", &mut r[0]) | num(ui, "r", &mut r[1]); if ui.small_button("✖").clicked() { del = Some(i); } });
            }
            if let Some(i) = del { if radii.len() > 2 { radii.remove(i); c = true; } }
            if ui.small_button("+ Add point").clicked() { radii.push([0.5, 2.0]); radii.sort_by(|a, b| a[0].total_cmp(&b[0])); c = true; }
            c | ui.checkbox(smooth, "Smooth").changed()
        }
        Feature::Thread { at, dir, thread, diameter, pitch, length, internal } => {
            let mut c = vec3(ui, "Start (centre of the end)", at) | vec3(ui, "Direction into the part", dir) | thread_ui(ui, thread);
            if thread.is_empty() { c |= num(ui, "Diameter", diameter) | num(ui, "Pitch", pitch); }
            c | num(ui, "Length", length) | ui.checkbox(internal, "Inside a hole (nut thread)").changed()
        }
        Feature::Dome { face, height, spherical, .. } => vec3(ui, "Face point", face) | num(ui, "Height (− = dish)", height) | ui.checkbox(spherical, "Spherical (else elliptical)").changed(),
        Feature::PathPattern { path, count, align, features } => {
            let mut n = *count as f64;
            let mut c = int(ui, "Count", &mut n);
            *count = (n.max(2.0) as u32).min(200);
            ui.label("Path points");
            let mut del = None;
            for (i, p) in path.iter_mut().enumerate() { ui.horizontal(|ui| { c |= vec3(ui, &format!("{}", i + 1), p); if ui.small_button("✖").clicked() { del = Some(i); } }); }
            if let Some(i) = del { if path.len() > 2 { path.remove(i); c = true; } }
            if ui.small_button("+ Add point").clicked() { let l = path[path.len() - 1]; path.push([l[0] + 20.0, l[1], l[2]]); c = true; }
            c | ui.checkbox(align, "Turn copies with the path").changed() | repeat_ui(ui, features, can)
        }
        Feature::Scale { factor, center } => vec3(ui, "Factor X Y Z", factor) | vec3(ui, "About point", center),
        Feature::Boss { at, axis, dir, height, outer_d, hole_d, hole_depth, draft_deg, ribs, rib_thickness } => {
            let mut c = vec3(ui, "Top centre", at) | (if let Some(d) = dir { vec3(ui, "Direction", d) } else { axis_ui(ui, axis) })
                | num(ui, "Height", height) | num(ui, "Outer Ø", outer_d) | num(ui, "Screw hole Ø", hole_d) | num(ui, "Hole depth (0 = full)", hole_depth) | num(ui, "Draft °", draft_deg);
            let mut n = *ribs as f64;
            c |= int(ui, "Gussets", &mut n);
            *ribs = (n.max(0.0) as u32).min(12);
            c | num(ui, "Gusset thickness (0 = auto)", rib_thickness)
        }
        Feature::Rib { sketch, thickness, flip } => {
            let mut k = *sketch as f64 + 1.0;
            let c = int(ui, "Sketch #", &mut k) | num(ui, "Thickness", thickness) | ui.checkbox(flip, "Other side").changed();
            *sketch = (k.max(1.0) as usize) - 1;
            c
        }
        Feature::SurfaceLoft { sketches, thickness, symmetric, op } => {
            ui.label("Sketches, in order (first shape of each)");
            let mut c = false;
            let mut del = None;
            for (i, s) in sketches.iter_mut().enumerate() {
                ui.horizontal(|ui| { let mut k = *s as f64 + 1.0; c |= int(ui, "Sketch #", &mut k); *s = (k.max(1.0) as usize) - 1; if ui.small_button("✖").clicked() { del = Some(i); } });
            }
            if let Some(i) = del { if sketches.len() > 2 { sketches.remove(i); c = true; } }
            if ui.small_button("+ Add sketch").clicked() { let l = sketches[sketches.len() - 1]; sketches.push(l + 1); c = true; }
            c | num(ui, "Thickness", thickness) | ui.checkbox(symmetric, "Both sides").changed() | op_ui(ui, op)
        }
        Feature::SheetMetal { sketch, thickness, bend_radius, width, k_factor, op } => {
            let mut k = *sketch as f64 + 1.0;
            let c = int(ui, "Sketch #", &mut k) | num(ui, "Thickness", thickness) | num(ui, "Bend radius (inside)", bend_radius) | num(ui, "Width", width) | num(ui, "K-factor", k_factor) | op_ui(ui, op);
            *sketch = (k.max(1.0) as usize) - 1;
            c
        }
        Feature::Import { path, op, .. } => { ui.label("File"); let c = ui.text_edit_singleline(path).lost_focus(); c | op_ui(ui, op) }
        Feature::PushPull { faces, distance, .. } => { ui.label(count(faces.len(), "face")); num(ui, "Distance (+ out, − in)", distance) }
        Feature::Draft { faces, angle_deg, pull, neutral, .. } => { ui.label(count(faces.len(), "face")); num(ui, "Angle °", angle_deg) | axis_ui(ui, pull) | num(ui, "Neutral plane at", neutral) }
        Feature::DeleteFace { faces, .. } => { ui.label(count(faces.len(), "face") + " removed"); false }
        Feature::Split { plane, offset, flip } => plane_ui(ui, plane) | num(ui, "Offset", offset) | ui.checkbox(flip, "Keep the other side").changed(),
        Feature::Shell { thickness, open, .. } => { ui.label(count(open.len(), "open face")); num(ui, "Thickness", thickness) }
        Feature::Pattern { count, step, features, count2, step2 } => {
            let (mut k, mut k2) = (*count as f64, *count2 as f64);
            let c = repeat_ui(ui, features, can) | int(ui, "Count", &mut k) | vec3(ui, "Step", step) | int(ui, "Rows (2nd direction)", &mut k2) | vec3(ui, "Row step", step2);
            *count = k.clamp(1.0, 100.0) as u32; *count2 = k2.clamp(1.0, 100.0) as u32;
            c
        }
        Feature::CircularPattern { count, axis, angle_deg, features, center } => { let mut k = *count as f64; let c = repeat_ui(ui, features, can) | int(ui, "Count", &mut k) | axis_ui(ui, axis) | vec3(ui, "Axis through", center) | num(ui, "Angle °", angle_deg); *count = k.clamp(1.0, 360.0) as u32; c }
        Feature::Mirror { plane, features, offset } => repeat_ui(ui, features, can) | plane_ui(ui, plane) | num(ui, "Plane offset", offset),
    }
}


/// Which steps a pattern or mirror repeats: a list of step numbers, or none for the whole part.
fn repeat_ui(ui: &mut egui::Ui, features: &mut Vec<usize>, can: &[usize]) -> bool {
    let mut c = false;
    if features.is_empty() {
        ui.label("Repeats: the whole part so far");
    } else {
        ui.label("Repeats these steps (holes stay holes)");
        let mut del = None;
        for (i, s) in features.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let mut k = *s as f64 + 1.0;
                c |= int(ui, "Step #", &mut k);
                *s = (k.max(1.0) as usize) - 1;
                if ui.small_button("✖").on_hover_text("Stop repeating this step (none left = whole part)").clicked() { del = Some(i); }
            });
        }
        if let Some(i) = del { features.remove(i); c = true; }
    }
    // The nearest earlier step that is not repeated yet, kept in the order they were made.
    let next = can.iter().rev().find(|k| !features.contains(k)).copied();
    if ui.add_enabled(next.is_some(), egui::Button::new("+ Add step").small()).clicked() { features.extend(next); features.sort_unstable(); c = true; }
    c
}

/// Where a played script is: the commands left, how many ran, since when.
struct Playing { p: Play, total: usize, t0: Option<crate::plat::Instant>, finished: Option<f32>, rx: Option<std::sync::mpsc::Receiver<(usize, TriMesh, bool)>>, fin: Vec<bool>, goal: Option<([f32; 3], f32)> }

/// A number set on the canvas while a tool is open: typed (sums too), stepped with the arrow keys,
/// or dragged on the arrow. The whole session is one undo step; Esc takes the step away again.
struct Live { item: usize, text: String, edited: bool, drag: Option<(f64, Pos2)>, depth: u64 }

/// The one number a step is set by on the canvas: (value, name, unit).
fn live_value(f: &Feature) -> Option<(f64, &'static str, &'static str)> {
    match f {
        Feature::Extrude { distance, through_all: false, .. } => Some((*distance, "Extrude distance", "mm")),
        Feature::PushPull { distance, .. } => Some((*distance, "Push/pull distance", "mm")),
        Feature::Fillet { radius, .. } => Some((*radius, "Fillet radius", "mm")),
        Feature::Chamfer { distance, .. } => Some((*distance, "Chamfer distance", "mm")),
        Feature::Shell { thickness, .. } => Some((*thickness, "Shell thickness", "mm")),
        _ => None,
    }
}
/// A number the step can take: a length that is not zero (fillet, chamfer, shell: above zero).
fn live_ok(f: &Feature, v: f64) -> bool {
    v.is_finite() && v.abs() < 1e6 && match f { Feature::Extrude { .. } | Feature::PushPull { .. } => v.abs() > 1e-9, _ => v > 1e-9 }
}
fn set_live_value(f: &mut Feature, v: f64) {
    match f {
        Feature::Extrude { distance, .. } | Feature::PushPull { distance, .. } | Feature::Chamfer { distance, .. } => *distance = v,
        Feature::Fillet { radius, .. } => *radius = v,
        Feature::Shell { thickness, .. } => *thickness = v,
        _ => {}
    }
}
fn blender_nav_path() -> Option<std::path::PathBuf> { autosave_path().map(|p| p.with_file_name("blender-mouse")) }

/// Extra rows of the shortcut sheet: what is not a command in ACTIONS.
const MORE_KEYS: &[(&str, &[(&str, &str)])] = &[
    ("While setting a value (after E, Q, F, Apply)", &[("0–9 . , + - * x / ^ ( )", "Type the value; a sum like 20/2+3 works"), ("↑ / ↓", "One more / less (Shift: 0.1)"), ("Drag the orange arrow", "Pull the extrude (Shift: fine)"), ("Enter", "Keep it"), ("Esc", "Cancel: the step is removed"), ("Backspace", "Delete the last typed character")]),
    ("Mouse", &[("Left or right drag", "Orbit"), ("Middle drag", "Pan (Blender mouse: orbit)"), ("Shift + left drag", "Window select edges, faces or sketch points"), (if cfg!(target_os = "linux") { "Ctrl + Shift + left drag" } else { "Alt + left drag" }, "Freeform (lasso) select"), ("Ctrl + left drag", "Paint select: everything the stroke touches"), ("Drag on empty space", "Sketch select: window select"), ("Shift + middle drag", "Orbit (Blender mouse: pan)"), ("Wheel", "Zoom at the pointer"), ("Double-click", "Fit everything in view")]),
    ("View (number row or numpad)", &[("1 / 3 / 7", "Front / right / top"), ("Ctrl + 1 / 3 / 7", "Back / left / bottom"), ("2 / 4 / 6 / 8", "Turn the view 15°"), ("0", "Corner (iso) view"), ("5", "Orthographic / perspective"), ("Home or F6", "Fit everything in view"), ("+ / -", "Zoom in / out")]),
    ("Sketch", &[("A", "Line tool: switch lines / tangent arcs"), ("X", "Selected shapes: construction on / off"), ("Enter", "Line or spline: finish, leave it open"), ("Backspace", "Remove the last point"), ("Delete", "Delete the selected shapes"), ("Esc", "Drop the shape, then the selection, then the tool, then finish the sketch")]),
    ("Anywhere", &[("S, F3, Shift+A or Ctrl+K", "Search all commands"), ("Delete", "Delete the selected step"), ("Ctrl+N / Ctrl+O", "New / open"), ("Ctrl+S / Ctrl+Shift+S", "Save / save as"), ("F1 or ?", "This sheet")]),
];

/// An action that would throw away unsaved changes.
#[derive(Clone)]
enum Pending { Close, New, Open(String) }
/// What a picked file is for.
#[derive(Clone, Copy, PartialEq)]
pub enum Pick { Open, Insert, Import }
/// What to do with the file chosen in a file window.
#[derive(Clone)]
enum Then { Pick(Pick), Save(Option<Pending>), Step, Stl, Mf3, Drawing }
impl Then {
    /// File ending and description of a file to be written.
    fn kind(&self) -> (&'static str, &'static str) {
        match self { Then::Step => ("step", "STEP"), Then::Stl => ("stl", "STL"), Then::Mf3 => ("3mf", "3MF"), Then::Drawing => ("svg", "SVG drawing"), _ => ("cuba", "Cuba design") }
    }
}

impl App {
    fn new() -> App {
        let mut doc = Doc::new();
        doc.rebuild();
        App {
            logo: None,
            r3d: Default::default(), geo: std::sync::Arc::new(crate::gl3d::Geometry { gen: u64::MAX, ..Default::default() }),
            doc, tab: Tab::Design, tool: Tool::Select, cam: Cam { yaw: -0.9, pitch: 0.55, dist: 220.0, target: [0.0; 3], ortho: false },
            sk_plane: PlaneSel::XY, sk_off: 0.0, sk_frame: None, sk_constr: vec![], sk_shapes: vec![], sk_cons: vec![], sk_info: None, editing: None, poly_pts: vec![], poly_bulge: vec![], arc_mode: false, round_r: 5.0, sel: vec![], drag_pt: None, poly_n: 6, drag: None, click_a: None, click_preview: None, drag_done: false, sk_undo: vec![], sk_redo: vec![], sk_seen: (vec![], vec![]), sk_on: false, edit_group: None, pending_add: None, press: None, upd_rx: None, upd_ready: None, upd_msg: crate::update::just_updated().map(|v| format!("Updated to Cuba {v}")), upd_forced: false,
            #[cfg(not(target_arch = "wasm32"))]
            parent: rfd::FileDialog::new(),
            #[cfg(not(any(windows, target_arch = "wasm32")))]
            folder: None,
            #[cfg(not(any(windows, target_arch = "wasm32")))]
            waiting: None,
            #[cfg(target_os = "linux")]
            drops: None,
            #[cfg(target_os = "linux")]
            fit_screen: Some(()), fit_after_build: false, later: None, title_gen: (u64::MAX, false), dim_boxes: vec![], focus_con: None, typed: (None, false), edit_from: (vec![], vec![], vec![]), persp_back: false, picked: vec![], gsel: Default::default(), selected: None, hole_d: 6.0,
            error: String::new(), beginner: true,
            phone: false, reach: 1.0, fingers: false,
            #[cfg(target_arch = "wasm32")]
            num_keys: false,
            #[cfg(target_arch = "wasm32")]
            typing: false,
            #[cfg(target_arch = "wasm32")]
            fit_built: false,
            #[cfg(target_arch = "wasm32")]
            sheet_tool: Tool::Select,
            #[cfg(target_arch = "wasm32")]
            sheet: phone::Sheet::None,
            #[cfg(target_arch = "wasm32")]
            sheet_sel: None,
            #[cfg(target_arch = "wasm32")]
            waiting: Default::default(),
            #[cfg(target_arch = "wasm32")]
            checking: None,
            asm_sel: 0, mate_a: None, move_part: None, interf: None, offset_d: 2.0, meas: vec![], loading: None, build: None, play: None, rib: Rib::Sketch, path: None, face_op: 0, section: None, analysis: (0, 2, 1.0), hole_kind: HoleKind::Simple, hole_thread: String::new(), autosave: (crate::plat::Instant::now(), 0), recover: autosave_path().filter(|p| crate::plat::fs::exists(p).unwrap_or(false)), show_mass: false, palette: None, recent: load_recent(), saved: 0, ask: None, closing: false, zcache: ZCache::default(), live: None, sel_drag: None, box_keys: false, show_keys: false, blender_nav: blender_nav_path().is_some_and(|p| p.exists()),
        }
    }

    fn exec(&mut self, c: Command) {
        // Edits return at once; the model is built on another thread (build_poll) while the window
        // keeps showing the last one. Reads (exports, measures) still see it up to date.
        if matches!(c, Command::AddPart { .. } | Command::SelectPart { .. } | Command::CopyPart { .. }) && !self.sketching() {
            self.sk_plane = PlaneSel::XY; self.sk_off = 0.0; self.sk_frame = None;
            self.fit_after_build = true;
        }
        self.doc.defer = c.is_modelling();
        // An overlap found before a change may no longer be true: check again rather than show it.
        if c.is_modelling() || matches!(c, Command::AddMate { .. } | Command::EditMate { .. } | Command::DeleteMate { .. } | Command::ImportPart { .. }) { self.interf = None; }
        #[cfg(target_arch = "wasm32")]
        {
            let reads = !c.is_modelling() && !matches!(c, Command::Save { .. });
            if reads && (self.build.is_some() || self.doc.is_stale()) { self.waiting.push_back(c); return; }
            self.doc.defer = !matches!(c, Command::ExportStep { .. } | Command::ExportStl { .. } | Command::Export3mf { .. } | Command::ExportDrawing { .. });
        }
        let was = self.doc.active;
        self.error = match self.doc.run(c) { Ok(_) => String::new(), Err(e) => e };
        if self.doc.active != was { self.asm_sel = self.doc.active; } // the list shows the part being edited
        self.doc.defer = false;
    }

    /// Find overlaps: at once on a PC, on a worker in a browser (it can take seconds).
    fn interference(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        match self.doc.run(Command::Interference) { Ok(v) => { self.interf = v.get("interference").cloned(); self.error.clear(); } Err(e) => { self.interf = None; self.error = e; } }
        #[cfg(target_arch = "wasm32")]
        {
            let mut d = self.doc.fork_build();
            let (tx, rx) = std::sync::mpsc::channel();
            crate::plat::thread::spawn(move || { crate::plat::background(); let _ = tx.send(d.run(Command::Interference).map(|v| (v.get("interference").cloned(), d.status.clone()))); });
            self.checking = Some(rx);
        }
    }

    /// Once a frame in a browser: files the user picked, files to hand over, work done by the workers.
    #[cfg(target_arch = "wasm32")]
    fn web_tick(&mut self, ctx: &egui::Context) {
        let busy = self.build.is_some() || self.loading.is_some() || self.checking.is_some() || self.play.is_some() || !self.waiting.is_empty() || self.doc.is_stale();
        if self.doc.status.contains("/files/") { self.doc.status = self.doc.status.replace("/files/", ""); }
        crate::web::note(busy, &self.doc.status, &self.error);
        if busy { ctx.request_repaint_after(std::time::Duration::from_millis(30)); }
        while let Some((what, p)) = crate::web::next_file() { self.picked_file(what, p, ctx); }
        if self.build.is_none() && !self.doc.is_stale() { if let Some(c) = self.waiting.pop_front() { self.exec(c); } }
        if let Some(r) = self.checking.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.checking = None;
            match r { Ok((v, s)) => { self.interf = v; self.doc.status = s; self.error.clear(); } Err(e) => { self.interf = None; self.error = e; } }
        }
        crate::web::hand_over(self.title_gen.1);
    }

    /// Play a script at the speed it really builds: every command is taken at once, then one build
    /// of the whole model runs (as `cuba run` does), each part shown as it grows and when done.
    fn play_tick(&mut self, ctx: &egui::Context) {
        let Some(pl) = &mut self.play else { return };
        if pl.t0.is_none() {
            let cmds: Vec<Command> = pl.p.cmds.drain(..).collect();
            let (tx, rx) = std::sync::mpsc::channel::<(usize, TriMesh, bool)>();
            let c = ctx.clone();
            pl.rx = Some(rx);
            pl.t0 = Some(crate::plat::Instant::now());
            self.doc.defer = true;
            for c in cmds { if let Err(e) = self.doc.run(c) { self.error = e; } }
            self.doc.defer = false;
            self.doc.live = Some(std::sync::Arc::new(move |i, m, fin| { let _ = tx.send((i, m, fin)); wake(&c); }));
            self.doc.cache.resize_with(self.doc.parts.len(), Default::default);
            return;
        }
        // Parts as they arrive: a rough mesh while building, the finished one at the end.
        let mut got = false;
        if let Some(rx) = &pl.rx {
            while let Ok((i, m, fin)) = rx.try_recv() {
                if pl.fin.len() <= i { pl.fin.resize(i + 1, false); }
                if pl.fin[i] && !fin { continue; }
                pl.fin[i] |= fin;
                if self.doc.cache.len() < self.doc.parts.len() { self.doc.cache.resize_with(self.doc.parts.len(), Default::default); }
                if i == self.doc.active { self.doc.mesh = m; } else if let Some(c) = self.doc.cache.get_mut(i) { c.mesh = m; }
                got = true;
            }
        }
        let Some(pl) = &mut self.play else { return };
        if pl.finished.is_none() && self.build.is_none() && !self.doc.is_stale() {
            pl.finished = pl.t0.map(|t| t.elapsed().as_secs_f32());
            pl.rx = None;
            self.doc.live = None;
            got = true;
        }
        // The camera follows the model as it grows, gliding rather than jumping.
        if got {
            let [lo, hi] = self.doc.asm_bbox();
            let d = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt() as f32;
            if d > 1e-6 { pl.goal = Some(([((lo[0] + hi[0]) / 2.0) as f32, ((lo[1] + hi[1]) / 2.0) as f32, ((lo[2] + hi[2]) / 2.0) as f32], d * 1.5)); }
        }
        if let Some((t, d)) = pl.goal {
            let k = 0.12;
            for j in 0..3 { self.cam.target[j] += (t[j] - self.cam.target[j]) * k; }
            self.cam.dist += (d - self.cam.dist) * k;
            if (d - self.cam.dist).abs() > d * 0.002 || (0..3).any(|j| (t[j] - self.cam.target[j]).abs() > d * 0.001) { ctx.request_repaint(); } else { pl.goal = None; }
        }
        if pl.finished.is_none() { ctx.request_repaint_after(std::time::Duration::from_millis(30)); }
    }

    /// The script being played: how far it is, and the time since its build started.
    fn play_banner(&self, ctx: &egui::Context) {
        let Some(pl) = &self.play else { return };
        egui::Area::new(egui::Id::NULL.with("play")).anchor(egui::Align2::RIGHT_TOP, Vec2::new(-24.0, 190.0)).interactable(false).show(ctx, |ui| {
            egui::Frame::new().fill(Color32::from_black_alpha(170)).corner_radius(6.0).inner_margin(10.0).show(ui, |ui| {
                ui.set_min_width(300.0);
                ui.label(RichText::new(format!("▶ {}", pl.p.name)).size(15.0).strong().color(Color32::WHITE));
                let secs = pl.finished.unwrap_or_else(|| pl.t0.map_or(0.0, |t| t.elapsed().as_secs_f32()));
                let shown = pl.fin.iter().filter(|f| **f).count();
                let what = match pl.finished {
                    Some(_) => format!("built: {} commands, {} parts", pl.total, self.doc.parts.len()),
                    None => format!("building {} commands: {} of {} parts done", pl.total, shown, self.doc.parts.len().max(1)),
                };
                ui.label(RichText::new(what).size(13.0).color(Color32::from_gray(210)));
                ui.label(RichText::new(format!("{secs:.2} s")).size(26.0).strong().monospace().color(Color32::from_rgb(56, 214, 255)));
                if pl.finished.is_some() { ui.label(RichText::new(format!("{:.1} cm³ · {:.2} kg", (0..self.doc.parts.len()).map(|i| self.doc.part_volume(i)).sum::<f64>() / 1000.0, self.doc.total_mass())).size(13.0).color(Color32::from_gray(210))); }
            });
        });
    }

    /// Start a build when the model is out of date and none is running; take a finished one back.
    fn build_poll(&mut self, ctx: &egui::Context) {
        if let Some((rx, _)) = &self.build {
            match rx.try_recv() {
                Ok(b) => {
                    self.doc.adopt(b); self.build = None; self.check_added();
                    if self.fit_after_build && !self.doc.is_stale() { self.fit_after_build = false; self.fit(); }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => { self.build = None; }
            }
        }
        if self.loading.is_some() || !self.doc.is_stale() { return; }
        let mut b = self.doc.fork_build();
        let (tx, rx) = std::sync::mpsc::channel();
        let c = ctx.clone();
        crate::plat::thread::spawn(move || { crate::plat::background(); b.refresh(); let _ = tx.send(b); wake(&c); });
        self.build = Some((rx, crate::plat::Instant::now()));
    }

    fn design_hash(&mut self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.doc.design_json().hash(&mut h);
        h.finish()
    }
    /// Changed since it was opened or saved (an empty new design never counts).
    fn dirty(&mut self) -> bool {
        if self.sketch_pending() { return true; }
        // An empty design is nothing to save, unless it was emptied: then its file still holds the old one.
        if self.path.is_none() && self.doc.parts.iter().all(|p| p.features.is_empty()) && self.doc.items.is_empty() && self.doc.parts.len() < 2 { return false; }
        self.design_hash() != self.saved
    }
    /// A sketch is open with work in it that is not in the design yet.
    fn sketch_pending(&self) -> bool {
        self.sketching() && (!self.poly_pts.is_empty() || match self.editing {
            Some(_) => self.sk_shapes != self.edit_from.0 || self.sk_cons != self.edit_from.1 || self.sk_constr != self.edit_from.2,
            None => !self.sk_shapes.is_empty(),
        })
    }
    /// Leave the open sketch without keeping it.
    fn drop_sketch(&mut self) {
        self.sk_shapes.clear(); self.sk_cons.clear(); self.sk_constr.clear();
        self.poly_pts.clear(); self.poly_bulge.clear(); self.sel.clear();
        self.editing = None; self.sk_info = None; self.drag = None; self.click_a = None; self.drag_pt = None;
        self.sk_plane = PlaneSel::XY; self.sk_off = 0.0; self.sk_frame = None;
        self.tool = Tool::Select;
        self.persp_again();
    }
    /// Back to perspective after a sketch, if the sketch had switched it off.
    fn persp_again(&mut self) { if std::mem::take(&mut self.persp_back) { self.cam.ortho = false; } }
    fn mark_saved(&mut self) { self.saved = self.design_hash(); self.title_gen.0 = u64::MAX; }
    /// Window title: the design's name, with ● while it has unsaved changes. Worked out only after a change.
    fn title_tick(&mut self, ctx: &egui::Context) {
        let g = self.doc.edit_count() ^ self.path.as_ref().map_or(0, |p| p.len() as u64) << 48 ^ (self.sketch_pending() as u64) << 40;
        if g == self.title_gen.0 { return; }
        let d = self.dirty();
        self.title_gen = (g, d);
        let name = self.path.as_deref().and_then(|p| std::path::Path::new(p).file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into());
        // Linux: the usual star there; the font of the title bar has no dot, and drew an empty box.
        let mark = if cfg!(target_os = "linux") { "*" } else { "● " };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{}{name} – Cuba", if d { mark } else { "" })));
    }
    /// Close, New or Open: ask first if that would lose unsaved changes.
    fn request(&mut self, p: Pending, ctx: &egui::Context) {
        if self.dirty() { self.ask = Some(p); } else { self.go(p, ctx); }
    }
    fn go(&mut self, p: Pending, ctx: &egui::Context) {
        match p {
            Pending::Close => { self.closing = true; ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
            Pending::New => {
                self.drop_sketch(); self.exec(Command::New); self.selected = None; self.path = None; self.mark_saved();
                (self.cam.yaw, self.cam.pitch, self.cam.dist, self.cam.target) = (-0.9, 0.55, 220.0, [0.0; 3]);
            }
            Pending::Open(path) => { self.drop_sketch(); self.open(path, ctx) }
        }
    }
    fn save_changes_dialog(&mut self, ctx: &egui::Context) {
        let Some(p) = self.ask.clone() else { return };
        let name = self.path.as_deref().and_then(|x| std::path::Path::new(x).file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "this design".into());
        let r = egui::Modal::new(egui::Id::NULL.with("save_changes")).show(ctx, |ui| {
            if self.phone { ui.set_max_width(ctx.content_rect().width() - 60.0); }
            ui.heading("Save changes?");
            ui.label(format!("Save changes to {name} before {}?", match p { Pending::Close => "closing", Pending::New => "starting a new design", Pending::Open(_) => "opening another file" }));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Save").strong()).clicked() {
                    self.ask = None;
                    self.save(false, Some(p.clone()), ctx);
                }
                if ui.button("Don't save").clicked() { self.ask = None; self.go(p.clone(), ctx); }
                if ui.button("Cancel").on_hover_text("Esc").clicked() { self.ask = None; }
            });
        });
        if r.should_close() { self.ask = None; }
    }

    fn add(&mut self, f: Feature) {
        // A step made from a sketch that cannot work (an open profile, a profile across the axis) is
        // refused once its build says so, rather than left in the history as a red step.
        let refuse = matches!(f, Feature::Extrude { .. } | Feature::Revolve { .. } | Feature::SheetMetal { .. } | Feature::Loft { .. });
        self.exec(Command::Add { feature: f });
        self.selected = Some(self.doc.items.len().saturating_sub(1));
        self.pending_add = (refuse && self.error.is_empty()).then(|| self.doc.items.len().saturating_sub(1));
    }
    /// After the build: take back a refused step (see `add`) and say why.
    fn check_added(&mut self) {
        let Some(i) = self.pending_add else { return };
        if self.build.is_some() || self.doc.is_stale() { return; }
        self.pending_add = None;
        if let Some((k, e)) = self.doc.fail.clone() {
            if k == i && self.doc.items.len() == i + 1 {
                let name = self.doc.items[i].f.name();
                self.exec(Command::Undo);
                self.doc.drop_redo();
                self.selected = None;
                self.error = format!("{name} not added: {e}");
            }
        }
    }

    /// Middle of the part's box, to 0.1 mm: where a mirror plane or pattern axis usually goes.
    /// Keep the sketch's undo history: a state is recorded once it settles (not during a drag).
    fn sk_track(&mut self) {
        if !self.sketching() {
            if !self.sk_undo.is_empty() || !self.sk_redo.is_empty() { self.sk_undo.clear(); self.sk_redo.clear(); }
            self.sk_seen = (vec![], vec![]);
            self.sk_on = false;
            return;
        }
        if !self.sk_on { self.sk_on = true; self.sk_seen = (self.sk_shapes.clone(), self.sk_cons.clone()); return; }
        if self.drag_pt.is_some() || self.drag.is_some() { return; }
        if self.sk_shapes != self.sk_seen.0 || self.sk_cons != self.sk_seen.1 {
            let old = std::mem::replace(&mut self.sk_seen, (self.sk_shapes.clone(), self.sk_cons.clone()));
            self.sk_undo.push(old);
            if self.sk_undo.len() > 100 { self.sk_undo.remove(0); }
            self.sk_redo.clear();
        }
    }
    /// Ctrl+Z / Ctrl+Y in a sketch: a point being drawn first, then the sketch's own history.
    fn sk_step(&mut self, back: bool) {
        if back && !self.poly_pts.is_empty() { self.poly_pts.pop(); self.poly_bulge.truncate(self.poly_pts.len().saturating_sub(1)); return; }
        if back && self.click_a.take().is_some() { return; }
        let Some(st) = (if back { self.sk_undo.pop() } else { self.sk_redo.pop() }) else { return };
        let cur = (std::mem::replace(&mut self.sk_shapes, st.0.clone()), std::mem::replace(&mut self.sk_cons, st.1.clone()));
        if back { self.sk_redo.push(cur); } else { self.sk_undo.push(cur); }
        self.sk_seen = st;
        let n = self.sk_shapes.len();
        self.sk_constr.retain(|&c| c < n);
        self.sel.clear();
        self.sk_solve();
    }

    /// Import STEP / IGES: a file with one solid goes into the part being edited; one with several
    /// solids becomes one part per solid (an assembly stays an assembly), named as in the file.
    fn import_file(&mut self, p: String) {
        let names = crate::model::step_solids(&p);
        if names.len() <= 1 {
            self.add(Feature::Import { path: p, op: Op::Join, body: None });
            self.fit();
            return;
        }
        let into_this = self.doc.items.is_empty();
        for (k, n) in names.into_iter().enumerate() {
            if k == 0 && into_this {
                self.exec(Command::SetPart { index: self.doc.active, name: Some(n), at: None, rot: None, fixed: None, hidden: None });
            } else {
                self.exec(Command::AddPart { name: Some(n) });
            }
            self.exec(Command::Add { feature: Feature::Import { path: p.clone(), op: Op::Join, body: Some(k) } });
        }
        self.selected = None;
        self.set_rib(Rib::Assemble);
        self.fit();
    }

    /// Pick a sketch tool; a new, empty sketch first turns the view to face its plane.
    fn sk_tool(&mut self, t: Tool) {
        // A flat face is selected already: no need to click it again.
        if t == Tool::SketchFace { if let Some((at, n)) = self.geo_flat() { self.sketch_on(at, n); return; } }
        if !self.sketching() && self.sk_shapes.is_empty() && self.editing.is_none() && t != Tool::SketchFace {
            // Constrain and Trim work on what is drawn: open the selected sketch, or the one just finished.
            if matches!(t, Tool::SkSelect | Tool::Trim) {
                let is = |i: &usize| matches!(self.doc.items.get(*i).map(|it| &it.f), Some(Feature::Sketch { .. }));
                match self.selected.filter(is).or(self.doc.items.len().checked_sub(1).filter(is)) {
                    Some(i) => { self.selected = Some(i); self.start_edit(i); }
                    None => { self.error = "Draw something first, or select a sketch in the list on the left".into(); return; }
                }
            }
            self.look_at_plane();
        }
        self.tool = t;
    }

    /// Move the sketch plane onto the flat face through `a` that faces `n`.
    fn sketch_on(&mut self, a: V3, n: V3) {
        let pick = [(PlaneSel::XY, 2usize), (PlaneSel::XZ, 1), (PlaneSel::YZ, 0)].into_iter().find(|(_, k)| n[*k].abs() > 0.999);
        match pick {
            Some((pl, _)) => {
                let o = crate::model::plane_of(pl, 1.0).origin;
                let off = (a[0] as f64 * o.x + a[1] as f64 * o.y + a[2] as f64 * o.z) * 1000.0;
                if pl != self.sk_plane { self.sk_shapes.clear(); self.sk_cons.clear(); self.sk_info = None; }
                self.sk_plane = pl;
                self.sk_frame = None;
                self.sk_off = off.round() / 1000.0;
            }
            None => {
                // An angled face: sketch on its own plane, through the picked point.
                self.sk_shapes.clear(); self.sk_cons.clear(); self.sk_constr.clear(); self.sk_info = None;
                self.sk_frame = Some(crate::model::Frame { origin: [a[0] as f64, a[1] as f64, a[2] as f64], normal: [n[0] as f64, n[1] as f64, n[2] as f64], x: None, through: None });
                self.sk_off = 0.0;
            }
        }
        self.look_at_plane();
        self.error.clear();
        self.tool = Tool::Select;
        self.gsel.clear();
    }

    /// The ribbon button `n` was chosen in the command palette.
    fn pressed(&mut self, n: &str) -> bool { if self.press.as_deref() == Some(n) { self.press = None; true } else { false } }

    /// Revolve the last sketch about the sketch axis its profile touches or lies beside (X before Y),
    /// so a half-profile drawn on the X axis spins about X without a failed step first.
    fn revolve(&mut self) {
        self.finish_sketch();
        let Some(k) = self.last_sketch() else { return };
        let mut axis_x = false;
        if let Some(Feature::Sketch { shapes, construction, .. }) = self.doc.items.get(k).map(|it| &it.f) {
            let pts: Vec<[f64; 2]> = shapes.iter().enumerate().filter(|(i, _)| !construction.contains(i)).flat_map(|(_, s)| s.points()).collect();
            if !pts.is_empty() {
                let lo = |i: usize| pts.iter().map(|p| p[i]).fold(f64::MAX, f64::min);
                let hi = |i: usize| pts.iter().map(|p| p[i]).fold(f64::MIN, f64::max);
                let side = |i: usize| lo(i) >= -1e-6 || hi(i) <= 1e-6;
                let touch = |i: usize| lo(i).abs() < 1e-6 || hi(i).abs() < 1e-6;
                axis_x = if side(1) && touch(1) { true } else if side(0) && touch(0) { false } else { side(1) && !side(0) };
            }
        }
        self.add(Feature::Revolve { sketch: k, axis_x, angle_deg: 360.0, op: Op::Join });
    }

    /// A sweep path from an open line or spline of sketch `k` (the profile is a different sketch).
    fn path_from_sketch(&self, k: usize) -> Option<(Vec<[f64; 3]>, bool)> {
        let Some(Feature::Sketch { plane, offset, shapes, frame, .. }) = self.doc.items.get(k).map(|it| &it.f) else { return None };
        let pl = crate::model::sketch_plane(*plane, *offset, frame.as_ref());
        let at = |q: [f64; 2]| { let p = to3(&pl, q); [p[0] as f64, p[1] as f64, p[2] as f64].map(|x| (x * 1e4).round() / 1e4) };
        shapes.iter().find_map(|s| match s {
            Shape2::Poly { pts, bulge, closed: false } if bulge.iter().all(|b| b.abs() < 1e-9) => Some((pts.iter().map(|q| at(*q)).collect(), false)),
            // A spline: its own points and three between each pair, enough for the same curve and quick to build.
            Shape2::Spline { closed: false, .. } => Some((s.points().into_iter().step_by(4).map(at).collect(), true)),
            Shape2::Poly { closed: false, .. } => Some((s.points().into_iter().map(at).collect(), true)),
            _ => None,
        })
    }

    /// Profile and path for a new sweep, from the last two sketches when one is an open line and the
    /// other a closed shape (whichever was drawn first).
    fn sweep_pair(&self) -> Option<(usize, (Vec<[f64; 3]>, bool))> {
        let open = |k: usize| matches!(&self.doc.items[k].f, Feature::Sketch { shapes, construction, .. } if shapes.iter().enumerate().filter(|(i, _)| !construction.contains(i)).all(|(_, s)| matches!(s, Shape2::Poly { closed: false, .. } | Shape2::Spline { closed: false, .. })));
        let used: Vec<usize> = self.doc.items.iter().flat_map(|it| crate::model::refs(&it.f)).collect();
        let free: Vec<usize> = (0..self.doc.items.len()).rev().filter(|k| matches!(self.doc.items[*k].f, Feature::Sketch { .. }) && !used.contains(k)).take(2).collect();
        let [b, a] = free[..] else { return None };
        let (prof, path) = match (open(a), open(b)) { (true, false) => (b, a), (false, true) => (a, b), _ => return None };
        Some((prof, self.path_from_sketch(path)?))
    }

    fn mid(&self) -> [f64; 3] { let [lo, hi] = self.doc.bbox; [0, 1, 2].map(|k| (((lo[k] + hi[k]) / 2.0) * 10.0).round() / 10.0) }

    fn last_sketch(&self) -> Option<usize> { self.doc.items.iter().rposition(|it| matches!(it.f, Feature::Sketch { .. })) }

    fn sketching(&self) -> bool { matches!(self.tool, Tool::Rect | Tool::Circle | Tool::Polygon | Tool::Slot | Tool::Line | Tool::Spline | Tool::SkSelect | Tool::Trim) }

    /// The polyline being drawn with the Line tool as a shape (closing it or leaving it open).
    fn take_poly(&mut self, closed: bool) {
        let pts = std::mem::take(&mut self.poly_pts);
        let mut bulge = std::mem::take(&mut self.poly_bulge);
        if self.tool == Tool::Spline {
            if pts.len() < if closed { 3 } else { 2 } { return; }
            self.sk_shapes.push(Shape2::Spline { pts, closed });
            self.sk_solve();
            return;
        }
        if closed {
            let n = pts.len();
            let k = if self.arc_mode && n >= 2 { geom2::tangent_bulge(geom2::Seg { a: pts[n - 2], b: pts[n - 1], k: bulge[n - 2] }.tangents().1, pts[n - 1], pts[0]) } else { 0.0 };
            bulge.push(k);
        } else if pts.len() < 2 { return; }
        let s = self.sk_shapes.len();
        let mut cons = self.sk_cons.clone();
        for j in 0..bulge.len() {
            let (a, b) = (pts[j], pts[(j + 1) % pts.len()]);
            if bulge[j].abs() > 1e-9 { continue; }
            if (a[1] - b[1]).abs() < 1e-9 { cons.push(Con::Horizontal { l: [s, j] }); } else if (a[0] - b[0]).abs() < 1e-9 { cons.push(Con::Vertical { l: [s, j] }); }
        }
        self.sk_shapes.push(Shape2::Poly { pts, bulge, closed });
        self.try_cons(cons, "Auto constraint");
    }

    /// Trim: delete the piece of curve between crossings nearest to `q` (sketch coordinates).
    fn trim_at(&mut self, q: [f64; 2], tol: f64) {
        let Some((shapes, keep)) = geom2::trim(&self.sk_shapes, q, tol) else { return };
        let map = |s: usize| keep.iter().position(|&k| k == s);
        let plain: Vec<Con> = self.sk_cons.iter().filter_map(|c| sk::remap(c, &map)).collect();
        let kept: Vec<Con> = self.sk_cons.iter().flat_map(|c| sk::carry(c, &self.sk_shapes, &shapes, &keep)).collect();
        self.sk_constr = self.sk_constr.iter().filter_map(|&c| map(c)).collect();
        self.sk_shapes = shapes;
        self.sk_cons = plain;
        self.sel.clear();
        self.sk_solve();
        // Sides that are still there keep what held them.
        self.try_cons(kept, "Trim");
    }

    /// Round the corner at polyline vertex `p` with a tangent arc, keeping the other constraints.
    fn round_corner(&mut self, p: [usize; 2]) {
        match geom2::round_corner(&self.sk_shapes[p[0]], p[1], self.round_r) {
            Ok(s) => {
                let (si, i) = (p[0], p[1]);
                let fp = |r: [usize; 2]| if r[0] != si || r[1] < i { Some(r) } else if r[1] == i { None } else { Some([si, r[1] + 1]) };
                let fl = |r: [usize; 2]| if r[0] != si || r[1] < i { Some(r) } else { Some([si, r[1] + 1]) };
                // The two sides end where the arc begins: a length held on one of them is shorter by that much.
                let v = self.pt(p);
                let cut = if let Shape2::Poly { pts, .. } = &s { ((pts[i][0] - v[0]).powi(2) + (pts[i][1] - v[1]).powi(2)).sqrt() } else { 0.0 };
                let n = sk::ref_points(&self.sk_shapes[si]).len();
                let sides = [[si, (i + n - 1) % n], [si, i]];
                self.sk_cons = self.sk_cons.iter().map(|c| match *c { Con::Length { l, d } if sides.contains(&l) => Con::Length { l, d: ((d - cut) * 1e6).round() / 1e6 }, c => c })
                    .filter_map(|c| sk::map_refs(&c, &Some, &fp, &fl)).collect();
                self.sk_shapes[si] = s;
                self.sel.clear();
                self.sk_solve();
                // Keep it a round corner: tangent to both sides, with the radius asked for.
                let mut cons = self.sk_cons.clone();
                cons.extend([Con::Smooth { p: [si, i] }, Con::Smooth { p: [si, i + 1] }, Con::ArcRadius { l: [si, i], r: self.round_r }]);
                self.try_cons(cons, "Round corner");
            }
            Err(e) => self.error = e,
        }
    }

    fn finish_sketch(&mut self) {
        self.poly_pts.clear();
        self.poly_bulge.clear();
        self.sel.clear();
        if !self.sk_shapes.is_empty() {
            let f = Feature::Sketch { plane: self.sk_plane, offset: self.sk_off, shapes: std::mem::take(&mut self.sk_shapes), constraints: std::mem::take(&mut self.sk_cons), frame: self.sk_frame, construction: std::mem::take(&mut self.sk_constr) };
            match self.editing.take() {
                Some(i) => { self.exec(Command::Edit { index: i, feature: f }); self.selected = Some(i); }
                None => self.add(f),
            }
        }
        self.editing = None;
        self.sk_cons.clear();
        self.sk_info = None;
        self.tool = Tool::Select;
        self.persp_again();
    }

    fn start_edit(&mut self, i: usize) {
        if let Some(Feature::Sketch { plane, offset, shapes, constraints, frame, construction }) = self.doc.items.get(i).map(|it| it.f.clone()) {
            self.sk_plane = plane;
            self.sk_off = offset;
            self.sk_frame = frame;
            self.sk_constr = construction;
            self.sk_shapes = shapes;
            self.sk_cons = constraints;
            self.editing = Some(i);
            self.tool = Tool::SkSelect;
            self.sk_solve();
            self.edit_from = (self.sk_shapes.clone(), self.sk_cons.clone(), self.sk_constr.clone());
        }
    }

    /// Re-solve the sketch being edited; false if the constraints conflict.
    fn sk_solve(&mut self) -> bool {
        match sk::solve(&mut self.sk_shapes, &self.sk_cons) {
            Ok(s) => { self.sk_info = Some(s); s.ok }
            Err(e) => { self.error = e; false }
        }
    }

    /// Apply a change to the sketch's constraints; undo it if it over-constrains the sketch.
    fn try_cons(&mut self, cons: Vec<Con>, what: &str) {
        let (bs, bc) = (self.sk_shapes.clone(), std::mem::replace(&mut self.sk_cons, cons));
        if self.sk_solve() {
            self.error.clear();
        } else {
            self.sk_shapes = bs;
            self.sk_cons = bc;
            self.sk_solve();
            self.error = format!("{what} conflicts with the other constraints (over-constrained)");
        }
    }

    fn add_con(&mut self, c: Con) {
        let mut v = self.sk_cons.clone();
        v.push(c);
        let n = v.len();
        self.try_cons(v, c.name());
        self.sel.clear();
        // A new dimension takes the next number typed.
        let mut c = c;
        if self.sk_cons.len() == n && c.value_mut().is_some() { self.focus_con = Some((n - 1, 4)); }
    }

    fn delete_shapes(&mut self, del: &[usize]) {
        let keep: Vec<usize> = (0..self.sk_shapes.len()).filter(|i| !del.contains(i)).collect();
        let map = |s: usize| keep.iter().position(|&k| k == s);
        self.sk_cons = self.sk_cons.iter().filter_map(|c| sk::remap(c, &map)).collect();
        self.sk_constr = self.sk_constr.iter().filter_map(|&c| map(c)).collect();
        self.sk_shapes = keep.iter().map(|&i| self.sk_shapes[i].clone()).collect();
        self.sel.clear();
        self.sk_solve();
    }

    fn pt(&self, p: [usize; 2]) -> [f64; 2] { sk::ref_points(&self.sk_shapes[p[0]])[p[1]] }
    fn line(&self, l: [usize; 2]) -> ([f64; 2], [f64; 2]) {
        let s = &self.sk_shapes[l[0]];
        let ij = sk::ref_lines(s)[l[1]];
        let p = sk::ref_points(s);
        (p[ij[0]], p[ij[1]])
    }
    fn radius(&self, s: usize) -> f64 {
        let v = sk::params(&self.sk_shapes[s]);
        if matches!(self.sk_shapes[s], Shape2::Slot { .. }) { v[4] } else { v[2] }
    }

    /// Nearest sketch entity to the pointer: points first, then lines, then circles.
    fn sk_pick(&self, v: &View, h: Pos2) -> Option<Ent> {
        let pr = |q: [f64; 2]| v.project(to3(&self.sk_pl(), q)).map(|x| x.0);
        let mut best: Option<(Ent, f32)> = None;
        for (si, s) in self.sk_shapes.iter().enumerate() {
            for (i, q) in sk::ref_points(s).into_iter().enumerate() {
                if let Some(c) = pr(q) { let d = (c - h).length(); if d < 9.0 * self.reach && best.is_none_or(|b| d < b.1) { best = Some((Ent::P([si, i]), d)); } }
            }
        }
        if best.is_some() { return best.map(|b| b.0); }
        for (si, s) in self.sk_shapes.iter().enumerate() {
            let pts = sk::ref_points(s);
            for j in 0..sk::ref_lines(s).len() {
                let path: Vec<Pos2> = self.side_samples([si, j]).into_iter().filter_map(pr).collect();
                for w in path.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    let ab = b - a;
                    let t = ((h - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
                    let d = (a + ab * t - h).length();
                    if d < 6.0 * self.reach && best.is_none_or(|b| d < b.1) { best = Some((Ent::L([si, j]), d)); }
                }
            }
            if matches!(s, Shape2::Circle { .. } | Shape2::Polygon { .. }) {
                let c = pts[0];
                let r = self.radius(si);
                let ring: Vec<Pos2> = (0..32).filter_map(|k| { let a = std::f64::consts::TAU * k as f64 / 32.0; pr([c[0] + r * a.cos(), c[1] + r * a.sin()]) }).collect();
                let d = ring.iter().map(|q| (*q - h).length()).fold(f32::MAX, f32::min);
                if d < 7.0 * self.reach && best.is_none_or(|b| d < b.1) { best = Some((Ent::C(si), d)); }
            }
        }
        if best.is_some() { return best.map(|b| b.0); }
        // Nothing of the sketch there: the origin, then the axes.
        if pr([0.0, 0.0]).is_some_and(|c| (c - h).length() < 9.0 * self.reach) { return Some(Ent::O); }
        let near_line = |a: [f64; 2], b: [f64; 2]| -> f32 {
            let (Some(a), Some(b)) = (pr(a), pr(b)) else { return f32::MAX };
            let ab = b - a;
            let t = (h - a).dot(ab) / ab.length_sq().max(1e-6);
            (a + ab * t - h).length()
        };
        let e = 1e4;
        let (dx, dy) = (near_line([-e, 0.0], [e, 0.0]), near_line([0.0, -e], [0.0, e]));
        if dx < 6.0 * self.reach && dx <= dy { return Some(Ent::AX); }
        if dy < 6.0 * self.reach { return Some(Ent::AY); }
        None
    }

    /// Where a dragged sketch point lands: on another point, the origin or an axis when within a few
    /// pixels (marked on screen), else on the 0.1 mm grid.
    fn snap_drag(&self, v: &View, h: Pos2, q: [f64; 2], p: &egui::Painter) -> [f64; 2] {
        let pr = |q: [f64; 2]| v.project(to3(&self.sk_pl(), q)).map(|x| x.0);
        let mark = |q: [f64; 2]| { if let Some(s) = pr(q) { p.circle_stroke(s, 7.0, Stroke::new(2.0, Color32::from_rgb(120, 230, 255))); } };
        let me = self.drag_pt;
        let mut best: Option<([f64; 2], f32)> = pr([0.0, 0.0]).map(|c| ([0.0, 0.0], (c - h).length())).filter(|b| b.1 < 10.0);
        for (si, s) in self.sk_shapes.iter().enumerate() {
            for (i, o) in sk::ref_points(s).into_iter().enumerate() {
                if Some([si, i]) == me { continue; }
                if let Some(c) = pr(o) { let d = (c - h).length(); if d < 10.0 && best.is_none_or(|b| d < b.1) { best = Some((o, d)); } }
            }
        }
        if let Some((o, _)) = best { mark(o); return o; }
        let r = |x: f64| (x * 10.0).round() / 10.0;
        let mut out = [r(q[0]), r(q[1])];
        // Onto an axis: the pixel distance from it, measured along the screen.
        let off = |a: [f64; 2]| pr(a).map_or(f32::MAX, |c| (c - h).length());
        if off([q[0], 0.0]) < 8.0 { out[1] = 0.0; mark([out[0], 0.0]); }
        if off([0.0, q[1]]) < 8.0 { out[0] = 0.0; mark([0.0, out[1]]); }
        out
    }

    /// Points along a referable side: the arc for a bent polyline side, else the straight chord.
    fn side_samples(&self, l: [usize; 2]) -> Vec<[f64; 2]> {
        let s = &self.sk_shapes[l[0]];
        if let Shape2::Poly { .. } = s { if let Some(g) = geom2::segs(s).get(l[1]) { return g.samples(24); } }
        let (a, b) = self.line(l);
        vec![a, b]
    }

    /// The plane the sketch being edited is on.
    fn sk_pl(&self) -> crate::model::Plane3 { crate::model::sketch_plane(self.sk_plane, self.sk_off, self.sk_frame.as_ref()) }
    fn spos(&self, v: &View, q: [f64; 2]) -> Option<Pos2> { v.project(to3(&self.sk_pl(), q)).map(|x| x.0) }

    fn draw_ent(&self, p: &egui::Painter, v: &View, e: Ent, c: Color32) {
        match e {
            Ent::P(q) => { if let Some(s) = self.spos(v, self.pt(q)) { p.circle_filled(s, 5.0, c); } }
            Ent::L(l) => { let pts: Vec<Pos2> = self.side_samples(l).into_iter().filter_map(|q| self.spos(v, q)).collect(); p.add(Shape::line(pts, Stroke::new(3.5, c))); }
            Ent::C(s) => {
                let (cc, r) = (sk::ref_points(&self.sk_shapes[s])[0], self.radius(s));
                let ring: Vec<Pos2> = (0..=48).filter_map(|k| { let a = std::f64::consts::TAU * k as f64 / 48.0; self.spos(v, [cc[0] + r * a.cos(), cc[1] + r * a.sin()]) }).collect();
                p.add(Shape::line(ring, Stroke::new(3.5, c)));
            }
            Ent::O => { if let Some(s) = self.spos(v, [0.0, 0.0]) { p.circle_stroke(s, 6.0, Stroke::new(3.0, c)); } }
            Ent::AX | Ent::AY => {
                let far = 1e4;
                let (a, b) = if e == Ent::AX { ([-far, 0.0], [far, 0.0]) } else { ([0.0, -far], [0.0, far]) };
                if let (Some(a), Some(b)) = (self.spos(v, a), self.spos(v, b)) { p.line_segment([a, b], Stroke::new(3.0, c)); }
            }
        }
    }

    /// Vertex markers, constraint symbols and dimension values.
    fn draw_glyphs(&self, p: &egui::Painter, v: &View) -> Vec<(usize, Rect)> {
        // Where each dimension's label is drawn (double-click it to type a new value).
        let boxes = std::cell::RefCell::new(Vec::new());
        let now = std::cell::Cell::new(0usize);
        for s in &self.sk_shapes {
            for q in sk::ref_points(s) { if let Some(x) = self.spos(v, q) { p.rect_filled(Rect::from_center_size(x, Vec2::splat(5.0)), 0.0, Color32::from_gray(230)); } }
        }
        let font = egui::FontId::proportional(13.0);
        let (sym, dim) = (Color32::from_rgb(200, 160, 255), Color32::from_rgb(120, 200, 255));
        let mid = |l: [usize; 2]| { let s = self.side_samples(l); if s.len() == 2 { [(s[0][0] + s[1][0]) / 2.0, (s[0][1] + s[1][1]) / 2.0] } else { s[s.len() / 2] } };
        // Symbols (H, V, ∥ …) stack above the spot, dimensions below it on a dark plate, so the two
        // never sit on each other and a value stays readable over a light face.
        let tag = |q: [f64; 2], t: String, c: Color32, k: &mut std::collections::HashMap<(i64, i64, bool), f32>| {
            if let Some(x) = self.spos(v, q) {
                let is_dim = c == dim;
                let key = ((x.x / 8.0) as i64, (x.y / 8.0) as i64, is_dim);
                let n = k.entry(key).or_insert(0.0);
                if is_dim {
                    let g = p.layout_no_wrap(t, font.clone(), Color32::from_rgb(150, 215, 255));
                    let at = x + Vec2::new(8.0, 6.0 + *n);
                    let r = Rect::from_min_size(at - Vec2::new(3.0, 1.0), g.size() + Vec2::new(6.0, 2.0));
                    p.rect_filled(r, 3.0, Color32::from_black_alpha(190));
                    p.galley(at, g, Color32::WHITE);
                    boxes.borrow_mut().push((now.get(), r));
                } else {
                    plate_text(p, x + Vec2::new(8.0, -8.0 - *n), egui::Align2::LEFT_BOTTOM, t, font.clone(), c);
                }
                *n += 15.0;
            }
        };
        let mut stack = std::collections::HashMap::new();
        for (ci, c) in self.sk_cons.iter().enumerate() {
            now.set(ci);
            match *c {
                Con::Horizontal { l } => tag(mid(l), "H".into(), sym, &mut stack),
                Con::Vertical { l } => tag(mid(l), "V".into(), sym, &mut stack),
                Con::Parallel { a, b } => { tag(mid(a), "∥".into(), sym, &mut stack); tag(mid(b), "∥".into(), sym, &mut stack); }
                Con::Perpendicular { a, b } => { tag(mid(a), "⊥".into(), sym, &mut stack); tag(mid(b), "⊥".into(), sym, &mut stack); }
                Con::Equal { a, b } => { tag(mid(a), "=".into(), sym, &mut stack); tag(mid(b), "=".into(), sym, &mut stack); }
                Con::Tangent { l, .. } => tag(mid(l), "T".into(), sym, &mut stack),
                Con::Length { l, d } => tag(mid(l), format!("{d:.2}"), dim, &mut stack),
                Con::Angle { a, deg, .. } => tag(mid(a), format!("{deg:.1}°"), dim, &mut stack),
                Con::Fix { p: q, .. } => tag(self.pt(q), "⚓".into(), sym, &mut stack),
                Con::Smooth { p: q } => tag(self.pt(q), "S".into(), sym, &mut stack),
                Con::FixX { p: q, x } => tag(self.pt(q), format!("x {x:.2}"), dim, &mut stack),
                Con::FixY { p: q, y } => tag(self.pt(q), format!("y {y:.2}"), dim, &mut stack),
                Con::ArcRadius { l, r } => tag(mid(l), format!("R{r:.2}"), dim, &mut stack),
                Con::Radius { s, r } => { let cc = sk::ref_points(&self.sk_shapes[s])[0]; tag([cc[0] + r * 0.7, cc[1] + r * 0.7], format!("R{r:.2}"), dim, &mut stack); }
                Con::Distance { a, b, d } | Con::HDistance { a, b, d } | Con::VDistance { a, b, d } => {
                    let (pa, pb) = (self.pt(a), self.pt(b));
                    if let (Some(x), Some(y)) = (self.spos(v, pa), self.spos(v, pb)) { p.add(Shape::dashed_line(&[x, y], Stroke::new(1.0, dim), 4.0, 3.0)); }
                    tag([(pa[0] + pb[0]) / 2.0, (pa[1] + pb[1]) / 2.0], format!("{d:.2}"), dim, &mut stack);
                }
                _ => {}
            }
        }
        boxes.into_inner()
    }

    fn sketch_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading(if self.editing.is_some() { "Editing sketch" } else { "New sketch" });
        match self.sk_info {
            Some(s) if !s.ok => { ui.colored_label(Color32::from_rgb(240, 90, 70), "Constraints conflict"); }
            _ if self.sk_shapes.is_empty() => { ui.weak("Draw shapes, then constrain them."); }
            Some(s) if s.dof == 0 => { ui.colored_label(Color32::from_rgb(110, 210, 110), "Fully constrained ✔"); }
            Some(s) => { ui.colored_label(Color32::from_rgb(240, 190, 60), format!("{} degrees of freedom left", s.dof)); }
            None => { ui.weak("Draw shapes, then constrain them."); }
        }
        if self.beginner { ui.weak("Use ⌖ Constrain: click points, lines or circles to select them, then a constraint. Drag points to move them; constraints keep holding."); }
        ui.separator();
        let ps: Vec<[usize; 2]> = self.sel.iter().filter_map(|e| if let Ent::P(p) = e { Some(*p) } else { None }).collect();
        let ls: Vec<[usize; 2]> = self.sel.iter().filter_map(|e| if let Ent::L(l) = e { Some(*l) } else { None }).collect();
        let cs: Vec<usize> = self.sel.iter().filter_map(|e| if let Ent::C(c) = e { Some(*c) } else { None }).collect();
        let (np, nl, nc) = (ps.len(), ls.len(), cs.len());
        let refs: Vec<Ent> = self.sel.iter().filter(|e| e.shape().is_none()).copied().collect();
        let only = |p: usize, l: usize, c: usize| np == p && nl == l && nc == c && refs.is_empty();
        let rname = |e: &Ent| match e { Ent::O => "origin", Ent::AX => "X axis", _ => "Y axis" };
        ui.label(format!("Selected: {np} points, {nl} lines, {nc} circles{}", refs.iter().map(|e| format!(", {}", rname(e))).collect::<String>()));
        let mut add: Option<Con> = None;
        let mut adds: Vec<Con> = Vec::new();
        // To the sketch's origin or axes (click them with ⌖ Constrain).
        if refs.len() == 1 {
            let r = refs[0];
            ui.horizontal_wrapped(|ui| {
                let mut b = |ui: &mut egui::Ui, on: bool, label: &str, tip: &str, c: &dyn Fn() -> Con| { if ui.add_enabled(on, egui::Button::new(label)).on_hover_text(tip).clicked() { add = Some(c()); } };
                let p1 = np == 1 && nl == 0 && nc == 0;
                let cur = |i: usize| ((self.pt(ps[0])[i]) * 100.0).round() / 100.0;
                match r {
                    Ent::O => {
                        b(ui, p1, "● On origin", "point + origin", &|| Con::Fix { p: ps[0], at: [0.0, 0.0] });
                        b(ui, p1, "⇿ X from origin", "point + origin: horizontal dimension", &|| Con::FixX { p: ps[0], x: cur(0) });
                        b(ui, p1, "⇳ Y from origin", "point + origin: vertical dimension", &|| Con::FixY { p: ps[0], y: cur(1) });
                        b(ui, nc == 1 && np == 0 && nl == 0, "◎ Centre on origin", "circle + origin", &|| Con::Fix { p: [cs[0], 0], at: [0.0, 0.0] });
                    }
                    Ent::AX => {
                        b(ui, p1, "⋯ On X axis", "point + X axis", &|| Con::FixY { p: ps[0], y: 0.0 });
                        b(ui, p1, "⇳ Distance", "point + X axis: dimension", &|| Con::FixY { p: ps[0], y: cur(1) });
                        b(ui, nl == 1 && np == 0 && nc == 0, "∥ Parallel", "line + X axis", &|| Con::Horizontal { l: ls[0] });
                        b(ui, nl == 1 && np == 0 && nc == 0, "⊥ Perpendicular", "line + X axis", &|| Con::Vertical { l: ls[0] });
                        b(ui, nc == 1 && np == 0 && nl == 0, "◎ Centre on axis", "circle + X axis", &|| Con::FixY { p: [cs[0], 0], y: 0.0 });
                    }
                    _ => {
                        b(ui, p1, "⋯ On Y axis", "point + Y axis", &|| Con::FixX { p: ps[0], x: 0.0 });
                        b(ui, p1, "⇿ Distance", "point + Y axis: dimension", &|| Con::FixX { p: ps[0], x: cur(0) });
                        b(ui, nl == 1 && np == 0 && nc == 0, "∥ Parallel", "line + Y axis", &|| Con::Vertical { l: ls[0] });
                        b(ui, nl == 1 && np == 0 && nc == 0, "⊥ Perpendicular", "line + Y axis", &|| Con::Horizontal { l: ls[0] });
                        b(ui, nc == 1 && np == 0 && nl == 0, "◎ Centre on axis", "circle + Y axis", &|| Con::FixX { p: [cs[0], 0], x: 0.0 });
                    }
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            let mut b = |ui: &mut egui::Ui, on: bool, label: &str, tip: &str, c: &dyn Fn() -> Con| { if ui.add_enabled(on, egui::Button::new(label)).on_hover_text(tip).clicked() { add = Some(c()); } };
            let dist = |a: [f64; 2], b: [f64; 2]| ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            let ang = |(a, b): ([f64; 2], [f64; 2]), (c, d): ([f64; 2], [f64; 2])| {
                let (u, v) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
                (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs().to_degrees()
            };
            b(ui, only(0, 1, 0), "— Horizontal", "1 line", &|| Con::Horizontal { l: ls[0] });
            b(ui, only(0, 1, 0), "| Vertical", "1 line", &|| Con::Vertical { l: ls[0] });
            b(ui, only(0, 1, 0), "↔ Length", "1 line: dimension", &|| { let (a, c) = self.line(ls[0]); Con::Length { l: ls[0], d: (dist(a, c) * 100.0).round() / 100.0 } });
            b(ui, only(0, 2, 0), "∥ Parallel", "2 lines", &|| Con::Parallel { a: ls[0], b: ls[1] });
            b(ui, only(0, 2, 0), "⊥ Perpendicular", "2 lines", &|| Con::Perpendicular { a: ls[0], b: ls[1] });
            b(ui, only(0, 2, 0), "= Equal", "2 lines: same length", &|| Con::Equal { a: ls[0], b: ls[1] });
            b(ui, only(0, 2, 0), "∠ Angle", "2 lines: angle dimension", &|| Con::Angle { a: ls[0], b: ls[1], deg: ang(self.line(ls[0]), self.line(ls[1])).round() });
            b(ui, only(2, 0, 0), "● Coincident", "2 points", &|| Con::Coincident { a: ps[0], b: ps[1] });
            b(ui, only(2, 0, 0), "↕ Distance", "2 points: dimension", &|| Con::Distance { a: ps[0], b: ps[1], d: (dist(self.pt(ps[0]), self.pt(ps[1])) * 100.0).round() / 100.0 });
            b(ui, only(2, 0, 0), "⇿ H distance", "2 points: horizontal dimension", &|| Con::HDistance { a: ps[0], b: ps[1], d: ((self.pt(ps[1])[0] - self.pt(ps[0])[0]).abs() * 100.0).round() / 100.0 });
            b(ui, only(2, 0, 0), "⇳ V distance", "2 points: vertical dimension", &|| Con::VDistance { a: ps[0], b: ps[1], d: ((self.pt(ps[1])[1] - self.pt(ps[0])[1]).abs() * 100.0).round() / 100.0 });
            b(ui, only(1, 0, 0), "⚓ Fix", "1 point: lock in place", &|| Con::Fix { p: ps[0], at: self.pt(ps[0]) });
            b(ui, only(1, 1, 0), "⋯ On line", "point + line", &|| Con::PointOnLine { p: ps[0], l: ls[0] });
            b(ui, only(1, 1, 0), "⊹ Midpoint", "point + line", &|| Con::Midpoint { p: ps[0], l: ls[0] });
            b(ui, only(0, 0, 1), "R Radius", "1 circle: dimension", &|| Con::Radius { s: cs[0], r: (self.radius(cs[0]) * 100.0).round() / 100.0 });
            if ui.add_enabled(nc >= 2 && np == 0 && nl == 0 && refs.is_empty(), egui::Button::new("= Equal radius")).on_hover_text("2 or more circles: all the size of the first").clicked() {
                adds = cs[1..].iter().map(|&c| Con::EqualRadius { a: cs[0], b: c }).collect();
            }
            b(ui, only(0, 0, 2), "◎ Concentric", "2 circles", &|| Con::Coincident { a: [cs[0], 0], b: [cs[1], 0] });
            b(ui, only(0, 1, 1), "◡ Tangent", "line + circle", &|| Con::Tangent { l: ls[0], s: cs[0] });
            let is_arc = |l: [usize; 2]| matches!(&self.sk_shapes[l[0]], Shape2::Poly { bulge, .. } if bulge.get(l[1]).is_some_and(|k| k.abs() > 1e-9));
            let is_poly = |s: usize| matches!(self.sk_shapes[s], Shape2::Poly { .. });
            b(ui, only(0, 1, 0) && is_arc(ls[0]), "R Arc radius", "1 arc side: dimension", &|| {
                let (a, c) = self.line(ls[0]);
                let k = if let Shape2::Poly { bulge, .. } = &self.sk_shapes[ls[0][0]] { bulge[ls[0][1]] } else { 0.0 };
                let r = geom2::Seg { a, b: c, k }.arc().1;
                Con::ArcRadius { l: ls[0], r: (r * 100.0).round() / 100.0 }
            });
            b(ui, only(1, 0, 0) && is_poly(ps[0][0]), "∿ Smooth", "1 line vertex: the two sides meet tangentially", &|| Con::Smooth { p: ps[0] });
        });
        if let Some(c) = add { self.add_con(c); }
        if !adds.is_empty() {
            let mut v = self.sk_cons.clone();
            v.extend(adds);
            self.try_cons(v, "Equal radius");
            self.sel.clear();
        }
        ui.horizontal(|ui| {
            let corner = only(1, 0, 0) && matches!(self.sk_shapes[ps[0][0]], Shape2::Poly { .. });
            if ui.add_enabled(corner, egui::Button::new("◜ Round corner")).on_hover_text("1 vertex between two straight sides").clicked() { self.round_corner(ps[0]); }
            wide(ui, 66.0, dv(&mut self.round_r).prefix("r ").suffix(" mm").speed(per_px(0.2)).range(0.01..=1e4));
            let side = only(0, 1, 0) && matches!(self.sk_shapes[ls[0][0]], Shape2::Poly { .. });
            if ui.add_enabled(side, egui::Button::new("⌒ Arc ⇄ line")).on_hover_text("Bend a straight side into an arc, or straighten an arc").clicked() {
                let l = ls[0];
                if let Shape2::Poly { bulge, .. } = &mut self.sk_shapes[l[0]] {
                    if let Some(k) = bulge.get_mut(l[1]) { *k = if k.abs() > 1e-9 { 0.0 } else { (std::f64::consts::PI / 8.0).tan() }; }
                }
                let cons = self.sk_cons.clone();
                self.try_cons(cons, "Bending that side");
            }
        });
        let shapes_sel: Vec<usize> = { let mut v: Vec<usize> = self.sel.iter().filter_map(Ent::shape).collect(); v.sort(); v.dedup(); v };
        ui.horizontal(|ui| {
            if ui.add_enabled(shapes_sel.len() == 1, egui::Button::new("⧈ Offset")).on_hover_text("Copy the selected shape at a distance (+ outward, − inward)").clicked() {
                match geom2::offset(&self.sk_shapes[shapes_sel[0]], self.offset_d) { Ok(s) => { self.sk_shapes.push(s); self.sk_solve(); } Err(e) => self.error = e }
            }
            wide(ui, 66.0, dv(&mut self.offset_d).prefix("d ").suffix(" mm").speed(per_px(0.2)));
        });
        ui.horizontal(|ui| {
            if ui.add_enabled(!shapes_sel.is_empty(), egui::Button::new("┄ Construction")).on_hover_text("Make the selected shapes guides only (dashed): they hold constraints but never become solid. Click again to make them solid").clicked() {
                let all = shapes_sel.iter().all(|s| self.sk_constr.contains(s));
                for s in &shapes_sel { if all { self.sk_constr.retain(|c| c != s); } else if !self.sk_constr.contains(s) { self.sk_constr.push(*s); } }
                self.sk_constr.sort();
            }
            if ui.add_enabled(!shapes_sel.is_empty(), egui::Button::new("🗑 Delete selected shapes")).clicked() { self.delete_shapes(&shapes_sel); }
        });
        ui.separator();
        ui.label(format!("Constraints ({})", self.sk_cons.len()));
        let mut change: Option<Vec<Con>> = None;
        egui::ScrollArea::new([false, !self.phone]).id_salt("cons").show(ui, |ui| {
            for i in 0..self.sk_cons.len() {
                ui.horizontal(|ui| {
                    let mut c = self.sk_cons[i];
                    ui.label(format!("{}. {}", i + 1, c.name()));
                    if let Some(v) = c.value_mut() {
                        // Focused before it is drawn, so its text is selected and typing replaces it.
                        // Asked for over a few frames: the click that added it, or a button above that
                        // changes state, can take the focus away again on the next one.
                        let left = self.focus_con.filter(|f| f.0 == i).map(|f| f.1);
                        let go = left.is_some();
                        if let Some(k) = left {
                            self.focus_con = (k > 1).then_some((i, k - 1));
                            let id = ui.next_auto_id();
                            ui.memory_mut(|m| if !m.has_focus(id) { m.request_focus(id) });
                            ui.ctx().request_repaint();
                        }
                        let r = ui.add(dv(v).speed(per_px(0.2)).max_decimals(3));
                        if go { r.scroll_to_me(None); }
                        if r.changed() {
                            let mut all = self.sk_cons.clone();
                            all[i] = c;
                            change = Some(all);
                        }
                    }
                    if ui.small_button("✖").on_hover_text("Remove").clicked() {
                        let mut all = self.sk_cons.clone();
                        all.remove(i);
                        change = Some(all);
                    }
                });
            }
        });
        if let Some(c) = change { self.try_cons(c, "That value"); }
        ui.separator();
        if ui.button(RichText::new("✔ Finish sketch").color(Color32::from_rgb(120, 220, 120))).clicked() { self.finish_sketch(); }
    }

    fn fit(&mut self) {
        let [lo, hi] = if self.tab == Tab::Assembly { self.doc.asm_bbox() } else { self.doc.bbox };
        let d = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt() as f32;
        if d > 1e-6 {
            self.cam.target = [((lo[0] + hi[0]) / 2.0) as f32, ((lo[1] + hi[1]) / 2.0) as f32, ((lo[2] + hi[2]) / 2.0) as f32];
            self.cam.dist = d * 1.6;
        }
    }

    /// Let the user choose a file, then open, insert or import it.
    fn pick(&mut self, what: Pick, ctx: &egui::Context) {
        let (label, exts): (&str, &[&str]) = match what {
            Pick::Open => ("All supported", &["cuba", "json", "stl", "3mf", "step", "stp", "igs", "iges"]),
            Pick::Insert => ("All supported", &["cuba", "step", "stp", "igs", "iges", "stl", "3mf"]),
            Pick::Import => ("STEP / IGES", &["step", "stp", "igs", "iges"]),
        };
        #[cfg(not(target_arch = "wasm32"))]
        self.file_window(label, exts, None, Then::Pick(what), ctx);
        #[cfg(target_arch = "wasm32")]
        { let _ = (label, ctx); crate::web::pick(what, exts); }
    }
    fn picked_file(&mut self, what: Pick, p: String, ctx: &egui::Context) {
        match what {
            Pick::Open => self.request(Pending::Open(p), ctx),
            Pick::Insert => { self.exec(Command::ImportPart { path: p }); self.fit(); }
            Pick::Import => self.import_file(p),
        }
    }

    /// Ask where to write a file, then write it. A browser puts it with the other downloads.
    fn save_window(&mut self, then: Then, ctx: &egui::Context) {
        let (ext, desc) = then.kind();
        let stem = self.path.as_deref().and_then(|p| std::path::Path::new(p).file_stem()).map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.doc.parts.first().map_or("part".into(), |p| p.name.clone()));
        #[cfg(target_arch = "wasm32")]
        if let Some(p) = crate::web::save_name(&stem, ext, desc) { self.chosen(then, p, ctx); }
        #[cfg(not(target_arch = "wasm32"))]
        self.file_window(desc, &[ext], Some(format!("{stem}.{ext}")), then, ctx);
    }
    /// Show the system's file window. Windows keeps Cuba alive behind it; elsewhere it runs beside Cuba,
    /// because a program that stops answering is offered to be closed ("Cuba is not responding").
    /// `name`: the name to suggest for a file to be written; without one, a file is chosen.
    #[cfg(not(target_arch = "wasm32"))]
    fn file_window(&mut self, label: &str, exts: &[&str], name: Option<String>, then: Then, ctx: &egui::Context) {
        let (d, save) = (self.parent.clone().add_filter(label, exts), name.is_some());
        let d = match &name { Some(n) => d.set_file_name(n), None => d };
        // The other file window, for when the desktop's own fails. It must not ask the same broken service itself.
        #[cfg(not(windows))]
        let mut zenity = std::process::Command::new("zenity");
        #[cfg(not(windows))]
        zenity.env("GDK_DEBUG", "no-portals").arg("--file-selection").args(save.then_some("--save"))
            .args(["--file-filter".into(), format!("{label} | {}", exts.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(" "))]);
        #[cfg(not(windows))]
        let d = {
            let own = self.path.as_ref().and_then(|p| std::fs::canonicalize(p).ok()).and_then(|p| p.parent().map(|p| p.to_path_buf()));
            let folder = if save { own.or(self.folder.clone()) } else { self.folder.clone().or(own) };
            zenity.arg("--filename").arg(folder.clone().unwrap_or_default().join(name.unwrap_or_default()));
            match folder {
                None => d,
                Some(f) if save => d.set_directory(f),
                Some(f) => d.set_file_name(format!("{}/", f.display())).set_directory(f), // zenity only looks at the name, the desktop's own window only at the folder
            }
        };
        let run = move || if save { d.save_file() } else { d.pick_file() };
        #[cfg(windows)]
        if let Some(p) = run() { self.chosen(then, p.to_string_lossy().into_owned(), ctx); }
        #[cfg(not(windows))]
        {
            if self.waiting.is_some() { return; }
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let mut t = std::time::Instant::now();
                let mut p = run();
                // Nobody closes a window this fast: the desktop has a file window that does not work.
                if p.is_none() && t.elapsed().as_millis() < 400 {
                    t = std::time::Instant::now();
                    p = zenity.output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).map(|s| s.trim_end_matches('\n').to_string()).filter(|s| !s.is_empty()).map(Into::into);
                }
                // Closed this soon, it may never have come up: say so instead of nothing.
                let failed = p.is_none() && t.elapsed().as_millis() < 1500;
                let _ = tx.send(if failed { Err(()) } else { Ok(p) });
                ctx.request_repaint();
            });
            self.waiting = Some((rx, then));
        }
    }
    /// While the file window is open Cuba keeps drawing, but takes no input.
    #[cfg(not(any(windows, target_arch = "wasm32")))]
    fn waiting_ui(&mut self, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError;
        let Some((rx, then)) = &self.waiting else { return };
        match rx.try_recv() {
            Err(TryRecvError::Empty) => {
                ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Copy | egui::Event::Cut)));
                egui::Modal::new(egui::Id::NULL.with("file_window")).show(ctx, |ui| {
                    ui.label("Choose the file in the window that opened.");
                    if ui.button("Cancel").clicked() { self.waiting = None; }
                });
            }
            Ok(Ok(Some(p))) => {
                let (then, mut p) = (then.clone(), p);
                self.waiting = None;
                self.folder = p.parent().map(|f| f.to_path_buf());
                // These file windows give back the name as typed: add the ending, without replacing a file unasked.
                if !matches!(then, Then::Pick(_)) && !p.extension().is_some_and(|e| e.eq_ignore_ascii_case(then.kind().0)) {
                    p.as_mut_os_string().push(format!(".{}", then.kind().0));
                    if p.exists() { self.error = format!("{} already exists: choose it in the list to replace it", p.file_name().unwrap_or_default().to_string_lossy()); return; }
                }
                self.chosen(then, p.to_string_lossy().into_owned(), ctx);
            }
            Ok(Ok(None)) => self.waiting = None,
            _ => { self.waiting = None; self.error = "No file chosen. If no file window came up, install xdg-desktop-portal-gtk or zenity".into(); }
        }
    }
    fn chosen(&mut self, then: Then, path: String, ctx: &egui::Context) {
        match then {
            Then::Pick(what) => self.picked_file(what, path, ctx),
            Then::Save(next) => self.save_to(path, next, ctx),
            Then::Step => self.exec(Command::ExportStep { path }), Then::Stl => self.exec(Command::ExportStl { path }),
            Then::Mf3 => self.exec(Command::Export3mf { path }), Then::Drawing => self.exec(Command::ExportDrawing { path }),
        }
    }

    fn set_rib(&mut self, r: Rib) {
        self.rib = r;
        let tab = match r { Rib::Assemble => Tab::Assembly, _ => Tab::Design };
        if tab != self.tab || !matches!(r, Rib::Sketch) && self.sketching() {
            if self.sketching() { self.finish_sketch(); }
            self.tool = Tool::Select; self.mate_a = None; self.picked.clear();
        }
        if tab != self.tab { self.tab = tab; self.fit(); }
        // The view turns to the sketch plane when you start drawing, not when the tab opens, so a side
        // face can still be clicked for "On face".
    }

    /// Turn the view to face the sketch plane, as other CAD tools do when a sketch starts.
    fn look_at_plane(&mut self) {
        // Square-on and to scale: in perspective a straight line on the plane looks crooked against the part.
        if !self.cam.ortho { self.cam.ortho = true; self.persp_back = true; }
        if self.sk_frame.is_some() {
            let pl = self.sk_pl();
            let n = [pl.x.y * pl.y.z - pl.x.z * pl.y.y, pl.x.z * pl.y.x - pl.x.x * pl.y.z, pl.x.x * pl.y.y - pl.x.y * pl.y.x];
            self.cam.pitch = (n[2].clamp(-1.0, 1.0).asin() as f32).clamp(-1.5499, 1.5499);
            self.cam.yaw = -(n[1].atan2(n[0]) as f32);
            return;
        }
        let (yaw, pitch) = match self.sk_plane { PlaneSel::XY => (-std::f32::consts::FRAC_PI_2, 1.5499), PlaneSel::XZ => (-std::f32::consts::FRAC_PI_2, 0.0), PlaneSel::YZ => (0.0, 0.0) };
        self.cam.yaw = yaw; self.cam.pitch = pitch;
    }

    /// The file's name, with a dot when it has unsaved changes.
    fn design_name(&self) -> String {
        let name = self.path.as_deref().and_then(|p| std::path::Path::new(p).file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into());
        if self.title_gen.1 { format!("● {name}") } else { name }
    }
    fn file_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(RichText::new("File").size(13.5), |ui| {
            if ui.button("🗋  New").clicked() { self.request(Pending::New, ui.ctx()); ui.close(); }
            if ui.button("📂  Open…").clicked() { self.later = Some(("Open…", 2)); ui.close(); }
            if !self.recent.is_empty() {
                ui.menu_button("🕘  Open recent", |ui| {
                    for p in self.recent.clone() {
                        let name = std::path::Path::new(&p).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or(p.clone());
                        if ui.button(name).on_hover_text(&p).clicked() { self.request(Pending::Open(p), ui.ctx()); ui.close(); }
                    }
                });
            }
            if ui.button("⌘  Command palette").on_hover_text("Ctrl+K").clicked() { self.palette = Some((String::new(), 0)); ui.close(); }
            if ui.button("💾  Save").on_hover_text("Ctrl+S").clicked() { self.later = Some(("Save", 2)); ui.close(); }
            if ui.button("💾  Save as…").clicked() { self.later = Some(("Save as…", 2)); ui.close(); }
            ui.separator();
            if ui.button("⇪  Import STEP / IGES…").clicked() { self.later = Some(("Import STEP / IGES", 2)); ui.close(); }
            ui.menu_button("⇩  Export", |ui| {
                if ui.button("STEP (other CAD)").clicked() { self.later = Some(("Export STEP", 2)); ui.close(); }
                if ui.button("STL (3D printing)").clicked() { self.later = Some(("Export STL", 2)); ui.close(); }
                if ui.button("3MF (slicers, keeps parts)").clicked() { self.later = Some(("Export 3MF", 2)); ui.close(); }
                if ui.button("Drawing (SVG, 4 views)").clicked() { self.later = Some(("Export drawing", 2)); ui.close(); }
            });
            if crate::update::managed() {
                ui.separator();
                ui.menu_button("⟳  Updates", |ui| {
                    let mut on = crate::update::enabled();
                    let (label, tip) = if crate::update::by_system() { ("Tell me about new versions", "Once a day Cuba asks GitHub whether there is a newer version. Nothing about you or your designs is sent.") } else { ("Update automatically", "Once a day Cuba asks GitHub for a newer version, downloads it and installs it when you close Cuba. Nothing about you or your designs is sent.") };
                    if ui.checkbox(&mut on, label).on_hover_text(tip).changed() { crate::update::set_enabled(on); }
                    if ui.add_enabled(self.upd_rx.is_none(), egui::Button::new("Check for updates now")).clicked() {
                        self.upd_forced = true; self.upd_msg = Some("Checking for updates…".into());
                        self.upd_rx = crate::update::check(ui.ctx(), true); ui.close();
                    }
                });
            }
        });
    }
    fn part_box(&mut self, ui: &mut egui::Ui) {
        let mut a = self.doc.active;
        egui::ComboBox::from_id_salt("part").selected_text(format!("✎ {}", self.doc.parts[a].name)).show_ui(ui, |ui| { for (i, p) in self.doc.parts.iter().enumerate() { ui.selectable_value(&mut a, i, &p.name); } }).response.on_hover_text("The part you are editing");
        if a != self.doc.active { self.finish_sketch(); self.tool = Tool::Select; self.selected = None; self.exec(Command::SelectPart { index: a }); self.fit(); }
    }
    fn material_box(&mut self, ui: &mut egui::Ui) {
        let mut m = self.doc.material.clone();
        egui::ComboBox::from_id_salt("mat").selected_text(format!("◼ {m}")).show_ui(ui, |ui| { for n in MATERIALS { ui.selectable_value(&mut m, n.to_string(), n); } }).response.on_hover_text("Material of the part");
        if m != self.doc.material { self.exec(Command::Material { name: m }); }
    }
    fn ribbon(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| match self.rib {
            Rib::Sketch => self.rib_sketch(ui),
            Rib::Solid => self.rib_solid(ui),
            Rib::Modify => self.rib_modify(ui),
            Rib::Inspect => self.rib_inspect(ui),
            Rib::Assemble => self.asm_ribbon(ui),
        });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let logo = self.logo.get_or_insert_with(|| ui.ctx().load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([64, 64], include_bytes!("../assets/icon-64.rgba")), egui::TextureOptions::LINEAR)).clone();
            ui.add(egui::Image::new(&logo).fit_to_exact_size(Vec2::splat(20.0)));
            ui.label(RichText::new("Cuba").strong().size(16.0).color(Color32::from_gray(235)));
            ui.add_space(8.0);
            self.file_menu(ui);
            ui.add_space(4.0);
            if ui.add(egui::Button::new(RichText::new("⟲").size(16.0)).frame(false)).on_hover_text("Undo (Ctrl+Z)").clicked() { self.exec(Command::Undo); }
            if ui.add(egui::Button::new(RichText::new("⟳").size(16.0)).frame(false)).on_hover_text("Redo (Ctrl+Y)").clicked() { self.exec(Command::Redo); }
            ui.separator();
            if self.doc.assembly() {
                self.part_box(ui);
            }
            ui.label(RichText::new(self.design_name()).color(Color32::from_gray(200))).on_hover_text(if self.title_gen.1 { "Unsaved changes (Ctrl+S saves)" } else { "Saved" });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.toggle_value(&mut self.beginner, "❓ Hints").on_hover_text("Show tips for beginners");
                self.material_box(ui);
            });
        });
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            for (r, n) in [(Rib::Sketch, "SKETCH"), (Rib::Solid, "SOLID"), (Rib::Modify, "MODIFY"), (Rib::Inspect, "INSPECT"), (Rib::Assemble, "ASSEMBLE")] {
                let on = self.rib == r;
                let t = RichText::new(n).size(12.5).strong().color(if on { Color32::WHITE } else { Color32::from_gray(160) });
                let resp = ui.add(egui::Button::new(t).frame(false).min_size(Vec2::new(86.0, 24.0)));
                if on { let rc = resp.rect; ui.painter().line_segment([rc.left_bottom(), rc.right_bottom()], Stroke::new(2.5, ACCENT)); }
                if resp.clicked() { self.set_rib(r); }
            }
        });
        egui::Frame::new().fill(Color32::from_rgb(44, 48, 57)).inner_margin(egui::Margin::symmetric(8, 5)).corner_radius(4.0).show(ui, |ui| {
            ui.set_min_height(74.0);
            ui.set_max_height(74.0);
            self.ribbon(ui);
        });
    }

    /// Open a .cuba design, or run a JSON command script (like the examples) on a new design.
    /// Open a .cuba design, or run a JSON command script (like the examples), on a background thread:
    /// big designs take a while to build and the window stays responsive meanwhile.
    fn open(&mut self, p: String, ctx: &egui::Context) {
        if self.loading.is_some() { return; }
        self.remember(&p);
        let (tx, rx) = std::sync::mpsc::channel();
        let c = ctx.clone();
        let path = p.clone();
        crate::plat::thread::spawn(move || { crate::plat::background();
            let mut d = Doc::new();
            let ext = std::path::Path::new(&path).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if matches!(ext.as_str(), "stl" | "3mf" | "step" | "stp" | "igs" | "iges") {
                // A mesh or CAD exchange file opens as a new design whose first feature imports it.
                let abs = crate::plat::fs::canonicalize(&path).map(|p| p.to_string_lossy().trim_start_matches(r"\\?\").to_string()).unwrap_or(path.clone());
                let stem = std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let solids = crate::model::step_solids(&abs);
                let cmds = if solids.len() > 1 {
                    // Several solids (an assembly): one part each, the first one grounded.
                    let mut v = Vec::new();
                    for (k, n) in solids.iter().enumerate() {
                        v.push(if k == 0 { json!({"cmd": "set_part", "index": 0, "name": n, "fixed": true}) } else { json!({"cmd": "add_part", "name": n}) });
                        v.push(json!({"cmd": "add", "feature": {"type": "Import", "path": abs, "op": "Join", "body": k}}));
                    }
                    Value::Array(v)
                } else { json!([{"cmd": "set_part", "index": 0, "name": stem, "fixed": true}, {"cmd": "add", "feature": {"type": "Import", "path": abs, "op": "Join"}}]) };
                let r = crate::run_all(&mut d, cmds).map(|_| None).and_then(|x| match d.part_fail(d.active) { Some((_, e)) => Err(e.clone()), None => Ok(x) });
                let _ = tx.send((d, r));
                wake(&c);
                return;
            }
            let script = crate::plat::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('﻿')).ok()).filter(Value::is_array);
            let r = match script {
                Some(Value::Array(list)) => {
                    // Opening a script only builds the model: never let a downloaded file write anywhere
                    // (save, exports, render) or pull in other designs (load, import_part).
                    let keep: Vec<Value> = list.into_iter().filter(|c| matches!(c["cmd"].as_str(), Some("add" | "edit" | "delete" | "suppress" | "reorder" | "undo" | "redo" | "new"
                        | "material" | "add_part" | "select_part" | "set_part" | "copy_part" | "delete_part" | "add_mate" | "edit_mate" | "delete_mate" | "info" | "interference"))).collect();
                    crate::run_all(&mut d, Value::Array(keep)).map(|_| None).map_err(|e| format!("script stopped: {e}"))
                }
                _ => d.run(Command::Load { path: path.clone() }).map(|_| Some(path)),
            };
            let _ = tx.send((d, r));
            wake(&c);
        });
        let name = std::path::Path::new(&p).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or(p);
        self.loading = Some((rx, name, crate::plat::Instant::now()));
    }

    fn load_poll(&mut self, ctx: &egui::Context) {
        let Some((rx, name, t0)) = &self.loading else { return };
        match rx.try_recv() {
            Ok((d, r)) => {
                self.doc = d;
                self.doc.forget_undo();
                let restored = matches!(&r, Ok(Some(x)) if x.ends_with("autosave.restore.cuba"));
                match r { Ok(p) => { self.path = p.filter(|x| !x.ends_with("autosave.restore.cuba")); self.error.clear(); } Err(e) => self.error = e }
                if restored { self.saved = 0; } else { self.mark_saved(); }
                self.loading = None;
                self.selected = None; self.tool = Tool::Select; self.picked.clear();
                self.set_rib(if self.doc.assembly() { Rib::Assemble } else { Rib::Solid });
                self.fit();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                let secs = t0.elapsed().as_secs();
                egui::Area::new(egui::Id::NULL.with("loading")).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).inner_margin(16).show(ui, |ui| {
                        ui.horizontal(|ui| { ui.spinner(); ui.label(RichText::new(format!("Opening {name}…")).size(16.0).strong()); });
                        ui.label(format!("Building every feature of every part ({secs} s)"));
                    });
                });
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
            Err(_) => { self.loading = None; self.error = "opening stopped unexpectedly".into(); }
        }
    }

    /// Save, asking for a name if there is none yet; then go on to `next`.
    fn save(&mut self, ask: bool, next: Option<Pending>, ctx: &egui::Context) {
        match self.path.clone() { Some(p) if !ask => self.save_to(p, next, ctx), _ => self.save_window(Then::Save(next), ctx) }
    }
    fn save_to(&mut self, p: String, next: Option<Pending>, ctx: &egui::Context) {
        {
            // An open sketch is saved too, and stays open where it was.
            if self.sketch_pending() {
                let (tool, cam, pts, bulge, back) = (self.tool, (self.cam.yaw, self.cam.pitch, self.cam.dist, self.cam.target, self.cam.ortho), std::mem::take(&mut self.poly_pts), std::mem::take(&mut self.poly_bulge), self.persp_back);
                let had = !self.sk_shapes.is_empty();
                if had {
                    self.finish_sketch();
                    if let Some(i) = self.selected { self.start_edit(i); }
                }
                self.tool = tool; self.poly_pts = pts; self.poly_bulge = bulge;
                (self.cam.yaw, self.cam.pitch, self.cam.dist, self.cam.target, self.cam.ortho) = cam;
                self.persp_back = back;
            }
            self.exec(Command::Save { path: p.clone() });
            if self.error.is_empty() { self.remember(&p); self.path = Some(p); self.mark_saved(); }
        }
        if let Some(n) = next { if !self.dirty() { self.go(n, ctx); } }
    }

    /// Section view: hide everything past a plane across X, Y or Z; cut faces show red inside.
    fn section_ui(&mut self, ui: &mut egui::Ui) {
        let mut on = self.section.is_some();
        if tbtn(ui, on, true, "◧", "Section", "Cut the view open with a plane to see inside") || self.pressed("Section") { on = !on;
            let bb = if self.tab == Tab::Assembly { self.doc.asm_bbox() } else { self.doc.bbox };
            self.section = on.then(|| (0, ((bb[0][0] + bb[1][0]) / 2.0) as f32, false));
        }
        if let Some((k, o, f)) = &mut self.section {
            egui::ComboBox::from_id_salt("secax").width(36.0).selected_text(["X", "Y", "Z"][*k]).show_ui(ui, |ui| { for (i, n) in ["X", "Y", "Z"].iter().enumerate() { ui.selectable_value(k, i, *n); } });
            let bb = if self.tab == Tab::Assembly { self.doc.asm_bbox() } else { self.doc.bbox };
            ui.add(egui::Slider::new(o, (bb[0][*k] as f32 - 1.0)..=(bb[1][*k] as f32 + 1.0)).suffix(" mm"));
            ui.checkbox(f, "flip");
        }
    }

    fn asm_ribbon(&mut self, ui: &mut egui::Ui) {
        group(ui, "PARTS", |ui| {
            if tbtn(ui, false, true, "＋", "New part", "Start a new part and model it") { self.exec(Command::AddPart { name: None }); self.set_rib(Rib::Sketch); self.cam.target = [0.0; 3]; self.cam.dist = 220.0; }
            if tbtn(ui, false, true, "⇪", "Insert", "Bring the parts of another design into this assembly: .cuba, STEP, IGES, STL or 3MF") {
                self.pick(Pick::Insert, &ui.ctx().clone());
            }
        });
        group(ui, "MATES", |ui| {
            for (k, (n, h)) in MATES.iter().enumerate() {
                let (ic, lb) = n.split_once(' ').unwrap_or(("", n));
                if tbtn(ui, self.tool == Tool::Mate(k as u8), true, ic, lb, h) { self.tool = Tool::Mate(k as u8); self.mate_a = None; }
            }
            if tbtn(ui, self.tool == Tool::Move, true, "✥", "Move", "Drag a part; mates keep it where they must") { self.tool = if self.tool == Tool::Move { Tool::Select } else { Tool::Move }; }
        });
        group(ui, "CHECK", |ui| {
            if tbtn(ui, false, true, "⚠", "Interference", "Find parts that overlap") || self.pressed("Interference") {
                // Shown first, then worked out: a large assembly takes seconds.
                self.interf = Some(json!("Checking for overlaps…"));
                self.later = Some(("Interference check", 2));
            }
            self.section_ui(ui);
        });
    }

    fn asm_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Assembly");
        let n = self.doc.parts.len();
        self.asm_sel = self.asm_sel.min(n - 1);
        let mut act = None;
        egui::ScrollArea::new([false, !self.phone]).id_salt("parts").max_height(ui.available_height() * 0.4).show(ui, |ui| {
            for (i, p) in self.doc.parts.iter().enumerate() {
                ui.horizontal(|ui| {
                    let c = PALETTE[i % PALETTE.len()];
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    ui.painter().rect_filled(r, 2.0, Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8));
                    let mut t = RichText::new(&p.name);
                    if p.hidden && self.asm_sel != i { t = t.weak(); } // grey on the blue of a selected row cannot be read
                    if self.doc.part_fail(i).is_some() { t = t.color(Color32::from_rgb(240, 90, 70)); }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if ui.add(sbtn(ui, "🗑")).on_hover_text("Delete part").clicked() { act = Some(Command::DeletePart { index: i }); }
                        if ui.add(sbtn(ui, "⧉")).on_hover_text("Copy part").clicked() { act = Some(Command::CopyPart { index: i }); }
                        if ui.add(sbtn(ui, if p.hidden { "◌" } else { "👁" })).on_hover_text("Show / hide").clicked() { act = Some(Command::SetPart { index: i, name: None, at: None, rot: None, fixed: None, hidden: Some(!p.hidden) }); }
                        if ui.add(sbtn(ui, if p.fixed { "📌" } else { "○" })).on_hover_text("Grounded: mates never move it").clicked() { act = Some(Command::SetPart { index: i, name: None, at: None, rot: None, fixed: Some(!p.fixed), hidden: None }); }
                        if ui.add(sbtn(ui, "✎")).on_hover_text("Edit this part's features").clicked() { act = Some(Command::SelectPart { index: i }); }
                        // The name takes what room is left and is cut short with … if it does not fit.
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::selectable(self.asm_sel == i, t).truncate()).on_hover_text(&p.name).clicked() { self.asm_sel = i; }
                        });
                    });
                });
            }
        });
        if let Some(c) = act {
            let edit = matches!(c, Command::SelectPart { .. });
            self.exec(c);
            if edit { self.tab = Tab::Design; self.selected = None; self.fit(); return; }
        }
        let i = self.asm_sel.min(self.doc.parts.len() - 1);
        ui.separator();
        let mut p = self.doc.parts[i].clone();
        ui.horizontal(|ui| { ui.label("Name"); ui.text_edit_singleline(&mut p.name); });
        let mut ch = p.name != self.doc.parts[i].name;
        ch |= vec3(ui, "Position mm", &mut p.at);
        ch |= vec3(ui, "Rotation °", &mut p.rot);
        ui.label(format!("Volume {:.1} cm³ · {}", self.doc.part_volume(i) / 1000.0, p.material));
        if ch { self.exec(Command::SetPart { index: i, name: Some(p.name), at: Some(p.at), rot: Some(p.rot), fixed: None, hidden: None }); }
        ui.separator();
        ui.label(RichText::new(format!("Mates ({})", self.doc.mates.len())).strong());
        let names: Vec<String> = self.doc.parts.iter().map(|p| p.name.clone()).collect();
        let mut act = None;
        for (k, m) in self.doc.mates.iter().enumerate() {
            let (a, b) = m.parts();
            ui.horizontal(|ui| {
                ui.label(format!("{}. {}: {} ↔ {}", k + 1, m.name(), names.get(a).map_or("?", |s| s), names.get(b).map_or("?", |s| s)));
                if ui.add(sbtn(ui, "🗑")).clicked() { act = Some(Command::DeleteMate { index: k }); }
            });
            if let crate::asm::Mate::Planar { offset, flip, .. } = m {
                let (mut o, mut f) = (*offset, *flip);
                ui.horizontal(|ui| {
                    wide(ui, 88.0, dv(&mut o).prefix("   gap ").suffix(" mm").speed(per_px(0.2)));
                    ui.checkbox(&mut f, "flush");
                });
                if o != *offset || f != *flip {
                    let mut m2 = m.clone();
                    if let crate::asm::Mate::Planar { offset, flip, .. } = &mut m2 { *offset = o; *flip = f; }
                    act = Some(Command::EditMate { index: k, mate: m2 });
                }
            }
        }
        if let Some(c) = act { self.exec(c); }
        let d = &self.doc;
        if let Some(e) = &d.asm_err { ui.colored_label(Color32::from_rgb(240, 90, 70), e); }
        else if !d.mates.is_empty() {
            let (t, c) = if !d.asm.ok { ("Mates conflict".to_string(), Color32::from_rgb(240, 90, 70)) } else if d.asm.dof == 0 { ("Fully placed ✔".into(), Color32::from_rgb(110, 220, 120)) } else { (format!("{} DOF free (parts can still slide/spin)", d.asm.dof), Color32::from_rgb(240, 190, 60)) };
            ui.colored_label(c, t);
        }
        ui.label(format!("Total mass {:.3} kg", d.total_mass()));
        if let Some(Value::String(s)) = &self.interf { ui.weak(s); }
        if let Some(Value::Array(v)) = &self.interf {
            if v.is_empty() { ui.colored_label(Color32::from_rgb(110, 220, 120), "No interference ✔"); }
            for h in v { ui.colored_label(Color32::from_rgb(240, 90, 70), format!("Overlap {} ↔ {}: {}{} mm³", h["names"][0].as_str().unwrap_or(""), h["names"][1].as_str().unwrap_or(""), if h["approx"] == json!(true) { "about " } else { "" }, h["overlap_mm3"])); }
        }
        if self.beginner { ui.weak("Tip: + New part to model another piece, then come back and use mates: Concentric puts a pin in a hole, Planar sits faces together. 📌 parts never move."); }
    }

    fn plane_offset(&mut self, ui: &mut egui::Ui) {
        wide(ui, 96.0, dv(&mut self.sk_off).prefix("offset ").suffix(" mm").speed(per_px(0.5))).on_hover_text("Move the sketch plane along its normal");
    }

    fn rib_sketch(&mut self, ui: &mut egui::Ui) {
        group(ui, "PLANE", |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let mut p = self.sk_plane;
                    let mut clicked = false;
                    let planes = [(PlaneSel::XY, "Top XY", "Sketch on the ground plane"), (PlaneSel::XZ, "Front XZ", "Sketch on the front plane"), (PlaneSel::YZ, "Right YZ", "Sketch on the side plane")];
                    if self.phone {
                        let now = planes.iter().find(|x| x.0 == p).map_or("", |x| x.1);
                        egui::ComboBox::from_id_salt("sk_plane").width(92.0).selected_text(now).show_ui(ui, |ui| for (o, n, _) in planes { clicked |= ui.selectable_value(&mut p, o, n).clicked(); });
                    } else {
                        for (o, n, h) in planes { clicked |= ui.selectable_value(&mut p, o, n).on_hover_text(h).clicked(); }
                    }
                    if self.sk_frame.is_some() && !self.phone { ui.weak("(on an angled plane)"); }
                    if p != self.sk_plane || (self.sk_frame.is_some() && clicked) { self.sk_plane = p; self.sk_frame = None; self.sk_shapes.clear(); self.sk_cons.clear(); self.sk_constr.clear(); self.sk_info = None; self.look_at_plane(); }
                });
                ui.horizontal(|ui| {
                    if !self.phone { self.plane_offset(ui); }
                    let on = self.tool == Tool::SketchFace;
                    if ui.selectable_label(on, "⬚ On face").on_hover_text("Click a flat face of the part: the sketch plane moves onto it").clicked() { self.tool = if on { Tool::Select } else { Tool::SketchFace }; }
                });
            });
        });
        group(ui, "CREATE", |ui| {
            for (t, ic, n, h) in [(Tool::Line, "╱", "Line", "Click points; click the first point to close, Enter to leave open (L)"), (Tool::Rect, "▭", "Rectangle", "Drag corner to corner (R)"), (Tool::Circle, "◯", "Circle", "Drag from the centre (C)"), (Tool::Polygon, "⬡", "Polygon", "Drag from the centre (P)"), (Tool::Slot, "⊂⊃", "Slot", "Drag end to end"), (Tool::Spline, "∿", "Spline", "Click points for a smooth curve")] {
                if tbtn(ui, self.tool == t, true, ic, n, h) { self.sk_tool(t); }
            }
            if tbtn(ui, self.arc_mode, self.tool == Tool::Line, "⌒", "Arc", "Line tool: next sides are tangent arcs (A)") { self.arc_mode = !self.arc_mode; }
        });
        group(ui, "MODIFY", |ui| {
            if tbtn(ui, self.tool == Tool::Trim, true, "✂", "Trim", "Click a piece of curve between crossings to delete it (T)") { self.sk_tool(Tool::Trim); }
            if tbtn(ui, self.tool == Tool::SkSelect, true, "⌖", "Constrain", "Select points/lines/circles to constrain, dimension, offset or round them; drag points (D)") { self.sk_tool(Tool::SkSelect); self.sk_solve(); }
        });
        if self.tool == Tool::Polygon {
            group(ui, "OPTIONS", |ui| { let mut k = self.poly_n as f64; wide(ui, 62.0, dv(&mut k).prefix("sides ").range(3.0..=64.0)); self.poly_n = k as u32; });
        }
        // The drawing tools come first on a phone; the offset is further along.
        if self.phone { group(ui, "PLANE OFFSET", |ui| self.plane_offset(ui)); }
        let on = self.sketching();
        if big_btn(ui, on, "✔", "Finish sketch", Color32::from_rgb(46, 140, 80)) { self.finish_sketch(); self.set_rib(Rib::Solid); }
    }

    fn rib_solid(&mut self, ui: &mut egui::Ui) {
        let ls = self.last_sketch();
        let has = ls.is_some();
        let sketches: Vec<usize> = self.doc.items.iter().enumerate().filter(|(_, it)| matches!(it.f, Feature::Sketch { .. })).map(|(i, _)| i).collect();
        group(ui, "FROM SKETCH", |ui| {
            if tbtn(ui, false, has, "⬆", "Extrude", "Pull the last sketch into a solid, then type or drag the distance (E)") { self.extrude(); }
            if tbtn(ui, false, has, "⟳", "Revolve", "Spin the last sketch about the sketch axis it sits on (X or Y)") { self.revolve(); }
            if tbtn(ui, false, has, "〰", "Sweep", "Sweep the last sketch along a path with bends (edit the points in Properties)") || has && self.pressed("Sweep") {
                self.finish_sketch();
                let drawn = self.sweep_pair();
                if let Some((k, (path, smooth))) = drawn {
                    self.add(Feature::Sweep { sketch: k, path, bend: 10.0, twist_deg: 0.0, scale: 1.0, op: Op::Join, smooth });
                } else if let Some(k) = self.last_sketch() {
                    if let Some(Feature::Sketch { plane, offset, frame, .. }) = self.doc.items.get(k).map(|it| it.f.clone()) {
                        let p = crate::model::sketch_plane(plane, offset, frame.as_ref());
                        let (o, x, y) = ([p.origin.x, p.origin.y, p.origin.z], [p.x.x, p.x.y, p.x.z], [p.y.x, p.y.y, p.y.z]);
                        let n = [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]];
                        let at = |a: f64, b: f64| [o[0] + n[0] * a + x[0] * b, o[1] + n[1] * a + x[1] * b, o[2] + n[2] * a + x[2] * b];
                        self.add(Feature::Sweep { sketch: k, path: vec![at(0.0, 0.0), at(40.0, 0.0), at(70.0, 30.0)], bend: 10.0, twist_deg: 0.0, scale: 1.0, op: Op::Join, smooth: false });
                    }
                }
            }
            if tbtn(ui, false, sketches.len() >= 2, "⏢", "Loft", "Blend between the last two sketches (sketch on parallel planes using offset)") || sketches.len() >= 2 && self.pressed("Loft") {
                self.finish_sketch();
                let n = sketches.len();
                self.add(Feature::Loft { sketches: vec![sketches[n - 2], sketches[n - 1]], op: Op::Join });
            }
            if tbtn(ui, false, sketches.len() >= 2, "⌒", "Surface loft", "A thin skin through the curves of the last two sketches (open lines/splines work): canopies, hulls") {
                self.finish_sketch();
                let n = sketches.len();
                self.add(Feature::SurfaceLoft { sketches: vec![sketches[n - 2], sketches[n - 1]], thickness: 1.5, symmetric: false, op: Op::Join });
            }
            if tbtn(ui, false, has, "➰", "Coil", "Sweep the last sketch along a helix: springs and threads") || has && self.pressed("Coil") { self.finish_sketch(); if let Some(k) = self.last_sketch() { self.add(Feature::Coil { sketch: k, origin: [0.0; 3], axis: Axis::Z, pitch: 10.0, turns: 5.0, op: Op::Join }); } }
            if tbtn(ui, false, has, "⌐", "Sheet metal", "Bend an open line (Line tool, Enter) into a sheet; shows the flat length") || has && self.pressed("Sheet metal") { self.finish_sketch(); if let Some(k) = self.last_sketch() { self.add(Feature::SheetMetal { sketch: k, thickness: 2.0, bend_radius: 2.0, width: 30.0, k_factor: 0.44, op: Op::Join }); } }
        });
        group(ui, "PRIMITIVES", |ui| {
            if tbtn(ui, false, true, "▣", "Box", "Add a box") { self.add(Feature::Box { corner: [0.0; 3], size: [40.0, 30.0, 20.0], rot: [0.0; 3], op: Op::Join }); }
            if tbtn(ui, false, true, "⛁", "Cylinder", "Add a cylinder") { self.add(Feature::Cylinder { base: [0.0; 3], axis: Axis::Z, dir: None, radius: 10.0, height: 30.0, op: Op::Join }); }
            if tbtn(ui, false, true, "●", "Sphere", "Add a sphere") { self.add(Feature::Sphere { center: [0.0; 3], radius: 15.0, op: Op::Join }); }
            if tbtn(ui, false, true, "◎", "Torus", "Add a ring") { self.add(Feature::Torus { center: [0.0; 3], major: 20.0, minor: 5.0, op: Op::Join }); }
        });
        group(ui, "HOLE", |ui| {
            if tbtn(ui, self.tool == Tool::Hole, true, "⊙", "Hole", "Click a face to drill: plain, tapped, counterbore, countersink (H)") { self.tool = Tool::Hole; }
            if self.tool == Tool::Hole {
                // Two rows, so the ribbon keeps its height (the layout below never jumps).
                ui.vertical(|ui| {
                    ui.horizontal(|ui| { thread_ui(ui, &mut self.hole_thread); });
                    ui.horizontal(|ui| {
                        if self.hole_thread.is_empty() { wide(ui, 70.0, dv(&mut self.hole_d).prefix("Ø ").suffix(" mm").speed(per_px(0.2))); }
                        let d = head_base(&self.hole_thread, self.hole_d);
                        hole_kind_ui(ui, &mut self.hole_kind, d);
                    });
                });
            }
        });
        group(ui, "INSERT", |ui| {
            if tbtn(ui, false, true, "⇪", "Import", "Bring in a STEP or IGES solid from other CAD") {
                self.pick(Pick::Import, &ui.ctx().clone());
            }
        });
    }

    fn extrude(&mut self) {
        self.finish_sketch();
        if let Some(k) = self.last_sketch() {
            // Open lines have no inside to fill: they become a wall.
            let open = matches!(&self.doc.items[k].f, Feature::Sketch { shapes, construction, .. } if { let s = crate::model::solid_shapes(shapes, construction); !s.is_empty() && s.iter().all(|s| matches!(s, Shape2::Poly { closed: false, .. } | Shape2::Spline { closed: false, .. })) });
            self.add(Feature::Extrude { sketch: k, distance: 10.0, symmetric: false, op: Op::Join, taper_deg: 0.0, through_all: false, thin: if open { 2.0 } else { 0.0 } }); self.set_rib(Rib::Solid); self.live_start(); }
    }

    /// Open the on-canvas value for the step just added, if it is set by one number.
    fn live_start(&mut self) {
        if !self.error.is_empty() { return; }
        let i = self.doc.items.len().wrapping_sub(1);
        if self.doc.items.get(i).and_then(|it| live_value(&it.f)).is_some() { self.live = Some(Live { item: i, text: String::new(), edited: false, drag: None, depth: self.doc.depth }); self.selected = Some(i); }
    }
    fn live_cur(&self) -> Option<f64> { self.live.as_ref().and_then(|l| self.doc.items.get(l.item)).and_then(|it| live_value(&it.f)).map(|x| x.0) }
    /// Set the live step's number: every change after the first joins the same undo step.
    fn live_set(&mut self, v: f64) {
        let Some((i, edited)) = self.live.as_ref().map(|l| (l.item, l.edited)) else { return };
        let Some(mut f) = self.doc.items.get(i).map(|it| it.f.clone()) else { return };
        if !live_ok(&f, v) { return; }
        set_live_value(&mut f, v);
        if self.doc.items[i].f == f { return; }
        self.doc.merge_edit = edited;
        self.exec(Command::Edit { index: i, feature: f });
        self.doc.merge_edit = false;
        if self.error.is_empty() { if let Some(l) = &mut self.live { l.edited = true; } }
    }
    /// Enter keeps the step; Esc removes it as if it was never added.
    fn live_end(&mut self, keep: bool) {
        let Some(l) = self.live.take() else { return };
        // Back to just before the step was added, however many undo steps its edits made.
        if !keep && l.item + 1 == self.doc.items.len() && self.doc.depth >= l.depth {
            while self.doc.depth >= l.depth { if self.doc.run(Command::Undo).is_err() { break; } }
            self.doc.drop_redo();
            self.selected = None; self.pending_add = None; self.error.clear();
        } else if keep { self.doc.squash(l.depth); }
    }
    fn live_keys(&mut self, ctx: &egui::Context) {
        let (events, shift) = ctx.input(|i| (i.events.clone(), i.modifiers.shift));
        let mut done = None;
        let before = self.live.as_ref().map(|l| l.text.clone());
        for e in events {
            match e {
                // A comma is the decimal point on many keyboards (numpad too); x means times.
                egui::Event::Text(t) => { if let Some(l) = &mut self.live { l.text.extend(t.chars().map(|c| match c { ',' => '.', 'x' => '*', c => c }).filter(|c| c.is_ascii_digit() || "+-*/().^".contains(*c))); } }
                egui::Event::Key { key, pressed: true, modifiers, .. } if !modifiers.command => match key {
                    egui::Key::Backspace => { if let Some(l) = &mut self.live { l.text.pop(); } }
                    egui::Key::Enter => done = Some(true),
                    egui::Key::Escape => done = Some(false),
                    egui::Key::ArrowUp | egui::Key::ArrowDown => {
                        let step = if shift { 0.1 } else { 1.0 };
                        if let Some(v) = self.live_cur() {
                            if let Some(l) = &mut self.live { l.text.clear(); }
                            let v = v + if key == egui::Key::ArrowUp { step } else { -step };
                            self.live_set((v / step).round() * step);
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        // A typed value (or sum) shows in the model as it is typed.
        // Only when the text changed: an undo or a Properties edit is not overwritten by old typing.
        if self.live.as_ref().map(|l| l.text.clone()) != before { if let Some(v) = self.live.as_ref().filter(|l| !l.text.is_empty()).and_then(|l| calc(&l.text)) { self.live_set(v); } }
        if let Some(k) = done { self.live_end(k); }
    }
    /// Where the extrude arrow sits: (base on the end face, unit direction), in model space.
    fn live_arrow(&self) -> Option<(V3, V3)> {
        let l = self.live.as_ref()?;
        let Feature::Extrude { sketch, distance, symmetric, .. } = &self.doc.items.get(l.item)?.f else { return None };
        let Some(Feature::Sketch { plane, offset, shapes, frame, construction, .. }) = self.doc.items.get(*sketch).map(|it| &it.f) else { return None };
        let pl = crate::model::sketch_plane(*plane, *offset, frame.as_ref());
        let pts: Vec<[f64; 2]> = shapes.iter().enumerate().filter(|(i, _)| !construction.contains(i)).flat_map(|(_, s)| sk::ref_points(s)).collect();
        if pts.is_empty() { return None; }
        let c = [pts.iter().map(|p| p[0]).sum::<f64>() / pts.len() as f64, pts.iter().map(|p| p[1]).sum::<f64>() / pts.len() as f64];
        let n = norm(cross([pl.x.x as f32, pl.x.y as f32, pl.x.z as f32], [pl.y.x as f32, pl.y.y as f32, pl.y.z as f32]));
        let d = if *symmetric { *distance / 2.0 } else { *distance } as f32;
        let o = to3(&pl, c);
        Some(([o[0] + n[0] * d, o[1] + n[1] * d, o[2] + n[2] * d], n))
    }
    /// The arrow on screen: (base, tip, pixels per mm along it). None when it points at the viewer.
    fn live_arrow_px(&self, v: &View) -> Option<(Pos2, Pos2, f32)> {
        let (b, n) = self.live_arrow()?;
        let s = self.cam.dist * 0.05;
        let (p0, _) = v.project(b)?;
        let (p1, _) = v.project([b[0] + n[0] * s, b[1] + n[1] * s, b[2] + n[2] * s])?;
        let d = p1 - p0;
        if d.length() < 6.0 { return None; }
        Some((p0, p0 + d.normalized() * 60.0, d.length() / s))
    }
    /// The value box under the viewport, with OK and Cancel for the mouse.
    fn live_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        let Some(l) = &self.live else { return };
        let Some((v, name, unit)) = self.doc.items.get(l.item).and_then(|it| live_value(&it.f)) else { self.live = None; return };
        if self.selected != Some(l.item) { self.live_end(true); return; }
        let shown = if l.text.is_empty() { format!("{}", (v * 1000.0).round() / 1000.0) } else { l.text.clone() };
        let bad = !l.text.is_empty() && !calc(&l.text).is_some_and(|x| self.doc.items.get(l.item).is_some_and(|it| live_ok(&it.f, x)));
        // The value typed may not build (a shell wall too thick): say so where the value is.
        let failed = self.doc.fail.as_ref().filter(|f| f.0 == l.item).map(|f| f.1.clone());
        let bad = bad || failed.is_some();
        let mut end = None;
        // No keys on a phone: a box that opens the number keyboard, and buttons for a step up or down.
        if self.phone {
            let mut x = v;
            egui::Area::new(egui::Id::NULL.with("live_phone")).pivot(egui::Align2::CENTER_BOTTOM).fixed_pos(Pos2::new(rect.center().x, rect.max.y - 10.0)).order(egui::Order::Foreground).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
                    ui.set_width((rect.width() - 50.0).min(360.0));
                    ui.label(RichText::new(name).strong());
                    if let Some(e) = &failed { let e: String = e.chars().take(150).collect(); ui.label(RichText::new(format!("Does not build: {e}")).size(12.0).color(Color32::from_rgb(240, 110, 90))); }
                    ui.horizontal(|ui| {
                        let step = if v.abs() < 10.0 { 0.5 } else { 1.0 };
                        if ui.add(egui::Button::new(RichText::new("−").size(20.0)).min_size(Vec2::splat(44.0))).clicked() { x -= step; }
                        ui.add_sized([108.0, 44.0], dv(&mut x).suffix(format!(" {unit}")).max_decimals(3).speed(0.2));
                        if ui.add(egui::Button::new(RichText::new("+").size(20.0)).min_size(Vec2::splat(44.0))).clicked() { x += step; }
                    });
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new("Cancel").min_size(Vec2::new(92.0, 42.0))).clicked() { end = Some(false); }
                        if ui.add(egui::Button::new(RichText::new("✔ OK").strong().color(Color32::WHITE)).fill(Color32::from_rgb(46, 140, 80)).min_size(Vec2::new(92.0, 42.0))).clicked() { end = Some(true); }
                    });
                });
            });
            if x != v && self.doc.items.get(l.item).is_some_and(|it| live_ok(&it.f, x)) { self.live_set(x); }
            if let Some(k) = end { self.live_end(k); }
            return;
        }
        egui::Area::new(egui::Id::NULL.with("live_value")).pivot(egui::Align2::LEFT_BOTTOM).fixed_pos(Pos2::new(rect.center().x - 210.0, rect.max.y - 38.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_width(396.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).strong());
                    egui::Frame::new().fill(Color32::from_rgb(20, 22, 28)).stroke(Stroke::new(1.0, if bad { Color32::from_rgb(240, 90, 70) } else { Color32::from_rgb(255, 159, 67) })).inner_margin(egui::Margin::symmetric(8, 3)).show(ui, |ui| {
                        ui.label(RichText::new(format!("{shown}{}", if l.text.is_empty() { "" } else { "▏" })).monospace().size(15.0));
                    });
                    ui.label(unit);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").on_hover_text("Esc: remove this step").clicked() { end = Some(false); }
                        if ui.button(RichText::new("✔ OK").strong()).on_hover_text("Enter").clicked() { end = Some(true); }
                    });
                });
                let arrow = if self.live_arrow().is_some() { " · drag the arrow" } else { "" };
                if let Some(e) = &failed { let e: String = e.chars().take(150).collect(); ui.label(RichText::new(format!("Does not build: {e}")).size(11.5).color(Color32::from_rgb(240, 110, 90))); }
                ui.label(RichText::new(format!("Type a number or sum · ↑/↓ step{arrow} · Enter OK · Esc cancel")).size(11.5).color(Color32::from_gray(150)));
            });
        });
        if let Some(k) = end { self.live_end(k); }
    }

    fn rib_modify(&mut self, ui: &mut egui::Ui) {
        let solid = !self.doc.mesh.tris.is_empty();
        group(ui, "EDGES", |ui| {
            if tbtn(ui, self.tool == Tool::PickEdges(true), solid, "◜", "Fillet", "Round edges: click them, then Apply (F)") { self.start_pick(Tool::PickEdges(true), 0); }
            if tbtn(ui, self.tool == Tool::PickEdges(false), solid, "◸", "Chamfer", "Bevel edges: click them, then Apply") { self.start_pick(Tool::PickEdges(false), 0); }
            if tbtn(ui, false, solid && self.picked.len() == 1 && self.tool == Tool::PickEdges(true), "◝", "Variable", "Pick one straight edge with Fillet, then this: the radius changes along it (set points in Properties)") {
                let e = self.picked[0];
                let b = self.doc.bbox;
                self.add(Feature::VariableFillet { edge: e, start: b[0], radii: vec![[0.0, 1.0], [1.0, 4.0]], smooth: false });
                self.picked.clear(); self.tool = Tool::Select;
            }
        });
        group(ui, "FACES", |ui| {
            for (k, ic, n, h) in [(0u8, "☐", "Shell", "Hollow the part: click faces to leave open, then Apply"), (1, "⇕", "Push/pull", "Move faces in or out: click faces, Apply, set the distance (Q)"), (2, "⟋", "Draft", "Tilt side faces for moulding: click faces, Apply, set the angle"), (3, "⌫", "Delete face", "Remove a feature by deleting its faces")] {
                if tbtn(ui, self.tool == Tool::PickFaces && self.face_op == k, solid, ic, n, h) { self.start_pick(Tool::PickFaces, k); }
            }
            if tbtn(ui, false, solid, "✂", "Split", "Cut the part with a plane and keep one side") || solid && self.pressed("Split") { let c = (self.doc.bbox[0][0] + self.doc.bbox[1][0]) / 2.0; self.add(Feature::Split { plane: PlaneSel::YZ, offset: (c * 10.0).round() / 10.0, flip: false }); }
        });
        group(ui, "PATTERN", |ui| {
            let features = crate::model::last_repeatable(&self.doc.items);
            if tbtn(ui, false, solid, "⋯", "Linear", "Repeat the last step in a row (a hole stays a hole); set the steps in its panel") || solid && self.pressed("Linear pattern") { self.add(Feature::Pattern { count: 3, step: [50.0, 0.0, 0.0], features: features.clone(), count2: 1, step2: [0.0; 3] }); }
            if tbtn(ui, false, solid, "✲", "Circular", "Repeat the last step around an axis; set the steps in its panel") || solid && self.pressed("Circular pattern") { let m = self.mid(); let c = crate::model::round_axis(&self.doc.items).unwrap_or([m[0], m[1]]); let (axis, center) = features.first().and_then(|&j| crate::model::level_axis(&self.doc.items, j)).unwrap_or((Axis::Z, [c[0], c[1], 0.0])); self.add(Feature::CircularPattern { count: 6, axis, angle_deg: 360.0, features: features.clone(), center }); }
            if tbtn(ui, false, solid, "⇋", "Mirror", "Mirror the last step across a plane; set the steps in its panel") || solid && self.pressed("Mirror") { let c = self.mid(); self.add(Feature::Mirror { plane: PlaneSel::YZ, features, offset: c[0] }); }
            if tbtn(ui, false, solid, "✥", "Move", "Move or turn the whole part so far") { self.add(Feature::Move { at: [0.0; 3], rot: [0.0; 3] }); }
        });
        if matches!(self.tool, Tool::PickEdges(_) | Tool::PickFaces) {
            let n = self.picked.len();
            if big_btn(ui, true, "✔", &format!("Apply ({n})"), Color32::from_rgb(46, 140, 80)) { self.apply_picks(); }
            if big_btn(ui, true, "✖", "Cancel", Color32::from_rgb(90, 94, 104)) { self.tool = Tool::Select; self.picked.clear(); }
        }
    }

    /// Apply the picked edges or faces (Apply button or Enter).
    fn apply_picks(&mut self) {
        if !matches!(self.tool, Tool::PickEdges(_) | Tool::PickFaces) { return; }
        // Push/pull, draft and delete need a face (a shell with none is a closed hollow, a fillet with none rounds every edge).
        if self.tool == Tool::PickFaces && matches!(self.face_op, 1..=3) && self.picked.is_empty() { self.error = "Click a face first, then Apply".into(); return; }
        {
            {
                let e = std::mem::take(&mut self.picked);
                let f = match self.tool { Tool::PickEdges(true) => Feature::Fillet { radius: 2.0, edges: e, names: vec![] }, Tool::PickEdges(false) => Feature::Chamfer { distance: 1.5, edges: e, names: vec![], distance2: None }, _ => match self.face_op { 1 => Feature::PushPull { faces: e, distance: 5.0, names: vec![] }, 2 => Feature::Draft { faces: e, angle_deg: 5.0, pull: Axis::Z, neutral: self.doc.bbox[0][2], names: vec![] }, 3 => Feature::DeleteFace { faces: e, names: vec![] }, _ => Feature::Shell { thickness: 2.0, open: e, names: vec![] } } };
                self.tool = Tool::Select;
                self.add(f);
                self.live_start();
            }
        }
    }

    fn rib_inspect(&mut self, ui: &mut egui::Ui) {
        group(ui, "MEASURE", |ui| {
            if tbtn(ui, self.tool == Tool::Measure, true, "📏", "Measure", "Click two points for a distance; hover a face for its area (I)") { self.tool = Tool::Measure; self.meas.clear(); }
        });
        group(ui, "PROPERTIES", |ui| {
            if tbtn(ui, self.show_mass, true, "⚖", "Mass", "Volume, area, mass and centre of mass") { self.show_mass = !self.show_mass; }
        });
        group(ui, "SECTION", |ui| self.section_ui(ui));
        group(ui, "SURFACE QUALITY", |ui| {
            let a = &mut self.analysis;
            for (m, ic, n, h) in [(1u8, "≋", "Zebra", "Reflected stripes: kinks show where surfaces only touch, smooth bends where they flow (G1/G2)"),
                (2, "◭", "Draft", "Can it come out of a mould? Green pulls free, red is undercut, yellow is too steep"),
                (3, "◍", "Curvature", "Colour by how tightly the surface bends: blue flat, red tight")] {
                if tbtn(ui, a.0 == m, true, ic, n, h) {
                    if a.0 == m { a.0 = 0 } else { a.0 = m; a.2 = if m == 2 { 1.0 } else { 0.2 }; }
                }
            }
            match a.0 {
                2 => { ui.vertical(|ui| {
                    egui::ComboBox::from_id_salt("pull").width(60.0).selected_text(["Pull X", "Pull Y", "Pull Z"][a.1]).show_ui(ui, |ui| { for (i, n) in ["Pull X", "Pull Y", "Pull Z"].iter().enumerate() { ui.selectable_value(&mut a.1, i, *n); } });
                    ui.add(egui::Slider::new(&mut a.2, 0.0..=10.0).suffix("° min"));
                }); }
                3 => { let mut r = 1.0 / a.2.max(0.01); if ui.add(egui::Slider::new(&mut r, 0.5..=100.0).logarithmic(true).text("red at R mm")).changed() { a.2 = 1.0 / r; } }
                _ => {}
            }
        });
        group(ui, "VIEW", |ui| {
            for (n, ic, yaw, pitch) in [("Home", "⌂", -0.9, 0.55), ("Top", "⬒", -std::f32::consts::FRAC_PI_2, 1.5499), ("Front", "◫", -std::f32::consts::FRAC_PI_2, 0.0), ("Right", "◨", 0.0, 0.0)] {
                if tbtn(ui, false, true, ic, n, "Look from here") { self.cam.yaw = yaw; self.cam.pitch = pitch; self.fit(); }
            }
            if tbtn(ui, false, true, "⛶", "Fit", "Fit everything in view (double-click empty space)") { self.fit(); }
        });
        group(ui, "OUTPUT", |ui| {
            if tbtn(ui, false, true, "📄", "Drawing", "Save an A4 drawing: front, top, right and iso views with sizes") { self.save_window(Then::Drawing, ui.ctx()); }
            if tbtn(ui, false, true, "⎙", "3D print", "Save STL for 3D printing") { self.save_window(Then::Stl, ui.ctx()); }
        });
    }

    fn browser(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("BROWSER").size(11.0).strong().color(Color32::from_gray(150)));
        ui.label(RichText::new(format!("📦 {}", self.doc.parts.get(self.doc.active).map_or("Part", |p| p.name.as_str()))).strong());
        ui.label(RichText::new(format!("   ◼ {}   ·   {:.3} kg", self.doc.material, self.doc.volume * 1e-9 * crate::model::density(&self.doc.material))).size(11.5).color(Color32::from_gray(170)));
        ui.separator();
        let mut act = None;
        let n_items = self.doc.items.len();
        egui::ScrollArea::new([false, !self.phone]).id_salt("tl").show(ui, |ui| {
            for (i, it) in self.doc.items.iter().enumerate() {
                let failed = self.doc.fail.as_ref().is_some_and(|f| f.0 == i);
                ui.horizontal(|ui| {
                    let mut txt = RichText::new(format!("{}  {}", ficon(&it.f), it.f.name()));
                    if it.off { txt = txt.strikethrough(); if self.selected != Some(i) { txt = txt.weak(); } }
                    if failed { txt = txt.color(Color32::from_rgb(240, 90, 70)); }
                    else if self.doc.warning(i).is_some() { txt = txt.color(Color32::from_rgb(240, 190, 60)); }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(sbtn(ui, "🗑")).on_hover_text("Delete").clicked() { act = Some(Command::Delete { index: i }); }
                        if ui.add_enabled(i + 1 < n_items, sbtn(ui, "▼")).on_hover_text("Move later in the history").clicked() { act = Some(Command::Reorder { index: i, to: i + 1 }); }
                        if ui.add_enabled(i > 0, sbtn(ui, "▲")).on_hover_text("Move earlier in the history").clicked() { act = Some(Command::Reorder { index: i, to: i - 1 }); }
                        if ui.add(sbtn(ui, if it.off { "○" } else { "●" })).on_hover_text("Suppress / enable").clicked() { act = Some(Command::Suppress { index: i, off: !it.off }); }
                        // The name takes what room is left and is cut short with … if it does not fit.
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::selectable(self.selected == Some(i), txt).truncate()).on_hover_text(format!("Step {}: {} (click to edit)", i + 1, it.f.name())).clicked() { self.selected = Some(i); }
                        });
                    });
                });
            }
            if self.doc.items.is_empty() { ui.weak("No features yet."); }
        });
        if let Some(c) = act { if matches!(c, Command::Delete { .. }) { self.selected = None; } self.exec(c); }
    }

    fn props(&mut self, ui: &mut egui::Ui) {
        self.geo_panel(ui);
        ui.label(RichText::new("PROPERTIES").size(11.0).strong().color(Color32::from_gray(150)));
        if let Some(i) = self.selected.filter(|&i| i < self.doc.items.len()) {
            ui.label(RichText::new(format!("{}  {}", ficon(&self.doc.items[i].f), self.doc.items[i].f.name())).size(16.0).strong());
            ui.separator();
            if let Feature::Sketch { constraints, .. } = &self.doc.items[i].f {
                ui.label(format!("{} constraints", constraints.len()));
                if ui.button("✎ Edit sketch").clicked() { self.start_edit(i); self.look_at_plane(); self.rib = Rib::Sketch; return; }
            }
            let mut f = self.doc.items[i].f.clone();
            let can = crate::model::repeatable(&self.doc.items[..i]);
            let changed = egui::ScrollArea::new([false, !self.phone]).id_salt("props").show(ui, |ui| feature_ui(ui, &mut f, &can)).inner;
            if changed {
                // Typing 1, 2 in one field (or dragging it) is one change to undo, not one per keystroke.
                let wid = ui.ctx().memory(|m| m.focused()).or(ui.ctx().dragged_id());
                self.doc.merge_edit = wid.is_some() && self.edit_group == wid.map(|w| (i, w));
                self.exec(Command::Edit { index: i, feature: f });
                self.doc.merge_edit = false;
                self.edit_group = wid.map(|w| (i, w));
            }
            if let Feature::Sweep { sketch, .. } = &self.doc.items[i].f {
                let prof = *sketch;
                let cands: Vec<usize> = (0..i).filter(|&k| k != prof && self.path_from_sketch(k).is_some()).collect();
                if !cands.is_empty() {
                    let mut pick = None;
                    ui.horizontal(|ui| {
                        ui.label("Path from sketch");
                        egui::ComboBox::from_id_salt("sweep_path").selected_text("pick…").show_ui(ui, |ui| { for k in &cands { if ui.selectable_label(false, format!("Step {}", k + 1)).clicked() { pick = Some(*k); } } });
                    }).response.on_hover_text("Use an open line or spline drawn in another sketch as the path (start it on the profile)");
                    if let Some((pts, smooth)) = pick.and_then(|k| self.path_from_sketch(k)) {
                        let mut f = self.doc.items[i].f.clone();
                        if let Feature::Sweep { path, smooth: sm, .. } = &mut f { *path = pts; *sm = smooth; }
                        self.exec(Command::Edit { index: i, feature: f });
                    }
                }
            }
            if let Some((k, e)) = &self.doc.fail { if *k == i { ui.colored_label(Color32::from_rgb(240, 90, 70), e); } }
            if let Some(w) = self.doc.warning(i) { ui.colored_label(Color32::from_rgb(240, 190, 60), format!("⚠ {w}")); }
            ui.separator();
            if ui.button("Done").clicked() { self.selected = None; }
        } else {
            ui.weak("Select a feature in the browser or timeline to edit it.");
            if self.beginner {
                ui.add_space(8.0);
                ui.label(RichText::new("Getting started").strong());
                for t in ["1. SKETCH tab: pick a plane, draw a rectangle (R) or circle (C).", "2. Press ✔ Finish sketch, then Extrude (E).", "3. SOLID: drill with Hole (H). MODIFY: round edges with Fillet (F).", "4. Click any step to change its numbers: everything stays editable.", if self.blender_nav { "Mouse: left or middle drag orbit · Shift+middle pan · wheel zoom. F1: all shortcuts." } else { "Mouse: left-drag orbit · middle-drag pan · wheel zoom. F1: all shortcuts." }] { ui.label(RichText::new(t).size(12.5).color(Color32::from_gray(185))); }
            }
        }
    }

    fn timeline_strip(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("⏵ TIMELINE").size(11.0).strong().color(Color32::from_gray(150)));
            egui::ScrollArea::horizontal().id_salt("strip").show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, it) in self.doc.items.iter().enumerate() {
                        let failed = self.doc.fail.as_ref().is_some_and(|f| f.0 == i);
                        let on = self.selected == Some(i);
                        let fill = if failed { Color32::from_rgb(120, 40, 36) } else if on { ACCENT } else if self.doc.warning(i).is_some() { Color32::from_rgb(110, 84, 30) } else { Color32::from_rgb(56, 61, 72) };
                        let mut t = RichText::new(ficon(&it.f)).size(15.0);
                        if it.off && !on { t = t.weak(); }
                        if ui.add(egui::Button::new(t).fill(fill).min_size(Vec2::new(30.0, 26.0))).on_hover_text(format!("{}. {}", i + 1, it.f.name())).clicked() { self.selected = Some(i); }
                    }
                });
            });
        });
    }

    /// Assembly view: part edges, picking faces for mates, selecting and dragging parts.
    fn asm_view(&mut self, p: &egui::Painter, v: &View, zb: &ZBuf, owner: &[(usize, u32, Vec<V3>)], resp: &egui::Response, hover: Option<Pos2>, _rect: Rect) {
        use crate::asm::{apply, unapply, Mate};
        // A drag moves the part it was started on: by the time it counts as a drag the pointer has moved on.
        let hover = if self.tool == Tool::Move && resp.drag_started_by(egui::PointerButton::Primary) { resp.ctx.input(|i| i.pointer.press_origin()).or(hover) } else { hover };
        // Part edges are drawn by the GPU view.
        let found = hover.and_then(|h| zb.at(h)).map(|k| zb.id[k]).filter(|&id| id != u32::MAX)
            .and_then(|id| owner.iter().rev().find(|o| id >= o.1).map(|o| (o, (id - o.1) as usize)));
        if let (Some(((pi, _, pos), ti)), Some(h)) = (found, hover) {
            let pi = *pi;
            let mm = self.doc.part_mesh(pi);
            if let Tool::Mate(_) = self.tool {
                let face = mm.tri_face.get(ti).copied();
                let mut hl = egui::Mesh::default();
                for (tj, t) in mm.tris.iter().enumerate() {
                    if mm.tri_face.get(tj).copied() != face { continue; }
                    if let (Some((a, _)), Some((b, _)), Some((c, _))) = (v.project(pos[t[0] as usize]), v.project(pos[t[1] as usize]), v.project(pos[t[2] as usize])) {
                        let i = hl.vertices.len() as u32;
                        for q in [a, b, c] { hl.colored_vertex(q, Color32::from_rgba_unmultiplied(255, 170, 40, 90)); }
                        hl.add_triangle(i, i + 1, i + 2);
                    }
                }
                p.add(Shape::mesh(hl));
            }
            if resp.clicked() {
                let t = mm.tris[ti];
                let [a, b, c] = t.map(|i| pos[i as usize]);
                let n = norm(cross(sub(b, a), sub(c, a)));
                let d = v.ray(h); let eye = v.org(h);
                let s = dot(sub(a, eye), n) / dot(d, n);
                let hit = [(eye[0] + d[0] * s) as f64, (eye[1] + d[1] * s) as f64, (eye[2] + d[2] * s) as f64];
                let local = unapply(&self.doc.parts[pi].matrix(), hit).map(|x| (x * 1e4).round() / 1e4);
                match (self.tool, self.mate_a) {
                    (Tool::Mate(_), None) => self.mate_a = Some((pi, local)),
                    (Tool::Mate(k), Some((a, fa))) if a != pi => {
                        let mate = if k == 2 { Mate::Concentric { a, fa, b: pi, fb: local, da: None, db: None } } else { Mate::Planar { a, fa, b: pi, fb: local, offset: 0.0, flip: k == 1, da: None, db: None } };
                        self.mate_a = None;
                        self.exec(Command::AddMate { mate });
                    }
                    (Tool::Select, _) => self.asm_sel = pi,
                    _ => {}
                }
            }
            if self.tool == Tool::Move && resp.drag_started_by(egui::PointerButton::Primary) && !self.doc.parts[pi].fixed {
                self.move_part = Some(pi);
                self.asm_sel = pi;
                let at = self.doc.parts[pi].at;
                self.exec(Command::SetPart { index: pi, name: None, at: Some(at), rot: None, fixed: None, hidden: None });
            }
        } else if resp.clicked() { self.mate_a = None; }
        if let Some(mp) = self.move_part {
            if resp.dragged_by(egui::PointerButton::Primary) {
                let d = resp.drag_delta() * (self.cam.dist / v.focal);
                let mut at = self.doc.parts[mp].at;
                for k in 0..3 { at[k] += (v.r[k] * d.x - v.u[k] * d.y) as f64; }
                self.doc.drag_part(mp, at);
                self.interf = None;
            }
            if resp.drag_stopped() { self.move_part = None; }
        }
        if let Some((a, fa)) = self.mate_a {
            if let Some((q, _)) = v.project(f3(apply(&self.doc.parts[a].matrix(), fa))) { p.circle_filled(q, 5.0, Color32::from_rgb(255, 170, 40)); }
        }
    }

    fn pan(&mut self, by: Vec2, rect: Rect, href: f32) {
        let v = View::new(&self.cam, rect, href);
        let d = by * (self.cam.dist / v.focal);
        for k in 0..3 { self.cam.target[k] += -v.r[k] * d.x + v.u[k] * d.y; }
    }
    fn zoom_to(&mut self, dist: f32, at: Option<Pos2>, rect: Rect, href: f32) {
        let nd = dist.clamp(2.0, 20000.0);
        let k = nd / self.cam.dist;
        // Keep the point under the mouse (on the plane through the target) fixed on screen.
        if let Some(h) = at {
            let v = View::new(&self.cam, rect, href);
            let d = v.ray(h); let eye = v.org(h);
            let t = if v.ortho > 0.0 { self.cam.dist + 20000.0 } else { self.cam.dist / dot(d, v.f).max(1e-3) };
            let q = [eye[0] + d[0] * t, eye[1] + d[1] * t, eye[2] + d[2] * t];
            for i in 0..3 { self.cam.target[i] = q[i] + (self.cam.target[i] - q[i]) * k; }
        }
        self.cam.dist = nd;
    }

    fn viewport(&mut self, ui: &mut egui::Ui) {
        // Two fingers zoom and move the view; what the first one began on its own is dropped.
        let two = ui.input(|i| i.multi_touch());
        let gesture = self.fingers || two.is_some();
        self.fingers = gesture && ui.input(|i| i.any_touches());
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), if gesture { Sense::hover() } else { Sense::click_and_drag() });
        let win = ui.ctx().content_rect().size();
        let href = (if self.phone { win.x.min(win.y - 230.0) } else { win.y - 230.0 }).max(200.0);
        if gesture {
            self.drag = None; self.sel_drag = None; self.drag_pt = None; self.move_part = None;
            if let Some(l) = &mut self.live { l.drag = None; }
        }
        if let Some(t) = two.filter(|t| rect.contains(t.start_pos)) {
            self.zoom_to(self.cam.dist / t.zoom_delta.max(0.01), Some(t.center_pos), rect, href);
            self.pan(t.translation_delta, rect, href);
        }
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, Color32::from_rgb(30, 34, 42));

        // Camera.
        let pick_tool = !matches!(self.tool, Tool::Select) && !(self.tool == Tool::Move && self.move_part.is_none() && !resp.drag_started());
        // Tools that pick with a click (edges, faces, holes, measure, mates) still orbit with a left drag.
        let click_picker = matches!(self.tool, Tool::PickEdges(_) | Tool::PickFaces | Tool::Hole | Tool::SketchFace | Tool::Measure | Tool::Mate(_));
        // The extrude arrow: a left drag that starts on it sets the distance instead of orbiting.
        let arrow = if self.live.is_some() { self.live_arrow_px(&View::new(&self.cam, rect, href)) } else { None };
        if let (Some((b, t, _)), true) = (arrow, resp.drag_started_by(egui::PointerButton::Primary)) {
            if let (Some(h), Some(v)) = (resp.interact_pointer_pos(), self.live_cur()) {
                let near = { let ab = t - b; let k = ((h - b).dot(ab) / ab.length_sq()).clamp(0.0, 1.0); (b + ab * k - h).length() < 14.0 * self.reach };
                if near { if let Some(l) = &mut self.live { l.drag = Some((v, h)); l.text.clear(); } }
            }
        }
        let arrow_drag = self.live.as_ref().is_some_and(|l| l.drag.is_some());
        // Window (Shift+drag, or any drag on empty space in sketch select), freeform (Alt+drag) and
        // paint (Ctrl+drag) selection of edges, faces and sketch points.
        if !arrow_drag && resp.drag_started_by(egui::PointerButton::Primary) && (matches!(self.tool, Tool::PickEdges(_) | Tool::PickFaces | Tool::SkSelect) || self.geo_on()) {
            let m = ui.input(|i| i.modifiers);
            let h0 = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos());
            let on_point = self.tool == Tool::SkSelect && h0.is_some_and(|h| matches!(self.sk_pick(&View::new(&self.cam, rect, href), h), Some(Ent::P(_))));
            // Ctrl+Shift too: many Linux desktops keep Alt+drag for moving windows.
            let mode = if m.alt || m.command && m.shift { Some(1) } else if m.shift { Some(0) } else if m.command { Some(2) } else if self.tool == Tool::SkSelect && !on_point { Some(3) } else { None };
            if let (Some(k), Some(h)) = (mode, h0) { self.sel_drag = Some((k, vec![h])); }
        }
        if let (Some((_, path)), Some(h)) = (&mut self.sel_drag, resp.interact_pointer_pos()) { if path.last().is_none_or(|l| l.distance(h) > 2.0) { path.push(h); } }
        let sel_dragging = self.sel_drag.is_some();
        if arrow_drag {
            if let (Some((b, t, ppm)), Some(h), Some((v0, h0))) = (arrow, resp.interact_pointer_pos(), self.live.as_ref().and_then(|l| l.drag)) {
                let step = if ui.input(|i| i.modifiers.shift) { 0.1 } else { 0.5 };
                let sym = self.live.as_ref().and_then(|l| self.doc.items.get(l.item)).is_some_and(|it| matches!(it.f, Feature::Extrude { symmetric: true, .. }));
                let v = v0 + ((h - h0).dot((t - b).normalized()) / ppm) as f64 * if sym { 2.0 } else { 1.0 };
                self.live_set((v / step).round() * step);
            }
            if !resp.dragged() { if let Some(l) = &mut self.live { l.drag = None; } }
        }
        // Middle drag pans and Shift+middle orbits (Fusion); the Blender mouse setting swaps them.
        let mid = resp.dragged_by(egui::PointerButton::Middle);
        let mid_orbit = mid && (ui.input(|i| i.modifiers.shift) != self.blender_nav);
        let orbit = !arrow_drag && !(sel_dragging && resp.dragged_by(egui::PointerButton::Primary)) && (mid_orbit || resp.dragged_by(egui::PointerButton::Secondary) || ((!pick_tool || click_picker) && resp.dragged_by(egui::PointerButton::Primary)));
        if orbit { let d = resp.drag_delta(); self.cam.yaw -= d.x * 0.008; self.cam.pitch = (self.cam.pitch + d.y * 0.008).clamp(-1.55, 1.55); }
        if mid && !mid_orbit {
            self.pan(resp.drag_delta(), rect, href);
        }
        if resp.hovered() {
            let s = ui.input(|i| i.smooth_scroll_delta.y);
            if s != 0.0 { self.zoom_to(self.cam.dist * (1.0 - s * 0.0015), resp.hover_pos(), rect, href); }
        }
        if resp.double_clicked() && !self.sketching() { self.fit(); }
        let v = View::new(&self.cam, rect, href);
        // A finger that lifts is gone at once: the tap still happened where it was.
        let hover = resp.hover_pos().or_else(|| if resp.clicked() { resp.interact_pointer_pos() } else { None });

        // Grid on the sketch plane.
        let gpl = if self.sketching() { self.sk_pl() } else { plane_of(PlaneSel::XY, 0.0) };
        let step = 10f64.powf((self.cam.dist as f64 / 15.0).log10().floor()).max(1.0);
        for i in -20..=20 {
            let k = i as f64 * step;
            let e = 20.0 * step;
            for (a, b) in [([k, -e], [k, e]), ([-e, k], [e, k])] {
                if let (Some((a, _)), Some((b, _))) = (v.project(to3(&gpl, a)), v.project(to3(&gpl, b))) {
                    let c = if i == 0 { Color32::from_rgb(70, 80, 100) } else { Color32::from_rgb(42, 47, 58) };
                    p.line_segment([a, b], Stroke::new(1.0, c));
                }
            }
        }
        for (ax, c) in [([30.0, 0.0, 0.0], Color32::from_rgb(220, 80, 80)), ([0.0, 30.0, 0.0], Color32::from_rgb(80, 200, 90)), ([0.0, 0.0, 30.0], Color32::from_rgb(80, 130, 240))] {
            if let (Some((a, _)), Some((b, _))) = (v.project([0.0; 3]), v.project(ax)) { p.line_segment([a, b], Stroke::new(2.0, c)); }
        }

        // Solid: the edited part (Design) or every visible part placed (Assembly).
        let assy = self.tab == Tab::Assembly;
        let show: Vec<usize> = if assy { (0..self.doc.parts.len()).filter(|&i| !self.doc.parts[i].hidden).collect() } else { vec![self.doc.active] };
        let light = norm([0.35, -0.45, 0.85]);
        self.geo_check();
        let geo = self.geo_on();
        // While the view turns or zooms nothing is picked, so a big part is not drawn into the buffer each frame.
        let geo_pick = geo && (self.sel_drag.is_some() || self.gsel.items.iter().any(|g| !matches!(g, pick::Geo::Face(..))) || hover.is_some() && !resp.dragged() && ui.input(|i| i.smooth_scroll_delta.y) == 0.0);
        // The CPU picking buffer is only needed by tools that pick under the mouse, and only
        // has to be redrawn when the view or the model changed (not every frame).
        let need_pick = assy || geo_pick || !self.picked.is_empty() || matches!(self.tool, Tool::PickEdges(_) | Tool::PickFaces | Tool::Hole | Tool::SketchFace | Tool::Measure | Tool::Move | Tool::Mate(_));
        let zkey = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for x in [self.cam.yaw, self.cam.pitch, self.cam.dist, self.cam.target[0], self.cam.target[1], self.cam.target[2], rect.min.x, rect.min.y, rect.max.x, rect.max.y] { x.to_bits().hash(&mut h); }
            (self.cam.ortho, assy, self.section.map(|(k, o, f)| (k, o.to_bits(), f))).hash(&mut h);
            for &pi in &show {
                let mm = self.doc.part_mesh(pi);
                (pi, mm.pos.as_ptr() as usize, mm.pos.len(), mm.tris.len()).hash(&mut h);
                for r in self.doc.parts[pi].matrix() { for x in r { x.to_bits().hash(&mut h); } }
            }
            h.finish()
        };
        let cached = self.zcache.0.take().filter(|c| need_pick && c.0 == zkey).map(|c| c.1);
        let fill = need_pick && cached.is_none();
        let mut zb = cached.unwrap_or_else(|| if need_pick { ZBuf::new(rect, 2.0) } else { ZBuf::empty(rect) });
        let sec = self.section;
        let mut owner: Vec<(usize, u32, Vec<V3>)> = Vec::new();
        let mut gid = 0u32;
        let hl_part = if assy { self.move_part.or(self.mate_a.map(|x| x.0)) } else { None };
        // GPU geometry is rebuilt only when what is shown changes (not when the camera moves).
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (assy, hl_part, self.asm_sel, self.tool == Tool::Select).hash(&mut h);
            for &pi in &show {
                let (mm, ed) = (self.doc.part_mesh(pi), self.doc.part_edges(pi));
                (pi, mm.pos.as_ptr() as usize, mm.pos.len(), mm.tris.len(), ed.as_ptr() as usize, ed.len()).hash(&mut h);
                for r in self.doc.parts[pi].matrix() { for x in r { x.to_bits().hash(&mut h); } }
            }
            for q in &self.picked { for x in q { x.to_bits().hash(&mut h); } }
            self.gsel.hash_into(&mut h);
            h.finish()
        };
        let rebuild = key != self.geo.gen;
        let (mut gt, mut gl_lines) = (Vec::new(), Vec::new());
        for &pi in &show {
            let mm = self.doc.part_mesh(pi);
            let place = self.doc.parts[pi].matrix();
            let pos: Vec<V3> = if assy { mm.pos.iter().map(|q| f3(crate::asm::apply(&place, q.map(|x| x as f64)))).collect() } else { mm.pos.clone() };
            if rebuild {
                let base = if assy { PALETTE[pi % PALETTE.len()] } else { PALETTE[0] };
                let lift = if hl_part == Some(pi) || (assy && self.asm_sel == pi && self.tool == Tool::Select) { 1.18 } else { 1.0 };
                let cn = crate::gl3d::corner_normals(&pos, &mm.tris);
                let on = if assy { vec![] } else { self.gsel.faces(self.doc.face_pts.len()) };
                gt.reserve(mm.tris.len() * 27);
                for (ti, t) in mm.tris.iter().enumerate() {
                    let sel = mm.tri_face.get(ti).is_some_and(|f| on.get(*f as usize) == Some(&true));
                    let c = if sel { [255.0, 170.0, 40.0] } else { base };
                    let c = [c[0] * lift / 255.0, c[1] * lift / 255.0, c[2] * lift / 255.0].map(|x: f32| x.min(1.0));
                    for (k, &vi) in t.iter().enumerate() { let q = pos[vi as usize]; let n = cn[ti * 3 + k]; gt.extend_from_slice(&[q[0], q[1], q[2], n[0], n[1], n[2], c[0], c[1], c[2]]); }
                }
                let ed = self.doc.part_edges(pi);
                for (ei, e) in ed.iter().enumerate() {
                    let picked = !assy && self.gsel.has_edge(ei) || !assy && self.doc.edge_mids.get(ei).is_some_and(|m| self.picked.iter().any(|q| (q[0] - m[0]).abs() + (q[1] - m[1]).abs() + (q[2] - m[2]).abs() < 1e-6));
                    let col = if picked { [1.0, 0.67, 0.16] } else { [0.06, 0.07, 0.09] };
                    for w in e.windows(2) {
                        for q in [w[0], w[1]] { let q = if assy { f3(crate::asm::apply(&place, q.map(|x| x as f64))) } else { q }; gl_lines.extend_from_slice(&[q[0], q[1], q[2], col[0], col[1], col[2]]); }
                    }
                }
            }
            // CPU depth buffer: only for picking faces/parts under the mouse.
            if fill { for (ti, t) in mm.tris.iter().enumerate() {
                let [a0, b0, c0] = t.map(|i| pos[i as usize]);
                for [a, b, c] in clip_tri([a0, b0, c0], sec) {
                    if let (Some(pa), Some(pb), Some(pc)) = (v.project(a), v.project(b), v.project(c)) { zb.tri([pa, pb, pc], gid + ti as u32); }
                }
            } }
            owner.push((pi, gid, pos));
            gid += mm.tris.len() as u32;
        }
        if rebuild { self.geo = std::sync::Arc::new(crate::gl3d::Geometry { gen: key, tris: gt, lines: gl_lines }); }
        let clip = match sec { Some((k, o, flip)) => { let s = if flip { -1.0 } else { 1.0 }; let mut n = [0.0f32; 4]; n[k] = s; n[3] = s * o; n } None => [0.0, 0.0, 0.0, 1e30] };
        let (ana, ana_k) = {
            let (m, ax, k) = self.analysis;
            let mut a = [m as f32, 0.0, 0.0, 0.0];
            a[1 + ax.min(2)] = 1.0;
            (a, if m == 3 { k.max(0.01) } else { k })
        };
        let cam3 = if v.ortho > 0.0 {
            crate::gl3d::Cam3 { eye: v.eye, r: v.r, u: v.u, f: v.f, sx: v.ortho / (rect.width() / 2.0), sy: v.ortho / (rect.height() / 2.0), near: 1.0, far: self.cam.dist * 40.0 + 42000.0, clip, ortho: true, ana, ana_k }
        } else {
            crate::gl3d::Cam3 { eye: v.eye, r: v.r, u: v.u, f: v.f, sx: v.focal / (rect.width() / 2.0), sy: v.focal / (rect.height() / 2.0), near: (self.cam.dist * 0.004).max(0.01), far: self.cam.dist * 40.0 + 2000.0, clip, ortho: false, ana, ana_k }
        };
        p.add(Shape::Callback(self.r3d.callback(rect, self.geo.clone(), cam3, light)));
        if assy { self.asm_view(&p, &v, &zb, &owner, &resp, hover, rect); }

        // Edges (hidden ones removed), hover + picked highlight.
        let mut hover_edge: Option<(usize, f32)> = None;
        let edge_overlay = !assy && (!self.picked.is_empty() || matches!(self.tool, Tool::PickEdges(_)));
        for (ei, e) in self.doc.edges.iter().enumerate().filter(|_| edge_overlay) {
            let picked = self.picked.iter().any(|q| (q[0] - self.doc.edge_mids[ei][0]).abs() + (q[1] - self.doc.edge_mids[ei][1]).abs() + (q[2] - self.doc.edge_mids[ei][2]).abs() < 1e-6);
            for w in e.windows(2) {
                let Some((w0, w1)) = clip_seg(w[0], w[1], sec) else { continue };
                if let (Some((a, za)), Some((b, zb2))) = (v.project(w0), v.project(w1)) {
                    // Seen at this share of the way along? A long edge can be covered in the middle and free at its ends.
                    let seen = |t: f32| zb.visible(a + (b - a) * t, if v.ortho > 0.0 { za + (zb2 - za) * t } else { 1.0 / ((1.0 - t) / za + t / zb2) });
                    if picked && [0.5, 0.05, 0.25, 0.75, 0.95].into_iter().any(seen) { p.line_segment([a, b], Stroke::new(2.5, Color32::from_rgb(255, 170, 40))); }
                    if let (Tool::PickEdges(_), Some(h)) = (self.tool, hover) {
                        let ab = b - a;
                        let t = ((h - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
                        let dd = (a + ab * t - h).length();
                        if dd < 8.0 * self.reach && hover_edge.is_none_or(|x| dd < x.1) && seen(t) { hover_edge = Some((ei, dd)); }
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

        // Faces, edges and vertices of the part with the plain Select tool.
        if geo {
            let hot = hover.filter(|_| geo_pick && !resp.dragged() && self.sel_drag.is_none()).and_then(|h| self.geo_under(&v, &zb, h));
            self.geo_draw(&p, &v, &zb, hot);
            if resp.clicked() { let m = ui.input(|i| i.modifiers); self.geo_click(hot, m.shift || m.command); }
        }
        let m = &self.doc.mesh;

        // A selection drag: draw it, and on release take what it holds.
        if let Some((mode, path)) = self.sel_drag.clone() {
            let fill = Color32::from_rgba_unmultiplied(90, 170, 255, 30);
            let st = Stroke::new(1.5, Color32::from_rgb(90, 170, 255));
            let (a, b) = (path[0], *path.last().unwrap_or(&path[0]));
            match mode {
                0 | 3 => { p.rect(Rect::from_two_pos(a, b), 0.0, fill, st, egui::StrokeKind::Inside); }
                1 => { let mut q = path.clone(); q.push(a); p.add(Shape::line(q, st)); }
                _ => { p.add(Shape::line(path.clone(), Stroke::new(18.0, fill))); }
            }
            if !resp.dragged() {
                self.sel_drag = None;
                let r = Rect::from_two_pos(a, b);
                let in_poly = |q: Pos2| { let mut c = false; let n = path.len(); for i in 0..n { let (u, w) = (path[i], path[(i + 1) % n]); if (u.y > q.y) != (w.y > q.y) && q.x < (w.x - u.x) * (q.y - u.y) / (w.y - u.y) + u.x { c = !c; } } c };
                let near = |q: Pos2| path.windows(2).any(|w| { let ab = w[1] - w[0]; let t = ((q - w[0]).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0); (w[0] + ab * t - q).length() < 10.0 }) || path.len() == 1 && path[0].distance(q) < 10.0;
                let inside = |q: Pos2| match mode { 0 | 3 => r.contains(q), 1 => in_poly(q), _ => near(q) };
                // Window and freeform take what lies wholly inside; paint takes what the stroke touches.
                let takes = |pts: &[Pos2]| !pts.is_empty() && if mode == 2 { pts.iter().any(|q| inside(*q)) } else { pts.iter().all(|q| inside(*q)) };
                match self.tool {
                    Tool::Select => { let got = self.geo_window(&v, &zb, mode, &path, &takes); self.gsel.extend(got); }
                    Tool::PickEdges(_) => {
                        for (ei, e) in self.doc.edges.iter().enumerate() {
                            let pr: Vec<(Pos2, f32)> = e.iter().filter_map(|q| v.project(*q)).collect();
                            if pr.len() != e.len() || pr.is_empty() { continue; }
                            let Some(mid) = v.project(f3(self.doc.edge_mids[ei])) else { continue };
                            if !zb.visible(mid.0, mid.1) { continue; }
                            let pts: Vec<Pos2> = if mode == 2 { pr.windows(2).flat_map(|w| { let n = ((w[1].0 - w[0].0).length() / 5.0).ceil().max(1.0) as usize; (0..=n).map(move |k| w[0].0 + (w[1].0 - w[0].0) * (k as f32 / n as f32)) }).collect() } else { pr.iter().map(|x| x.0).collect() };
                            let m = self.doc.edge_mids[ei];
                            if takes(&pts) && !self.picked.contains(&m) { self.picked.push(m); }
                        }
                    }
                    Tool::PickFaces => {
                        let nf = self.doc.face_pts.len();
                        let mut pts: Vec<Vec<Pos2>> = vec![vec![]; nf];
                        for (ti, t) in m.tris.iter().enumerate() {
                            let f = m.tri_face.get(ti).copied().unwrap_or(u32::MAX) as usize;
                            if f >= nf { continue; }
                            for &vi in t { if let Some((q, _)) = v.project(m.pos[vi as usize]) { pts[f].push(q); } }
                        }
                        let mut under = vec![false; nf];
                        if mode == 2 { for w in path.windows(2).chain(std::iter::once([path[0], path[0]].as_slice())) { let n = ((w[1] - w[0]).length() / 3.0).ceil().max(1.0) as usize; for k in 0..=n { if let Some(ti) = zb.at(w[0] + (w[1] - w[0]) * (k as f32 / n as f32)).map(|k| zb.id[k]).filter(|&id| id != u32::MAX).map(|x| x as usize) { if let Some(&f) = m.tri_face.get(ti) { if (f as usize) < nf { under[f as usize] = true; } } } } } }
                        for (f, fp) in self.doc.face_pts.iter().enumerate() {
                            if mode == 2 { if under[f] && !self.picked.contains(fp) { self.picked.push(*fp); } continue; }
                            let Some((q, z)) = v.project(f3(*fp)) else { continue };
                            if !zb.visible(q, z) { continue; }
                            if takes(&pts[f]) && !self.picked.contains(fp) { self.picked.push(*fp); }
                        }
                    }
                    _ => {
                        // A plain drag starts a new selection; with Shift, Alt or Ctrl it adds.
                        if mode == 3 { self.sel.clear(); }
                        let pl = self.sk_pl();
                        let pr = |q: [f64; 2]| v.project(to3(&pl, q)).map(|x| x.0);
                        let mut add: Vec<Ent> = vec![];
                        for (si, sh) in self.sk_shapes.iter().enumerate() {
                            for (k, q) in sk::ref_points(sh).iter().enumerate() {
                                if let Some(sp) = self.spos(&v, *q) { if inside(sp) { add.push(Ent::P([si, k])); } }
                            }
                            for j in 0..sk::ref_lines(sh).len() {
                                let s: Vec<Pos2> = self.side_samples([si, j]).into_iter().filter_map(pr).collect();
                                // A straight side is two points: paint needs the points between them too.
                                let s: Vec<Pos2> = if mode == 2 && s.len() > 1 { s.windows(2).flat_map(|w| { let n = ((w[1] - w[0]).length() / 5.0).ceil().max(1.0) as usize; (0..=n).map(move |k| w[0] + (w[1] - w[0]) * (k as f32 / n as f32)) }).collect() } else { s };
                                if takes(&s) { add.push(Ent::L([si, j])); }
                            }
                            if matches!(sh, Shape2::Circle { .. } | Shape2::Polygon { .. }) {
                                let (c, rr) = (sk::ref_points(sh)[0], self.radius(si));
                                let ring: Vec<Pos2> = (0..32).filter_map(|k| { let a = std::f64::consts::TAU * k as f64 / 32.0; pr([c[0] + rr * a.cos(), c[1] + rr * a.sin()]) }).collect();
                                if takes(&ring) { add.push(Ent::C(si)); }
                            }
                        }
                        for e in add { if !self.sel.contains(&e) { self.sel.push(e); } }
                    }
                }
            }
        }

        // Face picking (shell, hole).
        if matches!(self.tool, Tool::PickFaces | Tool::Hole | Tool::SketchFace) {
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
                            if self.tool == Tool::SketchFace {
                                let [a, b, c] = m.tris[ti].map(|i| m.pos[i as usize]);
                                let n = norm(cross(sub(b, a), sub(c, a)));
                                self.sketch_on(a, n);
                            } else if self.tool == Tool::PickFaces {
                                let [a, b, c] = m.tris[ti].map(|i| m.pos[i as usize]);
                                let n = norm(cross(sub(b, a), sub(c, a)));
                                let d = v.ray(h); let eye = v.org(h);
                                let s = dot(sub(a, eye), n) / dot(d, n);
                                let _ = face;
                                self.picked.push([(eye[0] + d[0] * s) as f64, (eye[1] + d[1] * s) as f64, (eye[2] + d[2] * s) as f64].map(|x| (x * 1e3).round() / 1e3));
                            } else {
                                // Hole: hit point on the face, drilled against the face normal's main axis.
                                let t = m.tris[ti];
                                let [a, b, c] = t.map(|i| m.pos[i as usize]);
                                let n = norm(cross(sub(b, a), sub(c, a)));
                                let d = v.ray(h); let eye = v.org(h);
                                let t = dot(sub(a, eye), n) / dot(d, n);
                                let hit = [(eye[0] + d[0] * t) as f64, (eye[1] + d[1] * t) as f64, (eye[2] + d[2] * t) as f64];
                                let ax = if n[0].abs() > n[1].abs() && n[0].abs() > n[2].abs() { Axis::X } else if n[1].abs() > n[2].abs() { Axis::Y } else { Axis::Z };
                                let sgn = match ax { Axis::X => n[0], Axis::Y => n[1], Axis::Z => n[2] };
                                let hit = hit.map(|x| (x * 10.0).round() / 10.0);
                                // Drilled into the part from the clicked face, as deep as the part goes that way.
                                let k = match ax { Axis::X => 0, Axis::Y => 1, Axis::Z => 2 };
                                let reach = if sgn > 0.0 { hit[k] - self.doc.bbox[0][k] } else { self.doc.bbox[1][k] - hit[k] };
                                let depth = ((reach * 10.0).ceil() / 10.0).max(1.0);
                                let d = head_base(&self.hole_thread, self.hole_d);
                                let kind = sized_head(&self.hole_kind, d);
                                // A face pointing -X/-Y/-Z: the hole's direction points that way out of the part.
                                let dir = (sgn < 0.0).then(|| { let mut v = [0.0; 3]; v[k] = -1.0; v });
                                self.add(Feature::Hole { at: hit, axis: ax, diameter: self.hole_d, depth, kind, thread: self.hole_thread.clone(), dir });
                                self.tool = Tool::Select;
                            }
                        }
                    }
                }
            }
            for c in &self.picked { if let Some((q, _)) = v.project(f3(*c)) { p.circle_filled(q, 5.0, Color32::from_rgb(255, 170, 40)); } }
        }

        // Measure: points snap to corners within 10 px.
        if self.tool == Tool::Measure {
            let m = &self.doc.mesh;
            if let Some(h) = hover {
                if let Some(ti) = zb.at(h).map(|k| zb.id[k]).filter(|&id| id != u32::MAX).map(|x| x as usize) {
                    let t = m.tris[ti];
                    let [a, b, c] = t.map(|i| m.pos[i as usize]);
                    let n = norm(cross(sub(b, a), sub(c, a)));
                    let d = v.ray(h); let eye = v.org(h);
                    let s = dot(sub(a, eye), n) / dot(d, n);
                    let mut hit = [eye[0] + d[0] * s, eye[1] + d[1] * s, eye[2] + d[2] * s];
                    // Snap: a corner (an end of a model edge) within 12 px, else a point on an edge within 6 px.
                    let mut corner: Option<(V3, f32)> = None;
                    let mut on_edge: Option<(V3, f32)> = None;
                    for e in &self.doc.edges {
                        for (k, w) in e.windows(2).enumerate() {
                            let (Some((pa, za)), Some((pb, zb2))) = (v.project(w[0]), v.project(w[1])) else { continue };
                            // The ends of an edge are the corners.
                            for (q, sp, z, end) in [(w[0], pa, za, k == 0), (w[1], pb, zb2, k + 2 == e.len())] {
                                let d = (sp - h).length();
                                if end && d < 12.0 * self.reach && zb.visible(sp, z) && corner.is_none_or(|c| d < c.1) { corner = Some((q, d)); }
                            }
                            let ab = pb - pa;
                            let t = ((h - pa).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
                            let d = (pa + ab * t - h).length();
                            if d < 6.0 * self.reach && on_edge.is_none_or(|c| d < c.1) {
                                let q = [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t, w[0][2] + (w[1][2] - w[0][2]) * t];
                                if zb.visible(pa + ab * t, za + (zb2 - za) * t) { on_edge = Some((q, d)); }
                            }
                        }
                    }
                    for q in [a, b, c] { if v.project(q).is_some_and(|(sp, _)| (sp - h).length() < 10.0) { hit = q; } }
                    if let Some((q, _)) = corner.or(on_edge) { hit = q; }
                    let face = m.tri_face.get(ti).copied();
                    let area: f32 = m.tris.iter().zip(&m.tri_face).filter(|(_, f)| Some(**f) == face).map(|(t, _)| { let [a, b, c] = t.map(|i| m.pos[i as usize]); let x = cross(sub(b, a), sub(c, a)); dot(x, x).sqrt() / 2.0 }).sum();
                    if let Some((q, _)) = v.project(hit) {
                        p.circle_stroke(q, 5.0, Stroke::new(2.0, Color32::from_rgb(120, 230, 255)));
                        let g = p.layout_no_wrap(format!("face area {area:.2} mm²"), egui::FontId::proportional(13.0), Color32::from_rgb(120, 230, 255));
                        let at = Rect::from_min_size(q + Vec2::new(12.0, 12.0), g.size());
                        // Beside the pointer, but never past the edge of the view.
                        let at = Pos2::new(at.min.x.min(rect.right() - 4.0 - at.width()), if at.max.y > rect.bottom() - 4.0 { q.y - 12.0 - at.height() } else { at.min.y });
                        p.galley(at, g, Color32::WHITE);
                    }
                    if resp.clicked() { if self.meas.len() >= 2 { self.meas.clear(); } self.meas.push(hit.map(|x| x as f64)); }
                }
            }
            let pts: Vec<Pos2> = self.meas.iter().filter_map(|q| v.project(f3(*q)).map(|x| x.0)).collect();
            for q in &pts { p.circle_filled(*q, 5.0, Color32::from_rgb(120, 230, 255)); }
            if let ([a, b], [pa, pb]) = (&self.meas[..], &pts[..]) {
                p.line_segment([*pa, *pb], Stroke::new(2.0, Color32::from_rgb(120, 230, 255)));
                let dd = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let l = (dd[0] * dd[0] + dd[1] * dd[1] + dd[2] * dd[2]).sqrt();
                let g = p.layout_no_wrap(format!("{l:.3} mm  (dx {:.2}, dy {:.2}, dz {:.2})", dd[0], dd[1], dd[2]), egui::FontId::proportional(if self.phone { 13.5 } else { 15.0 }), Color32::WHITE);
                // Above the middle of the line, and never past the edge of the view.
                let at = *pa + (*pb - *pa) * 0.5 - Vec2::new(g.size().x / 2.0, 16.0 + g.size().y);
                let x = at.x.min(rect.max.x - g.size().x - 6.0).max(rect.min.x + 6.0);
                p.galley(Pos2::new(x, at.y), g, Color32::WHITE);
            }
        }

        // Sketching.
        if self.sketching() {
            let skpl = self.sk_pl();
            let at = |s: Pos2| v.on_plane(s, &skpl).map(snap);
            // The Line tool lands level or upright with the last point when it is within a few pixels of it.
            let last = if self.tool == Tool::Line && !self.arc_mode { self.poly_pts.last().copied() } else { None };
            let mm = 9.0 * self.cam.dist as f64 / v.focal as f64;
            let at = |s: Pos2| at(s).map(|mut q| { if let (Some(l), Some(r)) = (last, v.on_plane(s, &skpl)) {
                let d = [(r[0] - l[0]).abs(), (r[1] - l[1]).abs()];
                if d[1] < mm && d[0] > 3.0 * mm { q[1] = l[1]; } else if d[0] < mm && d[1] > 3.0 * mm { q[0] = l[0]; }
            } q });
            let draw_tool = matches!(self.tool, Tool::Rect | Tool::Circle | Tool::Polygon | Tool::Slot);
            // The shape starts where the button went down, not where egui noticed the drag (a quick drag moves first).
            let press = ui.input(|i| i.pointer.press_origin());
            if draw_tool && resp.drag_started_by(egui::PointerButton::Primary) { self.click_a = None; if let Some(a) = press.or(resp.interact_pointer_pos()).and_then(at) { self.drag = Some((a, a)); } }
            if draw_tool && resp.dragged_by(egui::PointerButton::Primary) { if let (Some(d), Some(b)) = (self.drag.as_mut(), resp.interact_pointer_pos().and_then(at)) { d.1 = b; } }
            // Or click, then click again: first corner (or centre / first end), then the other.
            if draw_tool && resp.clicked() {
                if let Some(q) = resp.interact_pointer_pos().and_then(at) {
                    match self.click_a.take() { Some(a) if a != q => { self.drag = Some((a, q)); self.drag_done = true; } _ => self.click_a = Some(q) }
                }
            }
            if !draw_tool { self.click_a = None; }
            if let (Some(a), Some(h), None) = (self.click_a, hover.and_then(at), self.drag) { self.click_preview = Some((a, h)); } else { self.click_preview = None; }
            // Line tool: click points, click the first one again to close.
            if matches!(self.tool, Tool::Line | Tool::Spline) && resp.clicked() {
                if let Some(q) = resp.interact_pointer_pos().and_then(at) {
                    let first = self.poly_pts.first().and_then(|f| v.project(to3(&self.sk_pl(), *f))).map(|x| x.0);
                    let close = self.poly_pts.len() >= 3 && first.zip(resp.interact_pointer_pos()).is_some_and(|(f, h)| (f - h).length() < 10.0 * self.reach);
                    if close {
                        self.take_poly(true);
                    } else if self.poly_pts.last() != Some(&q) {
                        let n = self.poly_pts.len();
                        if n >= 1 {
                            let k = if !self.arc_mode || self.tool == Tool::Spline { 0.0 } else if n >= 2 {
                                geom2::tangent_bulge(geom2::Seg { a: self.poly_pts[n - 2], b: self.poly_pts[n - 1], k: self.poly_bulge[n - 2] }.tangents().1, self.poly_pts[n - 1], q)
                            } else { (std::f64::consts::PI / 8.0).tan() };
                            self.poly_bulge.push(k);
                        }
                        self.poly_pts.push(q);
                    }
                }
            }
            // Constrain tool: click to select, drag points (the solver keeps every constraint).
            if self.tool == Tool::SkSelect {
                let label = hover.and_then(|h| self.dim_boxes.iter().rev().find(|b| b.1.contains(h)).map(|b| b.0));
                let hit = if label.is_some() { None } else { hover.and_then(|h| self.sk_pick(&v, h)) };
                if label.is_some() { ui.ctx().set_cursor_icon(egui::CursorIcon::Text); }
                if label.is_some() && resp.double_clicked() { self.focus_con = label.map(|i| (i, 4)); }
                else if resp.clicked() && label.is_none() {
                    match hit {
                        Some(e) => { if let Some(k) = self.sel.iter().position(|x| *x == e) { self.sel.remove(k); } else { self.sel.push(e); } }
                        None => self.sel.clear(),
                    }
                }
                if resp.drag_started_by(egui::PointerButton::Primary) && self.sel_drag.is_none() {
                    if let Some(Ent::P(dp)) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()).and_then(|h| self.sk_pick(&v, h)) { self.drag_pt = Some(dp); }
                }
                if let (Some(dp), true) = (self.drag_pt, resp.dragged_by(egui::PointerButton::Primary)) {
                    if let Some(h) = resp.interact_pointer_pos() { if let Some(q) = v.on_plane(h, &self.sk_pl()) {
                        let q = self.snap_drag(&v, h, q, &p);
                        let mut sh = self.sk_shapes.clone();
                        let mut cons = self.sk_cons.clone();
                        cons.push(Con::Fix { p: dp, at: q });
                        if sk::solve(&mut sh, &cons).is_ok_and(|s| s.ok) { self.sk_shapes = sh; }
                    } }
                }
                if resp.drag_stopped() && self.drag_pt.take().is_some() { self.sk_solve(); }
                if let Some(e) = hit { self.draw_ent(&p, &v, e, Color32::from_rgb(255, 220, 120)); }
                for e in self.sel.clone() { self.draw_ent(&p, &v, e, Color32::from_rgb(90, 220, 255)); }
            }
            if !self.poly_pts.is_empty() {
                let n = self.poly_pts.len();
                let mut segs: Vec<geom2::Seg> = (0..n - 1).map(|j| geom2::Seg { a: self.poly_pts[j], b: self.poly_pts[j + 1], k: self.poly_bulge[j] }).collect();
                if let Some(h) = hover.and_then(at) {
                    let k = if self.arc_mode && n >= 2 { geom2::tangent_bulge(segs[n - 2].tangents().1, self.poly_pts[n - 1], h) } else if self.arc_mode { (std::f64::consts::PI / 8.0).tan() } else { 0.0 };
                    segs.push(geom2::Seg { a: self.poly_pts[n - 1], b: h, k });
                }
                let path = if self.tool == Tool::Spline { let mut q = self.poly_pts.clone(); if let Some(h) = hover.and_then(at) { q.push(h); } geom2::spline_points(&q, false) } else { geom2::sample_path(&segs) };
                let pts: Vec<Pos2> = path.iter().filter_map(|q| self.spos(&v, *q)).collect();
                for q in self.poly_pts.iter().filter_map(|q| self.spos(&v, *q)) { p.rect_filled(Rect::from_center_size(q, Vec2::splat(6.0)), 0.0, Color32::WHITE); }
                p.add(Shape::line(pts, Stroke::new(2.0, Color32::from_rgb(255, 190, 60))));
            }
            // Trim: highlight the piece under the pointer, click to delete it.
            if self.tool == Tool::Trim {
                let tol = 8.0 * self.reach as f64 * self.cam.dist as f64 / v.focal as f64;
                if let Some(h) = hover.and_then(|h| v.on_plane(h, &skpl)) {
                    let all: Vec<usize> = (0..self.sk_shapes.len()).collect();
                    let pcs = geom2::pieces(&self.sk_shapes, &all);
                    if let Some((_, g)) = pcs.iter().map(|(_, g)| (geom2::dist(g, h), g)).filter(|x| x.0 < tol).min_by(|a, b| a.0.total_cmp(&b.0)) {
                        let pts: Vec<Pos2> = g.samples(24).iter().filter_map(|q| self.spos(&v, *q)).collect();
                        p.add(Shape::line(pts, Stroke::new(4.0, Color32::from_rgb(240, 80, 70))));
                    }
                    if resp.clicked() { self.trim_at(h, tol); }
                }
            }
            if resp.drag_stopped() || std::mem::take(&mut self.drag_done) {
                if let Some((a, b)) = self.drag.take() {
                    let r = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
                    let s = match self.tool {
                        // A rectangle is a closed line with its sides held horizontal/vertical, so it stays constrainable.
                        Tool::Rect => Shape2::Poly { pts: vec![a, [b[0], a[1]], b, [a[0], b[1]]], bulge: vec![0.0; 4], closed: true },
                        Tool::Circle => Shape2::Circle { cx: a[0], cy: a[1], r },
                        Tool::Polygon => Shape2::Polygon { cx: a[0], cy: a[1], r, n: self.poly_n },
                        _ => Shape2::Slot { x0: a[0], y0: a[1], x1: b[0], y1: b[1], r: 5.0 },
                    };
                    let big = if self.tool == Tool::Rect { (b[0] - a[0]).abs() > 0.5 && (b[1] - a[1]).abs() > 0.5 } else { r > 0.5 };
                    if big {
                        let k = self.sk_shapes.len();
                        let rect = self.tool == Tool::Rect;
                        self.sk_shapes.push(s);
                        if rect {
                            let mut cons = self.sk_cons.clone();
                            cons.extend([Con::Horizontal { l: [k, 0] }, Con::Vertical { l: [k, 1] }, Con::Horizontal { l: [k, 2] }, Con::Vertical { l: [k, 3] }]);
                            self.try_cons(cons, "Rectangle");
                        } else {
                            self.sk_solve();
                        }
                    }
                }
            }
            if let Some(h) = hover.and_then(at) { if let Some((q, _)) = v.project(to3(&self.sk_pl(), h)) { p.circle_stroke(q, 4.0, Stroke::new(1.5, Color32::WHITE)); 
                // On the front and side planes the readout gives the real X / Y / Z, so up counts up.
                let w = to3(&self.sk_pl(), h).map(|x| x.round() + 0.0);
                let t = match (self.sk_frame.is_some(), self.sk_plane) { (false, PlaneSel::XZ) => format!("x {:.0}, z {:.0}", w[0], w[2]), (false, PlaneSel::YZ) => format!("y {:.0}, z {:.0}", w[1], w[2]), _ => format!("{:.0}, {:.0}", h[0] + 0.0, h[1] + 0.0) };
                plate_text(&p, q + Vec2::new(12.0, 10.0), egui::Align2::LEFT_TOP, t, egui::FontId::proportional(12.0), Color32::from_gray(225)); } }
        }
        let sk_col = match self.sk_info { Some(s) if s.ok && s.dof == 0 => Color32::from_rgb(110, 220, 120), _ => Color32::from_rgb(255, 190, 60) };
        let skpl = self.sk_pl();
        let mut draw_shapes: Vec<(crate::model::Plane3, Shape2, Color32)> = self.sk_shapes.iter().enumerate().map(|(k, s)| (skpl, s.clone(), if self.sk_constr.contains(&k) { Color32::from_rgb(130, 140, 160) } else { sk_col })).collect();
        self.dim_boxes = if self.sketching() { self.draw_glyphs(&p, &v) } else { Vec::new() };
        if let Some((a, b)) = self.drag.or(self.click_preview) {
            let r = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            let s = match self.tool { Tool::Rect => Shape2::Rect { x0: a[0], y0: a[1], x1: b[0], y1: b[1] }, Tool::Circle => Shape2::Circle { cx: a[0], cy: a[1], r }, Tool::Polygon => Shape2::Polygon { cx: a[0], cy: a[1], r, n: self.poly_n }, _ => Shape2::Slot { x0: a[0], y0: a[1], x1: b[0], y1: b[1], r: 5.0 } };
            let label = match &s { Shape2::Rect { .. } => format!("{:.0} × {:.0} mm", (b[0] - a[0]).abs(), (b[1] - a[1]).abs()), _ => format!("{r:.1} mm") };
            if let Some((q, _)) = v.project(to3(&self.sk_pl(), b)) { p.text(q + Vec2::new(10.0, -10.0), egui::Align2::LEFT_BOTTOM, label, egui::FontId::proportional(14.0), Color32::WHITE); }
            draw_shapes.push((skpl, s, Color32::WHITE));
        }
        if let Some(i) = self.selected.filter(|i| self.editing != Some(*i)) { if let Some(Feature::Sketch { plane, offset, shapes, frame, construction, .. }) = self.doc.items.get(i).map(|it| &it.f) { let pl = crate::model::sketch_plane(*plane, *offset, frame.as_ref()); for (k, s) in shapes.iter().enumerate() { draw_shapes.push((pl, s.clone(), if construction.contains(&k) { Color32::from_rgb(110, 130, 150) } else { Color32::from_rgb(90, 200, 255) })); } } }
        if let Some(Feature::Sweep { path, .. }) = self.selected.and_then(|i| self.doc.items.get(i)).map(|it| &it.f) {
            let pts: Vec<Pos2> = path.iter().filter_map(|q| v.project(f3(*q)).map(|x| x.0)).collect();
            for q in &pts { p.circle_filled(*q, 4.0, Color32::from_rgb(230, 90, 230)); }
            p.add(Shape::line(pts, Stroke::new(2.0, Color32::from_rgb(230, 90, 230))));
        }
        for (pl, s, c) in draw_shapes {
            let pts: Vec<Pos2> = s.points().iter().filter_map(|q| v.project(to3(&pl, *q)).map(|x| x.0)).collect();
            p.add(Shape::line(pts, Stroke::new(2.0, c)));
        }

        // View cube-ish buttons and hint.
        if !self.phone {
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
        if self.geo_on() {
            let mut x = 10.0;
            for (f, n, h) in pick::Filter::EACH {
                let w = if n == "All" { 40.0 } else { 62.0 };
                if ui.put(Rect::from_min_size(rect.left_top() + Vec2::new(x, 10.0), Vec2::new(w, 22.0)), egui::Button::new(n).small().selected(self.gsel.filter == f)).on_hover_text(h).clicked() { self.gsel.filter = f; }
                x += w + 4.0;
            }
        }
        let o = self.cam.ortho;
        if ui.put(Rect::from_min_size(rect.right_top() + Vec2::new(-120.0, 88.0), Vec2::new(112.0, 22.0)), egui::Button::new(if o { "▣ Orthographic" } else { "◩ Perspective" }).small().selected(o)).on_hover_text("Switch between perspective and orthographic (true-scale) view (5)").clicked() { self.cam.ortho = !o; self.persp_back = false; }
        }
        #[cfg(target_arch = "wasm32")]
        if self.phone {
            if self.beginner {
                let hint = self.geo_line().unwrap_or_else(|| self.phone_hint().into());
                let g = p.layout(hint, egui::FontId::proportional(13.5), Color32::from_gray(190), (rect.width() - 24.0).max(80.0));
                p.galley(rect.left_top() + Vec2::new(12.0, 8.0), g, Color32::from_gray(190));
            }
            self.phone_actions(&ui.ctx().clone(), rect);
        }
        if self.beginner && !self.phone {
            let hint = match self.tool {
                Tool::Select => if self.geo_on() { if self.blender_nav { "Click a face, edge or vertex to select it (Shift adds, Shift+drag: window) · Left or middle drag: orbit · Shift+middle drag: pan · Scroll: zoom" } else { "Click a face, edge or vertex to select it (Shift adds, Shift+drag: window) · Left-drag: orbit · Middle-drag: pan · Scroll: zoom" } } else if self.blender_nav { "Left or middle drag: orbit · Shift+middle drag: pan · Scroll: zoom · Double-click: fit" } else { "Left-drag: orbit · Middle-drag: pan · Scroll: zoom · Double-click: fit" },
                Tool::Rect | Tool::Circle | Tool::Polygon | Tool::Slot => "Drag on the grid to draw (snaps to 1 mm). Shapes inside shapes become holes. Then Finish or Extrude.",
                Tool::Line => "Click points (1 mm snap); click the first point to close, Enter to leave it open. A: tangent arcs on/off. Backspace: undo point.",
                Tool::Spline => "Click points for a smooth curve; click the first point to close it, Enter to leave it open. Backspace: undo point.",
                Tool::Trim => "Click a piece of curve between crossings to delete it. Draw overlapping shapes, then trim them into one outline.",
                Tool::SkSelect => "Click points, lines, circles, the origin or an axis to select (Esc clears), then a constraint on the right. Drag points (they snap). Green = done.",
                Tool::PickEdges(_) => "Click edges to round/bevel them, then Apply or Enter (none picked = all edges). Drag to orbit.",
                Tool::PickFaces => match self.face_op {
                    1 => "Click faces to move in or out, then Apply or Enter. Drag to orbit.",
                    2 => "Click side faces to tilt for the mould, then Apply or Enter. Drag to orbit.",
                    3 => "Click faces to delete (the part heals over them), then Apply or Enter. Drag to orbit.",
                    _ => "Click faces to leave open, then Apply or Enter. Drag to orbit.",
                },
                Tool::SketchFace => "Click a flat face: the sketch plane moves onto it. Drag to orbit.",
                Tool::Hole => "Click a face to drill a hole into the part from it. Drag to orbit.",
                Tool::Mate(_) if self.mate_a.is_some() => "Now click the matching face on another part. Click empty space to cancel.",
                Tool::Mate(2) => "Click a round face (pin, shaft or hole) on one part.",
                Tool::Mate(_) => "Click a flat face on one part.",
                Tool::Measure => "Click two points on the part (they snap to corners) to measure; hover a face to see its area. Esc to stop.",
                Tool::Move => "Drag a part to move it; mates keep it on its axis/face. Drag empty space to orbit.",
            };
            let g = p.layout(hint.to_string(), egui::FontId::proportional(14.0), Color32::from_gray(190), (rect.width() - 24.0).max(80.0));
            p.galley(rect.left_bottom() + Vec2::new(12.0, -10.0 - g.size().y), g, Color32::from_gray(190));
        }
        if need_pick { self.zcache.0 = Some((zkey, zb)); }
        if let Some((b, t, _)) = self.live_arrow_px(&View::new(&self.cam, rect, href)) {
            let c = Color32::from_rgb(255, 159, 67);
            let hot = self.live.as_ref().is_some_and(|l| l.drag.is_some()) || resp.hover_pos().is_some_and(|h| { let ab = t - b; let k = ((h - b).dot(ab) / ab.length_sq()).clamp(0.0, 1.0); (b + ab * k - h).length() < 14.0 });
            let w = if hot { 4.0 } else { 2.5 };
            let d = (t - b).normalized();
            let side = Vec2::new(-d.y, d.x) * 8.0;
            p.line_segment([b, t - d * 12.0], Stroke::new(w, c));
            p.add(Shape::convex_polygon(vec![t, t - d * 16.0 + side, t - d * 16.0 - side], c, Stroke::NONE));
            p.circle_filled(b, 4.0, c);
            if hot { ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical); }
        }
        self.live_panel(&ui.ctx().clone(), rect);
    }
}

impl App {
    fn remember(&mut self, p: &str) {
        if p.ends_with("autosave.restore.cuba") { return; }
        let abs = crate::plat::fs::canonicalize(p).map(|x| x.to_string_lossy().trim_start_matches(r"\\?\").to_string()).unwrap_or(p.to_string());
        self.recent.retain(|r| if cfg!(windows) { !r.eq_ignore_ascii_case(&abs) } else { *r != abs });
        self.recent.insert(0, abs);
        self.recent.truncate(8);
        if let Some(f) = recent_path() { if let Some(d) = f.parent() { let _ = crate::plat::fs::create_dir_all(d); } let _ = crate::plat::fs::write(f, self.recent.join("\n")); }
    }

    fn view(&mut self, yaw: f32, pitch: f32) { self.cam.yaw = yaw; self.cam.pitch = pitch; self.fit(); }

    fn act(&mut self, name: &str, ctx: &egui::Context) {
        use std::f32::consts::FRAC_PI_2;
        let sk = |me: &mut App, t: Tool| { if me.rib != Rib::Sketch { me.set_rib(Rib::Sketch); } me.sk_tool(t); };
        match name {
            "New design" => self.request(Pending::New, ctx),
            "Open…" => { self.pick(Pick::Open, ctx); }
            "Save" => self.save(false, None, ctx), "Save as…" => self.save(true, None, ctx),
            "Undo" => self.exec(Command::Undo), "Redo" => self.exec(Command::Redo),
            "Line" => sk(self, Tool::Line), "Rectangle" => sk(self, Tool::Rect), "Circle" => sk(self, Tool::Circle), "Polygon" => sk(self, Tool::Polygon),
            "Slot" => sk(self, Tool::Slot), "Spline" => sk(self, Tool::Spline), "Trim" => sk(self, Tool::Trim), "Constrain" => { sk(self, Tool::SkSelect); self.sk_solve(); }
            "Sketch on face" => sk(self, Tool::SketchFace),
            "Finish sketch" => { self.finish_sketch(); self.tool = Tool::Select; }
            "Extrude" => self.extrude(),
            "Revolve" => self.revolve(),
            "Box" => self.add(Feature::Box { corner: [0.0; 3], size: [40.0, 30.0, 20.0], rot: [0.0; 3], op: Op::Join }),
            "Cylinder" => self.add(Feature::Cylinder { base: [0.0; 3], axis: Axis::Z, dir: None, radius: 10.0, height: 30.0, op: Op::Join }),
            "Hole" => { self.set_rib(Rib::Solid); self.tool = Tool::Hole; }
            "Fillet" => { self.set_rib(Rib::Modify); self.start_pick(Tool::PickEdges(true), 0); }
            "Chamfer" => { self.set_rib(Rib::Modify); self.start_pick(Tool::PickEdges(false), 0); }
            "Push/pull" => { self.set_rib(Rib::Modify); self.start_pick(Tool::PickFaces, 1); }
            "Select all kinds" | "Select faces" | "Select edges" | "Select vertices" => {
                if self.tab != Tab::Design || self.sketching() { self.set_rib(Rib::Modify); }
                self.tool = Tool::Select; self.picked.clear();
                self.gsel.filter = match name { "Select faces" => pick::Filter::Faces, "Select edges" => pick::Filter::Edges, "Select vertices" => pick::Filter::Vertices, _ => pick::Filter::All };
            }
            "Measure" => { self.set_rib(Rib::Inspect); self.tool = Tool::Measure; self.meas.clear(); }
            "Mass properties" => self.show_mass = true,
            "Shell" => { self.set_rib(Rib::Modify); self.start_pick(Tool::PickFaces, 0); }
            "Draft" => { self.set_rib(Rib::Modify); self.start_pick(Tool::PickFaces, 2); }
            "Delete face" => { self.set_rib(Rib::Modify); self.start_pick(Tool::PickFaces, 3); }
            "Sweep" | "Loft" | "Coil" | "Sheet metal" => { self.set_rib(Rib::Solid); self.press = Some(name.to_string()); }
            "Split" | "Linear pattern" | "Circular pattern" | "Mirror" => { self.set_rib(Rib::Modify); self.press = Some(name.to_string()); }
            "Section" => { self.set_rib(Rib::Inspect); self.press = Some(name.to_string()); }
            "Interference check" => self.interference(),
            "Interference" => { self.set_rib(Rib::Assemble); self.press = Some(name.to_string()); }
            "Import STEP / IGES" => self.pick(Pick::Import, ctx),
            "View back" => self.view(FRAC_PI_2, 0.0), "View left" => self.view(std::f32::consts::PI, 0.0), "View bottom" => self.view(-FRAC_PI_2, -1.5499),
            "Move" => { if self.tab == Tab::Assembly { self.tool = Tool::Move; } else if !self.doc.mesh.tris.is_empty() { self.finish_sketch(); self.set_rib(Rib::Modify); self.tool = Tool::Select; self.add(Feature::Move { at: [0.0; 3], rot: [0.0; 3] }); } else { self.error = "Move: make a solid first".into(); } }
            "Delete step" => { if let Some(i) = self.selected.filter(|&i| i < self.doc.items.len()) { self.live = None; self.exec(Command::Delete { index: i }); if self.error.is_empty() { self.selected = None; } } }
            "Keyboard shortcuts" => self.show_keys = !self.show_keys,
            "Joint" => { self.tab = Tab::Assembly; self.set_rib(Rib::Assemble); self.tool = Tool::Mate(0); self.mate_a = None; }
            "Offset" => {
                let v: Vec<usize> = { let mut v: Vec<usize> = self.sel.iter().filter_map(Ent::shape).collect(); v.sort(); v.dedup(); v };
                if self.tool == Tool::SkSelect && v.len() == 1 {
                    match geom2::offset(&self.sk_shapes[v[0]], self.offset_d) { Ok(s) => { self.sk_shapes.push(s); self.sk_solve(); self.error.clear(); } Err(e) => self.error = e }
                } else if self.sketching() { self.sk_tool(Tool::SkSelect); self.error = "Offset: select one shape (D), then press O; set the distance in the sketch panel".into(); }
            }
            "Show / hide part" => {
                if self.tab == Tab::Assembly && self.asm_sel < self.doc.parts.len() {
                    let h = self.doc.parts[self.asm_sel].hidden;
                    self.exec(Command::SetPart { index: self.asm_sel, name: None, at: None, rot: None, fixed: None, hidden: Some(!h) });
                } else { self.error = "Show / hide works on parts in the Assembly tab: select a part, press V".into(); }
            }
            "View iso" => self.view(-0.9, 0.55), "View front" => self.view(-FRAC_PI_2, 0.0), "View right" => self.view(0.0, 0.0), "View top" => self.view(-FRAC_PI_2, 1.5499),
            "Fit view" => self.fit(), "Orthographic / perspective" => { self.cam.ortho = !self.cam.ortho; self.persp_back = false; }
            "Export STEP" => self.save_window(Then::Step, ctx),
            "Export STL" => self.save_window(Then::Stl, ctx),
            "Export 3MF" => self.save_window(Then::Mf3, ctx),
            "Export drawing" => self.save_window(Then::Drawing, ctx),
            _ => {}
        }
    }

    /// F1: every shortcut on one sheet, and the mouse style.
    fn keys_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut nav = self.blender_nav;
        egui::Window::new("Keyboard shortcuts").open(&mut open).collapsible(false).default_size([760.0, 520.0]).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Mouse:");
                ui.radio_value(&mut nav, false, "Fusion 360 style (middle pans, Shift+middle orbits)");
                ui.radio_value(&mut nav, true, "Blender style (middle orbits, Shift+middle pans)");
            });
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.columns(2, |c| {
                    let row = |ui: &mut egui::Ui, k: &str, d: &str| { ui.horizontal(|ui| { ui.add_sized([150.0, 18.0], egui::Label::new(RichText::new(k).monospace().color(Color32::from_rgb(255, 190, 120)))); ui.label(d); }); };
                    c[0].label(RichText::new("Commands").strong());
                    for (n, k, _) in ACTIONS.iter().filter(|a| !a.1.is_empty()) { row(&mut c[0], k, n); }
                    for (title, rows) in MORE_KEYS {
                        c[1].add_space(4.0);
                        c[1].label(RichText::new(*title).strong());
                        for (k, d) in *rows { row(&mut c[1], k, d); }
                    }
                });
            });
        });
        if nav != self.blender_nav {
            self.blender_nav = nav;
            if let Some(p) = blender_nav_path() { if nav { if let Some(d) = p.parent() { let _ = crate::plat::fs::create_dir_all(d); } let _ = crate::plat::fs::write(p, b"1"); } else { let _ = crate::plat::fs::remove_file(p); } }
        }
        if !open { self.show_keys = false; }
    }

    /// Ctrl+K: type part of a command name, Enter runs the highlighted one.
    fn palette_ui(&mut self, ctx: &egui::Context) {
        let Some((mut q, mut sel)) = self.palette.take() else { return };
        let ql = q.to_lowercase();
        let hits: Vec<&(&str, &str, &str)> = ACTIONS.iter().filter(|(n, _, h)| ql.split_whitespace().all(|w| n.to_lowercase().contains(w) || h.to_lowercase().contains(w))).collect();
        sel = sel.min(hits.len().saturating_sub(1));
        let (mut run, mut close) = (None, false);
        ctx.input(|i| {
            if i.key_pressed(egui::Key::ArrowDown) { sel = (sel + 1).min(hits.len().saturating_sub(1)); }
            if i.key_pressed(egui::Key::ArrowUp) { sel = sel.saturating_sub(1); }
            if i.key_pressed(egui::Key::Enter) { run = hits.get(sel).map(|h| h.0); }
            if i.key_pressed(egui::Key::Escape) { close = true; }
        });
        egui::Window::new("palette").title_bar(false).resizable(false).fixed_size([(ctx.content_rect().width() - 40.0).min(440.0), 0.0]).anchor(egui::Align2::CENTER_TOP, [0.0, if self.phone { 52.0 } else { 90.0 }]).show(ctx, |ui| {
            let te = ui.add(egui::TextEdit::singleline(&mut q).hint_text("Type a command: extrude, fillet, top view, export…").desired_width(f32::INFINITY));
            te.request_focus();
            ui.add_space(4.0);
            for (k, (n, key, h)) in hits.iter().take(if self.phone { 5 } else { 10 }).enumerate() {
                let r = ui.horizontal(|ui| {
                    let t = ui.selectable_label(k == sel, RichText::new(*n).strong());
                    if self.phone { return t; }
                    ui.label(RichText::new(*h).size(12.0).color(Color32::from_gray(150)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { if !key.is_empty() { ui.label(RichText::new(*key).size(11.5).color(Color32::from_gray(130))); } });
                    t
                }).inner;
                if r.clicked() { run = Some(n); }
            }
            if hits.is_empty() { ui.weak("No command matches."); }
        });
        if let Some(n) = run { self.act(n, ctx); } else if !close { self.palette = Some((q, sel)); }
    }

    /// Every minute, write the design to the autosave file if it changed (removed on a clean exit).
    fn autosave_tick(&mut self, ctx: &egui::Context) {
        ctx.request_repaint_after(std::time::Duration::from_secs(AUTOSAVE_SECS.min(30)));
        if self.autosave.0.elapsed().as_secs() < AUTOSAVE_SECS || self.recover.is_some() || self.loading.is_some() { return; }
        self.autosave.0 = crate::plat::Instant::now();
        if self.doc.parts.iter().all(|p| p.features.is_empty()) && self.doc.items.is_empty() { return; }
        // Nothing unsaved is nothing to recover after a crash.
        if !self.dirty() {
            if self.autosave.1 != 0 { if let Some(p) = autosave_path() { let _ = crate::plat::fs::remove_file(p); } self.autosave.1 = 0; }
            return;
        }
        let j = self.doc.design_json();
        let h = { use std::hash::{Hash, Hasher}; let mut h = std::collections::hash_map::DefaultHasher::new(); j.hash(&mut h); h.finish() };
        if h == self.autosave.1 { return; }
        if let Some(p) = autosave_path() {
            if let Some(d) = p.parent() { let _ = crate::plat::fs::create_dir_all(d); }
            if crate::plat::fs::replace(&p.to_string_lossy(), j.as_bytes()).is_ok() { self.autosave.1 = h; }
        }
    }

    fn recovery_dialog(&mut self, ctx: &egui::Context) {
        let Some(p) = self.recover.clone() else { return };
        let when = crate::plat::fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|e| {
            let m = e.as_secs() / 60;
            if m < 60 { format!("{m} min ago") } else if m < 48 * 60 { format!("{} h ago", m / 60) } else { format!("{} days ago", m / 1440) }
        }).unwrap_or_default();
        // Modal, and it stays until Restore or Discard: Esc must never throw away recoverable work.
        egui::Modal::new(egui::Id::NULL.with("recover")).show(ctx, |ui| {
            if self.phone { ui.set_max_width(ctx.content_rect().width() - 60.0); }
            ui.heading("Recover unsaved work?");
            ui.label(format!("Cuba closed without saving last time. A copy of that design was kept ({when})."));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Restore it").strong()).clicked() {
                    let tmp = p.with_extension("restore.cuba");
                    let _ = crate::plat::fs::copy(&p, &tmp);
                    self.recover = None;
                    self.open(tmp.to_string_lossy().into_owned(), ctx);
                }
                if ui.button("Discard").clicked() { let _ = crate::plat::fs::remove_file(&p); self.recover = None; }
            });
        });
    }

    fn mass_window(&mut self, ctx: &egui::Context) {
        let (area, com) = crate::model::mass_props(&self.doc.mesh);
        let rho = crate::model::density(&self.doc.material);
        let mut open = true;
        egui::Window::new("Mass properties").open(&mut open).resizable(false).default_pos(if self.phone { [12.0, 70.0] } else { [320.0, 140.0] }).show(ctx, |ui| {
            egui::Grid::new("mass").num_columns(2).striped(true).show(ui, |ui| {
                ui.label("Material"); ui.label(RichText::new(&self.doc.material).strong()); ui.end_row();
                ui.label("Volume"); ui.label(RichText::new(format!("{:.3} cm³", self.doc.volume / 1000.0)).strong()); ui.end_row();
                ui.label("Surface area"); ui.label(RichText::new(format!("{:.2} cm²", area / 100.0)).strong()); ui.end_row();
                ui.label("Mass"); ui.label(RichText::new(format!("{:.4} kg", self.doc.volume * 1e-9 * rho)).strong()); ui.end_row();
                ui.label("Centre of mass"); ui.label(RichText::new(format!("{:.2}, {:.2}, {:.2} mm", com[0], com[1], com[2])).strong()); ui.end_row();
                let [lo, hi] = self.doc.bbox;
                ui.label("Bounding box"); ui.label(format!("{:.1} × {:.1} × {:.1} mm", hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2])); ui.end_row();
            });
            ui.weak("Uniform density. Change the material in the top bar.");
        });
        if !open { self.show_mass = false; }
    }
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(p) = autosave_path() { let _ = crate::plat::fs::remove_file(&p); let _ = crate::plat::fs::remove_file(p.with_extension("restore.cuba")); }
        if let Some(r) = &self.upd_ready { crate::update::apply(r); }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        #[cfg(target_arch = "wasm32")]
        self.web_tick(&ui.ctx().clone());
        self.load_poll(&ui.ctx().clone());
        self.build_poll(&ui.ctx().clone());
        self.play_tick(&ui.ctx().clone());
        self.play_banner(ui.ctx());
        self.autosave_tick(ui.ctx());
        self.title_tick(&ui.ctx().clone());
        if let Some(f) = self.upd_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            use crate::update::Found;
            self.upd_rx = None;
            match f {
                Found::Ready(r) => { self.upd_msg = None; self.upd_ready = Some(r); }
                Found::Out(v) => self.upd_msg = Some(format!("Cuba {v} is out: get the new .deb at cubacad.pages.dev")),
                Found::UpToDate if self.upd_forced => self.upd_msg = Some(format!("Cuba {} is up to date", crate::update::VERSION)),
                Found::Failed(e) if self.upd_forced => self.upd_msg = Some(format!("Update check: {e}")),
                _ => {}
            }
        }
        // A menu command that opens a dialog: run once the menu has closed on screen.
        if let Some((n, k)) = self.later.take() {
            if k == 0 { self.act(n, &ui.ctx().clone()); } else { self.later = Some((n, k - 1)); ui.ctx().request_repaint(); }
        }
        #[cfg(not(any(windows, target_arch = "wasm32")))]
        self.waiting_ui(&ui.ctx().clone());
        // On a small laptop screen the title bar and the system's own bar would push the bottom of the window out of sight.
        #[cfg(target_os = "linux")]
        if let (Some(()), Some(m)) = (self.fit_screen, ui.ctx().input(|i| i.viewport().monitor_size)) {
            self.fit_screen = None;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark)); // a dark title bar on a dark window
            if m.y > 1.0 && (m.y < 900.0 || m.x < 1300.0) { ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(true)); }
        }
        self.recovery_dialog(ui.ctx());
        if ui.ctx().input(|i| i.viewport().close_requested()) && !self.closing {
            if self.dirty() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose); self.ask = Some(Pending::Close);
                #[cfg(not(any(windows, target_arch = "wasm32")))]
                { self.waiting = None; }
            }
        }
        self.save_changes_dialog(&ui.ctx().clone());
        if self.show_mass { self.mass_window(ui.ctx()); }
        if self.ask.is_none() && self.recover.is_none() && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::K)) { self.palette = if self.palette.is_some() { None } else { Some((String::new(), 0)) }; }
        let palette_open = self.palette.is_some();
        self.palette_ui(&ui.ctx().clone());
        // Drag a design, STL, 3MF or STEP file onto the window to open it.
        #[cfg(target_arch = "wasm32")]
        ui.ctx().input(|i| for f in &i.raw.dropped_files { crate::web::dropped(f.clone()); });
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(f) = ui.ctx().input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) { self.request(Pending::Open(f.to_string_lossy().into_owned()), &ui.ctx().clone()); }
        // A box remembers its typing by where it is: without this, Ctrl+Z in a new number brought back
        // the one shown in the same place before. With nothing typed yet, Ctrl+Z undoes the last change.
        let boxed = if ui.ctx().text_edit_focused() { ui.ctx().memory(|m| m.focused()) } else { None };
        if boxed != self.typed.0 {
            self.typed = (boxed, false);
            if let Some((id, mut st)) = boxed.and_then(|id| egui::text_edit::TextEditState::load(ui.ctx(), id).map(|s| (id, s))) { st.clear_undoer(); st.store(ui.ctx(), id); }
        }
        if let (Some(id), false, false) = (boxed, self.typed.1, palette_open) {
            if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Cut | egui::Event::Ime(_) | egui::Event::Key { key: egui::Key::Backspace | egui::Key::Delete, pressed: true, .. }))) { self.typed.1 = true; }
            else if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) { ui.ctx().memory_mut(|m| m.surrender_focus(id)); }
        }
        #[cfg(target_os = "linux")]
        if let Some(f) = self.drops.as_ref().and_then(|d| d.try_recv().ok()) { self.request(Pending::Open(f.to_string_lossy().into_owned()), &ui.ctx().clone()); }
        // Only a text or number box being typed in takes the keys: a button that has keyboard focus
        // (after Tab) must not swallow the shortcuts.
        let typing = ui.ctx().text_edit_focused() || palette_open || self.box_keys && ui.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter));
        if !typing && ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, key, modifiers, .. } if modifiers.is_none() && !matches!(key, egui::Key::Tab | egui::Key::Enter | egui::Key::Space)))) {
            if let Some(id) = ui.ctx().memory(|m| m.focused()) { ui.ctx().memory_mut(|m| m.surrender_focus(id)); }
        }
        self.sk_track();
        // While a value is being set on the canvas, number keys, Enter, Esc and the arrows are its.
        let modal = self.ask.is_some() || self.recover.is_some();
        // Esc closes the shortcut sheet or the mass window before anything behind them.
        if !modal && (self.show_keys || self.show_mass) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            if self.show_keys { self.show_keys = false; } else { self.show_mass = false; }
        }
        let live_keys = self.live.is_some() && !typing && !modal;
        if live_keys { self.live_keys(&ui.ctx().clone()); }
        let typing = typing || live_keys || modal;
        if !typing && (ui.input(|i| i.key_pressed(egui::Key::F1) || i.key_pressed(egui::Key::Questionmark))) { self.show_keys = !self.show_keys; }
        let typing = typing || self.show_keys; // the sheet covers the model: keys must not change it unseen
        if !typing && ui.input(|i| i.key_pressed(egui::Key::F3) || (i.modifiers.shift_only() && i.key_pressed(egui::Key::A))) { self.palette = Some((String::new(), 0)); }
        if !typing && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::N)) { self.act("New design", &ui.ctx().clone()); }
        if !typing && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::O)) { self.later = Some(("Open…", 1)); }
        if !typing && ui.input(|i| i.modifiers.command && !i.modifiers.shift) {
            let ctx = ui.ctx().clone();
            for (k, n) in [(egui::Key::Num1, "View back"), (egui::Key::Num3, "View left"), (egui::Key::Num7, "View bottom")] { if ui.input(|i| i.key_pressed(k)) { self.act(n, &ctx); } }
        }
        if !typing && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            if !self.poly_pts.is_empty() { self.poly_pts.clear(); }
            else if !self.sel.is_empty() { self.sel.clear(); }
            else if !self.gsel.items.is_empty() { self.gsel.clear(); }
            // Esc drops the drawing tool first and keeps the sketch open for dimensions; a second Esc finishes it.
            else if self.sketching() && self.tool != Tool::SkSelect { self.sk_tool(Tool::SkSelect); self.sk_solve(); }
            else { if self.sketching() { self.finish_sketch(); } self.tool = Tool::Select; self.picked.clear(); }
        }
        if !typing && ui.input(|i| i.key_pressed(egui::Key::Backspace)) { self.poly_pts.pop(); self.poly_bulge.truncate(self.poly_pts.len().saturating_sub(1)); }
        if !typing && self.tool == Tool::Line && ui.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::A)) { self.arc_mode = !self.arc_mode; }
        if !typing && matches!(self.tool, Tool::Line | Tool::Spline) && ui.input(|i| i.key_pressed(egui::Key::Enter)) { self.take_poly(false); }
        if !typing && matches!(self.tool, Tool::PickEdges(_) | Tool::PickFaces) && ui.input(|i| i.key_pressed(egui::Key::Enter)) { self.apply_picks(); }
        if !typing && self.tool == Tool::SkSelect && ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            let mut v: Vec<usize> = self.sel.iter().filter_map(Ent::shape).collect();
            v.sort();
            v.dedup();
            if !v.is_empty() { self.delete_shapes(&v); }
        }
        // Ctrl+Z inside a number box undoes the typing, not the model; inside a sketch it undoes the
        // sketch's last change, never the model behind it.
        if !typing && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) { if self.sketching() { self.sk_step(true); } else { self.exec(Command::Undo); } }
        if !typing && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) { if self.sketching() { self.sk_step(false); } else { self.exec(Command::Redo); } }
        if !typing && !ui.input(|i| i.modifiers.any()) {
            let key = |k: egui::Key| ui.input(|i| i.key_pressed(k));
            let sk = |me: &mut App, t: Tool| { if me.rib != Rib::Sketch { me.set_rib(Rib::Sketch); } me.sk_tool(t); };
            if key(egui::Key::L) { sk(self, Tool::Line); }
            if key(egui::Key::S) { self.palette = Some((String::new(), 0)); }
            if key(egui::Key::R) { sk(self, Tool::Rect); }
            if key(egui::Key::C) { sk(self, Tool::Circle); }
            if key(egui::Key::P) && self.tool != Tool::Line { sk(self, Tool::Polygon); }
            if key(egui::Key::T) { sk(self, Tool::Trim); }
            if key(egui::Key::D) { sk(self, Tool::SkSelect); self.sk_solve(); }
            if key(egui::Key::E) && (self.last_sketch().is_some() || (self.sketching() && !self.sk_shapes.is_empty())) { self.extrude(); }
            if key(egui::Key::F) { self.set_rib(Rib::Modify); self.start_pick(Tool::PickEdges(true), 0); }
            if key(egui::Key::Q) { self.set_rib(Rib::Modify); self.start_pick(Tool::PickFaces, 1); }
            if key(egui::Key::H) { self.set_rib(Rib::Solid); self.tool = Tool::Hole; }
            if key(egui::Key::I) { self.set_rib(Rib::Inspect); self.tool = Tool::Measure; self.meas.clear(); }
            if key(egui::Key::M) { self.act("Move", &ui.ctx().clone()); }
            if key(egui::Key::J) { if self.tab == Tab::Assembly { self.set_rib(Rib::Assemble); self.tool = Tool::Mate(0); self.mate_a = None; } else { self.error = "Joints (mates) are in the Assembly tab".into(); } }
            if key(egui::Key::O) { self.act("Offset", &ui.ctx().clone()); }
            if key(egui::Key::V) { self.act("Show / hide part", &ui.ctx().clone()); }
            if key(egui::Key::X) && self.tool == Tool::SkSelect {
                let mut v: Vec<usize> = self.sel.iter().filter_map(Ent::shape).collect();
                v.sort(); v.dedup();
                if !v.is_empty() {
                    let all = v.iter().all(|s| self.sk_constr.contains(s));
                    for s in &v { if all { self.sk_constr.retain(|c| c != s); } else if !self.sk_constr.contains(s) { self.sk_constr.push(*s); } }
                    self.sk_constr.sort();
                }
            }
            if key(egui::Key::Delete) && !self.sketching() && self.selected.is_some() { self.act("Delete step", &ui.ctx().clone()); }
            if key(egui::Key::Home) || key(egui::Key::F6) { self.fit(); }
            for (k, dy, dp) in [(egui::Key::Num4, 1.0f32, 0.0f32), (egui::Key::Num6, -1.0, 0.0), (egui::Key::Num8, 0.0, 1.0), (egui::Key::Num2, 0.0, -1.0)] {
                if key(k) { let a = 15f32.to_radians(); self.cam.yaw += dy * a; self.cam.pitch = (self.cam.pitch + dp * a).clamp(-1.55, 1.55); }
            }
            let ctx = ui.ctx().clone();
            for (k, n) in [(egui::Key::Num0, "View iso"), (egui::Key::Num1, "View front"), (egui::Key::Num3, "View right"), (egui::Key::Num7, "View top"), (egui::Key::Num5, "Orthographic / perspective")] { if key(k) { self.act(n, &ctx); } }
        }
        // Zoom: + is Shift+= on most keyboards, so Shift is allowed here.
        if !typing && ui.input(|i| !i.modifiers.command && !i.modifiers.alt) {
            if ui.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) { self.cam.dist = (self.cam.dist * 0.8).max(2.0); }
            if ui.input(|i| i.key_pressed(egui::Key::Minus)) { self.cam.dist = (self.cam.dist * 1.25).min(20000.0); }
        }
        if !modal && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) { let as_new = ui.input(|i| i.modifiers.shift); self.save(as_new, None, &ui.ctx().clone()); }
        if self.show_keys { self.keys_window(&ui.ctx().clone()); }
        #[cfg(target_arch = "wasm32")]
        if self.phone_check(&ui.ctx().clone()) {
            self.phone_ui(ui);
            self.box_keys = ui.ctx().text_edit_focused();
            return;
        }
        egui::Panel::top("top").frame(egui::Frame::new().fill(Color32::from_rgb(33, 36, 43)).inner_margin(egui::Margin::symmetric(8, 6))).show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status").frame(egui::Frame::new().fill(Color32::from_rgb(33, 36, 43)).inner_margin(egui::Margin::symmetric(8, 4))).show(ui, |ui| {
            if self.tab == Tab::Design { self.timeline_strip(ui); ui.separator(); }
            ui.horizontal(|ui| {
                let [lo, hi] = self.doc.bbox;
                match &self.build {
                    Some((_, t)) if t.elapsed().as_millis() > 150 => { ui.spinner(); ui.label(format!("Building… {:.1} s (you can keep working)", t.elapsed().as_secs_f32())); }
                    b => {
                        ui.label(&self.doc.status);
                        // Draw again when it is time to say so, asked for in every frame (the next frame forgets
                        // it): or a build that follows another at once looks stuck.
                        if b.is_some() { ui.ctx().request_repaint_after(std::time::Duration::from_millis(170)); }
                    }
                }
                ui.separator();
                ui.label(format!("Size {:.1} × {:.1} × {:.1} mm", hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]));
                if !self.error.is_empty() { ui.separator(); ui.colored_label(Color32::from_rgb(240, 90, 70), &self.error); }
                if let Some(r) = &self.upd_ready {
                    ui.separator();
                    ui.colored_label(Color32::from_rgb(120, 200, 140), format!("⬇ Cuba {} is ready: it installs when you close Cuba", r.version)).on_hover_text("Downloaded and checked. Turn automatic updates off in File > Updates.");
                } else if let Some(m) = &self.upd_msg { ui.separator(); ui.weak(m); }
            });
        });
        egui::Panel::left("side").default_size(250.0).show(ui, |ui| if self.tab == Tab::Assembly { self.asm_panel(ui) } else { self.browser(ui) });
        if self.tab == Tab::Design {
            egui::Panel::right("props").default_size(290.0).show(ui, |ui| if self.sketching() { self.sketch_panel(ui) } else { self.props(ui) });
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.viewport(ui));
        self.box_keys = ui.ctx().text_edit_focused();
    }
}
