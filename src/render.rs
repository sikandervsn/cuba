//! CPU-only result rendering to PNG (no GPU, no deps).

use crate::mesh::{Model, V3};

// Faces of the hex (local node indices, outward order) and their neighbour direction.
const FACES: [([usize; 4], [isize; 3]); 6] = [
    ([0, 3, 2, 1], [0, 0, -1]),
    ([4, 5, 6, 7], [0, 0, 1]),
    ([0, 1, 5, 4], [0, -1, 0]),
    ([2, 3, 7, 6], [0, 1, 0]),
    ([0, 4, 7, 3], [-1, 0, 0]),
    ([1, 2, 6, 5], [1, 0, 0]),
];

fn colormap(t: f64) -> [f64; 3] {
    let t = t.clamp(0.0, 1.0);
    let stops = [[0.15, 0.25, 0.85], [0.1, 0.75, 0.9], [0.2, 0.8, 0.3], [0.95, 0.85, 0.1], [0.9, 0.15, 0.1]];
    let s = t * 4.0;
    let i = (s.floor() as usize).min(3);
    let f = s - i as f64;
    std::array::from_fn(|c| stops[i][c] * (1.0 - f) + stops[i + 1][c] * f)
}

/// Render exposed voxel faces, nodes displaced by `disp*scale`, coloured by per-element value.
pub fn render(m: &Model, disp: Option<&[f64]>, scale: f64, val: &[f64], vmin: f64, vmax: f64, path: &str, w: usize, h: usize) -> Result<(), String> {
    let e = norm([1.0, -1.3, 0.9]);
    let r = norm([-e[1], e[0], 0.0]);
    let u = cross(e, r);
    let pos = |n: u32| -> V3 {
        let p = m.nodes[n as usize];
        match disp {
            Some(d) => std::array::from_fn(|a| p[a] + scale * d[3 * n as usize + a]),
            None => p,
        }
    };
    let mut quads = Vec::new();
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for (ei, el) in m.elems.iter().enumerate() {
        let [i, j, k] = m.elem_vox[ei];
        for (f, dir) in FACES {
            if m.vox(i as isize + dir[0], j as isize + dir[1], k as isize + dir[2]) {
                continue;
            }
            let ndir = [dir[0] as f64, dir[1] as f64, dir[2] as f64];
            if dot(ndir, e) <= 0.0 && disp.is_none() {
                continue;
            }
            let pts: [[f64; 3]; 4] = std::array::from_fn(|q| {
                let p = pos(el[f[q]]);
                [dot(p, r), dot(p, u), dot(p, e)]
            });
            for p in &pts {
                lo = [lo[0].min(p[0]), lo[1].min(p[1])];
                hi = [hi[0].max(p[0]), hi[1].max(p[1])];
            }
            quads.push((pts, ei));
        }
    }
    let bar = 24;
    let ph = h - bar;
    let sc = 0.9 * ((w as f64) / (hi[0] - lo[0])).min(ph as f64 / (hi[1] - lo[1]));
    let (ox, oy) = (w as f64 / 2.0 - sc * (lo[0] + hi[0]) / 2.0, ph as f64 / 2.0 + sc * (lo[1] + hi[1]) / 2.0);
    let mut img = vec![[245u8, 245, 248]; w * h];
    let mut zb = vec![f64::MIN; w * h];
    for (pts, ei) in &quads {
        let s: Vec<[f64; 3]> = pts.iter().map(|p| [ox + sc * p[0], oy - sc * p[1], p[2]]).collect();
        let n = cross(sub(pts[1], pts[0]), sub(pts[2], pts[0]));
        let shade = 0.35 + 0.65 * (dot(norm(n), [0.0, 0.0, 1.0]).abs());
        let t = if vmax > vmin { (val[*ei] - vmin) / (vmax - vmin) } else { 0.5 };
        let c = colormap(t);
        let px = [(c[0] * shade * 255.0) as u8, (c[1] * shade * 255.0) as u8, (c[2] * shade * 255.0) as u8];
        for tri in [[0, 1, 2], [0, 2, 3]] {
            let (a, b, cc) = (s[tri[0]], s[tri[1]], s[tri[2]]);
            let area = (b[0] - a[0]) * (cc[1] - a[1]) - (cc[0] - a[0]) * (b[1] - a[1]);
            if area.abs() < 1e-12 {
                continue;
            }
            let x0 = a[0].min(b[0]).min(cc[0]).floor().max(0.0) as usize;
            let x1 = (a[0].max(b[0]).max(cc[0]).ceil() as usize).min(w - 1);
            let y0 = a[1].min(b[1]).min(cc[1]).floor().max(0.0) as usize;
            let y1 = (a[1].max(b[1]).max(cc[1]).ceil() as usize).min(ph - 1);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
                    let w0 = ((b[0] - fx) * (cc[1] - fy) - (cc[0] - fx) * (b[1] - fy)) / area;
                    let w1 = ((cc[0] - fx) * (a[1] - fy) - (a[0] - fx) * (cc[1] - fy)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let z = w0 * a[2] + w1 * b[2] + w2 * cc[2];
                    let idx = y * w + x;
                    if z > zb[idx] {
                        zb[idx] = z;
                        img[idx] = px;
                    }
                }
            }
        }
    }
    // Colour bar along the bottom (low = blue, high = red).
    for y in ph + 6..h - 4 {
        for x in 20..w - 20 {
            let c = colormap((x - 20) as f64 / (w - 41) as f64);
            img[y * w + x] = [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8];
        }
    }
    write_png(path, w, h, &img)
}

fn write_png(path: &str, w: usize, h: usize, img: &[[u8; 3]]) -> Result<(), String> {
    let mut raw = Vec::with_capacity(h * (1 + 3 * w));
    for y in 0..h {
        raw.push(0);
        for p in &img[y * w..(y + 1) * w] {
            raw.extend_from_slice(p);
        }
    }
    let mut z = vec![0x78, 0x01];
    let chunks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, c) in chunks.iter().enumerate() {
        z.push((i + 1 == chunks.len()) as u8);
        let l = c.len() as u16;
        z.extend_from_slice(&l.to_le_bytes());
        z.extend_from_slice(&(!l).to_le_bytes());
        z.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    for (ty, data) in [(b"IHDR", &ihdr), (b"IDAT", &z), (b"IEND", &Vec::new())] {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = ty.to_vec();
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    }
    std::fs::write(path, out).map_err(|e| format!("write {path}: {e}"))
}

fn crc32(d: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in d {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn norm(a: V3) -> V3 { let l = dot(a, a).sqrt().max(1e-300); [a[0] / l, a[1] / l, a[2] / l] }
