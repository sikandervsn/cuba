//! 2D drawings: an A4 SVG sheet with front, top, right and isometric views (third-angle layout),
//! visible edges solid and hidden edges dashed (found with a small depth buffer per view),
//! overall dimensions and a title block.

use crate::model::TriMesh;

type V = [f64; 3];

struct View { name: &'static str, r: V, u: V, f: V }

fn dot(a: V, b: V) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }

/// Depth buffer of one view over the projected extents.
struct Depth { w: usize, h: usize, lo: [f64; 2], s: f64, z: Vec<f64> }

impl Depth {
    fn new(lo: [f64; 2], hi: [f64; 2]) -> Depth {
        let s = 900.0 / (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-9);
        let (w, h) = (((hi[0] - lo[0]) * s) as usize + 3, ((hi[1] - lo[1]) * s) as usize + 3);
        Depth { w, h, lo, s, z: vec![f64::MAX; w * h] }
    }
    fn px(&self, p: [f64; 3]) -> [f64; 3] { [(p[0] - self.lo[0]) * self.s + 1.0, (p[1] - self.lo[1]) * self.s + 1.0, p[2]] }
    fn tri(&mut self, a: [f64; 3], b: [f64; 3], c: [f64; 3]) {
        let (a, b, c) = (self.px(a), self.px(b), self.px(c));
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-12 { return; }
        let x0 = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
        let x1 = (a[0].max(b[0]).max(c[0]).ceil() as usize).min(self.w - 1);
        let y0 = a[1].min(b[1]).min(c[1]).floor().max(0.0) as usize;
        let y1 = (a[1].max(b[1]).max(c[1]).ceil() as usize).min(self.h - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let w0 = ((b[0] - px) * (c[1] - py) - (b[1] - py) * (c[0] - px)) / area;
                let w1 = ((c[0] - px) * (a[1] - py) - (c[1] - py) * (a[0] - px)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 { continue; }
                let z = w0 * a[2] + w1 * b[2] + w2 * c[2];
                let k = y * self.w + x;
                if z < self.z[k] { self.z[k] = z; }
            }
        }
    }
    /// Seen if nothing in a small neighbourhood is clearly in front.
    fn seen(&self, p: [f64; 3], eps: f64) -> bool {
        let q = self.px(p);
        let (x, y) = (q[0] as isize, q[1] as isize);
        let mut best = f64::MAX;
        for dy in -1..=1 { for dx in -1..=1 {
            let (xx, yy) = (x + dx, y + dy);
            if xx < 0 || yy < 0 || xx as usize >= self.w || yy as usize >= self.h { continue; }
            best = best.min(self.z[yy as usize * self.w + xx as usize]);
        } }
        // An edge lies on the surface: compare against the farthest of the near neighbours' fronts.
        p[2] <= best + eps || best == f64::MAX
    }
}

/// Ramer–Douglas–Peucker: drop points within `tol` of the line through their neighbours.
fn simplify(p: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    if p.len() < 3 { return p.to_vec(); }
    let (a, b) = (p[0], p[p.len() - 1]);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dy);
    let d = |q: [f64; 2]| if l < 1e-12 { (q[0] - a[0]).hypot(q[1] - a[1]) } else { ((q[0] - a[0]) * dy - (q[1] - a[1]) * dx).abs() / l };
    let (k, m) = p[1..p.len() - 1].iter().enumerate().map(|(i, q)| (i + 1, d(*q))).fold((0, -1.0), |x, y| if y.1 > x.1 { y } else { x });
    if m <= tol { return vec![a, b]; }
    let mut v = simplify(&p[..=k], tol);
    v.pop();
    v.extend(simplify(&p[k..], tol));
    v
}

