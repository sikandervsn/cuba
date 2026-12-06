//! Cuba: extremely lightweight parametric CAD + simulation. `cuba run <json>`, `cuba mcp`, `cuba cad ...`.

mod cad;
mod fem;
mod mesh;
mod render;

use fem::{Elastic, Mat, Thermal};
use mesh::Model;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

const HELP: &str = r#"cuba sim - tiny FEA (static stress, thermal, modal) for voxelized STL parts
usage: cuba run '<json>' | cuba run spec.json | cuba mcp | cuba cad <args> | cuba schema
units: mm, N, MPa, W, degC, Hz
spec: {"model":"part.stl"|"box:LX,LY,LZ", "analysis":"static"|"thermal"|"modal",
  "material":"steel"|{"E":MPa,"nu":..,"yield":MPa,"density":kg/m3,"k":W/mK},
  "resolution":48 (voxels on longest side), "fix":["xmin",...],
  "loads":[{"region":"xmax","force":[fx,fy,fz]}],      (static; total N spread over region)
  "gravity":[0,0,-9.81],                                (static; m/s^2, optional)
  "temps":[{"region":"xmin","t":20}], "heat":[{"region":"xmax","watts":5}],   (thermal)
  "modes":4, (modal)  "png":"result.png" (optional picture), "field":"f.json" (optional per-voxel result for 3D colouring)}
regions: xmin xmax ymin ymax zmin zmax all | "box:x0,y0,z0,x1,y1,z1" (nodes inside box)
materials: steel stainless aluminum titanium copper pla petg abs nylon"#;

fn material(v: &Value) -> Result<(String, Mat), String> {
    // E MPa, nu, yield MPa, density kg/m3, k W/mK
    let p = |n: &str, e, nu, y, d, k| Ok((n.to_string(), Mat { e, nu, yield_mpa: y, rho: d * 1e-12, k }));
    match v {
        Value::Null => p("steel", 200000.0, 0.30, 250.0, 7850.0, 50.0),
        Value::String(s) => match s.to_lowercase().as_str() {
            "steel" => p("steel", 200000.0, 0.30, 250.0, 7850.0, 50.0),
            "stainless" => p("stainless", 193000.0, 0.29, 215.0, 8000.0, 16.0),
            "aluminum" | "aluminium" => p("aluminum 6061-T6", 68900.0, 0.33, 276.0, 2700.0, 167.0),
            "titanium" => p("titanium Ti-6Al-4V", 113800.0, 0.342, 880.0, 4430.0, 6.7),
            "copper" => p("copper", 117000.0, 0.34, 70.0, 8960.0, 400.0),
            "pla" => p("PLA", 3500.0, 0.36, 50.0, 1240.0, 0.13),
            "petg" => p("PETG", 2100.0, 0.38, 50.0, 1270.0, 0.2),
            "abs" => p("ABS", 2300.0, 0.35, 40.0, 1040.0, 0.17),
            "nylon" => p("nylon PA12", 1700.0, 0.39, 48.0, 1010.0, 0.25),
            o => Err(format!("unknown material '{o}'")),
        },
        Value::Object(_) => {
            let g = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d);
            let e = v.get("E").and_then(Value::as_f64).ok_or("custom material needs E (MPa)")?;
            p("custom", e, g("nu", 0.3), g("yield", f64::INFINITY), g("density", 7850.0), g("k", 50.0))
        }
        _ => Err("material must be a name or object".into()),
    }
}

fn region(m: &Model, spec: &Value) -> Result<Vec<usize>, String> {
    let s = spec.as_str().ok_or("region must be a string")?;
    let (lo, hi) = m.bbox();
    let tol = m.h * 0.01;
    let pick: Box<dyn Fn(&[f64; 3]) -> bool> = match s {
        "all" => Box::new(|_| true),
        _ if s.starts_with("box:") => {
            let v: Vec<f64> = s[4..].split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if v.len() != 6 {
                return Err(format!("bad box region '{s}'"));
            }
            Box::new(move |p| (0..3).all(|a| p[a] >= v[a] - tol && p[a] <= v[a + 3] + tol))
        }
        _ => {
            let a = match &s[..1] { "x" => 0, "y" => 1, "z" => 2, _ => return Err(format!("bad region '{s}'")) };
            match &s[1..] {
                "min" => Box::new(move |p| p[a] <= lo[a] + tol),
                "max" => Box::new(move |p| p[a] >= hi[a] - tol),
                _ => return Err(format!("bad region '{s}'")),
            }
        }
    };
    let r: Vec<usize> = (0..m.nodes.len()).filter(|&i| pick(&m.nodes[i])).collect();
    if r.is_empty() {
        return Err(format!("region '{s}' selects no nodes (model bbox {lo:?}..{hi:?} mm)"));
    }
    Ok(r)
}

