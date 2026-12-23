//! Cuba: lightweight parametric CAD for people and AI agents.
//!   cuba                        open the window
//!   cuba part.cuba|stl|step     open a design (or STL/3MF/STEP/IGES) in the window
//!   cuba run cmds.json          run a JSON array of commands headless, print the result
//!   cuba play cmds.json         open the window and build the script there at full speed, live
//!   cuba mcp                    MCP server (stdio) for AI agents

// A windowed app on Windows (no console flash when opened from Explorer); the CLI commands
// attach to the terminal they were started from.
#![cfg_attr(target_arch = "wasm32", feature(stdarch_wasm_atomic_wait, asm_experimental_arch))]
#![cfg_attr(all(windows, feature = "gui"), windows_subsystem = "windows")]

mod asm;
mod drawing;
mod geom2;
mod mass;
mod gl3d;
mod meshio;
mod model;
mod names;
mod sketch;
#[cfg(any(target_arch = "wasm32", test))]
mod alloc;
mod plat;
mod stepcache;
#[cfg(feature = "gui")]
mod gui;
#[cfg(all(feature = "gui", target_os = "linux"))]
mod waydrop;
#[cfg(feature = "gui")]
#[cfg_attr(target_arch = "wasm32", path = "update_web.rs")]
mod update;
#[cfg(target_arch = "wasm32")]
mod web;

use model::{Command, Doc};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

