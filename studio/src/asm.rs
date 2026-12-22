//! Assemblies: parts placed in space and held together by mates (face on face, pin in hole).
//! Mates are solved like sketch constraints: Levenberg–Marquardt moves the free parts as little as
//! possible, so a part keeps any freedom its mates leave (a pin can still slide and spin).

use crate::model::{Item, TriMesh};
use serde::{Deserialize, Serialize};

type V = [f64; 3];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub name: String,
    #[serde(default)]
    pub features: Vec<Item>,
    #[serde(default = "steel")]
    pub material: String,
    /// Placement: position (mm), then rotation about X, then Y, then Z (degrees).
    #[serde(default)]
    pub at: V,
    #[serde(default)]
    pub rot: V,
    /// Grounded: mates never move it.
    #[serde(default)]
    pub fixed: bool,
    #[serde(default)]
    pub hidden: bool,
}
fn steel() -> String { "steel".into() }

impl Part {
    pub fn new(name: String) -> Part { Part { name, features: vec![], material: steel(), at: [0.0; 3], rot: [0.0; 3], fixed: false, hidden: false } }
    pub fn matrix(&self) -> M { matrix(self.at, self.rot.map(f64::to_radians)) }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mate")]
pub enum Mate {
    /// Flat face of part `a` (point `fa` on it, in a's own coordinates) against a flat face of part `b`:
    /// they touch with gap `offset` and face each other; `flip` makes them face the same way (flush).
    /// `da`/`db`: the face normal (or axis) when the mate was made, in the part's own coordinates.
    /// After an edit the mate keeps to a face pointing that way, and says so if there is none,
    /// rather than jumping to whatever face is now nearest.
    Planar { a: usize, fa: V, b: usize, fb: V, #[serde(default)] offset: f64, #[serde(default)] flip: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")] da: Option<V>, #[serde(default, skip_serializing_if = "Option::is_none")] db: Option<V> },
    /// Round faces share one axis (pin in hole, shaft in bearing).
    Concentric { a: usize, fa: V, b: usize, fb: V,
        #[serde(default, skip_serializing_if = "Option::is_none")] da: Option<V>, #[serde(default, skip_serializing_if = "Option::is_none")] db: Option<V> },
}

impl Mate {
    pub fn parts(&self) -> (usize, usize) { match *self { Mate::Planar { a, b, .. } | Mate::Concentric { a, b, .. } => (a, b) } }
    pub fn parts_mut(&mut self) -> (&mut usize, &mut usize) { match self { Mate::Planar { a, b, .. } | Mate::Concentric { a, b, .. } => (a, b) } }
    pub fn picks(&self) -> (V, V, Option<V>, Option<V>) { match *self { Mate::Planar { fa, fb, da, db, .. } | Mate::Concentric { fa, fb, da, db, .. } => (fa, fb, da, db) } }
    pub fn dirs_mut(&mut self) -> (&mut Option<V>, &mut Option<V>) { match self { Mate::Planar { da, db, .. } | Mate::Concentric { da, db, .. } => (da, db) } }
    pub fn name(&self) -> &'static str { match self { Mate::Planar { flip: false, .. } => "Planar", Mate::Planar { .. } => "Flush", Mate::Concentric { .. } => "Concentric" } }
}

/// Rigid placement: rows of [R | t].
pub type M = [[f64; 4]; 3];

pub fn matrix(at: V, r: V) -> M {
    let (sx, cx, sy, cy, sz, cz) = (r[0].sin(), r[0].cos(), r[1].sin(), r[1].cos(), r[2].sin(), r[2].cos());
    // R = Rz · Ry · Rx
    [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx, at[0]],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx, at[1]],
        [-sy, cy * sx, cy * cx, at[2]],
    ]
}
pub fn apply(m: &M, p: V) -> V { [0, 1, 2].map(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + m[i][3]) }
pub fn turn(m: &M, v: V) -> V { [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2]) }
/// Inverse of a rigid placement applied to a point.
pub fn unapply(m: &M, p: V) -> V { let d = [p[0] - m[0][3], p[1] - m[1][3], p[2] - m[2][3]]; [0, 1, 2].map(|j| m[0][j] * d[0] + m[1][j] * d[1] + m[2][j] * d[2]) }
/// Column-major 4×4 as the kernel's `transform_matrix` takes it.
pub fn kernel(m: &M) -> [[f64; 4]; 4] {
    [[m[0][0], m[1][0], m[2][0], 0.0], [m[0][1], m[1][1], m[2][1], 0.0], [m[0][2], m[1][2], m[2][2], 0.0], [m[0][3], m[1][3], m[2][3], 1.0]]
}
fn euler(m: &M) -> V {
    let ry = (-m[2][0]).clamp(-1.0, 1.0).asin();
    [m[2][1].atan2(m[2][2]), ry, m[1][0].atan2(m[0][0])]
}

