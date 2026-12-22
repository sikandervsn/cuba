//! Sketch constraints and a small Levenberg–Marquardt solver (own code, a few KB).
//! Point refs are `[shape, i]`, line refs `[shape, segment]`, circle refs a shape index.

use crate::model::Shape2;
use serde::{Deserialize, Serialize};

pub type PRef = [usize; 2];
pub type LRef = [usize; 2];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "c")]
pub enum Con {
    Fix { p: PRef, at: [f64; 2] },
    Coincident { a: PRef, b: PRef },
    Horizontal { l: LRef },
    Vertical { l: LRef },
    Parallel { a: LRef, b: LRef },
    Perpendicular { a: LRef, b: LRef },
    Equal { a: LRef, b: LRef },
    Length { l: LRef, d: f64 },
    Distance { a: PRef, b: PRef, d: f64 },
    HDistance { a: PRef, b: PRef, d: f64 },
    VDistance { a: PRef, b: PRef, d: f64 },
    Radius { s: usize, r: f64 },
    EqualRadius { a: usize, b: usize },
    Angle { a: LRef, b: LRef, deg: f64 },
    PointOnLine { p: PRef, l: LRef },
    Midpoint { p: PRef, l: LRef },
    Tangent { l: LRef, s: usize },
    /// Radius of an arc side of a polyline.
    ArcRadius { l: LRef, r: f64 },
    /// The two sides meeting at a polyline vertex are tangent (smooth joint).
    Smooth { p: PRef },
    /// The point's x (its distance from the sketch's Y axis, signed): dimensions to the origin.
    FixX { p: PRef, x: f64 },
    /// The point's y (its distance from the sketch's X axis, signed).
    FixY { p: PRef, y: f64 },
}

impl Con {
    pub fn name(&self) -> &'static str {
        match self {
            Con::Fix { .. } => "Fix", Con::Coincident { .. } => "Coincident", Con::Horizontal { .. } => "Horizontal",
            Con::Vertical { .. } => "Vertical", Con::Parallel { .. } => "Parallel", Con::Perpendicular { .. } => "Perpendicular",
            Con::Equal { .. } => "Equal length", Con::Length { .. } => "Length", Con::Distance { .. } => "Distance",
            Con::HDistance { .. } => "Horizontal distance", Con::VDistance { .. } => "Vertical distance", Con::Radius { .. } => "Radius",
            Con::EqualRadius { .. } => "Equal radius", Con::Angle { .. } => "Angle", Con::PointOnLine { .. } => "Point on line",
            Con::Midpoint { .. } => "Midpoint", Con::Tangent { .. } => "Tangent", Con::ArcRadius { .. } => "Arc radius",
            Con::Smooth { .. } => "Smooth joint", Con::FixX { .. } => "X from origin", Con::FixY { .. } => "Y from origin",
        }
    }
    /// The dimension value, if this constraint has one.
    pub fn value_mut(&mut self) -> Option<&mut f64> {
        match self {
            Con::Length { d, .. } | Con::Distance { d, .. } | Con::HDistance { d, .. } | Con::VDistance { d, .. } => Some(d),
            Con::Radius { r, .. } | Con::ArcRadius { r, .. } => Some(r),
            Con::Angle { deg, .. } => Some(deg),
            Con::FixX { x, .. } => Some(x),
            Con::FixY { y, .. } => Some(y),
            _ => None,
        }
    }
}

/// The constraint with its shape indices passed through `f`; `None` if `f` drops one of them.
pub fn remap(c: &Con, f: &dyn Fn(usize) -> Option<usize>) -> Option<Con> {
    let r = |x: [usize; 2]| f(x[0]).map(|s| [s, x[1]]);
    map_refs(c, f, &r, &r)
}

