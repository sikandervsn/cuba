//! Selecting faces, edges and vertices of the part with the plain Select tool: what is under the
//! pointer, what the selection measures, and handing it to the tools that work on faces or edges.

use super::*;

type P3 = [f64; 3];
fn d3(a: V3) -> P3 { a.map(|x| x as f64) }
fn psub(a: P3, b: P3) -> P3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn pdot(a: P3, b: P3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn pcross(a: P3, b: P3) -> P3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn plen(a: P3) -> f64 { pdot(a, a).sqrt() }
fn punit(a: P3) -> P3 { let l = plen(a).max(1e-300); a.map(|x| x / l) }

/// A picked piece of the part: a face (and a point on it), an edge, or a vertex.
#[derive(Clone, Copy, Debug)]
pub(super) enum Geo { Face(usize, P3), Edge(usize), Vertex(V3) }

impl PartialEq for Geo {
    /// The same face is the same pick wherever on it the click was.
    fn eq(&self, o: &Geo) -> bool {
        match (self, o) {
            (Geo::Face(a, _), Geo::Face(b, _)) | (Geo::Edge(a), Geo::Edge(b)) => a == b,
            (Geo::Vertex(a), Geo::Vertex(b)) => near(*a, *b),
            _ => false,
        }
    }
}

fn near(a: V3, b: V3) -> bool { let d = sub(a, b); dot(d, d) < 1e-6 }

/// What a click may take.
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Filter { #[default] All, Faces, Edges, Vertices }
impl Filter {
    pub(super) const EACH: [(Filter, &'static str, &'static str); 4] = [
        (Filter::All, "All", "Click a vertex, an edge or a face: the nearest one is taken"),
        (Filter::Faces, "Faces", "Only faces"), (Filter::Edges, "Edges", "Only edges"), (Filter::Vertices, "Vertices", "Only vertices (corners)"),
    ];
    fn takes(self, f: Filter) -> bool { self == Filter::All || self == f }
}

/// The selection, and which model it was made on.
#[derive(Default)]
pub(super) struct GeoSel {
    pub(super) items: Vec<Geo>,
    pub(super) filter: Filter,
    of: (usize, u64, usize, usize),
    /// What the panel says about it, worked out once per change.
    info: Option<Vec<(String, String)>>,
}

impl GeoSel {
    pub(super) fn clear(&mut self) { self.items.clear(); self.info = None; }
    /// A click: takes `g` alone, or with Shift or Ctrl adds it (or drops it if it was in).
    fn click(&mut self, g: Option<Geo>, add: bool) {
        self.info = None;
        if !add { self.items.clear(); }
        if let Some(g) = g { match self.items.iter().position(|x| *x == g) { Some(k) => { self.items.remove(k); } None => self.items.push(g) } }
    }
    pub(super) fn extend(&mut self, more: Vec<Geo>) {
        self.info = None;
        for g in more { if !self.items.contains(&g) { self.items.push(g); } }
    }
    pub(super) fn has_edge(&self, ei: usize) -> bool { self.items.contains(&Geo::Edge(ei)) }
    /// Which faces are in, by number.
    pub(super) fn faces(&self, n: usize) -> Vec<bool> {
        let mut v = vec![false; n];
        for g in &self.items { if let Geo::Face(f, _) = g { if let Some(x) = v.get_mut(*f) { *x = true; } } }
        v
    }
    pub(super) fn hash_into(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        for g in &self.items { match g { Geo::Face(f, _) => (0u8, *f).hash(h), Geo::Edge(e) => (1u8, *e).hash(h), Geo::Vertex(_) => {} } }
    }
}

/// An edge as measured: its kind and length.
#[derive(Debug, Clone, Copy)]
enum EdgeKind { Straight { len: f64, dir: P3 }, Round { len: f64, r: f64, c: P3, full: bool }, Curve { len: f64 } }

fn edge_kind(e: &[V3]) -> EdgeKind {
    let p: Vec<P3> = e.iter().map(|q| d3(*q)).collect();
    let seg: Vec<f64> = p.windows(2).map(|w| plen(psub(w[1], w[0]))).collect();
    let len: f64 = seg.iter().sum();
    let (Some(&a), Some(&b)) = (p.first(), p.last()) else { return EdgeKind::Curve { len } };
    let chord = plen(psub(b, a));
    if len - chord <= len * 1e-6 + 1e-6 { return EdgeKind::Straight { len: chord, dir: punit(psub(b, a)) }; }
    // Round: the circle through three of its points holds all of them.
    if p.len() >= 4 {
        let n = p.len() - 1;
        let (q, s) = (p[n / 3], p[2 * n / 3]);
        let (u, w) = (psub(q, a), psub(s, a));
        let x = pcross(u, w);
        let x2 = pdot(x, x);
        if x2 > 1e-18 {
            let t = pcross(psub(w.map(|k| k * pdot(u, u)), u.map(|k| k * pdot(w, w))), x);
            let o = t.map(|k| k / (2.0 * x2));
            let (c, r) = ([a[0] + o[0], a[1] + o[1], a[2] + o[2]], plen(o));
            let ax = punit(x);
            let tol = r * 2e-5 + 1e-4;
            if p.iter().all(|q| { let d = psub(*q, c); (plen(d) - r).abs() < tol && pdot(d, ax).abs() < tol }) {
                let ang: f64 = seg.iter().map(|d| 2.0 * (d / (2.0 * r)).clamp(0.0, 1.0).asin()).sum();
                return EdgeKind::Round { len: r * ang, r, c, full: chord < tol };
            }
        }
    }
    EdgeKind::Curve { len }
}

/// Area of a face, a point on it (middle of its largest triangle), and its outward direction if it is flat.
fn face_kind(m: &TriMesh, face: usize) -> (f64, P3, Option<P3>) {
    let (mut area, mut sum, mut best, mut at) = (0.0, [0.0; 3], -1.0, [0.0; 3]);
    for (t, f) in m.tris.iter().zip(&m.tri_face) {
        if *f as usize != face { continue; }
        let [a, b, c] = t.map(|i| d3(m.pos[i as usize]));
        let x = pcross(psub(b, a), psub(c, a));
        let l = plen(x) / 2.0;
        area += l;
        for k in 0..3 { sum[k] += x[k] / 2.0; }
        if l > best { best = l; at = [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0); }
    }
    (area, at, (area > 0.0 && plen(sum) > area * (1.0 - 1e-6)).then(|| punit(sum)))
}

/// What a pick is for measuring to another one. A round edge counts as its centre.
#[derive(Clone, Copy)]
enum Ref { Point(P3), Line(P3, P3), Plane(P3, P3) }

/// Three numbers for the panel, without a "-0.000".
fn xyz(q: P3) -> String {
    let [x, y, z] = q.map(|x| (x * 1e3).round() / 1e3 + 0.0);
    format!("{x:.3}, {y:.3}, {z:.3}")
}

/// Distance or angle between two picks: rows for the panel.
fn between(a: Ref, b: Ref) -> Vec<(String, String)> {
    let mm = |x: f64| format!("{x:.3} mm");
    let deg = |c: f64| format!("{:.2}°", c.abs().clamp(0.0, 1.0).acos().to_degrees());
    let row = |n: &str, v: String| vec![(n.to_string(), v)];
    let off_line = |p: P3, q: P3, d: P3| plen(pcross(psub(p, q), d));
    let level = |c: f64| c.abs() < 1e-5;
    let along = |c: f64| c.abs() > 1.0 - 1e-9;
    match (a, b) {
        (Ref::Point(p), Ref::Point(q)) => {
            let d = psub(q, p);
            vec![("Distance".into(), mm(plen(d))), ("dx, dy, dz".into(), xyz(d))]
        }
        (Ref::Point(p), Ref::Line(q, d)) | (Ref::Line(q, d), Ref::Point(p)) => row("Distance", mm(off_line(p, q, d))),
        (Ref::Point(p), Ref::Plane(q, n)) | (Ref::Plane(q, n), Ref::Point(p)) => row("Distance", mm(pdot(psub(p, q), n).abs())),
        (Ref::Line(p, d), Ref::Line(q, e)) => if along(pdot(d, e)) { row("Parallel, apart by", mm(off_line(p, q, e))) } else { row("Angle", deg(pdot(d, e))) },
        (Ref::Line(p, d), Ref::Plane(q, n)) | (Ref::Plane(q, n), Ref::Line(p, d)) => if level(pdot(d, n)) { row("Parallel, apart by", mm(pdot(psub(p, q), n).abs())) } else { row("Angle", format!("{:.2}°", pdot(d, n).abs().min(1.0).asin().to_degrees())) },
        (Ref::Plane(p, n), Ref::Plane(q, m)) => if along(pdot(n, m)) { row("Parallel, apart by", mm(pdot(psub(p, q), m).abs())) } else { row("Angle", deg(pdot(n, m))) },
    }
}

const HOT: Color32 = Color32::from_rgb(255, 220, 120);
const PICKED: Color32 = Color32::from_rgb(255, 170, 40);

impl App {
    /// Clicks on the part select its faces, edges and vertices: the Select tool in Design, with nothing else going on.
    pub(super) fn geo_on(&self) -> bool {
        self.tool == Tool::Select && self.tab == Tab::Design && !self.sketching() && self.live.is_none() && self.play.is_none() && !self.doc.mesh.tris.is_empty()
    }

    /// Drop a selection made with a tool or on a model that is no longer there (faces are numbered anew by each build).
    pub(super) fn geo_check(&mut self) {
        let of = (self.doc.active, self.doc.edit_count(), self.doc.mesh.pos.as_ptr() as usize, self.doc.mesh.pos.len());
        if !self.geo_on() || of != self.gsel.of { self.gsel.clear(); self.gsel.of = of; }
    }

    /// The vertex, else the edge, else the face under the pointer, of what the filter lets through.
    pub(super) fn geo_under(&self, v: &View, zb: &ZBuf, h: Pos2) -> Option<Geo> {
        let (sec, fi) = (self.section, self.gsel.filter);
        let (mut vert, mut edge): (Option<(V3, f32)>, Option<(usize, f32)>) = (None, None);
        if fi != Filter::Faces {
            for (ei, e) in self.doc.edges.iter().enumerate() {
                for w in e.windows(2) {
                    let Some((w0, w1)) = clip_seg(w[0], w[1], sec) else { continue };
                    let (Some((a, za)), Some((b, zc))) = (v.project(w0), v.project(w1)) else { continue };
                    let ab = b - a;
                    let t = ((h - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
                    let d = (a + ab * t - h).length();
                    let z = if v.ortho > 0.0 { za + (zc - za) * t } else { 1.0 / ((1.0 - t) / za + t / zc) };
                    if fi.takes(Filter::Edges) && d < 7.0 * self.reach && edge.is_none_or(|x| d < x.1) && zb.visible(a + ab * t, z) { edge = Some((ei, d)); }
                }
                if !fi.takes(Filter::Vertices) { continue; }
                for q in ends(e) {
                    if clip_seg(q, q, sec).is_none() { continue; }
                    let Some((s, z)) = v.project(q) else { continue };
                    let d = (s - h).length();
                    if d < 9.0 * self.reach && vert.is_none_or(|x| d < x.1) && zb.visible(s, z) { vert = Some((q, d)); }
                }
            }
        }
        if let Some((q, _)) = vert { return Some(Geo::Vertex(q)); }
        if let Some((ei, _)) = edge { return Some(Geo::Edge(ei)); }
        if !fi.takes(Filter::Faces) { return None; }
        let m = &self.doc.mesh;
        let ti = zb.at(h).map(|k| zb.id[k]).filter(|&id| id != u32::MAX)? as usize;
        let [a, b, c] = (*m.tris.get(ti)?).map(|i| m.pos[i as usize]);
        let n = norm(cross(sub(b, a), sub(c, a)));
        let (d, eye) = (v.ray(h), v.org(h));
        let s = dot(sub(a, eye), n) / dot(d, n);
        let hit = [0, 1, 2].map(|k| (((eye[k] + d[k] * s) as f64) * 1e3).round() / 1e3);
        Some(Geo::Face(*m.tri_face.get(ti)? as usize, hit))
    }

    pub(super) fn geo_click(&mut self, g: Option<Geo>, add: bool) { self.gsel.click(g, add); }

    /// Everything a selection drag holds: `takes` says whether a set of screen points counts (mode 2 paints along `path`).
    pub(super) fn geo_window(&self, v: &View, zb: &ZBuf, mode: u8, path: &[Pos2], takes: &dyn Fn(&[Pos2]) -> bool) -> Vec<Geo> {
        let (m, fi, sec) = (&self.doc.mesh, self.gsel.filter, self.section);
        let mut out = vec![];
        if fi.takes(Filter::Faces) {
            let nf = self.doc.face_pts.len();
            let (mut pts, mut rep, mut seen) = (vec![Vec::<Pos2>::new(); nf], vec![([0.0f32; 3], -1.0f32); nf], vec![false; nf]);
            for (t, f) in m.tris.iter().zip(&m.tri_face) {
                let f = *f as usize;
                if f >= nf { continue; }
                let [a, b, c] = t.map(|i| m.pos[i as usize]);
                let x = cross(sub(b, a), sub(c, a));
                if dot(x, x) > rep[f].1 { rep[f] = ([0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0), dot(x, x)); }
                for q in [a, b, c] { if let Some((s, _)) = v.project(q) { pts[f].push(s); } }
            }
            // Seen anywhere on the screen, or for paint, touched by the stroke.
            // A face turned away shows through in stray pixels along the outline: that is not being seen
            // (unless the part is cut open, where its inside is).
            let mut mark = |id: u32| {
                let (Some(&f), Some(t)) = (m.tri_face.get(id as usize), m.tris.get(id as usize)) else { return };
                if sec.is_none() && !towards(v, t.map(|i| m.pos[i as usize])) { return; }
                if let Some(x) = seen.get_mut(f as usize) { *x = true; }
            };
            if mode == 2 {
                for w in path.windows(2) { let n = ((w[1] - w[0]).length() / 3.0).ceil().max(1.0) as usize; for k in 0..=n { if let Some(i) = zb.at(w[0] + (w[1] - w[0]) * (k as f32 / n as f32)) { mark(zb.id[i]); } } }
            } else { zb.id.iter().for_each(|&id| mark(id)); }
            for f in 0..nf { if seen[f] && (mode == 2 || takes(&pts[f])) { out.push(Geo::Face(f, d3(rep[f].0))); } }
        }
        for (ei, e) in self.doc.edges.iter().enumerate() {
            if fi.takes(Filter::Edges) {
                let pr: Vec<(Pos2, f32)> = e.iter().filter_map(|q| v.project(*q)).collect();
                let mid = self.doc.edge_mids.get(ei).map(|q| f3(*q)).filter(|q| clip_seg(*q, *q, sec).is_some()).and_then(|q| v.project(q));
                if pr.len() == e.len() && mid.is_some_and(|(s, z)| zb.visible(s, z)) {
                    // Paint needs the points between the ends of a straight edge too.
                    let pts: Vec<Pos2> = if mode == 2 { pr.windows(2).flat_map(|w| { let (a, b) = (w[0].0, w[1].0); let n = ((b - a).length() / 5.0).ceil().max(1.0) as usize; (0..=n).map(move |k| a + (b - a) * (k as f32 / n as f32)) }).collect() } else { pr.iter().map(|x| x.0).collect() };
                    if takes(&pts) { out.push(Geo::Edge(ei)); }
                }
            }
            if fi.takes(Filter::Vertices) {
                for q in ends(e) {
                    if clip_seg(q, q, sec).is_some() && v.project(q).is_some_and(|(s, z)| zb.visible(s, z) && takes(&[s])) { out.push(Geo::Vertex(q)); }
                }
            }
        }
        out
    }

    /// Selected edges and vertices, and what the pointer is on. Selected faces are coloured in the 3D view itself.
    pub(super) fn geo_draw(&self, p: &egui::Painter, v: &View, zb: &ZBuf, hot: Option<Geo>) {
        for g in &self.gsel.items { if !matches!(g, Geo::Face(..)) { self.geo_mark(p, v, zb, g, PICKED, 2.5); } }
        if let Some(g) = &hot { self.geo_mark(p, v, zb, g, HOT, 3.0); }
    }

    fn geo_mark(&self, p: &egui::Painter, v: &View, zb: &ZBuf, g: &Geo, col: Color32, w: f32) {
        let m = &self.doc.mesh;
        match g {
            Geo::Vertex(q) => if let Some((s, z)) = v.project(*q) { if zb.visible(s, z) { p.circle(s, 5.0, col, Stroke::new(1.5, Color32::from_rgb(20, 22, 28))); } },
            Geo::Edge(ei) => for e in self.doc.edges.get(*ei).into_iter().flat_map(|e| e.windows(2)) {
                let Some((a, b)) = clip_seg(e[0], e[1], self.section) else { continue };
                let (Some((a, za)), Some((b, zc))) = (v.project(a), v.project(b)) else { continue };
                // In short pieces, so only the part of a long edge that is in sight lights up.
                let n = ((b - a).length() / 12.0).ceil().clamp(1.0, 200.0) as usize;
                let at = |t: f32| (a + (b - a) * t, if v.ortho > 0.0 { za + (zc - za) * t } else { 1.0 / ((1.0 - t) / za + t / zc) });
                for k in 0..n {
                    let (s, z) = at((k as f32 + 0.5) / n as f32);
                    if zb.visible(s, z) { p.line_segment([at(k as f32 / n as f32).0, at((k + 1) as f32 / n as f32).0], Stroke::new(w, col)); }
                }
            },
            Geo::Face(f, _) => {
                let mut hl = egui::Mesh::default();
                for (t, _) in m.tris.iter().zip(&m.tri_face).filter(|(_, x)| **x as usize == *f) {
                    for [a, b, c] in clip_tri(t.map(|i| m.pos[i as usize]), self.section) {
                        // Only what faces the eye: the far side of a round face would show through it.
                        if !towards(v, [a, b, c]) { continue; }
                        if let (Some((a, _)), Some((b, _)), Some((c, _))) = (v.project(a), v.project(b), v.project(c)) {
                            let i = hl.vertices.len() as u32;
                            for q in [a, b, c] { hl.colored_vertex(q, Color32::from_rgba_unmultiplied(255, 220, 120, 70)); }
                            hl.add_triangle(i, i + 1, i + 2);
                        }
                    }
                }
                p.add(Shape::mesh(hl));
            }
        }
    }

    fn geo_ref(&self, g: &Geo) -> Option<Ref> {
        Some(match g {
            Geo::Vertex(q) => Ref::Point(d3(*q)),
            Geo::Edge(ei) => { let e = self.doc.edges.get(*ei)?; match edge_kind(e) { EdgeKind::Straight { dir, .. } => Ref::Line(d3(e[0]), dir), EdgeKind::Round { c, .. } => Ref::Point(c), EdgeKind::Curve { .. } => return None } }
            Geo::Face(f, _) => { let (_, at, n) = face_kind(&self.doc.mesh, *f); Ref::Plane(at, n?) }
        })
    }

    /// What the selection measures, as name and value.
    fn geo_info(&self) -> Vec<(String, String)> {
        let it = &self.gsel.items;
                let s = |a: &str, b: String| (a.to_string(), b);
        if let [g] = &it[..] {
            return match g {
                Geo::Vertex(q) => vec![s("Vertex", String::new()), s("X, Y, Z", xyz(d3(*q)))],
                Geo::Edge(ei) => match self.doc.edges.get(*ei).map(|e| edge_kind(e)) {
                    Some(EdgeKind::Straight { len, .. }) => vec![s("Straight edge", String::new()), s("Length", format!("{len:.3} mm"))],
                    Some(EdgeKind::Round { len, r, c, full }) => vec![s(if full { "Circle" } else { "Arc" }, String::new()), s("Radius", format!("{r:.3} mm")), s("Diameter", format!("{:.3} mm", 2.0 * r)), s("Length", format!("{len:.3} mm")), s("Centre", xyz(c))],
                    Some(EdgeKind::Curve { len }) => vec![s("Curved edge", String::new()), s("Length", format!("about {len:.2} mm"))],
                    None => vec![],
                },
                Geo::Face(f, _) => {
                    let (area, _, n) = face_kind(&self.doc.mesh, *f);
                    match n {
                        Some(n) => vec![s("Flat face", String::new()), s("Area", format!("{area:.2} mm²")), s("Faces towards", xyz(n))],
                        None => vec![s("Curved face", String::new()), s("Area", format!("about {area:.1} mm²"))],
                    }
                }
            };
        }
        let (mut nf, mut ne, mut nv, mut area, mut len) = (0, 0, 0, 0.0, 0.0);
        for g in it {
            match g {
                Geo::Face(..) => nf += 1,
                Geo::Vertex(_) => nv += 1,
                Geo::Edge(ei) => { ne += 1; if let Some(e) = self.doc.edges.get(*ei) { len += match edge_kind(e) { EdgeKind::Straight { len, .. } | EdgeKind::Round { len, .. } | EdgeKind::Curve { len } => len }; } }
            }
        }
        if nf > 0 {
            let (m, on) = (&self.doc.mesh, self.gsel.faces(self.doc.face_pts.len()));
            for (t, f) in m.tris.iter().zip(&m.tri_face) { if on.get(*f as usize) == Some(&true) { let [a, b, c] = t.map(|i| d3(m.pos[i as usize])); area += plen(pcross(psub(b, a), psub(c, a))) / 2.0; } }
        }
        let count = |n: usize, one: &str, many: &str| (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }));
        let head: Vec<String> = [count(nf, "face", "faces"), count(ne, "edge", "edges"), count(nv, "vertex", "vertices")].into_iter().flatten().collect();
        let mut out = vec![(head.join(", "), String::new())];
        if let [a, b] = &it[..] { if let (Some(a), Some(b)) = (self.geo_ref(a), self.geo_ref(b)) { out.extend(between(a, b)); } }
        if nf > 0 { out.push(s("Total area", format!("{area:.2} mm²"))); }
        if ne > 1 { out.push(s("Total length", format!("{len:.3} mm"))); }
        out
    }

    fn geo_rows(&mut self) -> Vec<(String, String)> {
        if self.gsel.info.is_none() { self.gsel.info = Some(self.geo_info()); }
        self.gsel.info.clone().unwrap_or_default()
    }

    /// The selection in one line (for the phone, which has no side panel).
    #[cfg(target_arch = "wasm32")]
    pub(super) fn geo_line(&mut self) -> Option<String> {
        if self.gsel.items.is_empty() { return None; }
        Some(self.geo_rows().into_iter().map(|(a, b)| if b.is_empty() { a } else { format!("{a} {b}") }).collect::<Vec<_>>().join(" · "))
    }

    /// The selection at the top of the Properties panel: what it measures, and the tools that can use it.
    pub(super) fn geo_panel(&mut self, ui: &mut egui::Ui) {
        if self.gsel.items.is_empty() { return; }
        let rows = self.geo_rows();
        ui.label(RichText::new("SELECTION").size(11.0).strong().color(Color32::from_gray(150)));
        for (a, b) in &rows {
            if b.is_empty() { ui.label(RichText::new(a).size(16.0).strong()); }
            else { ui.horizontal_wrapped(|ui| { ui.label(RichText::new(a).color(Color32::from_gray(170))); ui.label(b); }); }
        }
        let (edges, faces) = (self.gsel.items.iter().any(|g| matches!(g, Geo::Edge(_))), self.gsel.items.iter().any(|g| matches!(g, Geo::Face(..))));
        let mut run = None;
        ui.horizontal_wrapped(|ui| {
            if edges { for n in ["Fillet", "Chamfer"] { if ui.button(n).clicked() { run = Some(n); } } }
            if faces { for n in ["Push/pull", "Shell", "Draft", "Delete face"] { if ui.button(n).clicked() { run = Some(n); } } }
            if self.gsel.items.len() == 1 && faces && rows.first().is_some_and(|r| r.0 == "Flat face") && ui.button("Sketch on face").clicked() { run = Some("Sketch on face"); }
            if ui.button("Clear").on_hover_text("Esc").clicked() { run = Some(""); }
        });
        match run { Some("") => self.gsel.clear(), Some(n) => self.act(n, &ui.ctx().clone()), None => {} }
        ui.separator();
    }

    /// Start a tool that works on edges or faces. If some are selected it is applied to them at once.
    pub(super) fn start_pick(&mut self, tool: Tool, op: u8) {
        let edges = matches!(tool, Tool::PickEdges(_));
        self.picked = self.gsel.items.iter().filter_map(|g| match g {
            Geo::Edge(ei) if edges => self.doc.edge_mids.get(*ei).copied(),
            Geo::Face(_, q) if !edges => Some(*q),
            _ => None,
        }).collect();
        self.gsel.clear();
        self.tool = tool;
        if !edges { self.face_op = op; }
        if !self.picked.is_empty() { self.apply_picks(); }
    }

    /// "Sketch on face" with one flat face selected: a point on it and its direction.
    pub(super) fn geo_flat(&self) -> Option<(V3, V3)> {
        let [Geo::Face(f, _)] = &self.gsel.items[..] else { return None };
        let (_, at, n) = face_kind(&self.doc.mesh, *f);
        Some((f3(at), f3(n?)))
    }
}

/// Whether a triangle's outer side faces the eye.
fn towards(v: &View, [a, b, c]: [V3; 3]) -> bool {
    dot(cross(sub(b, a), sub(c, a)), if v.ortho > 0.0 { v.f.map(|x| -x) } else { sub(v.eye, a) }) > 0.0
}

/// The two ends of an edge; none for a closed one, whose start is not a corner.
fn ends(e: &[V3]) -> impl Iterator<Item = V3> {
    let v = match e { [a, .., b] if !near(*a, *b) => [Some(*a), Some(*b)], _ => [None, None] };
    v.into_iter().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arc(r: f32, c: V3, from: f32, sweep: f32, n: usize) -> Vec<V3> {
        (0..=n).map(|i| { let a = from + sweep * i as f32 / n as f32; [c[0] + r * a.cos(), c[1], c[2] + r * a.sin()] }).collect()
    }

    #[test]
    fn edges_are_told_apart() {
        assert!(matches!(edge_kind(&[[0.0; 3], [3.0, 4.0, 0.0]]), EdgeKind::Straight { len, .. } if (len - 5.0).abs() < 1e-9));
        let full = edge_kind(&arc(7.5, [100.0, 20.0, -3.0], 0.4, std::f32::consts::TAU, 40));
        assert!(matches!(full, EdgeKind::Round { r, c, full: true, len } if (r - 7.5).abs() < 1e-4 && (c[0] - 100.0).abs() < 1e-3 && (c[2] + 3.0).abs() < 1e-3 && (len - 47.1239).abs() < 1e-2), "{full:?}");
        let part = edge_kind(&arc(2.0, [0.0; 3], 1.0, std::f32::consts::FRAC_PI_2, 6));
        assert!(matches!(part, EdgeKind::Round { r, full: false, len, .. } if (r - 2.0).abs() < 1e-4 && (len - 3.14159).abs() < 1e-3), "{part:?}");
        let wave: Vec<V3> = (0..20).map(|i| [i as f32, (i as f32 * 0.5).sin() * 3.0, 0.0]).collect();
        assert!(matches!(edge_kind(&wave), EdgeKind::Curve { .. }));
    }

    #[test]
    fn distances_and_angles() {
        let z = [0.0, 0.0, 1.0];
        let v = |a, b| between(a, b)[0].clone();
        assert_eq!(v(Ref::Plane([0.0; 3], z), Ref::Plane([5.0, 5.0, 12.0], [0.0, 0.0, -1.0])), ("Parallel, apart by".into(), "12.000 mm".into()));
        assert_eq!(v(Ref::Plane([0.0; 3], z), Ref::Plane([0.0; 3], [1.0, 0.0, 0.0])).1, "90.00°");
        assert_eq!(v(Ref::Line([0.0; 3], z), Ref::Line([3.0, 4.0, 9.0], z)).1, "5.000 mm");
        assert_eq!(v(Ref::Point([3.0, 4.0, 9.0]), Ref::Line([0.0; 3], z)).1, "5.000 mm");
        assert_eq!(v(Ref::Line([0.0; 3], [1.0, 0.0, 0.0]), Ref::Plane([0.0, 0.0, 8.0], z)).1, "8.000 mm");
        assert_eq!(v(Ref::Point([0.0; 3]), Ref::Point([1.0, 2.0, 2.0])).1, "3.000 mm");
        assert_eq!(xyz([-1e-9, -1.0, 0.0]), "0.000, -1.000, 0.000");
    }

    #[test]
    fn a_click_replaces_and_shift_adds_or_drops() {
        let mut s = GeoSel::default();
        s.click(Some(Geo::Edge(1)), false);
        s.click(Some(Geo::Edge(1)), false);
        assert_eq!(s.items, [Geo::Edge(1)]);
        s.click(Some(Geo::Face(1, [0.0; 3])), true);
        s.click(Some(Geo::Face(1, [9.0; 3])), true);
        assert_eq!(s.items, [Geo::Edge(1)]);
        s.click(None, true);
        assert_eq!(s.items.len(), 1);
        s.click(None, false);
        assert!(s.items.is_empty());
    }
}