/// Nodal weights (sum 1) for spreading a total load over a region: by exposed face area when the
/// region covers whole boundary faces, else equally.
fn weights(m: &Model, nodes: &[usize]) -> Vec<(usize, f64)> {
    const F: [[usize; 4]; 6] = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [2, 3, 7, 6], [0, 4, 7, 3], [1, 2, 6, 5]];
    const D: [[isize; 3]; 6] = [[0, 0, -1], [0, 0, 1], [0, -1, 0], [0, 1, 0], [-1, 0, 0], [1, 0, 0]];
    let mut inr = vec![false; m.nodes.len()];
    nodes.iter().for_each(|&n| inr[n] = true);
    let mut w = vec![0.0; m.nodes.len()];
    for (ei, e) in m.elems.iter().enumerate() {
        let [i, j, k] = m.elem_vox[ei];
        for (f, d) in F.iter().zip(D) {
            if !m.vox(i as isize + d[0], j as isize + d[1], k as isize + d[2]) && f.iter().all(|&a| inr[e[a] as usize]) {
                f.iter().for_each(|&a| w[e[a] as usize] += 0.25);
            }
        }
    }
    let tot: f64 = nodes.iter().map(|&n| w[n]).sum();
    if tot > 0.0 {
        nodes.iter().filter(|&&n| w[n] > 0.0).map(|&n| (n, w[n] / tot)).collect()
    } else {
        nodes.iter().map(|&n| (n, 1.0 / nodes.len() as f64)).collect()
    }
}

fn arr<'a>(spec: &'a Value, k: &str) -> &'a [Value] {
    spec.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn r3(v: f64) -> f64 {
    if v == 0.0 || !v.is_finite() { return v; }
    let d = 4 - v.abs().log10().floor() as i32;
    let f = 10f64.powi(d.clamp(-10, 12));
    (v * f).round() / f
}

fn at(m: &Model, i: usize) -> Value {
    json!(m.nodes[i].iter().map(|&x| r3(x)).collect::<Vec<_>>())
}

/// Per-voxel result (index i + nx*(j + ny*k), -1 = empty) for colouring a model.
fn write_field(path: &str, m: &mesh::Model, val: &[f64], what: &str) -> Result<(), String> {
    let mut v = vec![-1.0f64; m.solid.len()];
    let [nx, ny, _] = m.dims;
    for (e, x) in m.elem_vox.iter().zip(val) { v[e[0] + nx * (e[1] + ny * e[2])] = (*x * 1e4).round() / 1e4; }
    let (lo, hi) = val.iter().fold((f64::MAX, f64::MIN), |a, x| (a.0.min(*x), a.1.max(*x)));
    let f = json!({"origin": m.origin, "h": m.h, "dims": m.dims, "min": lo, "max": hi, "what": what, "v": v});
    std::fs::write(path, f.to_string()).map_err(|e| format!("{path}: {e}"))
}

