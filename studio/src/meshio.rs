//! Triangle-mesh import: STL (binary or ASCII) and 3MF (zip + XML), into kernel mesh bodies.

type Tri = [[f64; 3]; 3];

/// Read every triangle of an STL or 3MF file, in mm.
pub fn read_triangles(path: &str) -> Result<Vec<Tri>, String> {
    let data = crate::plat::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let low = path.to_ascii_lowercase();
    let tris = if low.ends_with(".3mf") { three_mf(&data)? } else { stl(&data)? };
    if tris.is_empty() { return Err(format!("no triangles in {path}")); }
    Ok(tris)
}

fn stl(d: &[u8]) -> Result<Vec<Tri>, String> {
    if d.len() >= 84 {
        let n = u32::from_le_bytes([d[80], d[81], d[82], d[83]]) as usize;
        if n > 0 && d.len() >= 84 + n * 50 && !(d.starts_with(b"solid") && d.len() != 84 + n * 50) {
            let f = |o: usize| f32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) as f64;
            return Ok((0..n).map(|i| {
                let b = 84 + i * 50 + 12;
                [0, 1, 2].map(|v| [f(b + v * 12), f(b + v * 12 + 4), f(b + v * 12 + 8)])
            }).collect());
        }
    }
    let text = String::from_utf8_lossy(d);
    let mut pts = Vec::new();
    for line in text.lines() {
        let mut w = line.split_whitespace();
        if w.next() == Some("vertex") {
            let v: Vec<f64> = w.filter_map(|x| x.parse().ok()).collect();
            if v.len() != 3 { return Err("bad STL vertex line".into()); }
            pts.push([v[0], v[1], v[2]]);
        }
    }
    Ok(pts.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect())
}

/// Files in a zip archive (stored or deflated), by name.
fn unzip(d: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let u16_ = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]) as usize;
    let u32_ = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) as usize;
    let eocd = (0..d.len().saturating_sub(21)).rev().find(|&i| d[i..].starts_with(b"PK\x05\x06")).ok_or("not a zip/3MF file")?;
    let (count, mut p) = (u16_(eocd + 10), u32_(eocd + 16));
    let mut out = Vec::new();
    for _ in 0..count {
        if p + 46 > d.len() || !d[p..].starts_with(b"PK\x01\x02") { return Err("broken zip directory".into()); }
        let (method, csize, nlen, xlen, clen, local) = (u16_(p + 10), u32_(p + 20), u16_(p + 28), u16_(p + 30), u16_(p + 32), u32_(p + 42));
        let name = String::from_utf8_lossy(d.get(p + 46..p + 46 + nlen).ok_or("broken zip entry name")?).into_owned();
        p += 46 + nlen + xlen + clen;
        if local + 30 > d.len() || !d[local..].starts_with(b"PK\x03\x04") { return Err("broken zip entry".into()); }
        let start = local + 30 + u16_(local + 26) + u16_(local + 28);
        let raw = d.get(start..start + csize).ok_or("truncated zip entry")?;
        let body = match method {
            0 => raw.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, 512 << 20).map_err(|e| format!("inflate: {e:?}"))?,
            m => return Err(format!("zip method {m} not supported")),
        };
        out.push((name, body));
    }
    Ok(out)
}

fn attr(tag: &str, key: &str) -> Option<String> {
    let k = format!(" {key}=\"");
    let i = tag.find(&k)? + k.len();
    Some(tag[i..].split('"').next()?.to_string())
}

type Objs = std::collections::HashMap<String, (Vec<Tri>, Vec<(String, [f64; 12])>)>;
const IDENT: [f64; 12] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

/// Objects of one model part, keyed "file#id" (components may point into other parts with p:path).
fn parse_model(file: &str, xml: &str, objs: &mut Objs, build: &mut Vec<(String, [f64; 12])>) -> f64 {
    let unit = match xml.find("<model").and_then(|i| attr(&xml[i..xml[i..].find('>').map(|k| i + k).unwrap_or(xml.len())], "unit")).as_deref() {
        Some("inch") => 25.4, Some("centimeter") => 10.0, Some("meter") => 1000.0, Some("micron") => 0.001, Some("foot") => 304.8, _ => 1.0,
    };
    let tf = |t: &str| attr(t, "transform").map(|s| { let v: Vec<f64> = s.split_whitespace().filter_map(|x| x.parse().ok()).collect(); if v.len() == 12 { let mut a = [0.0; 12]; a.copy_from_slice(&v); a } else { IDENT } }).unwrap_or(IDENT);
    let key = |t: &str, id: String| format!("{}#{id}", attr(t, "p:path").map(|p| p.trim_start_matches('/').to_string()).unwrap_or_else(|| file.to_string()));
    let num = |t: &str, k: &str| attr(t, k).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0) * unit;
    let (mut cur, mut verts, mut tris, mut comps) = (String::new(), Vec::<[f64; 3]>::new(), Vec::<Tri>::new(), Vec::new());
    for raw in xml.split('<').skip(1) {
        let tag = raw.split('>').next().unwrap_or("");
        let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
        let close = tag.starts_with('/');
        let local = name.rsplit(':').next().unwrap_or(name);
        match (close, local) {
            (false, "object") => { cur = format!("{file}#{}", attr(tag, "id").unwrap_or_default()); verts.clear(); tris.clear(); comps.clear(); }
            (false, "vertex") => verts.push([num(tag, "x"), num(tag, "y"), num(tag, "z")]),
            (false, "triangle") => {
                let ix = |k| attr(tag, k).and_then(|s| s.parse::<usize>().ok());
                if let (Some(a), Some(b), Some(c)) = (ix("v1"), ix("v2"), ix("v3")) {
                    if a.max(b).max(c) < verts.len() { tris.push([verts[a], verts[b], verts[c]]); }
                }
            }
            (false, "component") => if let Some(id) = attr(tag, "objectid") { comps.push((key(tag, id), tf(tag))); },
            (true, "object") => { objs.insert(cur.clone(), (std::mem::take(&mut tris), std::mem::take(&mut comps))); }
            (false, "item") => if let Some(id) = attr(tag, "objectid") { build.push((key(tag, id), tf(tag))); },
            _ => {}
        }
    }
    unit
}

