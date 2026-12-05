//! Matrix-free FEA on uniform voxel hex8 meshes.
//! Every element is the same cube, so one element matrix serves all of them.
//! Elasticity uses Wilson/Taylor incompatible modes (statically condensed once) to avoid
//! shear locking in bending.

use crate::mesh::{Model, HEX};

/// Gradients of hex8 shapes (8) + 3 bubble functions at natural point, in physical coords.
fn grads(xi: [f64; 3], h: f64) -> [[f64; 3]; 11] {
    let s = 2.0 / h;
    let mut g = [[0.0; 3]; 11];
    for (a, o) in HEX.iter().enumerate() {
        let n: [f64; 3] = [2.0 * o[0] as f64 - 1.0, 2.0 * o[1] as f64 - 1.0, 2.0 * o[2] as f64 - 1.0];
        let f = |d: usize| 1.0 + n[d] * xi[d];
        g[a] = [
            n[0] * f(1) * f(2) / 8.0 * s,
            f(0) * n[1] * f(2) / 8.0 * s,
            f(0) * f(1) * n[2] / 8.0 * s,
        ];
    }
    for m in 0..3 {
        g[8 + m][m] = -2.0 * xi[m] * s;
    }
    g
}

const GP: f64 = 0.577_350_269_189_625_8;
fn gauss() -> impl Iterator<Item = [f64; 3]> {
    (0..8).map(|q| {
        let p = |b: usize| if q >> b & 1 == 1 { GP } else { -GP };
        [p(0), p(1), p(2)]
    })
}

pub struct Mat {
    pub e: f64,
    pub nu: f64,
    pub yield_mpa: f64,
    pub rho: f64, // tonne/mm^3
    pub k: f64,   // W/(m K)
}

pub struct Elastic {
    ke: Vec<f64>, // 24x24
    pub d: [[f64; 6]; 6],
    ai: Vec<f64>,             // 9x24: internal dofs alpha = -ai * ue
    bc: Vec<Vec<[f64; 33]>>,  // B (6x33) at the 8 corners
}

fn bmat<const N: usize>(g: &[[f64; 3]]) -> Vec<[f64; N]> {
    let mut b = vec![[0.0; N]; 6];
    for (a, gr) in g.iter().enumerate().take(N / 3) {
        let c = 3 * a;
        b[0][c] = gr[0];
        b[1][c + 1] = gr[1];
        b[2][c + 2] = gr[2];
        b[3][c] = gr[1];
        b[3][c + 1] = gr[0];
        b[4][c + 1] = gr[2];
        b[4][c + 2] = gr[1];
        b[5][c] = gr[2];
        b[5][c + 2] = gr[0];
    }
    b
}

impl Elastic {
    pub fn new(m: &Mat, h: f64) -> Self {
        let (e, nu) = (m.e, m.nu);
        let lam = e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
        let mu = e / (2.0 * (1.0 + nu));
        let mut d = [[0.0; 6]; 6];
        for i in 0..3 {
            for j in 0..3 {
                d[i][j] = lam;
            }
            d[i][i] += 2.0 * mu;
            d[i + 3][i + 3] = mu;
        }
        const N: usize = 33;
        let det = (h / 2.0).powi(3);
        let mut k = vec![0.0; N * N];
        for xi in gauss() {
            let b = bmat::<N>(&grads(xi, h));
            let mut db = vec![[0.0; N]; 6];
            for i in 0..6 {
                for j in 0..N {
                    db[i][j] = (0..6).map(|l| d[i][l] * b[l][j]).sum();
                }
            }
            for i in 0..N {
                for j in 0..N {
                    k[i * N + j] += (0..6).map(|l| b[l][i] * db[l][j]).sum::<f64>() * det;
                }
            }
        }
        // Condense the 9 internal dofs: Ke = Kcc - Kci Kii^-1 Kic.
        let ni = 9;
        let mut kii: Vec<f64> = (0..ni * ni).map(|q| k[(24 + q / ni) * N + 24 + q % ni]).collect();
        let mut rhs: Vec<f64> = (0..ni * 24).map(|q| k[(24 + q / 24) * N + q % 24]).collect();
        solve_dense(&mut kii, &mut rhs, ni, 24);
        let mut ke = vec![0.0; 576];
        for i in 0..24 {
            for j in 0..24 {
                let corr: f64 = (0..ni).map(|l| k[i * N + 24 + l] * rhs[l * 24 + j]).sum();
                ke[i * 24 + j] = k[i * N + j] - corr;
            }
        }
        let bc = HEX
            .iter()
            .map(|o| bmat::<33>(&grads([2.0 * o[0] as f64 - 1.0, 2.0 * o[1] as f64 - 1.0, 2.0 * o[2] as f64 - 1.0], h)))
            .collect();
        Elastic { ke, d, ai: rhs, bc }
    }

