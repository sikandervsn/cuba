//! Exact volume of a solid, computed by Cuba from its faces' own surfaces.
//!
//! The divergence theorem turns the volume into a sum over the boundary:
//! `V = 1/3 Σ_faces ± ∫∫_D S·(S_u × S_v) du dv`, each face's integral taken over its trimmed
//! parameter domain `D` with the sign of the way the face points out of the material.
//! Green's theorem then turns each trimmed integral into one along the face's boundary curves
//! in (u, v): `∫∫_D h du dv = ∮ H(u, v) dv` with `H(u, v) = ∫_{u0}^{u} h(s, v) ds`, so no face
//! is ever meshed. Every integral is adaptive Gauss–Kronrod (7/15 points), split at the knots of
//! the splines involved, run until its own error estimate is inside a tolerance scaled to the
//! part, and refused if it does not get there.
//!
//! Planes, cylinders, cones, spheres, tori and (rational) B-spline surfaces, including the
//! certified nets of blends and sweeps, are evaluated exactly. Anything else, a shell that is not
//! closed and consistently oriented, a loop whose boundary curves do not join up in (u, v), or an
//! integral that does not converge gives `None`, and the caller asks the engine instead.

use solidcore_record::brep::{Brep, Curve2, Loop, Shell, Surface};
use solidcraft_kernel::Body;

type V3 = [f64; 3];
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn mul(a: V3, s: f64) -> V3 { [a[0] * s, a[1] * s, a[2] * s] }
fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }

/// Highest spline degree the record allows (`MAX_SPLINE_DEGREE` = 16) plus one.
const MAXP: usize = 17;

// ---------------------------------------------------------------- B-spline basis

/// The knot span holding `t` for `n` control points of degree `p` (`k[s] ≤ t < k[s+1]`,
/// the last non-empty span at the end of the range).
fn span(k: &[f64], p: usize, n: usize, t: f64) -> usize {
    if t >= k[n] {
        let mut s = n - 1;
        while s > p && k[s] >= k[s + 1] { s -= 1; }
        return s;
    }
    if t <= k[p] {
        let mut s = p;
        while s + 1 < n && k[s] >= k[s + 1] { s += 1; }
        return s;
    }
    let (mut lo, mut hi) = (p, n);
    let mut mid = (lo + hi) / 2;
    while t < k[mid] || t >= k[mid + 1] {
        if t < k[mid] { hi = mid } else { lo = mid }
        mid = (lo + hi) / 2;
    }
    mid
}

/// The `p + 1` basis functions non-zero on span `s` at `t`, and their first derivatives.
fn basis(k: &[f64], p: usize, s: usize, t: f64, nb: &mut [f64; MAXP], db: &mut [f64; MAXP]) {
    let mut ndu = [[0.0f64; MAXP]; MAXP];
    let (mut left, mut right) = ([0.0f64; MAXP], [0.0f64; MAXP]);
    ndu[0][0] = 1.0;
    for j in 1..=p {
        left[j] = t - k[s + 1 - j];
        right[j] = k[s + j] - t;
        let mut saved = 0.0;
        for r in 0..j {
            ndu[j][r] = right[r + 1] + left[j - r];
            let tmp = if ndu[j][r] != 0.0 { ndu[r][j - 1] / ndu[j][r] } else { 0.0 };
            ndu[r][j] = saved + right[r + 1] * tmp;
            saved = left[j - r] * tmp;
        }
        ndu[j][j] = saved;
    }
    for r in 0..=p {
        nb[r] = ndu[r][p];
        db[r] = 0.0;
        if p == 0 { continue; }
        let i = s + r - p;
        let a = if r >= 1 { let d = k[i + p] - k[i]; if d != 0.0 { ndu[r - 1][p - 1] / d } else { 0.0 } } else { 0.0 };
        let b = if r < p { let d = k[i + p + 1] - k[i + 1]; if d != 0.0 { ndu[r][p - 1] / d } else { 0.0 } } else { 0.0 };
        db[r] = p as f64 * (a - b);
    }
}

