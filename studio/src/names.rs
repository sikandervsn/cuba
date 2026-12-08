//! Stable names for faces and edges, so a fillet, shell or face edit finds the same edges and
//! faces after an earlier step changes (topological naming).
//!
//! Every kernel operation Cuba uses reports exact history: for each face of its result, the
//! operand faces (or edges, profile segments, caps) it came from. Walking the steps, each face is
//! named after what made it: `F3.s2` is the side swept from segment 2 of step 3's profile,
//! `F0.f4` face 4 of the box step 0 made, `F5.r[F0.f2|F0.f4]` the round step 5 made along the
//! edge between those two faces. A face that keeps or trims an earlier face keeps its name. An
//! edge is named by the two faces it separates.
//!
//! A pick stores its point (as in 1.0) and, once built, its name. On rebuild the name is looked up
//! first; if the name is gone, the stored point is used if it still lies on an edge or face; if
//! that misses too, the nearest one is taken and the step reports a warning to check it.

use crate::model::{Feature, Item, TriMesh};
use solidcore_record::Vec3;
use solidcraft_kernel::history::FaceOrigin;
use solidcraft_kernel::Body;

/// Names of `out`'s faces, made by step `i` from `prev` (the solid before it, with its face
/// names). `None` when the step's history is missing or doesn't fit.
pub fn step_names(i: usize, f: &Feature, prev: Option<(&Body, &[String])>, out: &Body) -> Option<Vec<String>> {
    let h = out.history()?;
    if h.faces.len() != out.face_count() { return None; }
    let whole_repeat = matches!(f, Feature::Pattern { features, .. } | Feature::CircularPattern { features, .. } | Feature::Mirror { features, .. } if features.is_empty());
    let prev_edges: Option<Vec<String>> = prev.map(|(b, n)| edge_names(b, n));
    let name = |o: &FaceOrigin| -> String {
        match *o {
            FaceOrigin::Face { operand, face } => match prev {
                None => format!("F{i}.f{face}"),
                Some((_, pn)) if operand == 0 => pn.get(face).cloned().unwrap_or_else(|| format!("F{i}.?{face}")),
                Some((_, pn)) if whole_repeat => format!("F{i}#{operand}:{}", pn.get(face).map_or("?", |s| s.as_str())),
                Some(_) => format!("F{i}.o{operand}f{face}"),
            },
            FaceOrigin::Profile { segment } => format!("F{i}.s{segment}"),
            FaceOrigin::Cap { end } => format!("F{i}.c{}", end as u8),
            FaceOrigin::Edge { operand, edge } => match &prev_edges {
                Some(pe) if operand == 0 => format!("F{i}.r[{}]", pe.get(edge).map_or("?", |s| s.as_str())),
                _ => format!("F{i}.e{operand}:{edge}"),
            },
            FaceOrigin::Offset { operand, face } => match prev {
                Some((_, pn)) if operand == 0 => format!("F{i}.off[{}]", pn.get(face).map_or("?", |s| s.as_str())),
                _ => format!("F{i}.off{operand}:{face}"),
            },
        }
    };
    Some(h.faces.iter().enumerate().map(|(k, fp)| {
        let mut parts: Vec<String> = fp.origins.iter().map(&name).collect();
        parts.sort();
        parts.dedup();
        if parts.is_empty() { format!("F{i}.g{k}") } else { parts.join("+") }
    }).collect())
}

/// Each edge's name: the names of the faces on either side, sorted.
pub fn edge_names(b: &Body, faces: &[String]) -> Vec<String> {
    let t = b.topology();
    (0..t.edge_count()).map(|e| {
        let mut n: Vec<&str> = t.edge_faces(e).iter().map(|&f| faces.get(f).map_or("?", |s| s.as_str())).collect();
        n.sort();
        n.join("|")
    }).collect()
}

fn dist(a: Vec3, b: Vec3) -> f64 { ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt() }
fn v3(a: [f64; 3]) -> Vec3 { Vec3::new(a[0], a[1], a[2]) }
fn arr(v: Vec3) -> [f64; 3] { [v.x, v.y, v.z] }

/// Picks of a step: (edges or faces, their points, their names).
fn picks(f: &mut Feature) -> Option<(bool, &mut Vec<[f64; 3]>, &mut Vec<String>)> {
    match f {
        Feature::Fillet { edges, names, .. } | Feature::Chamfer { edges, names, .. } => Some((true, edges, names)),
        Feature::Shell { open: faces, names, .. } | Feature::PushPull { faces, names, .. } | Feature::Draft { faces, names, .. } | Feature::DeleteFace { faces, names } => Some((false, faces, names)),
        _ => None,
    }
}

