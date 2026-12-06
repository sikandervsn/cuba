//! Cuba's document and command registry. The GUI, the CLI (and later MCP) all go through
//! `Doc::run`, so anything a person can click an agent can do too.

use solidcore_record::{Loop2, Plane, Region2, Vec2, Vec3};

/// One step in the design history.
#[derive(Clone, Debug)]
pub enum Feature {
    /// Rectangle sketch on the XY plane, from corner (x0,y0) to (x1,y1), in mm.
    Rect { x0: f64, y0: f64, x1: f64, y1: f64 },
    /// Extrude the last sketch by `depth` mm along +Z.
    Extrude { depth: f64 },
}

/// A command: what the GUI buttons, CLI words and MCP tools map to.
#[derive(Clone, Debug)]
pub enum Command {
    Add(Feature),
    Undo,
    ExportStl(String),
}

/// Triangle mesh for display/export (f32 is plenty for screens and STL).
#[derive(Clone, Debug, Default)]
pub struct TriMesh {
    pub pos: Vec<[f32; 3]>,
    pub tris: Vec<[u32; 3]>,
}

#[derive(Default)]
pub struct Doc {
    pub history: Vec<Feature>,
    pub mesh: TriMesh,
    pub status: String,
}

impl Doc {
    pub fn run(&mut self, cmd: Command) -> Result<(), String> {
        match cmd {
            Command::Add(f) => {
                self.history.push(f);
                if let Err(e) = self.rebuild() {
                    self.history.pop();
                    let _ = self.rebuild();
                    return Err(e);
                }
            }
            Command::Undo => {
                self.history.pop();
                self.rebuild()?;
            }
            Command::ExportStl(path) => {
                std::fs::write(&path, stl_binary(&self.mesh)).map_err(|e| format!("{path}: {e}"))?;
                self.status = format!("Saved {} triangles to {path}", self.mesh.tris.len());
            }
        }
        Ok(())
    }

    /// Replay the history through the kernel.
    pub fn rebuild(&mut self) -> Result<(), String> {
        let mut sketch: Option<Region2> = None;
        let mut mesh = TriMesh::default();
        for f in &self.history {
            match *f {
                Feature::Rect { x0, y0, x1, y1 } => {
                    let (ax, bx) = (x0.min(x1), x0.max(x1));
                    let (ay, by) = (y0.min(y1), y0.max(y1));
                    if bx - ax < 1e-6 || by - ay < 1e-6 {
                        return Err("rectangle has zero size".into());
                    }
                    let pts = [Vec2::new(ax, ay), Vec2::new(bx, ay), Vec2::new(bx, by), Vec2::new(ax, by)];
                    sketch = Some(Region2 { outer: Loop2::polygon(&pts), holes: vec![] });
                }
                Feature::Extrude { depth } => {
                    let region = sketch.take().ok_or("extrude needs a sketch first")?;
                    if depth.abs() < 1e-6 {
                        return Err("extrude depth is zero".into());
                    }
                    let (s, e) = if depth > 0.0 { (0.0, depth) } else { (depth, 0.0) };
                    let bodies = solidcraft_kernel::extrude(&Plane::XY, &[region], s, e).map_err(|e| e.to_string())?;
                    for b in &bodies {
                        let m = b.mesh(&solidcraft_kernel::display_tolerance(100.0)).map_err(|e| e.to_string())?;
                        let base = mesh.pos.len() as u32;
                        mesh.pos.extend(m.positions.iter().map(|p: &Vec3| [p.x as f32, p.y as f32, p.z as f32]));
                        mesh.tris.extend(m.triangles.iter().map(|t| [t[0] + base, t[1] + base, t[2] + base]));
                    }
                }
            }
        }
        self.mesh = mesh;
        self.status = format!("{} features, {} triangles", self.history.len(), self.mesh.tris.len());
        Ok(())
    }

    /// Outline of a pending (not yet extruded) rectangle, for display.
    pub fn open_sketch(&self) -> Option<[f64; 4]> {
        match self.history.last() {
            Some(Feature::Rect { x0, y0, x1, y1 }) => Some([*x0, *y0, *x1, *y1]),
            _ => None,
        }
    }
}

/// Parse CLI words into commands: `rect X0 Y0 X1 Y1`, `extrude D`, `stl PATH`, `undo`.
pub fn parse(args: &[String]) -> Result<Vec<Command>, String> {
    let mut out = Vec::new();
    let mut i = 0;
    let num = |i: usize| -> Result<f64, String> {
        args.get(i).ok_or("missing number")?.parse::<f64>().map_err(|e| format!("{e}"))
    };
    while i < args.len() {
        match args[i].as_str() {
            "rect" => {
                out.push(Command::Add(Feature::Rect { x0: num(i + 1)?, y0: num(i + 2)?, x1: num(i + 3)?, y1: num(i + 4)? }));
                i += 5;
            }
            "extrude" => {
                out.push(Command::Add(Feature::Extrude { depth: num(i + 1)? }));
                i += 2;
            }
            "stl" => {
                out.push(Command::ExportStl(args.get(i + 1).ok_or("stl needs a path")?.clone()));
                i += 2;
            }
            "undo" => {
                out.push(Command::Undo);
                i += 1;
            }
            w => return Err(format!("unknown command '{w}'")),
        }
    }
    Ok(out)
}

pub fn stl_binary(m: &TriMesh) -> Vec<u8> {
    let mut b = vec![0u8; 80];
    b[..10].copy_from_slice(b"cuba-studi");
    b.extend((m.tris.len() as u32).to_le_bytes());
    for t in &m.tris {
        let [a, c, d] = t.map(|i| m.pos[i as usize]);
        let u = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let v = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
        let mut n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-20);
        n.iter_mut().for_each(|x| *x /= l);
        for p in [n, a, c, d] {
            for x in p {
                b.extend(x.to_le_bytes());
            }
        }
        b.extend([0, 0]);
    }
    b
}