pub fn simulate(spec: &Value) -> Result<Value, String> {
    let t0 = std::time::Instant::now();
    let model = spec.get("model").and_then(Value::as_str).ok_or("missing 'model' (STL path or box:LX,LY,LZ)")?;
    let res = spec.get("resolution").and_then(Value::as_u64).unwrap_or(48).clamp(4, 400) as usize;
    let (mname, mat) = material(spec.get("material").unwrap_or(&Value::Null))?;
    let m = mesh::build(model, res)?;
    if m.elems.len() > 2_000_000 {
        return Err(format!("{} elements is too many; lower resolution", m.elems.len()));
    }
    let analysis = spec.get("analysis").and_then(Value::as_str).unwrap_or("static");
    let png = spec.get("png").and_then(Value::as_str);
    let field = spec.get("field").and_then(Value::as_str);
    let nn = m.nodes.len();
    let mass_kg = m.volume() * mat.rho * 1000.0;
    let mut out = json!({
        "analysis": analysis, "material": mname, "voxel_mm": r3(m.h), "elements": m.elems.len(),
        "nodes": nn, "volume_mm3": r3(m.volume()), "mass_kg": r3(mass_kg),
    });
    let fixed_nodes = |out: &mut Value| -> Result<Vec<bool>, String> {
        let mut fixed = vec![false; 3 * nn];
        let f = arr(spec, "fix");
        if f.is_empty() {
            return Err("static/modal need at least one 'fix' region".into());
        }
        let mut cnt = 0;
        for r in f {
            for n in region(&m, r)? {
                cnt += 1;
                fixed[3 * n..3 * n + 3].iter_mut().for_each(|x| *x = true);
            }
        }
        out["fixed_nodes"] = json!(cnt);
        Ok(fixed)
    };
    match analysis {
        "static" => {
            let fixed = fixed_nodes(&mut out)?;
            let el = Elastic::new(&mat, m.h);
            let mut f = vec![0.0; 3 * nn];
            let mut total = [0.0; 3];
            for l in arr(spec, "loads") {
                let nodes = region(&m, l.get("region").unwrap_or(&Value::Null))?;
                let fv: Vec<f64> = arr(l, "force").iter().filter_map(Value::as_f64).collect();
                if fv.len() != 3 {
                    return Err("load needs force:[fx,fy,fz] in N".into());
                }
                for (n, wt) in weights(&m, &nodes) {
                    for a in 0..3 {
                        f[3 * n + a] += fv[a] * wt;
                    }
                }
                for a in 0..3 { total[a] += fv[a]; }
            }
            if let Some(g) = spec.get("gravity").and_then(Value::as_array) {
                // m/s^2 -> mm/s^2; nodal mass in tonne gives N.
                let g: Vec<f64> = g.iter().filter_map(Value::as_f64).map(|x| x * 1000.0).collect();
                let mn = mat.rho * m.h.powi(3) / 8.0;
                for e in &m.elems {
                    for &n in e {
                        for a in 0..3.min(g.len()) {
                            f[3 * n as usize + a] += mn * g[a];
                        }
                    }
                }
                for a in 0..3.min(g.len()) { total[a] += mass_kg / 1000.0 * g[a]; }
            }
            if f.iter().all(|&x| x == 0.0) {
                return Err("no loads: give 'loads' and/or 'gravity'".into());
            }
            let mut u = vec![0.0; 3 * nn];
            let dg = el.diag(&m);
            let (it, rr) = fem::pcg(&|x, y| el.apply(&m, x, y), &dg, &f, &mut u, &fixed, 1e-8, 50_000);
            let mut ku = vec![0.0; 3 * nn];
            el.apply(&m, &u, &mut ku);
            let mut react = [0.0; 3];
            for i in 0..3 * nn {
                if fixed[i] { react[i % 3] += ku[i] - f[i]; }
            }
            let (mut dmax, mut dn) = (0.0, 0);
            for n in 0..nn {
                let d = (u[3 * n].powi(2) + u[3 * n + 1].powi(2) + u[3 * n + 2].powi(2)).sqrt();
                if d > dmax { dmax = d; dn = n; }
            }
            let vm: Vec<f64> = m.elems.iter().map(|e| el.stress(e, &u)).collect();
            let (mut smax, mut se) = (0.0, 0);
            for (i, &s) in vm.iter().enumerate() {
                if s > smax { smax = s; se = i; }
            }
            let c: [f64; 3] = std::array::from_fn(|a| m.origin[a] + (m.elem_vox[se][a] as f64 + 0.5) * m.h);
            // 99th percentile is a more robust number than a single corner voxel.
            let mut sorted = vm.clone();
            sorted.sort_by(f64::total_cmp);
            let p99 = sorted[((sorted.len() - 1) as f64 * 0.99) as usize];
            out["applied_force_N"] = json!(total.map(r3));
            out["reaction_force_N"] = json!(react.map(r3));
            out["max_displacement_mm"] = json!(r3(dmax));
            out["max_displacement_at_mm"] = at(&m, dn);
            out["max_von_mises_MPa"] = json!(r3(smax));
            out["max_von_mises_at_mm"] = json!(c.map(r3));
            out["p99_von_mises_MPa"] = json!(r3(p99));
            // Fully fixed supports create artificial stress peaks; report the peak away from them too.
            let away = m.elems.iter().zip(&vm).filter(|(e, _)| e.iter().all(|&n| !fixed[3 * n as usize])).map(|(_, &s)| s).fold(0.0, f64::max);
            out["max_von_mises_away_from_supports_MPa"] = json!(r3(away));
            out["safety_factor_away_from_supports"] = json!(r3(mat.yield_mpa / away.max(1e-300)));
            out["yield_MPa"] = json!(r3(mat.yield_mpa));
            out["safety_factor"] = json!(r3(mat.yield_mpa / smax.max(1e-300)));
            out["stress_note"] = json!("max_von_mises includes peaks at fixed supports/sharp corners (singular, mesh-dependent); away_from_supports is usually the realistic value");
            out["solver"] = json!({"cg_iterations": it, "rel_residual": r3(rr)});
            if let Some(f) = field { write_field(f, &m, &vm, "von Mises MPa")?; out["field"] = json!(f); }
            if let Some(p) = png {
                let (lo, hi) = m.bbox();
                let diag = (0..3).map(|a| (hi[a] - lo[a]).powi(2)).sum::<f64>().sqrt();
                let scale = if dmax > 0.0 { 0.05 * diag / dmax } else { 0.0 };
                render::render(&m, Some(&u), scale, &vm, 0.0, smax, p, 800, 600)?;
                out["png"] = json!(p);
                out["png_note"] = json!(format!("von Mises 0 (blue) .. {} MPa (red); deformation exaggerated x{}", r3(smax), r3(scale)));
            }
            if mat.yield_mpa / smax < 1.0 {
                out["warning"] = json!("stress exceeds yield: the part would permanently bend or break (linear result past yield is not exact)");
            }
        }
        "thermal" => {
            let th = Thermal::new(mat.k / 1000.0, m.h);
            let mut fixed = vec![false; nn];
            let mut t = vec![0.0; nn];
            let mut tsum = 0.0;
            let mut tc = 0;
            for r in arr(spec, "temps") {
                let tv = r.get("t").and_then(Value::as_f64).ok_or("temps entry needs t (degC)")?;
                for n in region(&m, r.get("region").unwrap_or(&Value::Null))? {
                    fixed[n] = true;
                    t[n] = tv;
                }
                tsum += tv;
                tc += 1;
            }
            if tc == 0 {
                return Err("thermal needs at least one 'temps' region (fixed temperature)".into());
            }
            for n in 0..nn {
                if !fixed[n] { t[n] = tsum / tc as f64; }
            }
            let mut q = vec![0.0; nn];
            for hq in arr(spec, "heat") {
                let w = hq.get("watts").and_then(Value::as_f64).ok_or("heat entry needs watts")?;
                let nodes = region(&m, hq.get("region").unwrap_or(&Value::Null))?;
                for (n, wt) in weights(&m, &nodes) { q[n] += w * wt; }
            }
            let dg = th.diag(&m);
            let (it, rr) = fem::pcg(&|x, y| th.apply(&m, x, y), &dg, &q, &mut t, &fixed, 1e-10, 50_000);
            let (mut tmax, mut tmin, mut ni) = (f64::MIN, f64::MAX, 0);
            for (n, &v) in t.iter().enumerate() {
                if v > tmax { tmax = v; ni = n; }
                tmin = tmin.min(v);
            }
            out["max_temp_C"] = json!(r3(tmax));
            out["max_temp_at_mm"] = at(&m, ni);
            out["min_temp_C"] = json!(r3(tmin));
            out["solver"] = json!({"cg_iterations": it, "rel_residual": r3(rr)});
            let ev: Vec<f64> = m.elems.iter().map(|e| e.iter().map(|&n| t[n as usize]).sum::<f64>() / 8.0).collect();
            if let Some(f) = field { write_field(f, &m, &ev, "temperature °C")?; out["field"] = json!(f); }
            if let Some(p) = png {
                render::render(&m, None, 0.0, &ev, tmin, tmax, p, 800, 600)?;
                out["png"] = json!(p);
                out["png_note"] = json!(format!("temperature {} (blue) .. {} C (red)", r3(tmin), r3(tmax)));
            }
        }
        "modal" => {
            let fixed = fixed_nodes(&mut out)?;
            let el = Elastic::new(&mat, m.h);
            let mut mass = vec![0.0; 3 * nn];
            let mn = mat.rho * m.h.powi(3) / 8.0;
            for e in &m.elems {
                for &n in e {
                    for a in 0..3 { mass[3 * n as usize + a] += mn; }
                }
            }
            let k = spec.get("modes").and_then(Value::as_u64).unwrap_or(4).clamp(1, 12) as usize;
            let modes = fem::modal(&el, &m, &mass, &fixed, k);
            out["frequencies_Hz"] = json!(modes.iter().map(|(l, _)| r3(l.max(0.0).sqrt() / (2.0 * std::f64::consts::PI))).collect::<Vec<_>>());
            if let Some((_, phi)) = modes.first() {
                let mag = |n: usize| (phi[3 * n].powi(2) + phi[3 * n + 1].powi(2) + phi[3 * n + 2].powi(2)).sqrt();
                let ev: Vec<f64> = m.elems.iter().map(|e| e.iter().map(|&n| mag(n as usize)).sum::<f64>() / 8.0).collect();
                let top = ev.iter().cloned().fold(1e-300, f64::max);
                if let Some(f) = field { write_field(f, &m, &ev.iter().map(|v| v / top).collect::<Vec<_>>(), "mode 1 relative motion")?; out["field"] = json!(f); }
              if let Some(p) = png {
                let vmax = ev.iter().cloned().fold(0.0, f64::max);
                let dmax = (0..nn).map(mag).fold(0.0, f64::max);
                let (lo, hi) = m.bbox();
                let diag = (0..3).map(|a| (hi[a] - lo[a]).powi(2)).sum::<f64>().sqrt();
                render::render(&m, Some(phi), 0.1 * diag / dmax.max(1e-300), &ev, 0.0, vmax, p, 800, 600)?;
                out["png"] = json!(p);
                out["png_note"] = json!("mode 1 shape, coloured by relative motion");
              }
            }
        }
        o => return Err(format!("unknown analysis '{o}' (static|thermal|modal)")),
    }
    out["time_ms"] = json!(t0.elapsed().as_millis() as u64);
    Ok(out)
}