/// The constraint with shape, point and line refs passed through `fs`, `fp`, `fl`.
pub fn map_refs(c: &Con, fs: &dyn Fn(usize) -> Option<usize>, fp: &dyn Fn(PRef) -> Option<PRef>, fl: &dyn Fn(LRef) -> Option<LRef>) -> Option<Con> {
    Some(match *c {
        Con::Fix { p, at } => Con::Fix { p: fp(p)?, at },
        Con::Coincident { a, b } => Con::Coincident { a: fp(a)?, b: fp(b)? },
        Con::Horizontal { l } => Con::Horizontal { l: fl(l)? },
        Con::Vertical { l } => Con::Vertical { l: fl(l)? },
        Con::Parallel { a, b } => Con::Parallel { a: fl(a)?, b: fl(b)? },
        Con::Perpendicular { a, b } => Con::Perpendicular { a: fl(a)?, b: fl(b)? },
        Con::Equal { a, b } => Con::Equal { a: fl(a)?, b: fl(b)? },
        Con::Length { l, d } => Con::Length { l: fl(l)?, d },
        Con::Distance { a, b, d } => Con::Distance { a: fp(a)?, b: fp(b)?, d },
        Con::HDistance { a, b, d } => Con::HDistance { a: fp(a)?, b: fp(b)?, d },
        Con::VDistance { a, b, d } => Con::VDistance { a: fp(a)?, b: fp(b)?, d },
        Con::Radius { s, r } => Con::Radius { s: fs(s)?, r },
        Con::EqualRadius { a, b } => Con::EqualRadius { a: fs(a)?, b: fs(b)? },
        Con::Angle { a, b, deg } => Con::Angle { a: fl(a)?, b: fl(b)?, deg },
        Con::PointOnLine { p, l } => Con::PointOnLine { p: fp(p)?, l: fl(l)? },
        Con::Midpoint { p, l } => Con::Midpoint { p: fp(p)?, l: fl(l)? },
        Con::Tangent { l, s } => Con::Tangent { l: fl(l)?, s: fs(s)? },
        Con::ArcRadius { l, r } => Con::ArcRadius { l: fl(l)?, r },
        Con::Smooth { p } => Con::Smooth { p: fp(p)? },
        Con::FixX { p, x } => Con::FixX { p: fp(p)?, x },
        Con::FixY { p, y } => Con::FixY { p: fp(p)?, y },
    })
}

fn nsides(pts: &[[f64; 2]], closed: bool) -> usize { if closed { pts.len() } else { pts.len().saturating_sub(1) } }

/// Free parameters of a shape, in order.
pub fn params(s: &Shape2) -> Vec<f64> {
    match s {
        Shape2::Rect { x0, y0, x1, y1 } => vec![*x0, *y0, *x1, *y1],
        Shape2::Circle { cx, cy, r } | Shape2::Polygon { cx, cy, r, .. } => vec![*cx, *cy, *r],
        Shape2::Slot { x0, y0, x1, y1, r } => vec![*x0, *y0, *x1, *y1, *r],
        Shape2::Spline { pts, .. } => pts.iter().flat_map(|p| [p[0], p[1]]).collect(),
        Shape2::Poly { pts, bulge, closed } => {
            // Only arc sides have a free bulge: a straight side stays straight.
            let mut v: Vec<f64> = pts.iter().flat_map(|p| [p[0], p[1]]).collect();
            v.extend((0..nsides(pts, *closed)).filter_map(|j| bulge.get(j).copied().filter(|k| k.abs() > 1e-9)));
            v
        }
    }
}

fn set_params(s: &mut Shape2, v: &[f64]) {
    match s {
        Shape2::Rect { x0, y0, x1, y1 } => { *x0 = v[0]; *y0 = v[1]; *x1 = v[2]; *y1 = v[3]; }
        Shape2::Circle { cx, cy, r } | Shape2::Polygon { cx, cy, r, .. } => { *cx = v[0]; *cy = v[1]; *r = v[2].abs(); }
        Shape2::Slot { x0, y0, x1, y1, r } => { *x0 = v[0]; *y0 = v[1]; *x1 = v[2]; *y1 = v[3]; *r = v[4].abs(); }
        Shape2::Spline { pts, .. } => { for (i, p) in pts.iter_mut().enumerate() { *p = [v[2 * i], v[2 * i + 1]]; } }
        Shape2::Poly { pts, bulge, closed } => {
            let n = pts.len();
            for (i, p) in pts.iter_mut().enumerate() { *p = [v[2 * i], v[2 * i + 1]]; }
            bulge.resize(nsides(pts, *closed), 0.0);
            let mut k = 2 * n;
            for b in bulge.iter_mut().filter(|b| b.abs() > 1e-9) {
                // An arc stays an arc (and keeps its bend direction) while solving.
                *b = v[k].clamp(-1e3, 1e3);
                if b.abs() < 1e-6 { *b = 1e-6 * v[k].signum(); }
                k += 1;
            }
        }
    }
}

