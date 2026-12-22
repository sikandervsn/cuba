//! 2D sketch curves: line/arc segments (arcs as a bulge = tan(sweep/4)), intersections,
//! splitting for trim, and chaining pieces back into outlines.

use crate::model::Shape2;
use solidcore_record::{Loop2, Seg2, Vec2};
use std::f64::consts::{PI, TAU};

pub type P2 = [f64; 2];
const EPS: f64 = 1e-7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg { pub a: P2, pub b: P2, pub k: f64 }

fn sub(a: P2, b: P2) -> P2 { [a[0] - b[0], a[1] - b[1]] }
fn len(a: P2) -> f64 { (a[0] * a[0] + a[1] * a[1]).sqrt() }
pub fn near(a: P2, b: P2) -> bool { len(sub(a, b)) < 1e-6 }

impl Seg {
    pub fn is_arc(&self) -> bool { self.k.abs() > 1e-9 }
    /// Centre, radius, start angle, signed sweep (positive = counter-clockwise).
    pub fn arc(&self) -> (P2, f64, f64, f64) {
        let d = sub(self.b, self.a);
        let c = len(d).max(1e-12);
        let left = [-d[1] / c, d[0] / c];
        let m = [(self.a[0] + self.b[0]) / 2.0, (self.a[1] + self.b[1]) / 2.0];
        let k = self.k;
        let h = c * (1.0 - k * k) / (4.0 * k);
        let ctr = [m[0] + left[0] * h, m[1] + left[1] * h];
        let r = c * (1.0 + k * k) / (4.0 * k.abs());
        ((ctr), r, (self.a[1] - ctr[1]).atan2(self.a[0] - ctr[0]), 4.0 * k.atan())
    }
    pub fn at(&self, t: f64) -> P2 {
        if !self.is_arc() { return [self.a[0] + (self.b[0] - self.a[0]) * t, self.a[1] + (self.b[1] - self.a[1]) * t]; }
        let (c, r, s, w) = self.arc();
        [c[0] + r * (s + w * t).cos(), c[1] + r * (s + w * t).sin()]
    }
    /// Parameter of a point lying on this segment's line/circle, if it falls within the segment.
    pub fn param(&self, p: P2) -> Option<f64> {
        let t = if !self.is_arc() {
            let d = sub(self.b, self.a);
            ((p[0] - self.a[0]) * d[0] + (p[1] - self.a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-24)
        } else {
            let (c, _, s, w) = self.arc();
            let ang = (p[1] - c[1]).atan2(p[0] - c[0]) - s;
            let a = if w > 0.0 { ang.rem_euclid(TAU) } else { (-ang).rem_euclid(TAU) };
            let t = a / w.abs();
            if t > 1.0 + EPS && (a - TAU).abs() / w.abs() < EPS { 0.0 } else { t }
        };
        (-EPS..=1.0 + EPS).contains(&t).then_some(t.clamp(0.0, 1.0))
    }
    pub fn sub_seg(&self, t0: f64, t1: f64) -> Seg {
        let k = if self.is_arc() { (self.arc().3 * (t1 - t0) / 4.0).tan() } else { 0.0 };
        Seg { a: self.at(t0), b: self.at(t1), k }
    }
    pub fn rev(&self) -> Seg { Seg { a: self.b, b: self.a, k: -self.k } }
    pub fn samples(&self, n: usize) -> Vec<P2> {
        let n = if self.is_arc() { n.max(2) } else { 1 };
        (0..=n).map(|i| self.at(i as f64 / n as f64)).collect()
    }
    /// Unit tangent at the start / end, in the direction of travel.
    pub fn tangents(&self) -> (P2, P2) {
        let d = sub(self.b, self.a);
        let c = len(d).max(1e-12);
        let d = [d[0] / c, d[1] / c];
        let h = 2.0 * self.k.atan();
        let rot = |v: P2, f: f64| [v[0] * f.cos() - v[1] * f.sin(), v[0] * f.sin() + v[1] * f.cos()];
        (rot(d, -h), rot(d, h))
    }
}

/// Bulge of the arc from `a` to `b` that leaves `a` along unit tangent `t`.
pub fn tangent_bulge(t: P2, a: P2, b: P2) -> f64 {
    let c = sub(b, a);
    let half = (t[0] * c[1] - t[1] * c[0]).atan2(t[0] * c[0] + t[1] * c[1]);
    (half / 2.0).tan()
}

/// The segments of a shape, in drawing order (counter-clockwise for the built-in shapes).
pub fn segs(s: &Shape2) -> Vec<Seg> {
    let ring = |p: &[P2], k: &dyn Fn(usize) -> f64, closed: bool| -> Vec<Seg> {
        let n = p.len();
        let m = if closed { n } else { n.saturating_sub(1) };
        (0..m).map(|i| Seg { a: p[i], b: p[(i + 1) % n], k: k(i) }).collect()
    };
    match s {
        Shape2::Rect { .. } | Shape2::Polygon { .. } => { let mut p = s.points(); p.pop(); ring(&p, &|_| 0.0, true) }
        Shape2::Circle { cx, cy, r } => vec![Seg { a: [cx + r, *cy], b: [cx - r, *cy], k: 1.0 }, Seg { a: [cx - r, *cy], b: [cx + r, *cy], k: 1.0 }],
        Shape2::Slot { x0, y0, x1, y1, r } => {
            let (dx, dy) = (x1 - x0, y1 - y0);
            let l = (dx * dx + dy * dy).sqrt().max(1e-12);
            let (nx, ny) = (-dy / l * r, dx / l * r);
            let p = [[x0 - nx, y0 - ny], [x1 - nx, y1 - ny], [x1 + nx, y1 + ny], [x0 + nx, y0 + ny]];
            ring(&p, &|i| if i % 2 == 1 { 1.0 } else { 0.0 }, true)
        }
        Shape2::Poly { pts, bulge, closed } => ring(pts, &|i| bulge.get(i).copied().unwrap_or(0.0), *closed),
        Shape2::Spline { pts, closed } => { let mut p = spline_points(pts, *closed); if *closed { p.pop(); } ring(&p, &|_| 0.0, *closed) }
    }
}

/// Catmull–Rom spline through the points as cubic Bézier spans [p0, c1, c2, p3].
pub fn spline_bez(p: &[P2], closed: bool) -> Vec<[P2; 4]> {
    let n = p.len();
    if n < 2 { return vec![]; }
    let at = |i: isize| -> P2 { if closed { p[i.rem_euclid(n as isize) as usize] } else { p[i.clamp(0, n as isize - 1) as usize] } };
    let m = if closed { n } else { n - 1 };
    (0..m as isize).map(|i| {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        [b, [b[0] + (c[0] - a[0]) / 6.0, b[1] + (c[1] - a[1]) / 6.0], [c[0] - (d[0] - b[0]) / 6.0, c[1] - (d[1] - b[1]) / 6.0], c]
    }).collect()
}

pub fn spline_points(p: &[P2], closed: bool) -> Vec<P2> {
    let mut v: Vec<P2> = Vec::new();
    for b in spline_bez(p, closed) {
        for i in 0..=16 {
            if i == 0 && !v.is_empty() { continue; }
            let t = i as f64 / 16.0;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            v.push([0, 1].map(|k| w[0] * b[0][k] + w[1] * b[1][k] + w[2] * b[2][k] + w[3] * b[3][k]));
        }
    }
    v
}

/// Offset a shape by `d` (positive = outward for closed shapes, to the right for open lines).
pub fn offset(s: &Shape2, d: f64) -> Result<Shape2, String> {
    let bad = || "offset is too large for this shape".to_string();
    Ok(match s {
        Shape2::Circle { cx, cy, r } => { if r + d <= 1e-9 { return Err(bad()); } Shape2::Circle { cx: *cx, cy: *cy, r: r + d } }
        Shape2::Slot { x0, y0, x1, y1, r } => { if r + d <= 1e-9 { return Err(bad()); } Shape2::Slot { x0: *x0, y0: *y0, x1: *x1, y1: *y1, r: r + d } }
        Shape2::Spline { pts, closed } => {
            // Move each point along the curve's normal there (exact for circles, close for smooth curves).
            let n = pts.len();
            let area: f64 = if *closed { (0..n).map(|i| { let (a, b) = (pts[i], pts[(i + 1) % n]); a[0] * b[1] - b[0] * a[1] }).sum() } else { 1.0 };
            let s = if area >= 0.0 { 1.0 } else { -1.0 };
            let at = |i: isize| if *closed { pts[i.rem_euclid(n as isize) as usize] } else { pts[i.clamp(0, n as isize - 1) as usize] };
            let out = (0..n as isize).map(|i| { let t = sub(at(i + 1), at(i - 1)); let l = len(t).max(1e-12); [at(i)[0] + s * d * t[1] / l, at(i)[1] - s * d * t[0] / l] }).collect();
            Shape2::Spline { pts: out, closed: *closed }
        }
        _ => {
            let (closed, sg) = match s { Shape2::Poly { closed, .. } => (*closed, segs(s)), _ => (true, segs(s)) };
            let pts = sample_path(&sg);
            let area: f64 = if closed { (0..pts.len()).map(|i| { let (a, b) = (pts[i], pts[(i + 1) % pts.len()]); a[0] * b[1] - b[0] * a[1] }).sum() } else { 1.0 };
            let sd = if area >= 0.0 { d } else { -d };
            // Offset carriers: a line (point, direction) or a circle (centre, radius).
            let car: Vec<(P2, P2, f64, bool)> = sg.iter().map(|g| {
                if g.is_arc() { let (c, r, ..) = g.arc(); let r2 = if g.k > 0.0 { r + sd } else { r - sd }; (c, [0.0; 2], r2, true) }
                else { let t = sub(g.b, g.a); let l = len(t).max(1e-12); ([g.a[0] + sd * t[1] / l, g.a[1] - sd * t[0] / l], [t[0] / l, t[1] / l], 0.0, false) }
            }).collect();
            if car.iter().any(|c| c.3 && c.2 <= 1e-9) { return Err(bad()); }
            let ends = |i: usize| -> (P2, P2) {
                let (g, c) = (&sg[i], &car[i]);
                if c.3 { let u = |p: P2| { let v = sub(p, c.0); let l = len(v).max(1e-12); [c.0[0] + c.2 * v[0] / l, c.0[1] + c.2 * v[1] / l] }; (u(g.a), u(g.b)) }
                else { let shift = sub(c.0, g.a); (c.0, [g.b[0] + shift[0], g.b[1] + shift[1]]) }
            };
            let n = sg.len();
            let mut out: Vec<P2> = Vec::new();
            for j in 0..n {
                let (start, _) = ends(j);
                if !closed && j == 0 { out.push(start); continue; }
                let i = (j + n - 1) % n;
                let (_, end) = ends(i);
                if near(end, start) { out.push(start); continue; }
                let want = [(end[0] + start[0]) / 2.0, (end[1] + start[1]) / 2.0];
                let best = carrier_hits(&car[i], &car[j]).into_iter().min_by(|a, b| len(sub(*a, want)).total_cmp(&len(sub(*b, want)))).unwrap_or(want);
                out.push(best);
            }
            if !closed { out.push(ends(n - 1).1); }
            let m = out.len();
            let bulge = (0..n).map(|i| {
                if !car[i].3 { return 0.0; }
                let (a, b, c) = (out[i], out[(i + 1) % m], car[i].0);
                let (ta, tb) = ((a[1] - c[1]).atan2(a[0] - c[0]), (b[1] - c[1]).atan2(b[0] - c[0]));
                let mut w = tb - ta;
                let tau = std::f64::consts::TAU;
                if sg[i].k > 0.0 { while w <= 1e-12 { w += tau; } } else { while w >= -1e-12 { w -= tau; } }
                (w / 4.0).tan()
            }).collect();
            Shape2::Poly { pts: out, bulge, closed }
        }
    })
}

fn carrier_hits(a: &(P2, P2, f64, bool), b: &(P2, P2, f64, bool)) -> Vec<P2> {
    let line_circle = |p: P2, t: P2, c: P2, r: f64| -> Vec<P2> {
        let f = sub(p, c);
        let (bb, cc) = (2.0 * (f[0] * t[0] + f[1] * t[1]), f[0] * f[0] + f[1] * f[1] - r * r);
        let disc = bb * bb - 4.0 * cc;
        if disc < -1e-9 { return vec![]; }
        let q = disc.max(0.0).sqrt();
        [(-bb - q) / 2.0, (-bb + q) / 2.0].iter().map(|s| [p[0] + t[0] * s, p[1] + t[1] * s]).collect()
    };
    match (a.3, b.3) {
        (false, false) => {
            let den = a.1[0] * b.1[1] - a.1[1] * b.1[0];
            if den.abs() < 1e-12 { return vec![]; }
            let f = sub(b.0, a.0);
            let s = (f[0] * b.1[1] - f[1] * b.1[0]) / den;
            vec![[a.0[0] + a.1[0] * s, a.0[1] + a.1[1] * s]]
        }
        (false, true) => line_circle(a.0, a.1, b.0, b.2),
        (true, false) => line_circle(b.0, b.1, a.0, a.2),
        (true, true) => {
            let dd = sub(b.0, a.0);
            let d = len(dd);
            if d < 1e-12 || d > a.2 + b.2 + 1e-9 || d < (a.2 - b.2).abs() - 1e-9 { return vec![]; }
            let x = (a.2 * a.2 - b.2 * b.2 + d * d) / (2.0 * d);
            let h = (a.2 * a.2 - x * x).max(0.0).sqrt();
            let m = [a.0[0] + x * dd[0] / d, a.0[1] + x * dd[1] / d];
            vec![[m[0] - h * dd[1] / d, m[1] + h * dd[0] / d], [m[0] + h * dd[1] / d, m[1] - h * dd[0] / d]]
        }
    }
}

pub fn sample_path(segs: &[Seg]) -> Vec<P2> {
    let mut v: Vec<P2> = Vec::new();
    for s in segs { let p = s.samples(24); v.extend(if v.is_empty() { &p[..] } else { &p[1..] }); }
    v
}

/// Kernel loop, counter-clockwise.
pub fn to_loop(segs: &[Seg]) -> Loop2 {
    let pts = sample_path(segs);
    let area: f64 = (0..pts.len()).map(|i| { let (a, b) = (pts[i], pts[(i + 1) % pts.len()]); a[0] * b[1] - b[0] * a[1] }).sum();
    let ordered: Vec<Seg> = if area < 0.0 { segs.iter().rev().map(Seg::rev).collect() } else { segs.to_vec() };
    Loop2 { segs: ordered.iter().map(|s| {
        if s.is_arc() { let (c, r, st, w) = s.arc(); Seg2::Arc { center: Vec2::new(c[0], c[1]), radius: r, start: st, sweep: w } }
        else { Seg2::Line { a: Vec2::new(s.a[0], s.a[1]), b: Vec2::new(s.b[0], s.b[1]) } }
    }).collect() }
}

/// Intersection points of two segments.
pub fn intersect(s: &Seg, o: &Seg) -> Vec<P2> {
    let mut cand: Vec<P2> = Vec::new();
    match (s.is_arc(), o.is_arc()) {
        (false, false) => {
            let (d, e) = (sub(s.b, s.a), sub(o.b, o.a));
            let den = d[0] * e[1] - d[1] * e[0];
            if den.abs() > 1e-12 {
                let f = sub(o.a, s.a);
                let t = (f[0] * e[1] - f[1] * e[0]) / den;
                cand.push([s.a[0] + d[0] * t, s.a[1] + d[1] * t]);
            }
        }
        (true, true) => {
            let ((c1, r1, ..), (c2, r2, ..)) = (s.arc(), o.arc());
            let dd = sub(c2, c1);
            let d = len(dd);
            if d > 1e-12 && d <= r1 + r2 + 1e-9 && d >= (r1 - r2).abs() - 1e-9 {
                let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
                let h = (r1 * r1 - a * a).max(0.0).sqrt();
                let m = [c1[0] + a * dd[0] / d, c1[1] + a * dd[1] / d];
                cand.push([m[0] - h * dd[1] / d, m[1] + h * dd[0] / d]);
                cand.push([m[0] + h * dd[1] / d, m[1] - h * dd[0] / d]);
            }
        }
        _ => {
            let (l, c) = if s.is_arc() { (o, s) } else { (s, o) };
            let (ctr, r, ..) = c.arc();
            let d = sub(l.b, l.a);
            let f = sub(l.a, ctr);
            let (aa, bb, cc) = (d[0] * d[0] + d[1] * d[1], 2.0 * (f[0] * d[0] + f[1] * d[1]), f[0] * f[0] + f[1] * f[1] - r * r);
            let disc = bb * bb - 4.0 * aa * cc;
            if disc >= -1e-12 && aa > 1e-24 {
                let q = disc.max(0.0).sqrt();
                for t in [(-bb - q) / (2.0 * aa), (-bb + q) / (2.0 * aa)] { cand.push([l.a[0] + d[0] * t, l.a[1] + d[1] * t]); }
            }
        }
    }
    cand.into_iter().filter(|p| s.param(*p).is_some() && o.param(*p).is_some()).collect()
}

/// Every segment of the given shapes cut at its crossings with all others: (shape, piece).
pub fn pieces(shapes: &[Shape2], only: &[usize]) -> Vec<(usize, Seg)> {
    let all: Vec<(usize, usize, Seg)> = shapes.iter().enumerate().flat_map(|(i, s)| segs(s).into_iter().enumerate().map(move |(j, g)| (i, j, g))).collect();
    let mut out = Vec::new();
    for &(i, j, g) in all.iter().filter(|x| only.contains(&x.0)) {
        let mut ts = vec![0.0, 1.0];
        for &(i2, j2, g2) in &all {
            if i == i2 && j == j2 { continue; }
            for p in intersect(&g, &g2) { if let Some(t) = g.param(p) { ts.push(t); } }
        }
        ts.sort_by(|a, b| a.total_cmp(b));
        ts.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        for w in ts.windows(2) { if w[1] - w[0] > 1e-6 { out.push((i, g.sub_seg(w[0], w[1]))); } }
    }
    out
}

/// Shapes that cross another shape somewhere other than at shared end points.
pub fn crossing_shapes(shapes: &[Shape2]) -> Vec<usize> {
    let ss: Vec<Vec<Seg>> = shapes.iter().map(segs).collect();
    let mut v = Vec::new();
    for i in 0..ss.len() {
        'outer: for j in 0..ss.len() {
            if i == j { continue; }
            for g in &ss[i] { for h in &ss[j] { if !intersect(g, h).is_empty() { v.push(i); break 'outer; } } }
        }
    }
    v
}

/// Both pieces lie on one straight line, or on one circle.
pub fn same_carrier(g: &Seg, h: &Seg) -> bool {
    match (g.is_arc(), h.is_arc()) {
        (false, false) => {
            let (d, e) = (sub(g.b, g.a), sub(h.b, h.a));
            let cr = |u: P2, v: P2| (u[0] * v[1] - u[1] * v[0]).abs() / (len(u) * len(v)).max(1e-24);
            cr(d, e) < 1e-9 && cr(d, sub(h.a, g.a)).min(cr(d, sub(h.b, g.a))) < 1e-9
        }
        (true, true) => { let ((c1, r1, ..), (c2, r2, ..)) = (g.arc(), h.arc()); near(c1, c2) && (r1 - r2).abs() < 1e-6 }
        _ => false,
    }
}

/// Merge consecutive sides that continue the same line or circle (same direction of travel).
fn merge(path: Vec<Seg>, closed: bool) -> Vec<Seg> {
    let join = |g: &Seg, h: &Seg| -> Option<Seg> {
        if !same_carrier(g, h) || !near(g.b, h.a) { return None; }
        if !g.is_arc() { let (d, e) = (sub(g.b, g.a), sub(h.b, h.a)); return (d[0] * e[0] + d[1] * e[1] > 0.0).then_some(Seg { a: g.a, b: h.b, k: 0.0 }); }
        let (w1, w2) = (g.arc().3, h.arc().3);
        (w1 * w2 > 0.0 && (w1 + w2).abs() < TAU - 1e-6).then(|| Seg { a: g.a, b: h.b, k: ((w1 + w2) / 4.0).tan() })
    };
    let mut out: Vec<Seg> = Vec::new();
    for s in path {
        match (out.last().and_then(|l| join(l, &s)), out.last_mut()) {
            (Some(m), Some(l)) => *l = m,
            _ => out.push(s),
        }
    }
    if closed && out.len() > 2 {
        if let Some(m) = join(&out[out.len() - 1], &out[0]) { out[0] = m; out.pop(); }
    }
    out
}

/// Join pieces end to end into polylines (closed where they close).
pub fn chain(mut left: Vec<Seg>) -> Vec<Shape2> {
    let mut out = Vec::new();
    while let Some(first) = left.pop() {
        let mut path = vec![first];
        loop {
            let end = path[path.len() - 1].b;
            if near(end, path[0].a) { break; }
            let Some(k) = left.iter().position(|s| near(s.a, end) || near(s.b, end)) else { break };
            let s = left.swap_remove(k);
            path.push(if near(s.a, end) { s } else { s.rev() });
        }
        if !near(path[path.len() - 1].b, path[0].a) {
            loop {
                let start = path[0].a;
                let Some(k) = left.iter().position(|s| near(s.a, start) || near(s.b, start)) else { break };
                let s = left.swap_remove(k);
                path.insert(0, if near(s.b, start) { s } else { s.rev() });
            }
        }
        let closed = near(path[path.len() - 1].b, path[0].a);
        let path = merge(path, closed);
        let mut pts: Vec<P2> = path.iter().map(|s| s.a).collect();
        if !closed { pts.push(path[path.len() - 1].b); }
        out.push(Shape2::Poly { pts, bulge: path.iter().map(|s| s.k).collect(), closed });
    }
    out
}

/// Delete the piece nearest `q` (within `tol`). Returns the new shapes and, for the shapes kept
/// unchanged at the front of the list, their old indices; changed shapes are rebuilt after them.
pub fn trim(shapes: &[Shape2], q: P2, tol: f64) -> Option<(Vec<Shape2>, Vec<usize>)> {
    let all: Vec<usize> = (0..shapes.len()).collect();
    let pcs = pieces(shapes, &all);
    let (hit, _) = pcs.iter().enumerate().map(|(i, (_, g))| (i, dist(g, q))).filter(|x| x.1 < tol).min_by(|a, b| a.1.total_cmp(&b.1))?;
    // Grow the deleted span across joints that are not real junctions: the next piece continues
    // the same line or circle and no other piece meets there (a circle's halves, re-joined pieces).
    let mut span = vec![hit];
    loop {
        let mut grew = false;
        for &e in &[pcs[span[0]].1, pcs[span[span.len() - 1]].1] {
            for end in [e.a, e.b] {
                let meet: Vec<usize> = (0..pcs.len()).filter(|&i| near(pcs[i].1.a, end) || near(pcs[i].1.b, end)).collect();
                let others: Vec<usize> = meet.iter().copied().filter(|i| !span.contains(i)).collect();
                if meet.len() == 2 && others.len() == 1 && same_carrier(&e, &pcs[others[0]].1) {
                    span.push(others[0]);
                    grew = true;
                }
            }
        }
        if !grew { break; }
    }
    let mut affected = crossing_shapes(shapes);
    affected.push(pcs[hit].0);
    let rest: Vec<Seg> = pcs.iter().enumerate().filter(|(i, (s, _))| !span.contains(i) && affected.contains(s)).map(|(_, (_, g))| *g).collect();
    let keep: Vec<usize> = all.into_iter().filter(|i| !affected.contains(i)).collect();
    let mut out: Vec<Shape2> = keep.iter().map(|&i| shapes[i].clone()).collect();
    out.extend(chain(rest));
    Some((out, keep))
}

/// Area enclosed by a closed shape (arcs sampled finely).
#[cfg(test)]
pub fn area(s: &Shape2) -> f64 {
    let p: Vec<P2> = segs(s).iter().flat_map(|g| { let v = g.samples(2000); v[..v.len() - 1].to_vec() }).collect();
    (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>().abs() / 2.0
}

/// Distance from a point to a segment (sampled for arcs).
pub fn dist(s: &Seg, p: P2) -> f64 {
    s.samples(32).windows(2).map(|w| {
        let d = sub(w[1], w[0]);
        let t = (((p[0] - w[0][0]) * d[0] + (p[1] - w[0][1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-24)).clamp(0.0, 1.0);
        len(sub(p, [w[0][0] + d[0] * t, w[0][1] + d[1] * t]))
    }).fold(f64::MAX, f64::min)
}

/// A wall `t` thick along an open line, which may have arcs in it; corners between straight sides are rounded.
pub fn thin_line(line: &Shape2, t: f64) -> Result<Shape2, String> {
    let Shape2::Poly { pts, bulge, closed: false } = line else { return Err("a thin wall needs an open line".into()) };
    if bulge.iter().all(|k| k.abs() < 1e-9) { return sheet_profile(line, t, t * 0.5, 0.5).map(|x| x.0); }
    if t <= 0.0 { return Err("the wall thickness must be more than 0".into()); }
    let straight = |j: usize| bulge.get(j).is_none_or(|k| k.abs() < 1e-9);
    let mut mid = line.clone();
    for i in (1..pts.len() - 1).rev() {
        if !(straight(i - 1) && straight(i)) { continue; }
        mid = match round_corner(&mid, i, t) { Ok(s) => s, Err(e) if e == "corner is straight" => mid, Err(e) => return Err(format!("corner {i}: {e}")) };
    }
    wall(&mid, t)
}

/// The closed outline of an open line made `t` thick.
fn wall(mid: &Shape2, t: f64) -> Result<Shape2, String> {
    let (Shape2::Poly { pts: pa, bulge: ba, .. }, Shape2::Poly { pts: pb, bulge: bb, .. }) = (offset(mid, t / 2.0)?, offset(mid, -t / 2.0)?) else { return Err("sheet offset failed".into()) };
    let mut p = pa.clone();
    p.extend(pb.iter().rev());
    let mut k = ba.clone();
    k.push(0.0);
    k.extend(bb.iter().rev().map(|x| -x));
    k.push(0.0);
    Ok(Shape2::Poly { pts: p, bulge: k, closed: true })
}

/// Sheet metal: an open line (the sheet's middle) bent with inside radius `r` at every corner, made `t` thick.
/// Returns the closed cross-section and the flat (developed) length for K-factor `kf`.
pub fn sheet_profile(line: &Shape2, t: f64, r: f64, kf: f64) -> Result<(Shape2, f64), String> {
    let Shape2::Poly { pts, closed: false, .. } = line else { return Err("sheet metal needs an open line (draw it with Line, press Enter)".into()) };
    if t <= 0.0 || r < 0.0 { return Err("thickness must be > 0 and bend radius >= 0".into()); }
    let mut mid = line.clone();
    for i in (1..pts.len().saturating_sub(1)).rev() {
        mid = match round_corner(&mid, i, r + t / 2.0) { Ok(s) => s, Err(e) if e == "corner is straight" => mid, Err(e) => return Err(format!("bend {i}: {e}")) };
    }
    let flat: f64 = segs(&mid).iter().map(|g| if g.is_arc() { 4.0 * g.k.abs().atan() * (r + kf * t) } else { len(sub(g.b, g.a)) }).sum();
    Ok((wall(&mid, t)?, flat))
}

/// Round a polyline corner: vertex `i` becomes a tangent arc of radius `r` (both sides must be lines).
pub fn round_corner(s: &Shape2, i: usize, r: f64) -> Result<Shape2, String> {
    let Shape2::Poly { pts, bulge, closed } = s else { return Err("round corner works on line sketches".into()) };
    let n = pts.len();
    if !*closed && (i == 0 || i + 1 >= n) { return Err("an open line's end has no corner".into()); }
    let (ip, inx) = ((i + n - 1) % n, (i + 1) % n);
    let bg = |j: usize| bulge.get(j).copied().unwrap_or(0.0);
    if bg(ip).abs() > 1e-9 || bg(i).abs() > 1e-9 { return Err("both sides of the corner must be straight".into()); }
    let (p, a, b) = (pts[i], pts[ip], pts[inx]);
    let (u, v) = (sub(a, p), sub(b, p));
    let (lu, lv) = (len(u), len(v));
    let (u, v) = ([u[0] / lu, u[1] / lu], [v[0] / lv, v[1] / lv]);
    let phi = (u[0] * v[0] + u[1] * v[1]).clamp(-1.0, 1.0).acos();
    if phi < 1e-6 || (PI - phi) < 1e-6 { return Err("corner is straight".into()); }
    let t = r / (phi / 2.0).tan();
    if t >= lu - 1e-9 || t >= lv - 1e-9 { return Err("radius too big for this corner".into()); }
    let (p1, p2) = ([p[0] + u[0] * t, p[1] + u[1] * t], [p[0] + v[0] * t, p[1] + v[1] * t]);
    let turn = (p[0] - a[0]) * (b[1] - p[1]) - (p[1] - a[1]) * (b[0] - p[0]);
    let k = ((PI - phi) / 4.0).tan() * turn.signum();
    let mut np = pts.clone();
    np.splice(i..=i, [p1, p2]);
    let mut nb: Vec<f64> = (0..if *closed { n } else { n - 1 }).map(bg).collect();
    nb.insert(i, k);
    Ok(Shape2::Poly { pts: np, bulge: nb, closed: *closed })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offset_rect_and_rounded() {
        let r = Shape2::Poly { pts: vec![[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [0.0, 10.0]], bulge: vec![0.0; 4], closed: true };
        assert!((area(&offset(&r, 2.0).unwrap()) - 24.0 * 14.0).abs() < 1e-6);
        assert!((area(&offset(&r, -2.0).unwrap()) - 16.0 * 6.0).abs() < 1e-6);
        let k = (std::f64::consts::PI / 4.0).tan();
        let st = Shape2::Poly { pts: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]], bulge: vec![0.0, k, 0.0, k], closed: true };
        let o = offset(&st, 3.0).unwrap();
        let want = 40.0 * 26.0 + std::f64::consts::PI * 13.0 * 13.0;
        assert!((area(&o) - want).abs() < 0.05, "{} vs {want}", area(&o));
    }

    fn rect() -> Shape2 { Shape2::Poly { pts: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]], bulge: vec![0.0; 4], closed: true } }

    #[test]
    fn arc_math() {
        let s = Seg { a: [1.0, 0.0], b: [-1.0, 0.0], k: 1.0 };
        let (c, r, _, w) = s.arc();
        assert!(near(c, [0.0, 0.0]) && (r - 1.0).abs() < 1e-12 && (w - PI).abs() < 1e-12);
        assert!(near(s.at(0.5), [0.0, 1.0]));
        assert!((s.param([0.0, 1.0]).unwrap() - 0.5).abs() < 1e-9);
        let (t0, t1) = s.tangents();
        assert!(near(t0, [0.0, 1.0]) && near(t1, [0.0, -1.0]));
    }

    #[test]
    fn round_corner_area() {
        let s = round_corner(&rect(), 0, 5.0).unwrap();
        let want = 800.0 - (25.0 - PI * 25.0 / 4.0);
        assert!((area(&s) - want).abs() < 1e-3, "{} vs {want}", area(&s));
    }

    #[test]
    fn trim_rect_and_circle_into_one_outline() {
        let shapes = vec![rect(), Shape2::Circle { cx: 40.0, cy: 10.0, r: 6.0 }];
        let (s1, _) = trim(&shapes, [40.0, 10.0], 0.5).unwrap(); // rect side inside the circle
        let (s2, keep) = trim(&s1, [34.0, 10.0], 0.5).unwrap(); // circle arc inside the rect
        assert!(keep.is_empty());
        assert_eq!(s2.len(), 1);
        assert!(matches!(s2[0], Shape2::Poly { closed: true, .. }));
        let want = 800.0 + PI * 36.0 / 2.0;
        assert!((area(&s2[0]) - want).abs() < 1e-2, "{} vs {want}", area(&s2[0]));
    }
}