/// One face of `m` per face index: a point on it (the middle of its largest triangle).
fn face_points(m: &TriMesh, nf: usize) -> Vec<Option<Vec3>> {
    let mut best: Vec<(f64, Option<Vec3>)> = vec![(-1.0, None); nf];
    for (t, &f) in m.tris.iter().zip(&m.tri_face) {
        let p = t.map(|i| m.pos[i as usize].map(|x| x as f64));
        let (u, w) = ([p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]], [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]]);
        let a = ((u[1] * w[2] - u[2] * w[1]).powi(2) + (u[2] * w[0] - u[0] * w[2]).powi(2) + (u[0] * w[1] - u[1] * w[0]).powi(2)).sqrt();
        if let Some(slot) = best.get_mut(f as usize) {
            if a > slot.0 { *slot = (a, Some(Vec3::new((p[0][0] + p[1][0] + p[2][0]) / 3.0, (p[0][1] + p[1][1] + p[2][1]) / 3.0, (p[0][2] + p[1][2] + p[2][2]) / 3.0))); }
        }
    }
    best.into_iter().map(|b| b.1).collect()
}

/// Step `i` with its picks found on `body` (the solid before it, faces named `fnames` if known):
/// the step to build (points moved onto the edges and faces they name, names filled in), and a
/// warning when a pick had to fall back to the nearest edge or face. `None`: nothing to change.
pub fn resolve(items: &[Item], i: usize, body: &Body, fnames: Option<&[String]>) -> Result<Option<(Feature, Option<String>)>, String> {
    let mut f = items[i].f.clone();
    let Some((is_edge, pts, names)) = picks(&mut f) else { return Ok(None) };
    if pts.is_empty() { return Ok(None); }
    let ke = |e: solidcraft_kernel::KernelError| e.to_string();
    // Candidates: (name, a point on it, its index) for every edge or face of the body.
    let mesh = if is_edge { None } else {
        let m = body.mesh(&solidcraft_kernel::MeshTolerance { chord: 0.05, angle: Some(0.2) }).map_err(ke)?;
        Some(TriMesh { pos: m.positions.iter().map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect(), tris: m.triangles.clone(), tri_face: m.tri_face.clone() })
    };
    let cands: Vec<(Option<String>, Vec3, usize)> = match &mesh {
        None => {
            let ens = fnames.map(|n| edge_names(body, n));
            body.edges(0.05).map_err(ke)?.into_iter().map(|e| (ens.as_ref().and_then(|n| n.get(e.index).cloned()), e.mid, e.index)).collect()
        }
        Some(tm) => face_points(tm, body.face_count()).into_iter().enumerate().filter_map(|(k, p)| p.map(|p| (fnames.and_then(|n| n.get(k).cloned()), p, k))).collect(),
    };
    if cands.is_empty() { return Ok(None); }
    // Which candidate a point takes: an edge as the kernel's own pick takes it; a face within a
    // tenth of a millimetre (the mesh's chord error is 0.05).
    let hit = |p: Vec3| -> Option<usize> {
        let idx = match &mesh {
            None => solidcraft_kernel::blend_edges(body, &[p]).ok()?.into_iter().next()?,
            Some(tm) => crate::asm::face_within(tm, arr(p), 0.1)? as usize,
        };
        cands.iter().position(|c| c.2 == idx)
    };
    let mut warn = Vec::new();
    let mut changed = false;
    names.resize(pts.len(), String::new());
    for k in 0..pts.len() {
        let p = v3(pts[k]);
        let by_name = (!names[k].is_empty()).then(|| {
            cands.iter().enumerate().filter(|(_, c)| c.0.as_deref() == Some(names[k].as_str())).min_by(|a, b| dist(a.1 .1, p).total_cmp(&dist(b.1 .1, p))).map(|(j, _)| j)
        }).flatten();
        let pick = match by_name {
            Some(j) => Some(j),
            None => match hit(p) {
                Some(j) => Some(j),
                None => {
                    let j = cands.iter().enumerate().min_by(|a, b| dist(a.1 .1, p).total_cmp(&dist(b.1 .1, p))).map(|(j, _)| j);
                    if j.is_some() { warn.push(k); }
                    j
                }
            },
        };
        let Some(j) = pick else { continue };
        let (n, q, _) = &cands[j];
        // Keep the user's own point when it still takes this very edge or face; move it otherwise.
        if by_name.is_some() || warn.last() == Some(&k) {
            if hit(p) != Some(j) && dist(p, *q) > 1e-9 { pts[k] = arr(*q); changed = true; }
        }
        if let Some(n) = n { if names[k] != *n { names[k] = n.clone(); changed = true; } }
    }
    if names.iter().all(|n| n.is_empty()) { names.clear(); }
    let warning = (!warn.is_empty()).then(|| format!(
        "{} {} it used before changed; Cuba took the nearest {} instead. Check the result and pick again if it's wrong",
        warn.len(), if is_edge { if warn.len() == 1 { "edge" } else { "edges" } } else if warn.len() == 1 { "face" } else { "faces" },
        if is_edge { "edge" } else { "face" }));
    Ok((changed || warning.is_some()).then_some((f, warning)))
}