    pub fn apply(&self, m: &Model, x: &[f64], y: &mut [f64]) {
        par_apply(&m.elems, y, |els, y| {
            let mut ue = [0.0; 24];
            for el in els {
                for a in 0..8 {
                    for c in 0..3 {
                        ue[3 * a + c] = x[3 * el[a] as usize + c];
                    }
                }
                for i in 0..24 {
                    let row = &self.ke[i * 24..i * 24 + 24];
                    let s: f64 = row.iter().zip(ue.iter()).map(|(a, b)| a * b).sum();
                    y[3 * el[i / 3] as usize + i % 3] += s;
                }
            }
        });
    }

    pub fn diag(&self, m: &Model) -> Vec<f64> {
        let mut dg = vec![0.0; 3 * m.nodes.len()];
        for el in &m.elems {
            for i in 0..24 {
                dg[3 * el[i / 3] as usize + i % 3] += self.ke[i * 25];
            }
        }
        dg
    }

    /// Max von Mises over the element's 8 corners (surface stresses), with internal modes recovered.
    pub fn stress(&self, el: &[u32; 8], u: &[f64]) -> f64 {
        let mut q = [0.0; 33];
        for a in 0..8 {
            for c in 0..3 {
                q[3 * a + c] = u[3 * el[a] as usize + c];
            }
        }
        for l in 0..9 {
            q[24 + l] = -(0..24).map(|j| self.ai[l * 24 + j] * q[j]).sum::<f64>();
        }
        let mut best = 0.0f64;
        for b in &self.bc {
            let eps: [f64; 6] = std::array::from_fn(|i| (0..33).map(|j| b[i][j] * q[j]).sum());
            let s: [f64; 6] = std::array::from_fn(|i| (0..6).map(|l| self.d[i][l] * eps[l]).sum());
            let vm = (0.5 * ((s[0] - s[1]).powi(2) + (s[1] - s[2]).powi(2) + (s[2] - s[0]).powi(2))
                + 3.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5]))
                .sqrt();
            best = best.max(vm);
        }
        best
    }
}