/// Degree of a spline of `n` control points on `k`, if the record is well formed.
fn degree(k: &[f64], n: usize) -> Option<usize> {
    let p = k.len().checked_sub(n + 1)?;
    (p < MAXP && n > p).then_some(p)
}

// ---------------------------------------------------------------- surfaces

/// A face's surface in its own (u, v): point and both first partials.
enum Surf<'a> {
    Plane { o: V3, u: V3, v: V3 },
    Cyl { o: V3, x: V3, y: V3, z: V3, r: f64 },
    Cone { o: V3, x: V3, y: V3, z: V3, r0: f64, tan: f64 },
    Sphere { o: V3, x: V3, y: V3, z: V3, r: f64 },
    Torus { o: V3, x: V3, y: V3, z: V3, big: f64, small: f64, start: f64 },
    Nurbs { uk: &'a [f64], vk: &'a [f64], pu: usize, pv: usize, nu: usize, nv: usize, pts: Pts<'a> },
}
enum Pts<'a> { Plain(&'a [Vec<[f64; 3]>]), Rational(&'a [Vec<[f64; 4]>]) }

impl<'a> Surf<'a> {
    fn of(s: &'a Surface) -> Option<Surf<'a>> {
        let fr = |f: &solidcore_record::brep::Frame| (f.origin, f.x_axis, f.y_axis, cross(f.x_axis, f.y_axis));
        Some(match s {
            Surface::Plane { origin, u_axis, v_axis } => Surf::Plane { o: *origin, u: *u_axis, v: *v_axis },
            Surface::PlaneThrough { origin, u_point, v_point } => Surf::Plane { o: *origin, u: sub(*u_point, *origin), v: sub(*v_point, *origin) },
            Surface::Cylinder { frame, radius } => { let (o, x, y, z) = fr(frame); Surf::Cyl { o, x, y, z, r: *radius } }
            Surface::Cone { frame, radius_at_origin, half_angle } => { let (o, x, y, z) = fr(frame); Surf::Cone { o, x, y, z, r0: *radius_at_origin, tan: half_angle.tan() } }
            Surface::Sphere { frame, radius } => { let (o, x, y, z) = fr(frame); Surf::Sphere { o, x, y, z, r: *radius } }
            Surface::Torus { frame, major_radius, minor_radius, tube_start } => { let (o, x, y, z) = fr(frame); Surf::Torus { o, x, y, z, big: *major_radius, small: *minor_radius, start: *tube_start } }
            Surface::Spline { u_knots, v_knots, points } => {
                let (nu, nv) = (points.len(), points.first()?.len());
                if points.iter().any(|r| r.len() != nv) { return None; }
                Surf::Nurbs { uk: u_knots, vk: v_knots, pu: degree(u_knots, nu)?, pv: degree(v_knots, nv)?, nu, nv, pts: Pts::Plain(points) }
            }
            Surface::RationalSpline { u_knots, v_knots, homogeneous } => {
                let (nu, nv) = (homogeneous.len(), homogeneous.first()?.len());
                if homogeneous.iter().any(|r| r.len() != nv) { return None; }
                Surf::Nurbs { uk: u_knots, vk: v_knots, pu: degree(u_knots, nu)?, pv: degree(v_knots, nv)?, nu, nv, pts: Pts::Rational(homogeneous) }
            }
            _ => return None,
        })
    }

    /// `S·(S_u × S_v)` at (u, v): the divergence theorem's integrand for `F = p`.
    fn flux(&self, u: f64, v: f64) -> f64 {
        let (s, su, sv) = self.eval(u, v);
        dot(s, cross(su, sv))
    }

    fn eval(&self, u: f64, v: f64) -> (V3, V3, V3) {
        let ring = |x: V3, y: V3, a: f64| (add(mul(x, a.cos()), mul(y, a.sin())), add(mul(x, -a.sin()), mul(y, a.cos())));
        match *self {
            Surf::Plane { o, u: uu, v: vv } => (add(o, add(mul(uu, u), mul(vv, v))), uu, vv),
            Surf::Cyl { o, x, y, z, r } => {
                let (e, de) = ring(x, y, u);
                (add(o, add(mul(z, v), mul(e, r))), mul(de, r), z)
            }
            Surf::Cone { o, x, y, z, r0, tan } => {
                let (e, de) = ring(x, y, u);
                let r = r0 + v * tan;
                (add(o, add(mul(z, v), mul(e, r))), mul(de, r), add(z, mul(e, tan)))
            }
            Surf::Sphere { o, x, y, z, r } => {
                let (e, de) = ring(x, y, u);
                let (cv, sv) = (v.cos(), v.sin());
                (add(o, mul(add(mul(e, cv), mul(z, sv)), r)), mul(de, r * cv), mul(add(mul(e, -sv), mul(z, cv)), r))
            }
            Surf::Torus { o, x, y, z, big, small, start } => {
                let (e, de) = ring(x, y, u);
                let w = v + start;
                let rr = big + small * w.cos();
                (add(o, add(mul(e, rr), mul(z, small * w.sin()))), mul(de, rr), add(mul(e, -small * w.sin()), mul(z, small * w.cos())))
            }
            Surf::Nurbs { uk, vk, pu, pv, nu, nv, ref pts } => {
                let (su, sv) = (span(uk, pu, nu, u), span(vk, pv, nv, v));
                let (mut bu, mut du, mut bv, mut dv) = ([0.0; MAXP], [0.0; MAXP], [0.0; MAXP], [0.0; MAXP]);
                basis(uk, pu, su, u, &mut bu, &mut du);
                basis(vk, pv, sv, v, &mut bv, &mut dv);
                // Homogeneous point and partials.
                let (mut a, mut au, mut av) = ([0.0f64; 4], [0.0f64; 4], [0.0f64; 4]);
                for r in 0..=pu {
                    let i = su - pu + r;
                    for c in 0..=pv {
                        let j = sv - pv + c;
                        let q: [f64; 4] = match pts { Pts::Plain(p) => { let p = p[i][j]; [p[0], p[1], p[2], 1.0] } Pts::Rational(p) => p[i][j] };
                        let (n, nu_, nv_) = (bu[r] * bv[c], du[r] * bv[c], bu[r] * dv[c]);
                        for d in 0..4 { a[d] += n * q[d]; au[d] += nu_ * q[d]; av[d] += nv_ * q[d]; }
                    }
                }
                let w = a[3];
                let s = [a[0] / w, a[1] / w, a[2] / w];
                let part = |g: [f64; 4]| [(g[0] - s[0] * g[3]) / w, (g[1] - s[1] * g[3]) / w, (g[2] - s[2] * g[3]) / w];
                (s, part(au), part(av))
            }
        }
    }

    /// Parameter values in `[a, b]` where the integrand along u may lose smoothness.
    fn u_breaks(&self) -> &[f64] { if let Surf::Nurbs { uk, .. } = self { uk } else { &[] } }
}

// ---------------------------------------------------------------- boundary curves

/// A pcurve in a face's (u, v): point and derivative at t.
fn curve2(c: &Curve2, t: f64) -> Option<([f64; 2], [f64; 2])> {
    let (k, n) = match c { Curve2::Spline { knots, points } => (knots, points.len()), Curve2::RationalSpline { knots, homogeneous } => (knots, homogeneous.len()) };
    let p = degree(k, n)?;
    let s = span(k, p, n, t);
    let (mut b, mut d) = ([0.0; MAXP], [0.0; MAXP]);
    basis(k, p, s, t, &mut b, &mut d);
    let (mut a, mut ad) = ([0.0f64; 3], [0.0f64; 3]);
    for r in 0..=p {
        let i = s - p + r;
        let q = match c { Curve2::Spline { points, .. } => [points[i][0], points[i][1], 1.0], Curve2::RationalSpline { homogeneous, .. } => homogeneous[i] };
        for x in 0..3 { a[x] += b[r] * q[x]; ad[x] += d[r] * q[x]; }
    }
    let w = a[2];
    let pt = [a[0] / w, a[1] / w];
    Some((pt, [(ad[0] - pt[0] * ad[2]) / w, (ad[1] - pt[1] * ad[2]) / w]))
}
fn curve2_knots(c: &Curve2) -> &[f64] { match c { Curve2::Spline { knots, .. } | Curve2::RationalSpline { knots, .. } => knots } }

// ---------------------------------------------------------------- integration

const XGK: [f64; 8] = [0.991455371120812639206854697526329, 0.949107912342758524526189684047851, 0.864864423359769072789712788640926, 0.741531185599394439863864773280788, 0.586087235467691130294144845693013, 0.405845151377397166906606412076961, 0.207784955007898467600689403773245, 0.0];
const WGK: [f64; 8] = [0.022935322010529224963732008058970, 0.063092092629978553290700663189204, 0.104790010322250183839876322541518, 0.140653259715525918745189590510238, 0.169004726639267902826583426598550, 0.190350578064785409913256402421014, 0.204432940075298892414161999234649, 0.209482141084727828012999174891714];
const WG: [f64; 4] = [0.129484966168869693270611432679082, 0.279705391489276667901467771423780, 0.381830050505118944950369775488975, 0.417959183673469387755102040816327];

/// `∫_a^b f`, adaptive 7/15-point Gauss–Kronrod to an absolute `tol`. Sets `*ok = false` if
/// some piece does not converge (or the integrand stops being finite).
fn integrate(f: &mut dyn FnMut(f64) -> f64, a: f64, b: f64, tol: f64, depth: u32, ok: &mut bool) -> f64 {
    if a == b || !*ok { return 0.0; }
    let left = BUDGET.with(|c| { let v = c.get() - 15; c.set(v); v });
    if left < 0 { *ok = false; return 0.0; }
    let (c, h) = ((a + b) / 2.0, (b - a) / 2.0);
    let fc = f(c);
    let (mut k, mut g, mut ka) = (fc * WGK[7], fc * WG[3], fc.abs() * WGK[7]);
    for j in 0..7 {
        let x = h * XGK[j];
        let (f1, f2) = (f(c - x), f(c + x));
        k += WGK[j] * (f1 + f2);
        ka += WGK[j] * (f1.abs() + f2.abs());
        if j % 2 == 1 { g += WG[j / 2] * (f1 + f2); }
    }
    let (k, g, ka) = (k * h, g * h, ka * h.abs());
    if !k.is_finite() { *ok = false; return 0.0; }
    let err = (k - g).abs();
    // Converged when inside the tolerance, or down at the rounding noise of the values summed.
    if err <= tol.max(ka * 1e-13) || depth == 0 {
        if err > tol { *ok = false; }
        return k;
    }
    integrate(f, a, c, tol / 2.0, depth - 1, ok) + integrate(f, c, b, tol / 2.0, depth - 1, ok)
}

/// `∫_a^b f` split at the `breaks` strictly inside `(a, b)` (either order of a and b).
fn integrate_split(f: &mut dyn FnMut(f64) -> f64, a: f64, b: f64, breaks: &[f64], tol: f64, ok: &mut bool) -> f64 {
    let (lo, hi, sign) = if a <= b { (a, b, 1.0) } else { (b, a, -1.0) };
    let mut cuts: Vec<f64> = vec![lo];
    let eps = (hi - lo).abs() * 1e-12;
    for &k in breaks { if k > lo + eps && k < hi - eps && cuts.last().is_none_or(|l| k > *l + eps) { cuts.push(k); } }
    cuts.push(hi);
    let n = (cuts.len() - 1) as f64;
    let mut sum = 0.0;
    for w in cuts.windows(2) { sum += integrate(f, w[0], w[1], tol / n, 24, ok); }
    sign * sum
}

thread_local! {
    /// Integrand evaluations a face may still spend; past it the face is left to the engine.
    static BUDGET: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}
/// Evaluations one face may take: far above what any face in the tests needs.
const FACE_BUDGET: i64 = 4_000_000;

// ---------------------------------------------------------------- the solid

/// The solid's exact volume from its faces, or `None` where Cuba cannot vouch for it.
pub fn brep_volume(rec: &Brep) -> Option<f64> {
    // Scale: the part's size sets the tolerances (an absolute 1e-13 of its bounding cube).
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for v in &rec.vertices { for d in 0..3 { lo[d] = lo[d].min(v.point[d]); hi[d] = hi[d].max(v.point[d]); } }
    let size = (0..3).map(|d| hi[d] - lo[d]).fold(0.0f64, f64::max).max(1e-3);
    let mut jobs: Vec<(u32, f64)> = Vec::new();
    for sh in &rec.shells {
        let Shell::Faces { faces, .. } = sh else { continue };
        // Closed and consistently oriented: every edge used once each way round.
        let mut ways = vec![[0u32; 2]; rec.edges.len()];
        for of in faces {
            let face = rec.faces.get(of.face as usize)?;
            for l in &face.loops {
                if let Loop::Edges { edges } = l { for oe in edges { ways.get_mut(oe.edge as usize)?[usize::from(oe.forward == of.forward)] += 1; } }
            }
        }
        if !ways.iter().all(|w| *w == [1, 1] || *w == [0, 0]) { return None; }
        jobs.extend(faces.iter().map(|of| (of.face, if of.forward { 1.0 } else { -1.0 })));
    }
    if jobs.is_empty() { return None; }
    let tol = (size * size * size * std::env::var("CUBA_MASS_TOL").ok().and_then(|t| t.parse().ok()).unwrap_or(1e-12)).max(1e-15);
    let run = |part: &[(u32, f64)]| -> Option<f64> {
        let mut sum = 0.0;
        for &(f, sign) in part { sum += sign * face_flux(rec, f as usize, tol)?; }
        Some(sum)
    };
    // Faces are independent: share them out over the cores.
    let threads = crate::plat::thread::available_parallelism().map_or(1, |n| n.get()).min(16);
    let total = if jobs.len() < 32 || threads < 2 {
        run(&jobs)?
    } else {
        let chunk = jobs.len().div_ceil(threads);
        let parts: Vec<Option<f64>> = crate::plat::thread::scope(|s| {
            let hs: Vec<_> = jobs.chunks(chunk).map(|c| s.spawn(move || run(c))).collect();
            hs.into_iter().map(|h| h.join().ok().flatten()).collect()
        });
        parts.into_iter().sum::<Option<f64>>()?
    };
    let v = total / 3.0;
    (v.is_finite() && v > 0.0).then_some(v)
}

/// `∫∫_D S·(S_u × S_v) du dv` over one face's trimmed domain, natural normal.
fn face_flux(rec: &Brep, f: usize, tol: f64) -> Option<f64> {
    BUDGET.with(|c| c.set(FACE_BUDGET));
    let t = crate::plat::Instant::now();
    let face = rec.faces.get(f)?;
    let surf = Surf::of(face.parameters());
    let (out, how) = match &surf {
        None => (None, "unsupported"),
        Some(s) => match rect_of(face) {
            Some(r) => (rect_flux(s, r, tol), "grid"),
            None => (green_flux(rec, face, s, tol), "boundary"),
        },
    };
    if std::env::var("CUBA_MASS").is_ok_and(|m| m == "faces") {
        let what = match &face.surface { Surface::Blend { .. } => "blend-net ", Surface::Sweep { .. } => "sweep-net ", Surface::BallPatch { .. } => "ball-net ", _ => "" };
        let kind = what.to_string() + &match face.parameters() { Surface::Spline { u_knots, v_knots, .. } | Surface::RationalSpline { u_knots, v_knots, .. } => format!("spline {}x{} knots", u_knots.len(), v_knots.len()), s => format!("{:?}", std::mem::discriminant(s)) };
        let used = FACE_BUDGET - BUDGET.with(|c| c.get());
        eprintln!("[face] #{f:<4} {kind:<24} {how:<9} {:>8.2} ms {used:>9} evals {}", t.elapsed().as_secs_f64() * 1e3, if out.is_some() { "ok" } else { "REFUSED" });
    }
    out
}

/// The face's trimmed domain when it is a plain rectangle of (u, v): one loop whose boundary
/// curves all run along u or v on the rectangle round their ends. `None` for anything else.
fn rect_of(face: &solidcore_record::brep::Face) -> Option<[[f64; 2]; 2]> {
    let [Loop::Edges { edges }] = face.loops.as_slice() else { return None };
    let ctrl = |c: &Curve2| -> Vec<[f64; 2]> { match c { Curve2::Spline { points, .. } => points.clone(), Curve2::RationalSpline { homogeneous, .. } => homogeneous.iter().map(|h| [h[0] / h[2], h[1] / h[2]]).collect() } };
    let pts: Vec<Vec<[f64; 2]>> = edges.iter().map(|oe| ctrl(&oe.pcurve)).collect();
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in pts.iter().flatten() { for d in 0..2 { lo[d] = lo[d].min(p[d]); hi[d] = hi[d].max(p[d]); } }
    let eps = 1e-9 * (hi[0] - lo[0]).abs().max((hi[1] - lo[1]).abs()).max(1e-12);
    if hi[0] - lo[0] <= eps || hi[1] - lo[1] <= eps { return None; }
    for c in &pts {
        let on = |d: usize, x: f64| c.iter().all(|p| (p[d] - x).abs() <= eps);
        if !(on(0, lo[0]) || on(0, hi[0]) || on(1, lo[1]) || on(1, hi[1])) { return None; }
    }
    Some([[lo[0], hi[0]], [lo[1], hi[1]]])
}

/// `∫∫` over a whole rectangle of (u, v), cell by cell between the knots.
fn rect_flux(surf: &Surf, r: [[f64; 2]; 2], tol: f64) -> Option<f64> {
    let (uk, vk): (&[f64], &[f64]) = match surf { Surf::Nurbs { uk, vk, .. } => (uk, vk), _ => (&[], &[]) };
    let du = (r[0][1] - r[0][0]).max(1e-12);
    let mut ok = true;
    let mut outer = |u: f64| -> f64 {
        let mut iok = true;
        let mut inner = |v: f64| surf.flux(u, v);
        let h = integrate_split(&mut inner, r[1][0], r[1][1], vk, tol / du * 0.1, &mut iok);
        if !iok { BUDGET.with(|c| c.set(-1)); }
        h
    };
    let v = integrate_split(&mut outer, r[0][0], r[0][1], uk, tol, &mut ok);
    (ok && BUDGET.with(|c| c.get()) >= 0).then_some(v)
}

/// `∫∫_D` by Green's theorem along the face's boundary curves.
fn green_flux(rec: &Brep, face: &solidcore_record::brep::Face, surf: &Surf, tol: f64) -> Option<f64> {
    let u0 = face.domain[0][0];
    let span_uv = (face.domain[0][1] - face.domain[0][0]).abs().max((face.domain[1][1] - face.domain[1][0]).abs()).max(1e-12);
    let mut ok = true;
    let mut sum = 0.0;
    for l in &face.loops {
        let Loop::Edges { edges } = l else { continue };
        let mut first: Option<[f64; 2]> = None;
        let mut last: Option<[f64; 2]> = None;
        for oe in edges {
            let e = rec.edges.get(oe.edge as usize)?;
            let [t0, t1] = e.interval;
            let (ta, tb) = if oe.forward { (t0, t1) } else { (t1, t0) };
            // The loop must join up in (u, v), or Green's theorem does not hold.
            let start = curve2(&oe.pcurve, ta)?.0;
            if let Some(prev) = last { if (prev[0] - start[0]).abs().max((prev[1] - start[1]).abs()) > 1e-7 * span_uv { return None; } }
            if first.is_none() { first = Some(start); }
            last = Some(curve2(&oe.pcurve, tb)?.0);
            let breaks = curve2_knots(&oe.pcurve);
            let mut bad = false;
            let mut outer = |t: f64| -> f64 {
                let Some(((u, v), (_, dv))) = curve2(&oe.pcurve, t).map(|(p, d)| ((p[0], p[1]), (d[0], d[1]))) else { bad = true; return 0.0 };
                if dv == 0.0 { return 0.0; }
                let mut inner = |s: f64| surf.flux(s, v);
                let mut iok = true;
                let h = integrate_split(&mut inner, u0, u, surf.u_breaks(), tol / span_uv * 0.1, &mut iok);
                if !iok { bad = true; }
                h * dv
            };
            sum += integrate_split(&mut outer, ta, tb, breaks, tol, &mut ok);
            if bad { return None; }
        }
        if let (Some(a), Some(b)) = (first, last) { if (a[0] - b[0]).abs().max((a[1] - b[1]).abs()) > 1e-7 * span_uv { return None; } }
    }
    (ok && BUDGET.with(|c| c.get()) >= 0).then_some(sum)
}

/// The volume Cuba reports for `b`: its own exact integration where it can vouch for it, else
/// the engine's. `CUBA_MASS=engine` always asks the engine; `CUBA_MASS=check` computes both and
/// prints how far apart they are and how long each took.
pub fn volume(b: &Body) -> Option<f64> {
    if b.is_mesh() { return b.volume_at(0.01); }
    let mode = std::env::var("CUBA_MASS").unwrap_or_default();
    if mode == "engine" { return b.volume_at(0.01); }
    if mode != "check" { if let Some(v) = recalled(b) { return Some(v); } }
    let t = crate::plat::Instant::now();
    let own = brep_volume(b.record());
    if mode == "check" {
        let own_ms = t.elapsed().as_secs_f64() * 1e3;
        let t = crate::plat::Instant::now();
        let eng = b.volume_at(0.01);
        let eng_ms = t.elapsed().as_secs_f64() * 1e3;
        let rel = match (own, eng) { (Some(a), Some(e)) => format!("{:.3e}", ((a - e) / e).abs()), _ => "-".into() };
        eprintln!("[mass] cuba {own:?} in {own_ms:.2} ms | engine {eng:?} in {eng_ms:.1} ms | rel diff {rel}");
    }
    own.or_else(|| b.volume_at(0.01))
}

/// Volumes already measured, by the solid they belong to (its shared record). The record is
/// held here too, so its address cannot be reused by another solid while it is remembered.
static KNOWN: std::sync::Mutex<Vec<(std::sync::Arc<Brep>, f64)>> = std::sync::Mutex::new(Vec::new());
const KNOWN_MAX: usize = 64;

/// Keep `v` as `b`'s volume (one measured anyway, by the engine's validity check).
pub fn remember(b: &Body, v: f64) {
    if b.is_mesh() || !v.is_finite() { return; }
    let rec = b.shared_record();
    if let Ok(mut k) = KNOWN.lock() {
        if k.iter().any(|(r, _)| std::sync::Arc::ptr_eq(r, &rec)) { return; }
        if k.len() >= KNOWN_MAX { k.remove(0); }
        k.push((rec, v));
    }
}

/// The volume already measured for `b`, if any (nothing is measured here).
pub fn known(b: &Body) -> Option<f64> { if b.is_mesh() { None } else { recalled(b) } }

fn recalled(b: &Body) -> Option<f64> {
    let rec = b.shared_record();
    KNOWN.lock().ok()?.iter().find(|(r, _)| std::sync::Arc::ptr_eq(r, &rec)).map(|(_, v)| *v)
}