fn schema() -> Value {
    let region = json!({"type":"string","description":"xmin|xmax|ymin|ymax|zmin|zmax|all|box:x0,y0,z0,x1,y1,z1 (mm)"});
    json!({
        "type":"object","required":["model"],
        "properties":{
            "model":{"type":"string","description":"STL path (mm) or box:LX,LY,LZ"},
            "analysis":{"type":"string","enum":["static","thermal","modal"]},
            "material":{"description":"steel|stainless|aluminum|titanium|copper|pla|petg|abs|nylon or {E MPa,nu,yield MPa,density kg/m3,k W/mK}"},
            "resolution":{"type":"integer","description":"voxels along longest side, default 48"},
            "fix":{"type":"array","items":region},
            "loads":{"type":"array","items":{"type":"object","properties":{"region":region,"force":{"type":"array","items":{"type":"number"},"description":"total N [fx,fy,fz]"}}}},
            "gravity":{"type":"array","items":{"type":"number"},"description":"m/s^2"},
            "temps":{"type":"array","items":{"type":"object","properties":{"region":region,"t":{"type":"number"}}}},
            "heat":{"type":"array","items":{"type":"object","properties":{"region":region,"watts":{"type":"number"}}}},
            "modes":{"type":"integer"},
            "png":{"type":"string","description":"optional output picture path"}
        }
    })
}