/// Points a constraint can refer to.
pub fn ref_points(s: &Shape2) -> Vec<[f64; 2]> {
    match s {
        Shape2::Rect { x0, y0, x1, y1 } | Shape2::Slot { x0, y0, x1, y1, .. } => vec![[*x0, *y0], [*x1, *y1]],
        Shape2::Circle { cx, cy, .. } | Shape2::Polygon { cx, cy, .. } => vec![[*cx, *cy]],
        Shape2::Poly { pts, .. } | Shape2::Spline { pts, .. } => pts.clone(),
    }
}

/// Lines a constraint can refer to, as point index pairs.
pub fn ref_lines(s: &Shape2) -> Vec<[usize; 2]> {
    match s {
        Shape2::Poly { pts, closed, .. } => (0..nsides(pts, *closed)).map(|j| [j, (j + 1) % pts.len()]).collect(),
        Shape2::Slot { .. } => vec![[0, 1]],
        _ => vec![],
    }
}

pub fn has_radius(s: &Shape2) -> bool { matches!(s, Shape2::Circle { .. } | Shape2::Polygon { .. } | Shape2::Slot { .. }) }

struct Map { off: Vec<usize>, shapes: Vec<Shape2> }

impl Map {
    fn p(&self, r: PRef) -> Result<usize, String> {
        let s = self.shapes.get(r[0]).ok_or("constraint refers to a missing shape")?;
        if r[1] >= ref_points(s).len() { return Err("constraint refers to a missing point".into()); }
        Ok(self.off[r[0]] + 2 * r[1])
    }
    fn l(&self, r: LRef) -> Result<(usize, usize), String> {
        let s = self.shapes.get(r[0]).ok_or("constraint refers to a missing shape")?;
        let l = *ref_lines(s).get(r[1]).ok_or("constraint refers to a missing line")?;
        Ok((self.off[r[0]] + 2 * l[0], self.off[r[0]] + 2 * l[1]))
    }
    /// Bulge parameter index of an arc side of a polyline; `None` for a straight side.
    fn k(&self, l: LRef) -> Result<Option<usize>, String> {
        match self.shapes.get(l[0]) {
            Some(Shape2::Poly { pts, closed, bulge }) if l[1] < nsides(pts, *closed) => {
                let arc = |j: usize| bulge.get(j).is_some_and(|k| k.abs() > 1e-9);
                Ok(arc(l[1]).then(|| self.off[l[0]] + 2 * pts.len() + (0..l[1]).filter(|&j| arc(j)).count()))
            }
            _ => Err("needs a side of a line sketch".into()),
        }
    }
    fn r(&self, s: usize) -> Result<usize, String> {
        let sh = self.shapes.get(s).ok_or("constraint refers to a missing shape")?;
        if !has_radius(sh) { return Err("constraint needs a circle".into()); }
        Ok(self.off[s] + if matches!(sh, Shape2::Slot { .. }) { 4 } else { 2 })
    }
}