/// Outline of curved faces seen along `f`: mesh edges inside one face whose two triangles face
/// opposite ways (one towards the viewer, one away).
/// Each comes with the face's normal there (pointing out of the part), to test it from just outside.
fn silhouettes(m: &TriMesh, f: V) -> Vec<(Vec<[f64; 3]>, V)> {
    use std::collections::HashMap;
    let key = |i: u32| { let p = m.pos[i as usize]; [(p[0] * 1e3).round() as i64, (p[1] * 1e3).round() as i64, (p[2] * 1e3).round() as i64] };
    let normal = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|i| m.pos[i as usize].map(|x| x as f64));
        let (u, w) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        let l = dot(n, n).sqrt().max(1e-12);
        n.map(|x| x / l)
    };
    let facing = |t: &[u32; 3]| dot(normal(t), f);
    let mut seen: HashMap<([i64; 3], [i64; 3]), (usize, u32, u32)> = HashMap::new();
    let mut out = Vec::new();
    for (ti, t) in m.tris.iter().enumerate() {
        for (i, j) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (ka, kb) = (key(i), key(j));
            let k = if ka < kb { (ka, kb) } else { (kb, ka) };
            match seen.remove(&k) {
                Some((other, a, b)) => {
                    if m.tri_face.get(other) != m.tri_face.get(ti) { continue; }
                    let (s0, s1) = (facing(&m.tris[other]), facing(t));
                    // Strictly opposite, not two triangles both seen edge-on.
                    if s0 * s1 < 0.0 && s0.abs().max(s1.abs()) > 1e-4 {
                        let (n0, n1) = (normal(&m.tris[other]), normal(t));
                        out.push((vec![m.pos[a as usize].map(|x| x as f64), m.pos[b as usize].map(|x| x as f64)], [n0[0] + n1[0], n0[1] + n1[1], n0[2] + n1[2]]));
                    }
                }
                None => { seen.insert(k, (ti, i, j)); }
            }
        }
    }
    out
}