/// Run `f` over element chunks on all cores, each with a private output buffer, then sum.
pub fn par_apply(elems: &[[u32; 8]], y: &mut [f64], f: impl Fn(&[[u32; 8]], &mut [f64]) + Sync) {
    y.iter_mut().for_each(|v| *v = 0.0);
    let t = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(8);
    if t < 2 || elems.len() < 4000 {
        return f(elems, y);
    }
    let chunk = elems.len().div_ceil(t);
    let n = y.len();
    let parts: Vec<Vec<f64>> = std::thread::scope(|s| {
        let hs: Vec<_> = elems[chunk..]
            .chunks(chunk)
            .map(|c| { let f = &f; s.spawn(move || { let mut b = vec![0.0; n]; f(c, &mut b); b }) })
            .collect();
        f(&elems[..chunk], y);
        hs.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    for p in parts {
        y.iter_mut().zip(p).for_each(|(a, b)| *a += b);
    }
}

/// Gaussian elimination: A (n x n) X = B (n x m), result in B.
fn solve_dense(a: &mut [f64], b: &mut [f64], n: usize, m: usize) {
    for c in 0..n {
        let p = (c..n).max_by(|&i, &j| a[i * n + c].abs().total_cmp(&a[j * n + c].abs())).unwrap_or(c);
        for j in 0..n {
            a.swap(c * n + j, p * n + j);
        }
        for j in 0..m {
            b.swap(c * m + j, p * m + j);
        }
        let piv = a[c * n + c];
        for r in 0..n {
            if r == c {
                continue;
            }
            let f = a[r * n + c] / piv;
            if f == 0.0 {
                continue;
            }
            for j in 0..n {
                a[r * n + j] -= f * a[c * n + j];
            }
            for j in 0..m {
                b[r * m + j] -= f * b[c * m + j];
            }
        }
    }
    for c in 0..n {
        let piv = a[c * n + c];
        for j in 0..m {
            b[c * m + j] /= piv;
        }
    }
}

/// Conduction element matrix (8x8) for conductivity k in W/(mm K).
pub struct Thermal {
    ke: [f64; 64],
}

impl Thermal {
    pub fn new(k: f64, h: f64) -> Self {
        let det = (h / 2.0).powi(3);
        let mut ke = [0.0; 64];
        for xi in gauss() {
            let g = grads(xi, h);
            for i in 0..8 {
                for j in 0..8 {
                    ke[i * 8 + j] += k * (g[i][0] * g[j][0] + g[i][1] * g[j][1] + g[i][2] * g[j][2]) * det;
                }
            }
        }
        Thermal { ke }
    }
    pub fn apply(&self, m: &Model, x: &[f64], y: &mut [f64]) {
        y.iter_mut().for_each(|v| *v = 0.0);
        for el in &m.elems {
            let te: [f64; 8] = std::array::from_fn(|a| x[el[a] as usize]);
            for i in 0..8 {
                y[el[i] as usize] += (0..8).map(|j| self.ke[i * 8 + j] * te[j]).sum::<f64>();
            }
        }
    }
    pub fn diag(&self, m: &Model) -> Vec<f64> {
        let mut d = vec![0.0; m.nodes.len()];
        for el in &m.elems {
            for i in 0..8 {
                d[el[i] as usize] += self.ke[i * 9];
            }
        }
        d
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Jacobi-preconditioned CG. `x` holds prescribed values at `fixed` dofs and an initial guess
/// elsewhere. Returns (iterations, relative residual).
pub fn pcg(
    apply: &dyn Fn(&[f64], &mut [f64]),
    diag: &[f64],
    b: &[f64],
    x: &mut [f64],
    fixed: &[bool],
    tol: f64,
    maxit: usize,
) -> (usize, f64) {
    let n = b.len();
    let mut r = vec![0.0; n];
    let mut q = vec![0.0; n];
    apply(x, &mut q);
    for i in 0..n {
        r[i] = if fixed[i] { 0.0 } else { b[i] - q[i] };
    }
    let bn = dot(b, b).sqrt().max(dot(&r, &r).sqrt()).max(1e-300);
    let mut z: Vec<f64> = (0..n).map(|i| if diag[i] > 0.0 { r[i] / diag[i] } else { 0.0 }).collect();
    let mut p = z.clone();
    let mut rz = dot(&r, &z);
    let mut res = dot(&r, &r).sqrt() / bn;
    for it in 0..maxit {
        if res < tol {
            return (it, res);
        }
        apply(&p, &mut q);
        for i in 0..n {
            if fixed[i] {
                q[i] = 0.0;
            }
        }
        let alpha = rz / dot(&p, &q);
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * q[i];
        }
        res = dot(&r, &r).sqrt() / bn;
        for i in 0..n {
            z[i] = if diag[i] > 0.0 { r[i] / diag[i] } else { 0.0 };
        }
        let rz2 = dot(&r, &z);
        let beta = rz2 / rz;
        rz = rz2;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
    }
    (maxit, res)
}

/// Lowest `nmodes` eigenpairs of K phi = lambda M phi (lumped M) by inverse iteration with
/// M-orthogonal deflation. Returns (lambda, phi) with phi M-normalized.
pub fn modal(el: &Elastic, m: &Model, mass: &[f64], fixed: &[bool], nmodes: usize) -> Vec<(f64, Vec<f64>)> {
    let n = mass.len();
    let dg = el.diag(m);
    let apply = |x: &[f64], y: &mut [f64]| el.apply(m, x, y);
    let mut modes: Vec<(f64, Vec<f64>)> = Vec::new();
    let mdot = |a: &[f64], b: &[f64]| -> f64 { (0..n).map(|i| a[i] * mass[i] * b[i]).sum() };
    let mut ky = vec![0.0; n];
    for mi in 0..nmodes {
        let mut x: Vec<f64> = (0..n)
            .map(|i| if fixed[i] { 0.0 } else { ((i * 7919 + mi * 104729) % 1000) as f64 / 1000.0 - 0.5 + (i % 3 == mi % 3) as u8 as f64 })
            .collect();
        let mut y = vec![0.0; n];
        let mut lam_prev = 0.0;
        let mut lam = 0.0;
        for _ in 0..60 {
            for (_, phi) in &modes {
                let c = mdot(phi, &x);
                x.iter_mut().zip(phi).for_each(|(a, b)| *a -= c * b);
            }
            let nrm = mdot(&x, &x).sqrt();
            if nrm == 0.0 {
                break;
            }
            x.iter_mut().for_each(|v| *v /= nrm);
            let b: Vec<f64> = (0..n).map(|i| mass[i] * x[i]).collect();
            pcg(&apply, &dg, &b, &mut y, fixed, 1e-8, 20 * n.max(100));
            for (_, phi) in &modes {
                let c = mdot(phi, &y);
                y.iter_mut().zip(phi).for_each(|(a, b)| *a -= c * b);
            }
            el.apply(m, &y, &mut ky);
            let ym = mdot(&y, &y);
            lam = (0..n).filter(|&i| !fixed[i]).map(|i| y[i] * ky[i]).sum::<f64>() / ym;
            x.copy_from_slice(&y);
            if lam_prev > 0.0 && ((lam - lam_prev) / lam).abs() < 1e-7 {
                break;
            }
            lam_prev = lam;
        }
        let nrm = mdot(&x, &x).sqrt();
        x.iter_mut().for_each(|v| *v /= nrm);
        modes.push((lam, x));
    }
    modes
}