fn mcp() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(req) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = req.get("id").cloned() else { continue }; // notification
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let result = match method {
            "initialize" => json!({
                "protocolVersion": req.pointer("/params/protocolVersion").cloned().unwrap_or(json!("2025-06-18")),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "cuba", "version": env!("CARGO_PKG_VERSION")}
            }),
            "ping" => json!({}),
            "tools/list" => json!({"tools": [{
                "name": "fea_simulate",
                "description": format!("Run FEA on a part (STL exported from CAD, e.g. SolidCraft file.export_stl). Returns JSON results.\n{HELP}"),
                "inputSchema": schema()
            }]}),
            "tools/call" => {
                let args = req.pointer("/params/arguments").cloned().unwrap_or(json!({}));
                match simulate(&args) {
                    Ok(v) => json!({"content":[{"type":"text","text": v.to_string()}]}),
                    Err(e) => json!({"content":[{"type":"text","text": e}], "isError": true}),
                }
            }
            _ => {
                let msg = json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"method not found"}});
                let _ = writeln!(stdout, "{msg}");
                let _ = stdout.flush();
                continue;
            }
        };
        let _ = writeln!(stdout, "{}", json!({"jsonrpc":"2.0","id":id,"result":result}));
        let _ = stdout.flush();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("mcp") => {
            if !cad::mcp_proxy() {
                mcp()
            }
        }
        Some("cad") => std::process::exit(cad::passthrough(&args[2..])),
        Some("schema") => println!("{}", serde_json::to_string_pretty(&schema()).unwrap_or_default()),
        Some("run" | "sim") if args.len() > 2 => {
            let a = &args[2];
            let text = if a.trim_start().starts_with('{') { a.clone() } else {
                std::fs::read_to_string(a).unwrap_or_else(|e| { eprintln!("{a}: {e}"); std::process::exit(2) })
            };
            let spec: Value = serde_json::from_str(&text).unwrap_or_else(|e| { eprintln!("bad JSON: {e}"); std::process::exit(2) });
            match simulate(&spec) {
                Ok(v) => println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default()),
                Err(e) => { eprintln!("error: {e}"); std::process::exit(1) }
            }
        }
        _ => println!("{HELP}"),
    }
}