fn residuals(m: &Map, cons: &[Con], x: &[f64], out: &mut Vec<f64>) -> Result<(), String> {
    out.clear();
    let pt = |i: usize| [x[i], x[i + 1]];
    let vec = |(a, b): (usize, usize)| [x[b] - x[a], x[b + 1] - x[a + 1]];
    let len = |v: [f64; 2]| (v[0] * v[0] + v[1] * v[1]).sqrt();
    for c in cons {
        match *c {
            Con::Fix { p, at } => { let q = pt(m.p(p)?); out.push(q[0] - at[0]); out.push(q[1] - at[1]); }
            Con::FixX { p, x: v } => out.push(x[m.p(p)?] - v),
            Con::FixY { p, y: v } => out.push(x[m.p(p)? + 1] - v),
            Con::Coincident { a, b } => { let (p, q) = (pt(m.p(a)?), pt(m.p(b)?)); out.push(p[0] - q[0]); out.push(p[1] - q[1]); }
            Con::Horizontal { l } => out.push(vec(m.l(l)?)[1]),
            Con::Vertical { l } => out.push(vec(m.l(l)?)[0]),
            Con::Parallel { a, b } => { let (u, v) = (vec(m.l(a)?), vec(m.l(b)?)); out.push((u[0] * v[1] - u[1] * v[0]) / (len(u) * len(v)).max(1e-9) * len(u).max(1.0)); }
            Con::Perpendicular { a, b } => { let (u, v) = (vec(m.l(a)?), vec(m.l(b)?)); out.push((u[0] * v[0] + u[1] * v[1]) / (len(u) * len(v)).max(1e-9) * len(u).max(1.0)); }
            Con::Equal { a, b } => out.push(len(vec(m.l(a)?)) - len(vec(m.l(b)?))),
            Con::Length { l, d } => out.push(len(vec(m.l(l)?)) - d),
            Con::Distance { a, b, d } => { let (p, q) = (pt(m.p(a)?), pt(m.p(b)?)); out.push(len([q[0] - p[0], q[1] - p[1]]) - d); }
            Con::HDistance { a, b, d } => out.push((x[m.p(b)?] - x[m.p(a)?]).abs() - d),
            Con::VDistance { a, b, d } => out.push((x[m.p(b)? + 1] - x[m.p(a)? + 1]).abs() - d),
            Con::Radius { s, r } => out.push(x[m.r(s)?] - r),
            Con::EqualRadius { a, b } => out.push(x[m.r(a)?] - x[m.r(b)?]),
            Con::Angle { a, b, deg } => {
                let (u, v) = (vec(m.l(a)?), vec(m.l(b)?));
                let ang = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs();
                let mut e = ang - deg.to_radians();
                // A line has no direction: 30° and 150° between lines are the same pair of lines.
                let alt = (std::f64::consts::PI - ang) - deg.to_radians();
                if alt.abs() < e.abs() { e = alt; }
                out.push(e * len(u).max(1.0));
            }
            Con::PointOnLine { p, l } => {
                let (a, _) = m.l(l)?;
                let (u, q, o) = (vec(m.l(l)?), pt(m.p(p)?), pt(a));
                out.push((u[0] * (q[1] - o[1]) - u[1] * (q[0] - o[0])) / len(u).max(1e-9));
            }
            Con::Midpoint { p, l } => {
                let (a, b) = m.l(l)?;
                let q = pt(m.p(p)?);
                out.push(q[0] - (x[a] + x[b]) / 2.0);
                out.push(q[1] - (x[a + 1] + x[b + 1]) / 2.0);
            }
            Con::Tangent { l, s } => {
                let (a, _) = m.l(l)?;
                let (u, o) = (vec(m.l(l)?), pt(a));
                if !matches!(m.shapes.get(s), Some(Shape2::Circle { .. })) { return Err("tangent needs a circle".into()); }
                let c = m.off[s];
                let dist = (u[0] * (x[c + 1] - o[1]) - u[1] * (x[c] - o[0])).abs() / len(u).max(1e-9);
                out.push(dist - x[m.r(s)?]);
            }
            Con::ArcRadius { l, r } => {
                let k = x[m.k(l)?.ok_or("arc radius needs an arc side")?];
                let c = len(vec(m.l(l)?));
                out.push(c * (1.0 + k * k) / (4.0 * k.abs().max(1e-9)) - r);
            }
            Con::Smooth { p } => {
                let Some(Shape2::Poly { pts, closed, .. }) = m.shapes.get(p[0]) else { return Err("smooth needs a line sketch vertex".into()) };
                let n = pts.len();
                let i = p[1];
                if i >= n || (!closed && (i == 0 || i + 1 >= n)) { return Err("smooth needs a vertex between two sides".into()); }
                let side = |j: usize| -> Result<crate::geom2::Seg, String> {
                    let (a, b) = m.l([p[0], j])?;
                    Ok(crate::geom2::Seg { a: pt(a), b: pt(b), k: m.k([p[0], j])?.map_or(0.0, |i| x[i]) })
                };
                let (t_in, t_out) = (side((i + n - 1) % n)?.tangents().1, side(i)?.tangents().0);
                out.push((t_in[0] * t_out[1] - t_in[1] * t_out[0]) * 10.0);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Solved {
    /// Remaining degrees of freedom (0 = fully constrained).
    pub dof: usize,
    /// All constraints met.
    pub ok: bool,
}

/// Dense linear solve with partial pivoting; `a` is n×n row-major.
pub(crate) fn gauss(a: &mut [f64], b: &mut [f64], n: usize) -> bool {
    for c in 0..n {
        let p = (c..n).max_by(|&i, &j| a[i * n + c].abs().total_cmp(&a[j * n + c].abs())).unwrap_or(c);
        if a[p * n + c].abs() < 1e-300 { return false; }
        if p != c { for k in 0..n { a.swap(c * n + k, p * n + k); } b.swap(c, p); }
        for r in c + 1..n {
            let f = a[r * n + c] / a[c * n + c];
            if f == 0.0 { continue; }
            for k in c..n { a[r * n + k] -= f * a[c * n + k]; }
            b[r] -= f * b[c];
        }
    }
    for c in (0..n).rev() {
        let mut s = b[c];
        for k in c + 1..n { s -= a[c * n + k] * b[k]; }
        b[c] = s / a[c * n + c];
    }
    true
}

pub(crate) fn rank(mut j: Vec<f64>, m: usize, n: usize) -> usize {
    let tol = 1e-7 * j.iter().fold(1e-12f64, |a, b| a.max(b.abs()));
    let (mut r, mut c) = (0, 0);
    while r < m && c < n {
        let p = (r..m).max_by(|&i, &k| j[i * n + c].abs().total_cmp(&j[k * n + c].abs())).unwrap_or(r);
        if j[p * n + c].abs() <= tol { c += 1; continue; }
        for k in 0..n { j.swap(r * n + k, p * n + k); }
        for i in r + 1..m {
            let f = j[i * n + c] / j[r * n + c];
            for k in c..n { j[i * n + k] -= f * j[r * n + k]; }
        }
        r += 1;
        c += 1;
    }
    r
}

/// Move the shapes as little as possible so every constraint holds.
pub fn solve(shapes: &mut [Shape2], cons: &[Con]) -> Result<Solved, String> {
    let mut off = Vec::with_capacity(shapes.len());
    let mut x = Vec::new();
    for s in shapes.iter() { off.push(x.len()); x.extend(params(s)); }
    let map = Map { off, shapes: shapes.to_vec() };
    let n = x.len();
    let mut r = Vec::new();
    residuals(&map, cons, &x, &mut r)?;
    let m = r.len();
    if m == 0 { return Ok(Solved { dof: n, ok: true }); }
    let cost = |r: &[f64]| r.iter().map(|v| v * v).sum::<f64>();
    let jac = |x: &[f64], r0: &[f64]| -> Result<Vec<f64>, String> {
        let mut j = vec![0.0; m * n];
        let mut xp = x.to_vec();
        let mut rp = Vec::with_capacity(m);
        for k in 0..n {
            let h = 1e-7 * x[k].abs().max(1.0);
            xp[k] = x[k] + h;
            residuals(&map, cons, &xp, &mut rp)?;
            for i in 0..m { j[i * n + k] = (rp[i] - r0[i]) / h; }
            xp[k] = x[k];
        }
        Ok(j)
    };
    let mut lambda = 1e-3;
    let mut c0 = cost(&r);
    for _ in 0..200 {
        if c0 < 1e-20 { break; }
        let j = jac(&x, &r)?;
        let mut a = vec![0.0; n * n];
        let mut g = vec![0.0; n];
        for i in 0..m {
            for p in 0..n {
                let jp = j[i * n + p];
                if jp == 0.0 { continue; }
                g[p] -= jp * r[i];
                for q in 0..n { a[p * n + q] += jp * j[i * n + q]; }
            }
        }
        let mut improved = false;
        for _ in 0..12 {
            let mut aa = a.clone();
            for p in 0..n { aa[p * n + p] += lambda; }
            let mut d = g.clone();
            if !gauss(&mut aa, &mut d, n) { lambda *= 10.0; continue; }
            let xn: Vec<f64> = x.iter().zip(&d).map(|(a, b)| a + b).collect();
            let mut rn = Vec::with_capacity(m);
            residuals(&map, cons, &xn, &mut rn)?;
            let cn = cost(&rn);
            if cn < c0 {
                x = xn; r = rn; c0 = cn;
                lambda = (lambda * 0.3).max(1e-12);
                improved = true;
                break;
            }
            lambda *= 10.0;
        }
        if !improved { break; }
    }
    let ok = c0 < 1e-12;
    let dof = n - rank(jac(&x, &r)?, m, n);
    let mut k = 0;
    for s in shapes.iter_mut() {
        let c = params(s).len();
        set_params(s, &x[k..k + c]);
        k += c;
    }
    Ok(Solved { dof, ok })
}

/// A constraint after shapes were cut up (trim): `keep` lists the old shapes still whole, in order; the
/// rest of `new` are the pieces. Whatever it held that is still there stays held; a level or upright
/// side cut in two gives two such sides.
pub fn carry(c: &Con, old: &[Shape2], new: &[Shape2], keep: &[usize]) -> Vec<Con> {
    let map = |s: usize| keep.iter().position(|&k| k == s);
    if let Some(c) = remap(c, &map) { return vec![c]; }
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
    let bulge = |s: &Shape2, j: usize| if let Shape2::Poly { bulge, .. } = s { bulge.get(j).copied().unwrap_or(0.0) } else { 0.0 };
    let ends = |v: &[Shape2], l: LRef| { let (p, ij) = (ref_points(&v[l[0]]), ref_lines(&v[l[0]])[l[1]]); (p[ij[0]], p[ij[1]], bulge(&v[l[0]], l[1])) };
    let made: Vec<LRef> = (keep.len()..new.len()).flat_map(|s| (0..ref_lines(&new[s]).len()).map(move |j| [s, j])).collect();
    // Pieces of a straight side.
    let parts = |l: LRef| -> Vec<LRef> {
        if let Some(s) = map(l[0]) { return vec![[s, l[1]]]; }
        let (a, b, k) = ends(old, l);
        if k.abs() > 1e-9 { return vec![]; }
        let d = [b[0] - a[0], b[1] - a[1]];
        let len = d[0].hypot(d[1]).max(1e-12);
        let on = |q: [f64; 2]| {
            let (t, h) = (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / len, ((q[0] - a[0]) * d[1] - (q[1] - a[1]) * d[0]) / len);
            h.abs() < 1e-6 && t > -1e-6 && t < len + 1e-6
        };
        made.iter().copied().filter(|&m| { let (p, q, k) = ends(new, m); k.abs() < 1e-9 && !near(p, q) && on(p) && on(q) }).collect()
    };
    // The same side, uncut (and run the same way when `same`).
    let whole = |l: LRef, same: bool| -> Option<LRef> {
        if let Some(s) = map(l[0]) { return Some([s, l[1]]); }
        let (a, b, k) = ends(old, l);
        made.iter().copied().find(|&m| { let (p, q, n) = ends(new, m); near(p, a) && near(q, b) && (n - k).abs() < 1e-6 || !same && near(p, b) && near(q, a) && (n + k).abs() < 1e-6 })
    };
    let pt = |p: PRef| -> Option<PRef> {
        if let Some(s) = map(p[0]) { return Some([s, p[1]]); }
        let q = ref_points(&old[p[0]])[p[1]];
        // A circle's centre is not a corner of its pieces.
        if !matches!(old[p[0]], Shape2::Poly { .. } | Shape2::Spline { .. }) { return None; }
        (keep.len()..new.len()).find_map(|s| ref_points(&new[s]).iter().position(|&x| near(x, q)).map(|i| [s, i]))
    };
    let first = |l: LRef| parts(l).first().copied();
    match *c {
        Con::Horizontal { l } => parts(l).into_iter().map(|l| Con::Horizontal { l }).collect(),
        Con::Vertical { l } => parts(l).into_iter().map(|l| Con::Vertical { l }).collect(),
        Con::Parallel { a, b } => first(a).zip(first(b)).map(|(a, b)| Con::Parallel { a, b }).into_iter().collect(),
        Con::Perpendicular { a, b } => first(a).zip(first(b)).map(|(a, b)| Con::Perpendicular { a, b }).into_iter().collect(),
        Con::PointOnLine { p, l } => pt(p).zip(first(l)).map(|(p, l)| Con::PointOnLine { p, l }).into_iter().collect(),
        // Only while both sides still meet there.
        Con::Smooth { p } => {
            let q = ref_points(&old[p[0]])[p[1]];
            let sides: Vec<LRef> = ref_lines(&old[p[0]]).iter().enumerate().filter(|(_, ij)| ij.contains(&p[1])).map(|(j, _)| [p[0], j]).collect();
            let meets = |l: LRef| whole(l, false).into_iter().chain(parts(l)).any(|m| { let (a, b, _) = ends(new, m); near(a, q) || near(b, q) });
            if sides.len() == 2 && sides.iter().all(|&l| meets(l)) { pt(p).map(|p| Con::Smooth { p }).into_iter().collect() } else { vec![] }
        }
        Con::Angle { .. } => map_refs(c, &map, &pt, &|l| whole(l, true)).into_iter().collect(),
        _ => map_refs(c, &map, &pt, &|l| whole(l, false)).into_iter().collect(),
    }
}

#[cfg(test)]
mod carry_tests {
    use super::*;

    #[test]
    fn trimming_one_side_keeps_the_others_level_and_upright() {
        let r = Shape2::Poly { pts: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]], bulge: vec![0.0; 4], closed: true };
        let old = vec![r, Shape2::Circle { cx: 20.0, cy: 20.0, r: 8.0 }];
        let cons = [Con::Horizontal { l: [0, 0] }, Con::Vertical { l: [0, 1] }, Con::Horizontal { l: [0, 2] }, Con::Vertical { l: [0, 3] }, Con::Length { l: [0, 0], d: 40.0 }];
        let (s1, k1) = crate::geom2::trim(&old, [20.0, 12.0], 1.0).unwrap();
        let c1: Vec<Con> = cons.iter().flat_map(|c| carry(c, &old, &s1, &k1)).collect();
        let (mut s2, k2) = crate::geom2::trim(&s1, [20.0, 20.0], 1.0).unwrap();
        let c2: Vec<Con> = c1.iter().flat_map(|c| carry(c, &s1, &s2, &k2)).collect();
        // Four sides, the cut one now in two pieces, and the length.
        assert_eq!(c2.iter().filter(|c| matches!(c, Con::Horizontal { .. })).count(), 3, "{c2:?}");
        assert_eq!(c2.iter().filter(|c| matches!(c, Con::Vertical { .. })).count(), 2, "{c2:?}");
        assert_eq!(c2.iter().filter(|c| matches!(c, Con::Length { .. })).count(), 1, "{c2:?}");
        assert!(solve(&mut s2, &c2).unwrap().ok);
    }

    #[test]
    fn trimming_elsewhere_keeps_a_round_corner_round() {
        let r = Shape2::Poly { pts: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]], bulge: vec![0.0; 4], closed: true };
        let r = crate::geom2::round_corner(&r, 1, 5.0).unwrap();
        let old = vec![r, Shape2::Circle { cx: 20.0, cy: 20.0, r: 8.0 }];
        let cons = [Con::Smooth { p: [0, 1] }, Con::Smooth { p: [0, 2] }, Con::ArcRadius { l: [0, 1], r: 5.0 }];
        let (mut new, keep) = crate::geom2::trim(&old, [20.0, 12.0], 1.0).unwrap();
        let c: Vec<Con> = cons.iter().flat_map(|c| carry(c, &old, &new, &keep)).collect();
        assert_eq!(c.len(), 3, "{c:?}");
        assert!(solve(&mut new, &c).unwrap().ok);
    }
}
