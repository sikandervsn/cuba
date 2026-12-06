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
}

impl Con {
    pub fn name(&self) -> &'static str {
        match self {
            Con::Fix { .. } => "Fix", Con::Coincident { .. } => "Coincident", Con::Horizontal { .. } => "Horizontal",
            Con::Vertical { .. } => "Vertical", Con::Parallel { .. } => "Parallel", Con::Perpendicular { .. } => "Perpendicular",
            Con::Equal { .. } => "Equal length", Con::Length { .. } => "Length", Con::Distance { .. } => "Distance",
            Con::HDistance { .. } => "Horizontal distance", Con::VDistance { .. } => "Vertical distance", Con::Radius { .. } => "Radius",
            Con::EqualRadius { .. } => "Equal radius", Con::Angle { .. } => "Angle", Con::PointOnLine { .. } => "Point on line",
            Con::Midpoint { .. } => "Midpoint", Con::Tangent { .. } => "Tangent",
        }
    }
    /// The dimension value, if this constraint has one.
    pub fn value_mut(&mut self) -> Option<&mut f64> {
        match self {
            Con::Length { d, .. } | Con::Distance { d, .. } | Con::HDistance { d, .. } | Con::VDistance { d, .. } => Some(d),
            Con::Radius { r, .. } => Some(r),
            Con::Angle { deg, .. } => Some(deg),
            _ => None,
        }
    }
}

/// The constraint with its shape indices passed through `f`; `None` if `f` drops one of them.
pub fn remap(c: &Con, f: &dyn Fn(usize) -> Option<usize>) -> Option<Con> {
    let p = |r: [usize; 2]| f(r[0]).map(|s| [s, r[1]]);
    Some(match *c {
        Con::Fix { p: a, at } => Con::Fix { p: p(a)?, at },
        Con::Coincident { a, b } => Con::Coincident { a: p(a)?, b: p(b)? },
        Con::Horizontal { l } => Con::Horizontal { l: p(l)? },
        Con::Vertical { l } => Con::Vertical { l: p(l)? },
        Con::Parallel { a, b } => Con::Parallel { a: p(a)?, b: p(b)? },
        Con::Perpendicular { a, b } => Con::Perpendicular { a: p(a)?, b: p(b)? },
        Con::Equal { a, b } => Con::Equal { a: p(a)?, b: p(b)? },
        Con::Length { l, d } => Con::Length { l: p(l)?, d },
        Con::Distance { a, b, d } => Con::Distance { a: p(a)?, b: p(b)?, d },
        Con::HDistance { a, b, d } => Con::HDistance { a: p(a)?, b: p(b)?, d },
        Con::VDistance { a, b, d } => Con::VDistance { a: p(a)?, b: p(b)?, d },
        Con::Radius { s, r } => Con::Radius { s: f(s)?, r },
        Con::EqualRadius { a, b } => Con::EqualRadius { a: f(a)?, b: f(b)? },
        Con::Angle { a, b, deg } => Con::Angle { a: p(a)?, b: p(b)?, deg },
        Con::PointOnLine { p: q, l } => Con::PointOnLine { p: p(q)?, l: p(l)? },
        Con::Midpoint { p: q, l } => Con::Midpoint { p: p(q)?, l: p(l)? },
        Con::Tangent { l, s } => Con::Tangent { l: p(l)?, s: f(s)? },
    })
}

/// Free parameters of a shape, in order.
pub fn params(s: &Shape2) -> Vec<f64> {
    match s {
        Shape2::Rect { x0, y0, x1, y1 } => vec![*x0, *y0, *x1, *y1],
        Shape2::Circle { cx, cy, r } | Shape2::Polygon { cx, cy, r, .. } => vec![*cx, *cy, *r],
        Shape2::Slot { x0, y0, x1, y1, r } => vec![*x0, *y0, *x1, *y1, *r],
        Shape2::Poly { pts } => pts.iter().flat_map(|p| [p[0], p[1]]).collect(),
    }
}

fn set_params(s: &mut Shape2, v: &[f64]) {
    match s {
        Shape2::Rect { x0, y0, x1, y1 } => { *x0 = v[0]; *y0 = v[1]; *x1 = v[2]; *y1 = v[3]; }
        Shape2::Circle { cx, cy, r } | Shape2::Polygon { cx, cy, r, .. } => { *cx = v[0]; *cy = v[1]; *r = v[2].abs(); }
        Shape2::Slot { x0, y0, x1, y1, r } => { *x0 = v[0]; *y0 = v[1]; *x1 = v[2]; *y1 = v[3]; *r = v[4].abs(); }
        Shape2::Poly { pts } => { for (i, p) in pts.iter_mut().enumerate() { *p = [v[2 * i], v[2 * i + 1]]; } }
    }
}

/// Points a constraint can refer to.
pub fn ref_points(s: &Shape2) -> Vec<[f64; 2]> {
    match s {
        Shape2::Rect { x0, y0, x1, y1 } | Shape2::Slot { x0, y0, x1, y1, .. } => vec![[*x0, *y0], [*x1, *y1]],
        Shape2::Circle { cx, cy, .. } | Shape2::Polygon { cx, cy, .. } => vec![[*cx, *cy]],
        Shape2::Poly { pts } => pts.clone(),
    }
}

/// Lines a constraint can refer to, as point index pairs.
pub fn ref_lines(s: &Shape2) -> Vec<[usize; 2]> {
    match s {
        Shape2::Poly { pts } => (0..pts.len()).map(|j| [j, (j + 1) % pts.len()]).collect(),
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
                let c = m.off[s];
                if !matches!(m.shapes.get(s), Some(Shape2::Circle { .. })) { return Err("tangent needs a circle".into()); }
                let dist = (u[0] * (x[c + 1] - o[1]) - u[1] * (x[c] - o[0])).abs() / len(u).max(1e-9);
                out.push(dist - x[m.r(s)?]);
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
fn gauss(a: &mut [f64], b: &mut [f64], n: usize) -> bool {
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

fn rank(mut j: Vec<f64>, m: usize, n: usize) -> usize {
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
