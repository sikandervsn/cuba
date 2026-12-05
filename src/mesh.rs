//! STL reading and voxel hex8 meshing.

pub type V3 = [f64; 3];

/// Local hex8 node offsets (i,j,k); also the natural-coordinate signs via 2*o-1.
pub const HEX: [[usize; 3]; 8] = [
    [0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0],
    [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1],
];

pub struct Model {
    pub h: f64,
    pub dims: [usize; 3],
    pub origin: V3,
    pub solid: Vec<bool>,      // voxel occupancy, index i + nx*(j + ny*k)
    pub nodes: Vec<V3>,
    pub elems: Vec<[u32; 8]>,
    pub elem_vox: Vec<[usize; 3]>,
}

impl Model {
    pub fn vox(&self, i: isize, j: isize, k: isize) -> bool {
        let [nx, ny, nz] = self.dims;
        if i < 0 || j < 0 || k < 0 || i >= nx as isize || j >= ny as isize || k >= nz as isize {
            return false;
        }
        self.solid[i as usize + nx * (j as usize + ny * k as usize)]
    }
    pub fn volume(&self) -> f64 {
        self.elems.len() as f64 * self.h.powi(3)
    }
    pub fn bbox(&self) -> (V3, V3) {
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for p in &self.nodes {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
        (lo, hi)
    }
}

pub fn read_stl(path: &str) -> Result<Vec<[V3; 3]>, String> {
    let data = std::fs::read(path).map_err(|e| format!("read {path}: {e}"))?;
    if data.len() >= 84 {
        let n = u32::from_le_bytes([data[80], data[81], data[82], data[83]]) as usize;
        if 84 + n * 50 == data.len() {
            let f = |o: usize| f32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as f64;
            return Ok((0..n)
                .map(|t| {
                    let b = 84 + t * 50 + 12;
                    let v = |q: usize| [f(b + q * 12), f(b + q * 12 + 4), f(b + q * 12 + 8)];
                    [v(0), v(1), v(2)]
                })
                .collect());
        }
    }
    let text = String::from_utf8_lossy(&data);
    let mut verts = Vec::new();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        if it.next() == Some("vertex") {
            let c: Vec<f64> = it.filter_map(|s| s.parse().ok()).collect();
            if c.len() == 3 {
                verts.push([c[0], c[1], c[2]]);
            }
        }
    }
    if verts.is_empty() || verts.len() % 3 != 0 {
        return Err(format!("{path}: not a valid STL"));
    }
    Ok(verts.chunks(3).map(|c| [c[0], c[1], c[2]]).collect())
}

fn grid_for(ext: V3, res: usize) -> (f64, [usize; 3]) {
    let h = ext.iter().cloned().fold(0.0, f64::max) / res as f64;
    let d = |e: f64| ((e / h).round() as usize).max(1);
    (h, [d(ext[0]), d(ext[1]), d(ext[2])])
}

/// "box:LX,LY,LZ" primitive, or an STL path.
pub fn build(model: &str, res: usize) -> Result<Model, String> {
    if let Some(s) = model.strip_prefix("box:") {
        let v: Vec<f64> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if v.len() != 3 || v.iter().any(|&x| x <= 0.0) {
            return Err("box:LX,LY,LZ needs 3 positive numbers (mm)".into());
        }
        let (h, dims) = grid_for([v[0], v[1], v[2]], res);
        let n = dims[0] * dims[1] * dims[2];
        return Ok(finish(h, dims, [0.0; 3], vec![true; n]));
    }
    let tris = read_stl(model)?;
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for t in &tris {
        for p in t {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
    }
    let (h, dims) = grid_for([hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]], res);
    let [nx, ny, nz] = dims;
    // Ray along +x through each (j,k) column centre; slight offset avoids hitting edges exactly.
    let cy = |j: usize| lo[1] + (j as f64 + 0.5 + 1.37e-6) * h;
    let cz = |k: usize| lo[2] + (k as f64 + 0.5 + 2.91e-6) * h;
    let mut cols: Vec<Vec<f64>> = vec![Vec::new(); ny * nz];
    for t in &tris {
        let (ymin, ymax) = (t[0][1].min(t[1][1]).min(t[2][1]), t[0][1].max(t[1][1]).max(t[2][1]));
        let (zmin, zmax) = (t[0][2].min(t[1][2]).min(t[2][2]), t[0][2].max(t[1][2]).max(t[2][2]));
        let j0 = (((ymin - lo[1]) / h - 0.5).floor().max(0.0)) as usize;
        let j1 = (((ymax - lo[1]) / h - 0.5).ceil().max(0.0) as usize).min(ny - 1);
        let k0 = (((zmin - lo[2]) / h - 0.5).floor().max(0.0)) as usize;
        let k1 = (((zmax - lo[2]) / h - 0.5).ceil().max(0.0) as usize).min(nz - 1);
        let (a, b, c) = (t[0], t[1], t[2]);
        let det = (b[1] - a[1]) * (c[2] - a[2]) - (c[1] - a[1]) * (b[2] - a[2]);
        if det.abs() < 1e-30 {
            continue;
        }
        for k in k0..=k1 {
            for j in j0..=j1 {
                let (py, pz) = (cy(j), cz(k));
                let u = ((py - a[1]) * (c[2] - a[2]) - (c[1] - a[1]) * (pz - a[2])) / det;
                let v = ((b[1] - a[1]) * (pz - a[2]) - (py - a[1]) * (b[2] - a[2])) / det;
                if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                    cols[j + ny * k].push(a[0] + u * (b[0] - a[0]) + v * (c[0] - a[0]));
                }
            }
        }
    }
    let mut solid = vec![false; nx * ny * nz];
    for k in 0..nz {
        for j in 0..ny {
            let xs = &mut cols[j + ny * k];
            xs.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
            for pair in xs.chunks_exact(2) {
                for i in 0..nx {
                    let x = lo[0] + (i as f64 + 0.5) * h;
                    if x >= pair[0] && x < pair[1] {
                        solid[i + nx * (j + ny * k)] = true;
                    }
                }
            }
        }
    }
    let m = finish(h, dims, lo, solid);
    if m.elems.is_empty() {
        return Err("voxelization produced no solid cells: is the STL closed? try higher resolution".into());
    }
    Ok(m)
}

fn finish(h: f64, dims: [usize; 3], origin: V3, solid: Vec<bool>) -> Model {
    let [nx, ny, nz] = dims;
    let (mx, my) = (nx + 1, ny + 1);
    let mut map = vec![u32::MAX; mx * my * (nz + 1)];
    let mut nodes = Vec::new();
    let mut elems = Vec::new();
    let mut elem_vox = Vec::new();
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                if !solid[i + nx * (j + ny * k)] {
                    continue;
                }
                let mut e = [0u32; 8];
                for (a, o) in HEX.iter().enumerate() {
                    let (gi, gj, gk) = (i + o[0], j + o[1], k + o[2]);
                    let g = gi + mx * (gj + my * gk);
                    if map[g] == u32::MAX {
                        map[g] = nodes.len() as u32;
                        nodes.push([
                            origin[0] + gi as f64 * h,
                            origin[1] + gj as f64 * h,
                            origin[2] + gk as f64 * h,
                        ]);
                    }
                    e[a] = map[g];
                }
                elems.push(e);
                elem_vox.push([i, j, k]);
            }
        }
    }
    Model { h, dims, origin, solid, nodes, elems, elem_vox }
}