const TOOL_DOC: &str = "Run Cuba CAD commands in order on the open design and return its state. \
Each command is an object with \"cmd\": add{feature} | edit{index,feature} | delete{index} | suppress{index,off} | undo | redo | new | \
material{name: steel|stainless|aluminum|titanium|copper|pla|petg|abs|nylon} | export_stl{path} | export_step{path} | export3mf{path} | export_drawing{path} (A4 SVG: front/top/right/iso views, hidden lines dashed, overall dimensions, title block) | save{path} | load{path} | \
info. \
Features (\"type\"): Sketch{plane: XY|XZ|YZ, offset, shapes:[{shape: Rect{x0,y0,x1,y1} | Circle{cx,cy,r} | Polygon{cx,cy,r,n} | Slot{x0,y0,x1,y1,r} | Spline{pts:[[x,y]...], closed (default true)} (smooth curve through the points) | Poly{pts:[[x,y]...], bulge:[per side: tan(arc sweep/4), 0 = line], closed (default true; open lines are not extruded)}}], constraints:[{c: Fix{p,at} | Coincident{a,b} | Horizontal{l} | Vertical{l} | \
Parallel{a,b} | Perpendicular{a,b} | Equal{a,b} | Length{l,d} | Distance{a,b,d} | HDistance{a,b,d} | VDistance{a,b,d} | Radius{s,r} | EqualRadius{a,b} | \
Angle{a,b,deg} | PointOnLine{p,l} | Midpoint{p,l} | Tangent{l,s} | ArcRadius{l,r} | Smooth{p} (sides meeting at Poly vertex p are tangent)}]} where a point ref p=[shape,i] (Poly vertex i; circle/polygon centre i=0; \
slot/rect ends i=0,1), a line ref l=[shape,j] (Poly side j from vertex j to j+1; slot centreline j=0), s = circle shape index; \
the solver moves geometry minimally to satisfy them (shapes inside others become holes); Extrude{sketch: feature index, distance, symmetric, op: Join|Cut|Intersect, taper_deg (optional, + narrows), through_all (optional bool), thin (optional wall thickness)}; Sketch also takes frame:{origin,normal,x?} (any plane) and construction:[shape indices that are guides only];  Revolve{sketch, axis_x, angle_deg, op}; \
Sweep{sketch, path:[[x,y,z]...] polyline starting on the profile, bend (corner radius, 0 = sharp), twist_deg, scale (end size factor), op}; Loft{sketches:[indices], op}; \
Coil{sketch, origin, axis, pitch, turns, op} (helix sweep: springs, threads); \
Box{corner,size,rot:[rx,ry,rz] degrees about X then Y then Z around corner (optional),op}; Cylinder{base,axis: X|Y|Z,dir:[x,y,z] (optional, any direction),radius,height,op}; Move{at:[dx,dy,dz],rot:[rx,ry,rz]} (turn the part so far about the origin, then shift); Sphere{center,radius,op}; Torus{center,major,minor,op}; Hole{at,axis,diameter,depth, thread: M2..M24 (tap drill size), kind:{style: Simple | Counterbore{head_d,head_depth} | Countersink{head_d,angle_deg}}, dir:[x,y,z] (optional, any angle, points out of the part)}; \
Fillet{radius, edges:[points on edges], empty = all}; Chamfer{distance, edges, distance2 (optional unequal)}; VariableFillet{edge: point on a straight edge, start: end point where position 0 is, radii:[[pos 0..1, r],...], smooth}; SurfaceLoft{sketches:[i,j,...], thickness, symmetric, op} (thin skin through open or closed curves); Thread{at, dir, thread: any catalogue thread (M10, 1/4-20 UNC, G 1/2, Tr20x4) or diameter+pitch, length, internal}; Boss{at (top centre), axis|dir, height, outer_d, hole_d, hole_depth, draft_deg, ribs, rib_thickness}; Rib{sketch (open line), thickness, flip}; Dome{face, height, spherical}; PathPattern{path, count, align, features}; Scale{factor:[x,y,z], center}; Pattern also takes count2+step2 for a grid; Shell{thickness, open:[points on faces to remove]}; \
Pattern{count, step:[dx,dy,dz]}; CircularPattern{count, axis, angle_deg}; Mirror{plane}; PushPull{faces:[points on faces], distance}; Draft{faces, angle_deg, pull: X|Y|Z, neutral (plane height along pull)}; DeleteFace{faces}; Split{plane, offset, flip} (keep one side); Import{path of .step/.stp/.igs/.iges, op}; SheetMetal{sketch (with an open Poly line = the sheet middle), thickness, bend_radius (inside), width, k_factor (default 0.44), op} (info gives flat_length_mm). \
Assemblies: feature commands edit the active part. add_part{name} (new part, becomes active) | select_part{index} | \
set_part{index, name, at:[x,y,z] mm, rot:[rx,ry,rz] degrees about X then Y then Z, fixed (grounded), hidden} | copy_part{index} | delete_part{index} | \
import_part{path of a .cuba, .step, .igs, .stl or .3mf; every solid becomes a part} | add_mate{mate} | edit_mate{index,mate} | delete_mate{index} | interference (overlap volume per pair of parts). \
Mates (\"mate\"): Planar{a,fa,b,fb,offset,flip} (flat faces touch, gap offset; flip = flush, facing the same way) | Concentric{a,fa,b,fb} (round faces share an axis); \
a,b = part indices, fa,fb = a point on the face in that part's own coordinates. The solver moves unfixed parts minimally; info reports mates_ok and assembly_dof. \
export_stl/export_step write every visible part, placed. reorder{index,to} moves a step (never above the sketch it uses). render{path, view: iso|top|bottom|front|back|right|left, size px} saves a PNG picture of the model: look at it to check your work. Files can only be read or written inside the folder the server started in. Units mm, degrees.";

pub(crate) fn run_all(doc: &mut Doc, cmds: Value) -> Result<Value, String> {
    let list: Vec<Command> = serde_json::from_value(if cmds.is_array() { cmds } else { json!([cmds]) }).map_err(|e| e.to_string())?;
    let mut last = doc.info();
    let mut stale_result = false;
    // Modelling commands run in batch mode (no meshing between them); anything that reads
    // the model (info, export, measure...) first brings the mesh up to date.
    for c in list {
        let modelling = c.is_modelling();
        doc.defer = modelling;
        if !modelling { doc.refresh(); }
        let r = doc.run(c);
        doc.defer = false;
        last = r?;
        stale_result = modelling;
    }
    doc.refresh();
    if stale_result { last = doc.info(); }
    Ok(last)
}