fn sub(a: V, b: V) -> V { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn add(a: V, b: V) -> V { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn mul(a: V, k: f64) -> V { [a[0] * k, a[1] * k, a[2] * k] }
fn dot(a: V, b: V) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V, b: V) -> V { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn unit(a: V) -> V { mul(a, 1.0 / dot(a, a).sqrt().max(1e-300)) }
fn perp(a: V) -> V { unit(if a[0].abs() < 0.9 { cross(a, [1.0, 0.0, 0.0]) } else { cross(a, [0.0, 1.0, 0.0]) }) }

/// What a mate needs from a face: a plane (point, normal) or an axis (point, direction).
#[derive(Clone, Copy, Debug)]
pub enum Geo { Plane { p: V, n: V }, Axis { p: V, d: V } }

/// A part as the mates see it: its triangles, and its exact solid when it has one.
pub type Solid<'a> = (&'a TriMesh, Option<&'a solidcraft_kernel::Body>);

fn tri_dist(q: V, a: V, b: V, c: V) -> f64 {
    let n = cross(sub(b, a), sub(c, a));
    let nn = dot(n, n);
    if nn > 1e-30 {
        let inside = [(a, b), (b, c), (c, a)].iter().all(|&(u, w)| dot(cross(sub(w, u), sub(q, u)), n) >= 0.0);
        if inside { return dot(sub(q, a), n).abs() / nn.sqrt(); }
    }
    [(a, b), (b, c), (c, a)].iter().map(|&(u, w)| {
        let e = sub(w, u);
        let t = (dot(sub(q, u), e) / dot(e, e).max(1e-30)).clamp(0.0, 1.0);
        let d = sub(q, add(u, mul(e, t)));
        dot(d, d).sqrt()
    }).fold(f64::MAX, f64::min)
}

/// Index of the face of `m` nearest to `q`.
pub fn face_at(m: &TriMesh, q: V) -> Option<u32> {
    let p = |i: u32| m.pos[i as usize].map(|x| x as f64);
    let (ti, _) = m.tris.iter().enumerate().map(|(i, t)| (i, tri_dist(q, p(t[0]), p(t[1]), p(t[2])))).min_by(|a, b| a.1.total_cmp(&b.1))?;
    m.tri_face.get(ti).copied()
}

/// The face of `m` within `tol` of `q`, if any.
pub fn face_within(m: &TriMesh, q: V, tol: f64) -> Option<u32> {
    let p = |i: u32| m.pos[i as usize].map(|x| x as f64);
    let (ti, d) = m.tris.iter().enumerate().map(|(i, t)| (i, tri_dist(q, p(t[0]), p(t[1]), p(t[2])))).min_by(|a, b| a.1.total_cmp(&b.1))?;
    if d > tol { return None; }
    m.tri_face.get(ti).copied()
}

/// The face a mate means: the nearest one of the right kind (flat or round) whose normal or axis
/// is parallel to `dir` (when known). Only when the nearest face does not fit are the others looked
/// at, so a mate whose face is still there costs no more than before.
pub fn mate_geo(part: Solid, q: V, plane: bool, dir: Option<V>) -> Result<Geo, &'static str> {
    let m = part.0;
    let fits = |g: &Geo| match (g, dir) {
        (Geo::Plane { .. }, _) if !plane => false,
        (Geo::Axis { .. }, _) if plane => false,
        (Geo::Plane { n, .. }, Some(d)) => dot(*n, unit(d)) > 0.999,
        (Geo::Axis { d: a, .. }, Some(d)) => dot(*a, unit(d)).abs() > 0.999,
        _ => true,
    };
    let near = face_at(m, q).ok_or("face not found")?;
    if let Some(g) = geo_of(part, near).filter(fits) { return Ok(g); }
    // The other faces, nearest to the picked point first.
    let p = |i: u32| m.pos[i as usize].map(|x| x as f64);
    let mut best: Vec<(f64, u32)> = Vec::new();
    for (t, f) in m.tris.iter().zip(&m.tri_face) {
        let d = tri_dist(q, p(t[0]), p(t[1]), p(t[2]));
        match best.iter_mut().find(|b| b.1 == *f) { Some(b) => { if d < b.0 { b.0 = d; } } None => best.push((d, *f)) }
    }
    best.sort_by(|a, b| a.0.total_cmp(&b.0));
    best.iter().filter(|b| b.1 != near).take(24).find_map(|b| geo_of(part, b.1).filter(fits))
        .ok_or(if plane { "its flat face is gone (no face near it points the same way): delete the mate and pick the faces again" } else { "its round face is gone (no round face near it on the same axis): delete the mate and pick the faces again" })
}

/// Face `face` as a plane or, if round, its axis: exact from the solid, else worked out from the
/// triangles (an imported mesh, or a round face held as a spline). None for a free curve.
pub fn geo_of(part: Solid, face: u32) -> Option<Geo> {
    use solidcraft_kernel::FaceSurface as S;
    let rough = geo_from_mesh(part.0, face);
    let arr = |v: solidcore_record::Vec3| [v.x, v.y, v.z];
    let mid = match rough { Some(Geo::Plane { p, .. } | Geo::Axis { p, .. }) => p, None => [0.0; 3] };
    // The point of the axis level with the middle of the face.
    let axis = |o: V, d: V| { let d = unit(d); Some(Geo::Axis { p: add(o, mul(d, dot(sub(mid, o), d))), d }) };
    match part.1.and_then(|b| solidcraft_kernel::face_surface(b, face as usize)) {
        Some(S::Plane { normal, point }) => {
            let n = unit(arr(normal.vec()));
            let n = match rough { Some(Geo::Plane { n: r, .. }) if dot(n, r) < 0.0 => mul(n, -1.0), _ => n };
            Some(Geo::Plane { p: sub(mid, mul(n, dot(sub(mid, arr(point)), n))), n })
        }
        Some(S::Cylinder { origin, axis: d, .. }) => axis(arr(origin), arr(d.vec())),
        Some(S::Cone { apex, axis: d, .. }) => axis(arr(apex), arr(d.vec())),
        Some(S::Torus { center, axis: d, .. }) => axis(arr(center), arr(d.vec())),
        Some(S::Sphere { center, .. }) => match rough { Some(Geo::Axis { d, .. }) => Some(Geo::Axis { p: arr(center), d }), g => g },
        None => rough,
    }
}

fn geo_from_mesh(m: &TriMesh, face: u32) -> Option<Geo> {
    let p = |i: u32| m.pos[i as usize].map(|x| x as f64);
    let mut ns = Vec::new();
    let mut verts = Vec::new();
    let (mut sum_n, mut cen, mut area) = ([0.0; 3], [0.0; 3], 0.0);
    for (t, f) in m.tris.iter().zip(&m.tri_face) {
        if *f != face { continue; }
        let [a, b, c] = t.map(p);
        let n2 = cross(sub(b, a), sub(c, a));
        let ar = dot(n2, n2).sqrt() / 2.0;
        if ar < 1e-12 { continue; }
        ns.push((unit(n2), ar));
        sum_n = add(sum_n, mul(n2, 0.5));
        cen = add(cen, mul(add(add(a, b), c), ar / 3.0));
        area += ar;
        verts.extend([a, b, c]);
    }
    if area <= 0.0 { return None; }
    let nbar = unit(sum_n);
    if ns.iter().all(|(n, _)| dot(*n, nbar) > 1.0 - 1e-5) { return Some(Geo::Plane { p: mul(cen, 1.0 / area), n: nbar }); }
    // Curved: the axis is the direction most perpendicular to every normal (smallest eigenvector of Σ a·n nᵀ).
    let mut mm = [[0.0; 3]; 3];
    for (n, a) in &ns { for i in 0..3 { for j in 0..3 { mm[i][j] += a * n[i] * n[j]; } } }
    let tr = mm[0][0] + mm[1][1] + mm[2][2];
    let mut d = ns.iter().map(|(n, _)| cross(ns[0].0, *n)).max_by(|a, b| dot(*a, *a).total_cmp(&dot(*b, *b))).map(unit).unwrap_or([0.0, 0.0, 1.0]);
    for _ in 0..100 { d = unit([0, 1, 2].map(|i| tr * d[i] - (mm[i][0] * d[0] + mm[i][1] * d[1] + mm[i][2] * d[2]))); }
    // Centre: circle fit of the vertices seen along the axis.
    let (u, w) = { let u = perp(d); (u, cross(d, u)) };
    let (mut a, mut rhs, mut along) = ([0.0; 9], [0.0; 3], 0.0);
    for v in &verts {
        let (x, y) = (dot(*v, u), dot(*v, w));
        let z = x * x + y * y;
        let r = [x, y, 1.0];
        for i in 0..3 { for j in 0..3 { a[i * 3 + j] += r[i] * r[j]; } rhs[i] -= r[i] * z; }
        along += dot(*v, d);
    }
    if !crate::sketch::gauss(&mut a, &mut rhs, 3) { return None; }
    // A straight-sided face that is not part of a circle (a blade, a cam) has no axis.
    if ns.iter().all(|(n, _)| dot(*n, d).abs() < 1e-3) {
        let far = |v: &V| (dot(*v, u) + rhs[0] / 2.0).hypot(dot(*v, w) + rhs[1] / 2.0);
        let (lo, hi) = verts.iter().map(far).fold((f64::MAX, 0.0f64), |a, r| (a.0.min(r), a.1.max(r)));
        // Three or four lines along the face always fit some circle: too few to tell.
        let mut lines: Vec<(i64, i64)> = verts.iter().map(|v| ((dot(*v, u) * 1e3).round() as i64, (dot(*v, w) * 1e3).round() as i64)).collect();
        lines.sort_unstable();
        lines.dedup_by(|a, b| (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1);
        if hi - lo > 1e-4 * hi + 1e-4 || lines.len() < 5 { return None; }
    }
    let c = add(add(mul(u, -rhs[0] / 2.0), mul(w, -rhs[1] / 2.0)), mul(d, along / verts.len() as f64));
    Some(Geo::Axis { p: c, d })
}

fn world(g: Geo, m: &M) -> Geo {
    match g { Geo::Plane { p, n } => Geo::Plane { p: apply(m, p), n: turn(m, n) }, Geo::Axis { p, d } => Geo::Axis { p: apply(m, p), d: turn(m, d) } }
}

/// Mate residuals for world-space faces.
fn residuals(mates: &[Mate], geos: &[(Geo, Geo)], mats: &[M], out: &mut Vec<f64>) {
    out.clear();
    for (mt, (ga, gb)) in mates.iter().zip(geos) {
        let (a, b) = mt.parts();
        match (mt, world(*ga, &mats[a]), world(*gb, &mats[b])) {
            (Mate::Planar { offset, flip, .. }, Geo::Plane { p: pa, n: na }, Geo::Plane { p: pb, n: nb }) => {
                let s = if *flip { -1.0 } else { 1.0 };
                out.extend((0..3).map(|i| 10.0 * (nb[i] + s * na[i])));
                out.push(dot(sub(pb, pa), na) - offset);
            }
            (_, Geo::Axis { p: pa, d: da }, Geo::Axis { p: pb, d: db }) => {
                out.extend(cross(db, da).map(|x| 10.0 * x));
                let r = sub(pb, pa);
                out.extend(sub(r, mul(da, dot(r, da))));
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report { pub ok: bool, pub dof: usize }

/// Move the free parts as little as possible so every mate holds. `meshes[i]` is part i in its own coordinates.
///
/// Parts turn only as far as the faces' directions need, then slide into place; both at once only when
/// that is not enough (linkages). Solved together from the start, two faces already level but far apart
/// were brought together by tilting both parts, since a small turn moves a far face a long way.
/// `hold`: the part that stays put when nothing it is mated to is pinned (the first one picked, or the one dragged).
pub fn solve(parts: &mut [Part], mates: &[Mate], meshes: &[Solid], hold: Option<usize>) -> Result<Report, String> {
    let mut geos = Vec::new();
    for (k, mt) in mates.iter().enumerate() {
        let (a, b) = mt.parts();
        let (fa, fb, da, db) = mt.picks();
        if a >= parts.len() || b >= parts.len() || a == b { return Err(format!("mate {}: needs two different parts", k + 1)); }
        let want_plane = matches!(mt, Mate::Planar { .. });
        let side = |i: usize, f: V, d: Option<V>| -> Result<Geo, String> {
            let m = *meshes.get(i).ok_or(format!("mate {}: face not found on {}", k + 1, parts[i].name))?;
            match mate_geo(m, f, want_plane, d) {
                Ok(g) => Ok(g),
                // A new mate on the wrong kind of face: say what it needs.
                Err(_) if d.is_none() => Err(format!("mate {}: {} needs {} faces", k + 1, mt.name(), if want_plane { "flat" } else { "round" })),
                Err(e) => Err(format!("mate {} ({} on {}): {e}", k + 1, mt.name(), parts[i].name)),
            }
        };
        geos.push((side(a, fa, da)?, side(b, fb, db)?));
    }
    let free: Vec<usize> = (0..parts.len()).filter(|&i| !parts[i].fixed && mates.iter().any(|m| { let (a, b) = m.parts(); a == i || b == i })).collect();
    if mates.is_empty() || free.is_empty() {
        let mut r = Vec::new();
        let mats: Vec<M> = parts.iter().map(Part::matrix).collect();
        residuals(mates, &geos, &mats, &mut r);
        return Ok(Report { ok: r.iter().all(|x| x.abs() < 1e-6), dof: 0 });
    }
    // The held part's group, if nothing in it is pinned.
    let held = hold.filter(|h| free.contains(h)).filter(|&h| {
        let mut g = vec![h];
        let mut k = 0;
        while k < g.len() {
            for m in mates { let (a, b) = m.parts(); for (p, q) in [(a, b), (b, a)] { if p == g[k] && !g.contains(&q) { g.push(q); } } }
            k += 1;
        }
        g.iter().all(|&i| !parts[i].fixed)
    });
    // Faces pointing the wrong way sit on a maximum of the residual: turn them over first.
    for (mt, (ga, gb)) in mates.iter().zip(&geos) {
        let (Mate::Planar { a, b, flip, .. }, Geo::Plane { p: pa, n: na }, Geo::Plane { p: pb, n: nb }) = (mt, ga, gb) else { continue };
        let (ma, mb) = (parts[*a].matrix(), parts[*b].matrix());
        let s = if *flip { 1.0 } else { -1.0 };
        let (mover, cur, pivot, tgt) = if free.contains(b) && !(held == Some(*b) && free.contains(a)) { (*b, turn(&mb, *nb), apply(&mb, *pb), mul(turn(&ma, *na), s)) }
            else if free.contains(a) { (*a, turn(&ma, *na), apply(&ma, *pa), mul(turn(&mb, *nb), s)) } else { continue };
        if dot(cur, tgt) >= 0.0 { continue; }
        let ax = { let c = cross(cur, tgt); if dot(c, c) < 1e-12 { perp(cur) } else { unit(c) } };
        let ang = dot(cur, tgt).clamp(-1.0, 1.0).acos();
        let q = matrix([0.0; 3], [0.0; 3]);
        let q = rodrigues(&q, ax, ang);
        let m = parts[mover].matrix();
        let mut r = [[0.0; 4]; 3];
        for i in 0..3 { for j in 0..3 { r[i][j] = (0..3).map(|k| q[i][k] * m[k][j]).sum(); } }
        let t = add(turn(&q, sub([m[0][3], m[1][3], m[2][3]], pivot)), pivot);
        for i in 0..3 { r[i][3] = t[i]; }
        parts[mover].at = t.map(tidy);
        parts[mover].rot = euler(&r).map(|a| tidy(a.to_degrees()));
    }
    let n = free.len() * 6;
    let mut x: Vec<f64> = free.iter().flat_map(|&i| { let p = &parts[i]; [p.at[0], p.at[1], p.at[2], p.rot[0].to_radians(), p.rot[1].to_radians(), p.rot[2].to_radians()] }).collect();
    let base: Vec<M> = parts.iter().map(Part::matrix).collect();
    let mats_of = |x: &[f64]| { let mut m = base.clone(); for (k, &i) in free.iter().enumerate() { let v = &x[k * 6..k * 6 + 6]; m[i] = matrix([v[0], v[1], v[2]], [v[3], v[4], v[5]]); } m };
    let mut r = Vec::new();
    residuals(mates, &geos, &mats_of(&x), &mut r);
    let cost = |r: &[f64]| r.iter().map(|v| v * v).sum::<f64>();
    let mut c = cost(&r);
    // Rows that only depend on which way the faces point.
    let turns: Vec<bool> = mates.iter().flat_map(|m| (0..if matches!(m, Mate::Planar { .. }) { 4 } else { 6 }).map(|i| i < 3)).collect();
    let mut jac = vec![0.0; r.len() * n];
    let mut r2 = Vec::new();
    for phase in 0..3 {
        // 0: turn only, for the directions; 1: slide only; 2: everything.
        let (start, cols): (Vec<f64>, Vec<usize>) = (x.clone(), (0..n).filter(|j| match phase { 0 => j % 6 >= 3, 1 => j % 6 < 3, _ => true } && (phase == 2 || held != Some(free[j / 6]))).collect());
        let res = |x: &[f64], out: &mut Vec<f64>| { residuals(mates, &geos, &mats_of(x), out); if phase == 0 && out.len() == turns.len() { for (v, t) in out.iter_mut().zip(&turns) { if !t { *v = 0.0; } } } };
        let w = cols.len();
        res(&x, &mut r);
        c = cost(&r);
        let mut lam = 1e-3;
        for _ in 0..300 {
            if c < 1e-20 || w == 0 { break; }
            let m = r.len();
            for (j, &cj) in cols.iter().enumerate() {
                let h = 1e-7;
                let mut xp = x.clone();
                xp[cj] += h;
                res(&xp, &mut r2);
                for i in 0..m { jac[i * w + j] = (r2[i] - r[i]) / h; }
            }
            let mut stepped = false;
            for _ in 0..12 {
                let mut a = vec![0.0; w * w];
                let mut g = vec![0.0; w];
                for i in 0..m { for p in 0..w { let jp = jac[i * w + p]; if jp == 0.0 { continue; } g[p] -= jp * r[i]; for q in 0..w { a[p * w + q] += jp * jac[i * w + q]; } } }
                for p in 0..w { a[p * w + p] += lam; }
                if !crate::sketch::gauss(&mut a, &mut g, w) { lam *= 10.0; continue; }
                let mut xt = x.clone();
                for (&cj, d) in cols.iter().zip(&g) { xt[cj] += d; }
                res(&xt, &mut r2);
                let ct = cost(&r2);
                if ct < c { x = xt; std::mem::swap(&mut r, &mut r2); c = ct; lam = (lam / 3.0).max(1e-12); stepped = true; break; }
                lam *= 4.0;
            }
            if !stepped { break; }
        }
        // Sliding alone cannot do it: let the last phase start from where the parts were.
        if phase == 1 && c >= 1e-12 { x = start; }
        if phase == 1 && c < 1e-20 { break; }
    }
    let m = r.len();
    jac.resize(m * n, 0.0);
    for j in 0..n {
        let mut xp = x.clone();
        xp[j] += 1e-7;
        residuals(mates, &geos, &mats_of(&xp), &mut r2);
        for i in 0..m { jac[i * n + j] = (r2[i] - r[i]) / 1e-7; }
    }
    let rank = crate::sketch::rank(jac, m, n);
    for (k, &i) in free.iter().enumerate() {
        let v = &x[k * 6..k * 6 + 6];
        let m = matrix([v[0], v[1], v[2]], [v[3], v[4], v[5]]);
        parts[i].at = [v[0], v[1], v[2]].map(tidy);
        parts[i].rot = euler(&m).map(|a| tidy(a.to_degrees()));
    }
    Ok(Report { ok: c < 1e-10, dof: n.saturating_sub(rank) })
}

/// Remember which way each mate's faces point (once, when the mate is made), so later edits keep it on them.
pub fn pin_dirs(mates: &mut [Mate], meshes: &[Solid]) {
    for mt in mates.iter_mut() {
        let (a, b) = mt.parts();
        let (fa, fb, _, _) = mt.picks();
        // The face the mate uses, which is not always the one nearest to the click.
        let plane = matches!(mt, Mate::Planar { .. });
        let dir = |i: usize, f: V| meshes.get(i).and_then(|m| mate_geo(*m, f, plane, None).ok()).map(|g| match g { Geo::Plane { n, .. } => n, Geo::Axis { d, .. } => d });
        let (na, nb) = (dir(a, fa), dir(b, fb));
        let (da, db) = mt.dirs_mut();
        if da.is_none() { *da = na; }
        if db.is_none() { *db = nb; }
    }
}

/// `m` rotated by `ang` about unit axis `k` (applied after m).
fn rodrigues(m: &M, k: V, ang: f64) -> M {
    let (s, c) = ang.sin_cos();
    let kx = [[0.0, -k[2], k[1]], [k[2], 0.0, -k[0]], [-k[1], k[0], 0.0]];
    let mut q = [[0.0; 3]; 3];
    for i in 0..3 { for j in 0..3 { q[i][j] = if i == j { 1.0 } else { 0.0 } + s * kx[i][j] + (1.0 - c) * (0..3).map(|l| kx[i][l] * kx[l][j]).sum::<f64>(); } }
    let mut r = [[0.0; 4]; 3];
    for i in 0..3 { for j in 0..3 { r[i][j] = (0..3).map(|l| q[i][l] * m[l][j]).sum(); } r[i][3] = m[i][3]; }
    r
}

/// To a millionth, and solver dust (or minus zero) as plain 0.
fn tidy(a: f64) -> f64 { if a.abs() < 5e-6 { 0.0 } else { (a * 1e6).round() / 1e6 } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matrix_round_trip() {
        let r = [0.3, -0.7, 1.9];
        let m = matrix([1.0, 2.0, 3.0], r);
        let e = euler(&m);
        for i in 0..3 { assert!((e[i] - r[i]).abs() < 1e-12); }
        let p = [4.0, -5.0, 6.0];
        let b = unapply(&m, apply(&m, p));
        for i in 0..3 { assert!((b[i] - p[i]).abs() < 1e-12); }
    }
}