fn ap(m: &[f64; 12], p: [f64; 3]) -> [f64; 3] { [p[0] * m[0] + p[1] * m[3] + p[2] * m[6] + m[9], p[0] * m[1] + p[1] * m[4] + p[2] * m[7] + m[10], p[0] * m[2] + p[1] * m[5] + p[2] * m[8] + m[11]] }

/// Apply a, then b.
fn mul(a: &[f64; 12], b: &[f64; 12]) -> [f64; 12] {
    let o = ap(b, [0.0; 3]);
    let mut r = [0.0; 12];
    for i in 0..3 { let t = ap(b, [a[i * 3], a[i * 3 + 1], a[i * 3 + 2]]); r[i * 3..i * 3 + 3].copy_from_slice(&[t[0] - o[0], t[1] - o[1], t[2] - o[2]]); }
    r[9..12].copy_from_slice(&ap(b, [a[9], a[10], a[11]]));
    r
}

fn emit(objs: &Objs, id: &str, m: &[f64; 12], depth: usize, out: &mut Vec<Tri>) {
    let Some((t, cs)) = objs.get(id) else { return };
    out.extend(t.iter().map(|tri| tri.map(|p| ap(m, p))));
    if depth < 8 { for (cid, cm) in cs { emit(objs, cid, &mul(cm, m), depth + 1, out); } }
}

/// 3MF: every build item, with nested components (also across model parts), in mm.
fn three_mf(d: &[u8]) -> Result<Vec<Tri>, String> {
    let files = unzip(d)?;
    let models: Vec<_> = files.iter().filter(|(n, _)| n.to_ascii_lowercase().ends_with(".model")).collect();
    if models.is_empty() { return Err("3MF has no model".into()); }
    let mut objs = Objs::default();
    let mut root_build = Vec::new();
    for (n, b) in &models {
        let mut build = Vec::new();
        parse_model(n.trim_start_matches('/'), &String::from_utf8_lossy(b), &mut objs, &mut build);
        if n.eq_ignore_ascii_case("3D/3dmodel.model") || root_build.is_empty() && !build.is_empty() { root_build = build; }
    }
    if root_build.is_empty() { root_build = objs.keys().map(|k| (k.clone(), IDENT)).collect(); }
    let mut out = Vec::new();
    for (id, m) in &root_build { emit(&objs, id, m, 0, &mut out); }
    Ok(out)
}

/// A kernel mesh body from triangles.
pub fn body(tris: &[Tri]) -> Result<solidcraft_kernel::Body, String> {
    // Weld corners closer than 0.5 µm and drop the slivers that collapse (float STL noise).
    let mut pos = Vec::with_capacity(tris.len());
    let mut idx = Vec::with_capacity(tris.len());
    let mut seen: std::collections::HashMap<[i64; 3], u32> = Default::default();
    for t in tris {
        let ix = t.map(|p| *seen.entry(p.map(|x| (x * 1e3).round() as i64)).or_insert_with(|| { pos.push(solidcore_record::Vec3::new(p[0], p[1], p[2])); pos.len() as u32 - 1 }));
        if ix[0] == ix[1] || ix[1] == ix[2] || ix[0] == ix[2] { continue; }
        idx.push(ix);
    }
    solidcraft_kernel::mesh_body(&pos, &idx).map_err(|e| e.to_string())
}

/// A closed mesh body as a real (polyhedral) solid, so it can be cut, joined and filleted:
/// the mesh intersected with a box around it. None if the mesh is open or self-touching.
pub fn solidify(mb: &solidcraft_kernel::Body) -> Option<solidcraft_kernel::Body> {
    let m = mb.mesh(&solidcraft_kernel::MeshTolerance { chord: 0.05, angle: Some(0.2) }).ok()?;
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in &m.positions { for (k, v) in [p.x, p.y, p.z].into_iter().enumerate() { lo[k] = lo[k].min(v); hi[k] = hi[k].max(v); } }
    let pad = 1.0 + (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max) * 0.01;
    let v = |a: [f64; 3]| solidcore_record::Vec3::new(a[0], a[1], a[2]);
    let bx = solidcraft_kernel::box_solid(v(lo.map(|x| x - pad)), v(hi.map(|x| x + pad))).ok()?;
    // Tight coplanar tolerance first: float STL facets are rarely exactly coplanar.
    [1e-7, 1e-9].into_iter().find_map(|tol| solidcraft_kernel::faceted_boolean(&bx, &m, solidcraft_kernel::BoolOp::Intersect, tol).ok().flatten())
}