/// `parts`: placed meshes and edges (world coordinates). Returns the SVG text.
pub fn svg(parts: &[(TriMesh, Vec<Vec<[f64; 3]>>)], title: &str, info: &str) -> Result<String, String> {
    if parts.iter().all(|p| p.0.tris.is_empty()) { return Err("nothing to draw".into()); }
    let s3 = 1.0 / 3f64.sqrt();
    let (s2, s6) = (1.0 / 2f64.sqrt(), 1.0 / 6f64.sqrt());
    let views = [
        View { name: "FRONT", r: [1.0, 0.0, 0.0], u: [0.0, 0.0, 1.0], f: [0.0, 1.0, 0.0] },
        View { name: "TOP", r: [1.0, 0.0, 0.0], u: [0.0, 1.0, 0.0], f: [0.0, 0.0, -1.0] },
        View { name: "RIGHT", r: [0.0, 1.0, 0.0], u: [0.0, 0.0, 1.0], f: [-1.0, 0.0, 0.0] },
        View { name: "ISO", r: [s2, s2, 0.0], u: [-s6, s6, 2.0 * s6], f: [-s3, s3, -s3] },
    ];
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for (m, _) in parts { for p in &m.pos { for k in 0..3 { lo[k] = lo[k].min(p[k] as f64); hi[k] = hi[k].max(p[k] as f64); } } }
    let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let diag = (size[0] * size[0] + size[1] * size[1] + size[2] * size[2]).sqrt().max(1e-9);
    // Per view: projected extents and polylines (visible, hidden).
    let mut out = Vec::new();
    for v in &views {
        let pr = |p: V| [dot(p, v.r), dot(p, v.u), dot(p, v.f)];
        let (mut a, mut b) = ([f64::MAX; 2], [f64::MIN; 2]);
        for (m, _) in parts { for p in &m.pos { let q = pr(p.map(|x| x as f64)); for k in 0..2 { a[k] = a[k].min(q[k]); b[k] = b[k].max(q[k]); } } }
        let mut zb = Depth::new(a, b);
        for (m, _) in parts { for t in &m.tris { let [x, y, z] = t.map(|i| pr(m.pos[i as usize].map(|c| c as f64))); zb.tri(x, y, z); } }
        let eps = diag * 4e-3;
        let (mut vis, mut hid): (Vec<Vec<[f64; 2]>>, Vec<Vec<[f64; 2]>>) = (vec![], vec![]);
        for (m, edges) in parts {
            // Round faces have no edge along their outline: draw where they turn away from the viewer.
            let sil = silhouettes(m, v.f);
            let plain = edges.iter().map(|e| (e, None));
            // An outline is tested two pixels outside it: right on it, the round face's own nearer
            // surface would count as hiding it.
            let outl = sil.iter().map(|(e, n)| {
                let d = [dot(*n, v.r), dot(*n, v.u)];
                let l = d[0].hypot(d[1]).max(1e-12);
                (e, Some([d[0] / l * 2.0 / zb.s, d[1] / l * 2.0 / zb.s]))
            });
            for (e, shift) in plain.chain(outl) {
                let mut cur: Option<(bool, Vec<[f64; 2]>)> = None;
                for w in e.windows(2) {
                    let (p0, p1) = (pr(w[0]), pr(w[1]));
                    let n = (((p1[0] - p0[0]).hypot(p1[1] - p0[1]) * zb.s) as usize).clamp(1, 400);
                    for i in 0..=n {
                        if i == 0 && cur.is_some() { continue; }
                        let t = i as f64 / n as f64;
                        let q = [p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t, p0[2] + (p1[2] - p0[2]) * t];
                        let s = match shift { Some(d) => zb.seen([q[0] + d[0], q[1] + d[1], q[2]], eps), None => zb.seen(q, eps) };
                        match &mut cur {
                            Some((k, pts)) if *k == s => pts.push([q[0], q[1]]),
                            _ => {
                                let last = cur.as_ref().and_then(|c| c.1.last().copied());
                                if let Some((k, pts)) = cur.take() { if pts.len() > 1 { if k { vis.push(pts) } else { hid.push(pts) } } }
                                let mut pts = last.map(|l| vec![l]).unwrap_or_default();
                                pts.push([q[0], q[1]]);
                                cur = Some((s, pts));
                            }
                        }
                    }
                }
                if let Some((k, pts)) = cur { if pts.len() > 1 { if k { vis.push(pts) } else { hid.push(pts) } } }
            }
        }
        out.push((v.name, a, b, vis, hid));
    }
    // Sheet layout (mm, A4 landscape): front bottom-left, top above it, right beside it, iso top-right.
    let (sw, sh) = (297.0, 210.0);
    let w = |i: usize| out[i].2[0] - out[i].1[0];
    let h = |i: usize| out[i].2[1] - out[i].1[1];
    let gap = 22.0;
    let need_w = w(0) + w(2) + w(3).max(0.0);
    let need_h = h(0) + h(1);
    let scale = ((sw - 40.0 - 3.0 * gap) / need_w.max(1e-9)).min((sh - 50.0 - 2.0 * gap) / need_h.max(1e-9));
    let nice = [10.0, 5.0, 2.0, 1.0, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01].into_iter().find(|k| *k <= scale).unwrap_or(scale);
    let sc = nice;
    let tw = (w(0) + w(2) + w(3)) * sc + 2.0 * gap;
    let th = (h(0) + h(1)) * sc + gap;
    let x0 = 10.0 + ((sw - 20.0) - tw) / 2.0;
    let yb = 14.0 + ((sh - 52.0) - th) / 2.0 + th; // baseline of the front view (bottom)
    let place = [
        [x0, yb],                                  // front: (left, bottom)
        [x0, yb - h(0) * sc - gap],                // top above front
        [x0 + w(0) * sc + gap, yb],                // right of front
        [x0 + (w(0) + w(2)) * sc + 2.0 * gap, yb - h(0) * sc - gap], // iso top-right
    ];
    let mut svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{sw}mm\" height=\"{sh}mm\" viewBox=\"0 0 {sw} {sh}\" font-family=\"Arial, sans-serif\">\n<rect width=\"{sw}\" height=\"{sh}\" fill=\"white\"/>\n<rect x=\"8\" y=\"8\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"black\" stroke-width=\"0.5\"/>\n", sw - 16.0, sh - 16.0);
    for (i, (name, a, b, vis, hid)) in out.iter().enumerate() {
        let [px, py] = place[i];
        let map = |q: [f64; 2]| [px + (q[0] - a[0]) * sc, py - (q[1] - a[1]) * sc];
        let poly = |pts: &Vec<[f64; 2]>| simplify(&pts.iter().map(|q| map(*q)).collect::<Vec<_>>(), 0.03).iter().map(|m| format!("{:.2},{:.2}", m[0], m[1])).collect::<Vec<_>>().join(" ");
        for p in hid { svg += &format!("<polyline points=\"{}\" fill=\"none\" stroke=\"#777\" stroke-width=\"0.18\" stroke-dasharray=\"1.2 0.8\"/>\n", poly(p)); }
        for p in vis { svg += &format!("<polyline points=\"{}\" fill=\"none\" stroke=\"black\" stroke-width=\"0.35\" stroke-linecap=\"round\"/>\n", poly(p)); }
        let (vw, vh) = ((b[0] - a[0]) * sc, (b[1] - a[1]) * sc);
        svg += &format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"3.2\" font-weight=\"bold\">{name}</text>\n", px, py - vh - 3.0);
        if i < 3 {
            // Overall width below, height on the left.
            let (y, x) = (py + 7.0, px - 7.0);
            let arrow = |x1: f64, y1: f64, x2: f64, y2: f64| format!("<line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" stroke=\"#1a5fb4\" stroke-width=\"0.2\" marker-start=\"url(#a)\" marker-end=\"url(#a)\"/>\n");
            svg += &arrow(px, y, px + vw, y);
            svg += &format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"3\" text-anchor=\"middle\" fill=\"#1a5fb4\">{:.2}</text>\n", px + vw / 2.0, y - 1.2, b[0] - a[0]);
            svg += &arrow(x, py, x, py - vh);
            svg += &format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"3\" text-anchor=\"middle\" fill=\"#1a5fb4\" transform=\"rotate(-90 {:.2} {:.2})\">{:.2}</text>\n", x - 1.2, py - vh / 2.0, x - 1.2, py - vh / 2.0, b[1] - a[1]);
        }
    }
    svg += "<defs><marker id=\"a\" viewBox=\"0 0 6 6\" refX=\"3\" refY=\"3\" markerWidth=\"3\" markerHeight=\"3\" orient=\"auto-start-reverse\"><path d=\"M0,0 L6,3 L0,6 z\" fill=\"#1a5fb4\"/></marker></defs>\n";
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;");
    let ratio = if sc >= 1.0 { format!("{sc}:1") } else { format!("1:{}", (1.0 / sc).round()) };
    let (tx, ty) = (sw - 128.0, sh - 30.0);
    svg += &format!("<rect x=\"{tx}\" y=\"{ty}\" width=\"120\" height=\"22\" fill=\"none\" stroke=\"black\" stroke-width=\"0.4\"/>\n\
<text x=\"{}\" y=\"{}\" font-size=\"5\" font-weight=\"bold\">{}</text>\n<text x=\"{}\" y=\"{}\" font-size=\"3\">{}</text>\n\
<text x=\"{}\" y=\"{}\" font-size=\"3\">Scale {ratio} · units mm · third-angle projection · Cuba</text>\n",
        tx + 3.0, ty + 7.0, esc(title), tx + 3.0, ty + 13.0, esc(info), tx + 3.0, ty + 19.0);
    svg += "</svg>\n";
    Ok(svg)
}