/// Every file path a command list would read or write (save, load, exports, imports, render).
fn paths_in(cmds: &Value, root: &std::path::Path) -> Vec<String> {
    let mut v = Vec::new();
    let list: Vec<&Value> = match cmds { Value::Array(a) => a.iter().collect(), o => vec![o] };
    for c in list {
        if let Some(p) = c.get("path").and_then(Value::as_str) { v.push(p.to_string()); }
        if let Some(p) = c.get("feature").and_then(|f| f.get("path")).and_then(Value::as_str) { v.push(p.to_string()); }
        // A design opened with load/import_part may itself import files: those count too.
        if matches!(c.get("cmd").and_then(Value::as_str), Some("load" | "import_part")) {
            if let Some(p) = c.get("path").and_then(Value::as_str).filter(|p| inside(root, p)) { v.extend(imports_in_file(p)); }
        }
    }
    v
}

/// Paths of the Import features inside a .cuba design file (both file versions).
fn imports_in_file(path: &str) -> Vec<String> {
    let Ok(t) = std::fs::read_to_string(path) else { return vec![] };
    let Ok(d) = serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')) else { return vec![] };
    let mut feats: Vec<&Value> = d.get("features").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    for p in d.get("parts").and_then(Value::as_array).into_iter().flatten() {
        feats.extend(p.get("features").and_then(Value::as_array).into_iter().flatten());
    }
    feats.iter().filter_map(|f| f.get("path").and_then(Value::as_str)).map(str::to_string).collect()
}

/// Is `p` inside `root`? Resolved lexically (relative paths are taken from the root, ".." is followed).
fn inside(root: &std::path::Path, p: &str) -> bool {
    use std::path::Component;
    let pb = std::path::Path::new(p);
    let abs = if pb.is_absolute() { pb.to_path_buf() } else { root.join(pb) };
    let mut out = std::path::PathBuf::new();
    for c in abs.components() { match c { Component::ParentDir => { out.pop(); } Component::CurDir => {} c => out.push(c) } }
    // Windows ignores case and takes both slashes; elsewhere /home/Bob and /home/bob are two folders.
    if !cfg!(windows) { return out.starts_with(root); }
    let (a, b) = (out.to_string_lossy().to_lowercase().replace('\\', "/"), root.to_string_lossy().to_lowercase().replace('\\', "/"));
    let b = b.trim_end_matches('/');
    a == b || a.starts_with(&format!("{b}/"))
}

/// Does a link lead `p` out of `root` (both as the system sees them)? What does not exist yet is where its folder is.
fn leads_out(root: &std::path::Path, p: &str) -> bool {
    let mut at = root.join(p);
    loop {
        if let Ok(real) = std::fs::canonicalize(&at) { return !inside(root, real.to_string_lossy().trim_start_matches(r"\\?\")); }
        // A link to something that is not there would be made by writing to it.
        if at.is_symlink() || !at.pop() { return true; }
    }
}

fn mcp(args: &[String]) {
    // Agents may only touch files under the folder the server runs in (or --root DIR); --any-path lifts this.
    let any = args.iter().any(|a| a == "--any-path");
    let root = args.iter().position(|a| a == "--root").and_then(|i| args.get(i + 1)).map(std::path::PathBuf::from)
        .or_else(|| std::env::current_dir().ok()).unwrap_or_default();
    let root = std::fs::canonicalize(&root).map(|p| std::path::PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\").to_string())).unwrap_or(root);
    if !any { let _ = std::env::set_current_dir(&root); }
    let mut doc = Doc::new();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    let (mut stdin, mut line) = (stdin.lock(), Vec::new());
    // By bytes: one that is not text must not end the session and lose the model.
    while { line.clear(); stdin.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) } {
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_start_matches('\u{feff}').trim();
        if text.is_empty() { continue; }
        let req = match serde_json::from_str::<Value>(text) {
            Ok(v) if v.is_object() => v,
            r => {
                // Without an answer the other side waits for ever.
                let (code, m) = match r { Err(e) => (-32700, format!("not valid JSON: {e}")), Ok(_) => (-32600, "a request is one JSON object per line".into()) };
                let _ = writeln!(out, "{}", json!({"jsonrpc": "2.0", "id": null, "error": {"code": code, "message": m}}));
                let _ = out.flush();
                continue;
            }
        };
        let Some(id) = req.get("id").cloned() else { continue };
        let result = match req["method"].as_str().unwrap_or("") {
            "initialize" => json!({"protocolVersion": "2024-11-05", "capabilities": {"tools": {}}, "serverInfo": {"name": "cuba", "version": env!("CARGO_PKG_VERSION")}}),
            "tools/list" => json!({"tools": [{"name": "cuba", "description": TOOL_DOC, "inputSchema": {"type": "object", "properties": {"commands": {"type": "array", "items": {"type": "object"}}}, "required": ["commands"]}}]}),
            "tools/call" => {
                let cmds = req["params"]["arguments"]["commands"].clone();
                let bad: Vec<String> = if any { vec![] } else { paths_in(&cmds, &root).into_iter().filter(|p| !inside(&root, p) || leads_out(&root, p)).collect() };
                let r = if bad.is_empty() { run_all(&mut doc, cmds) } else { Err(format!("refused: {} is outside the working folder {} (start the server with --root <folder> or --any-path)", bad.join(", "), root.display())) };
                let (text, err) = match r { Ok(v) => (serde_json::to_string_pretty(&v).unwrap_or_default(), false), Err(e) => (e, true) };
                json!({"content": [{"type": "text", "text": text}], "isError": err})
            }
            "ping" => json!({}),
            m => {
                let _ = writeln!(out, "{}", json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("unknown method {m}")}}));
                let _ = out.flush();
                continue;
            }
        };
        let _ = writeln!(out, "{}", json!({"jsonrpc": "2.0", "id": id, "result": result}));
        let _ = out.flush();
    }
}

