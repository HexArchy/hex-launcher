//! The Hex mark as five solid pieces: the facets of `docs/media/logo.svg`, given a thickness and rounded edges that catch the light.

/// Outline of each facet in the units of the logo (0..100, y down), clockwise from the top: top, right, lower right, lower left, left.
pub const FACETS: [&[(f32, f32)]; 5] = [
    &[(50.0, 6.0), (88.0, 28.0), (72.0, 37.0), (50.0, 24.0), (28.0, 37.0), (12.0, 28.0)],
    &[(88.0, 28.0), (88.0, 72.0), (72.0, 63.0), (72.0, 37.0)],
    &[(88.0, 72.0), (50.0, 94.0), (50.0, 76.0), (72.0, 63.0)],
    &[(50.0, 94.0), (12.0, 72.0), (28.0, 63.0), (50.0, 76.0)],
    &[(12.0, 72.0), (12.0, 28.0), (28.0, 37.0), (28.0, 63.0)],
];

/// The colours of the logo, sRGB.
pub const COLOURS: [[u8; 3]; 5] = [[0xff, 0x6b, 0x9d], [0xc4, 0x5b, 0xff], [0x7b, 0x5b, 0xff], [0x5b, 0x8c, 0xff], [0x5b, 0xd6, 0xff]];

const DEPTH: f32 = 0.30;
const ROUND: f32 = 0.045;
const GAP: f32 = 0.007;
const STEPS: usize = 5;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub piece: f32,
}

/// Outline in the space of the scene: centre 0, outer radius 1, y up, counter-clockwise.
pub fn outline(piece: usize) -> Vec<[f32; 2]> {
    FACETS[piece].iter().rev().map(|&(x, y)| [(x - 50.0) / 44.0, (50.0 - y) / 44.0]).collect()
}

/// Direction in which the piece leaves the ring.
pub fn direction(piece: usize) -> [f32; 2] {
    let a = [90.0f32, 0.0, -60.0, -120.0, 180.0][piece].to_radians();
    [a.cos(), a.sin()]
}

fn normals(o: &[[f32; 2]]) -> Vec<[f32; 2]> {
    (0..o.len())
        .map(|i| {
            let (a, b) = (o[i], o[(i + 1) % o.len()]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy);
            [dy / l, -dx / l]
        })
        .collect()
}

/// The outline moved inwards by `d`, corners mitred.
fn inset(o: &[[f32; 2]], n: &[[f32; 2]], d: f32) -> Vec<[f32; 2]> {
    (0..o.len())
        .map(|i| {
            let (a, b) = (n[(i + n.len() - 1) % n.len()], n[i]);
            let k = d / (1.0 + a[0] * b[0] + a[1] * b[1]);
            [o[i][0] - (a[0] + b[0]) * k, o[i][1] - (a[1] + b[1]) * k]
        })
        .collect()
}

/// Triangles of the front face; the chevron on top is two quads, everything else one.
fn face(n: usize) -> Vec<[usize; 3]> {
    if n == 4 {
        vec![[0, 1, 2], [0, 2, 3]]
    } else {
        // reversed order of FACETS[0]: 0 F(12,28) 1 E(28,37) 2 D(50,24) 3 C(72,37) 4 B(88,28) 5 A(50,6)
        vec![[0, 1, 2], [0, 2, 5], [2, 3, 4], [2, 4, 5]]
    }
}

pub fn build() -> Vec<Vertex> {
    let mut v = Vec::new();
    for piece in 0..5 {
        let raw = outline(piece);
        let n = normals(&raw);
        let o = inset(&raw, &n, GAP);
        // profile from the back edge over the wall to the front edge: (inset, z, how much the normal points outwards, along z)
        let mut profile = Vec::new();
        for s in 0..=STEPS {
            let a = s as f32 / STEPS as f32 * std::f32::consts::FRAC_PI_2;
            profile.push((ROUND * (1.0 - a.sin()), -DEPTH / 2.0 + ROUND * (1.0 - a.cos()), a.sin(), -a.cos()));
        }
        for s in 0..=STEPS {
            let a = s as f32 / STEPS as f32 * std::f32::consts::FRAC_PI_2;
            profile.push((ROUND * (1.0 - a.cos()), DEPTH / 2.0 - ROUND * (1.0 - a.sin()), a.cos(), a.sin()));
        }
        let rings: Vec<Vec<[f32; 2]>> = profile.iter().map(|p| inset(&o, &n, p.0)).collect();
        for (k, pair) in profile.windows(2).enumerate() {
            #[allow(clippy::needless_range_loop)] // the corner and the next one
            for e in 0..o.len() {
                let f = (e + 1) % o.len();
                let at = |ring: usize, i: usize| {
                    let p = profile[ring];
                    let q = rings[ring][i];
                    Vertex { pos: [q[0], q[1], p.1], normal: [n[e][0] * p.2, n[e][1] * p.2, p.3], piece: piece as f32 }
                };
                debug_assert!(pair.len() == 2);
                let (a, b, c, d) = (at(k, e), at(k, f), at(k + 1, f), at(k + 1, e));
                v.extend([a, b, c, a, c, d]);
            }
        }
        let front = rings.last().unwrap();
        let back = &rings[0];
        for t in face(o.len()) {
            for i in t {
                v.push(Vertex { pos: [front[i][0], front[i][1], DEPTH / 2.0], normal: [0.0, 0.0, 1.0], piece: piece as f32 });
            }
            for i in [t[0], t[2], t[1]] {
                v.push(Vertex { pos: [back[i][0], back[i][1], -DEPTH / 2.0], normal: [0.0, 0.0, -1.0], piece: piece as f32 });
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_triangle_faces_the_way_its_normal_says() {
        let m = build();
        assert_eq!(m.len() % 3, 0);
        for t in m.chunks(3) {
            let s = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
            let (u, w) = (s(t[1].pos, t[0].pos), s(t[2].pos, t[0].pos));
            let c = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
            let n: Vec<f32> = (0..3).map(|i| t[0].normal[i] + t[1].normal[i] + t[2].normal[i]).collect();
            let d = c[0] * n[0] + c[1] * n[1] + c[2] * n[2];
            assert!(d >= -1e-6, "piece {} turned inside out", t[0].piece);
        }
    }

    #[test]
    fn the_pieces_stay_inside_the_logo() {
        for v in build() {
            assert!(v.pos[0].hypot(v.pos[1]) <= 1.001 && v.pos[2].abs() <= DEPTH / 2.0 + 1e-6);
        }
    }
}