#[cfg(target_arch = "wasm32")]
#[global_allocator]
static ALLOC: alloc::Alloc = alloc::Alloc;

/// In a browser the page starts Cuba itself: see web.rs.
#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let _ = model::START.set(std::time::Instant::now());
    // Never load DLLs planted next to the exe or a double-clicked file.
    #[cfg(windows)]
    unsafe { windows_sys::Win32::System::LibraryLoader::SetDefaultDllDirectories(windows_sys::Win32::System::LibraryLoader::LOAD_LIBRARY_SEARCH_SYSTEM32); }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.first().map(String::as_str), Some("mcp" | "run" | "agent-guide" | "--agent-guide" | "licenses" | "--version" | "-V" | "--help" | "-h")) { attach_console(); }
    match args.first().map(String::as_str) {
        Some("mcp") => mcp(&args[1..]),
        Some("run") => {
            // A file, or the JSON itself.
            let src = match args.get(1) {
                None => { eprintln!("cuba: give a design to run: cuba run design.json"); std::process::exit(1); }
                Some(a) if a.trim_start().starts_with(['[', '{']) => a.clone(),
                Some(a) => std::fs::read_to_string(a).unwrap_or_else(|e| { eprintln!("cuba: {a}: {e}"); std::process::exit(1) }),
            };
            let mut doc = Doc::new();
            // CUBA_TRACE=out.json: where the engine spends its time, as a Chrome trace (chrome://tracing).
            let trace = std::env::var_os("CUBA_TRACE");
            if trace.is_some() { solidcraft_profile::set_enabled(true); }
            let res = serde_json::from_str::<Value>(&src).map_err(|e| e.to_string()).and_then(|v| run_all(&mut doc, v)).inspect(|_| stepcache::flush());
            if let Some(path) = trace { if let Ok(mut f) = std::fs::File::create(&path) { let _ = solidcraft_profile::write_chrome_trace(&mut f); } }
            match res {
                Ok(v) => println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default()),
                Err(e) => { eprintln!("cuba: {e}"); std::process::exit(1); }
            }
        }
        // cuba play <script.json> [--cold]: open the window and build the script there at full speed,
        // each part shown as it grows (only modelling commands: nothing is written anywhere).
        // --cold: build everything again, not from steps this machine has built before.
        Some("play") => {
            #[cfg(feature = "gui")]
            {
                let path = args.get(1).cloned().unwrap_or_default();
                if args.iter().any(|a| a == "--cold") { std::env::set_var("CUBA_CACHE", "off"); }
                let text = std::fs::read_to_string(&path).unwrap_or_else(|e| { eprintln!("cuba: {path}: {e}"); std::process::exit(1) });
                let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_else(|e| { eprintln!("cuba: {path}: {e}"); std::process::exit(1) });
                let list: Vec<Command> = serde_json::from_value(if v.is_array() { v } else { json!([v]) }).unwrap_or_else(|e| { eprintln!("cuba: {path}: {e}"); std::process::exit(1) });
                let cmds = list.into_iter().filter(|c| c.is_modelling()).collect();
                let name = std::path::Path::new(&path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or(path.clone());
                if let Err(e) = gui::run_with(None, Some(gui::Play { name, cmds })) { eprintln!("cuba: {e}"); std::process::exit(1); }
            }
        }
        Some("agent-guide" | "--agent-guide") => print!("{}", include_str!("../AGENT_GUIDE.md")),
        Some("licenses") => print!("{}\n\n{}", include_str!("../../LICENSE"), include_str!("../../THIRD_PARTY_LICENSES.txt")),
        Some("--version" | "-V") => println!("cuba {}\nFree to use under the Cuba License 1.0 (cuba licenses)", env!("CARGO_PKG_VERSION")),
        Some("--help" | "-h") => println!("cuba [file] | run <cmds.json | json> | play <cmds.json> [--cold] | mcp [--root DIR | --any-path] | agent-guide | licenses | --version\n\n{TOOL_DOC}"),
        _ => {
            #[cfg(feature = "gui")]
            if let Err(e) = gui::run(args.first().cloned()) { eprintln!("cuba: {e}"); std::process::exit(1); }
            #[cfg(not(feature = "gui"))]
            eprintln!("built without GUI; use: cuba run <cmds.json> | mcp");
        }
    }
}

/// Windowed builds have no console: reuse the parent terminal's, unless output is already redirected (pipes, files).
#[cfg(all(windows, feature = "gui"))]
fn attach_console() {
    use windows_sys::Win32::System::Console::{AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE};
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        if h.is_null() || h == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE { AttachConsole(ATTACH_PARENT_PROCESS); }
    }
}
#[cfg(not(all(windows, feature = "gui")))]
fn attach_console() {}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::inside;
    use std::path::Path;
    #[test]
    fn a_link_does_not_lead_agents_out() {
        let d = std::fs::canonicalize(std::env::temp_dir()).unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let base = Path::new(&d).join(format!("cuba-links-{}", std::process::id()));
        let root = base.join("in");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        for p in ["a.cuba", "sub/b.cuba", "new/c.cuba", "sub/../a.cuba"] { assert!(!super::leads_out(&root, p), "{p}"); }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&base, root.join("up")).unwrap();
            std::os::unix::fs::symlink(base.join("none.cuba"), root.join("gone.cuba")).unwrap();
            std::os::unix::fs::symlink(root.join("sub"), root.join("same")).unwrap();
            assert!(super::leads_out(&root, "up/x.cuba") && super::leads_out(&root, "up/../x.cuba") && super::leads_out(&root, "gone.cuba"));
            assert!(!super::leads_out(&root, "same/x.cuba"));
        }
        std::fs::remove_dir_all(&base).unwrap();
    }
    #[test]
    fn agents_stay_in_their_folder() {
        let root = std::env::temp_dir().join("cuba-Root");
        let at = |s: &str| root.join(s).to_string_lossy().into_owned();
        assert!(inside(&root, "a.cuba") && inside(&root, "sub/../a.cuba") && inside(&root, &at("b/c.step")));
        assert!(!inside(&root, "../a.cuba") && !inside(&root, &at("../other/a.cuba")) && !inside(&root, &format!("{}2", root.display())));
        let other = std::env::temp_dir().join("cuba-root").join("a.cuba");
        assert_eq!(inside(&root, &other.to_string_lossy()), cfg!(windows), "only Windows ignores case");
        assert_eq!(inside(Path::new(&root), &format!("{}\\x", root.display())), cfg!(windows), "only Windows splits at a backslash");
    }
}
