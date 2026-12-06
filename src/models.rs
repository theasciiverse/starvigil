//! The ships and the starbase, as small flat-shaded meshes. Every model
//! points its nose down -z, with +y up, in units of the world (a Darter is
//! about four units across).

use crate::raster::Vec3;

pub struct Mesh {
    pub verts: Vec<Vec3>,
    pub faces: Vec<([usize; 3], [f32; 3])>,
    /// how far the farthest vertex is from the centre
    pub radius: f32,
}

#[derive(Default)]
struct Builder {
    verts: Vec<Vec3>,
    faces: Vec<([usize; 3], [f32; 3])>,
}

impl Builder {
    fn v(&mut self, x: f32, y: f32, z: f32) -> usize {
        self.verts.push(Vec3::new(x, y, z));
        self.verts.len() - 1
    }
    fn tri(&mut self, a: usize, b: usize, c: usize, rgb: [f32; 3]) {
        self.faces.push(([a, b, c], rgb));
    }
    fn quad(&mut self, a: usize, b: usize, c: usize, d: usize, rgb: [f32; 3]) {
        self.tri(a, b, c, rgb);
        self.tri(a, c, d, rgb);
    }
    /// An axis-aligned box.
    fn cuboid(&mut self, c: Vec3, h: Vec3, rgb: [f32; 3]) {
        let mut i = [0usize; 8];
        for (k, slot) in i.iter_mut().enumerate() {
            let sx = if k & 1 == 0 { -1.0 } else { 1.0 };
            let sy = if k & 2 == 0 { -1.0 } else { 1.0 };
            let sz = if k & 4 == 0 { -1.0 } else { 1.0 };
            *slot = self.v(c.x + sx * h.x, c.y + sy * h.y, c.z + sz * h.z);
        }
        self.quad(i[0], i[1], i[3], i[2], rgb);
        self.quad(i[4], i[5], i[7], i[6], rgb);
        self.quad(i[0], i[1], i[5], i[4], rgb);
        self.quad(i[2], i[3], i[7], i[6], rgb);
        self.quad(i[0], i[2], i[6], i[4], rgb);
        self.quad(i[1], i[3], i[7], i[5], rgb);
    }
    /// A pyramid on a square base at `base` (half size `h`), apex at `tip`.
    fn spike(&mut self, base: Vec3, h: f32, axis: usize, tip: Vec3, rgb: [f32; 3]) {
        let off = |a: f32, b: f32| match axis {
            0 => Vec3::new(0.0, a, b),
            1 => Vec3::new(a, 0.0, b),
            _ => Vec3::new(a, b, 0.0),
        };
        let q: Vec<usize> = [(-h, -h), (h, -h), (h, h), (-h, h)].iter().map(|&(a, b)| {
            let p = base.add(off(a, b));
            self.v(p.x, p.y, p.z)
        }).collect();
        let t = self.v(tip.x, tip.y, tip.z);
        for k in 0..4 {
            self.tri(q[k], q[(k + 1) % 4], t, rgb);
        }
    }
    fn done(self) -> Mesh {
        self.scaled(1.0)
    }
    fn scaled(mut self, k: f32) -> Mesh {
        for v in &mut self.verts {
            *v = v.scale(k);
        }
        let radius = self.verts.iter().map(|v| v.len()).fold(0.0, f32::max);
        Mesh { verts: self.verts, faces: self.faces, radius }
    }
}

/// The Shoal's fighter: a flat arrowhead with a fin, quick and nervy.
pub fn darter() -> Mesh {
    let mut b = Builder::default();
    let body = [235.0, 110.0, 60.0];
    let wing = [200.0, 70.0, 50.0];
    let nose = b.v(0.0, 0.0, -2.4);
    let tail = b.v(0.0, 0.0, 1.2);
    let l = b.v(-2.4, -0.1, 1.0);
    let r = b.v(2.4, -0.1, 1.0);
    let top = b.v(0.0, 0.8, 0.6);
    let bot = b.v(0.0, -0.5, 0.4);
    b.tri(nose, l, top, body);
    b.tri(nose, top, r, body);
    b.tri(nose, r, bot, wing);
    b.tri(nose, bot, l, wing);
    b.tri(tail, top, l, wing);
    b.tri(tail, r, top, wing);
    b.tri(tail, bot, r, body);
    b.tri(tail, l, bot, body);
    b.scaled(1.5)
}

/// The Shoal's cruiser: a long hull with two prongs reaching forward.
pub fn pike() -> Mesh {
    let mut b = Builder::default();
    let hull = [170.0, 90.0, 220.0];
    let prong = [220.0, 140.0, 255.0];
    b.cuboid(Vec3::new(0.0, 0.0, 0.5), Vec3::new(1.1, 0.8, 2.6), hull);
    b.spike(Vec3::new(-1.4, 0.0, -1.6), 0.45, 2, Vec3::new(-1.0, 0.0, -4.4), prong);
    b.spike(Vec3::new(1.4, 0.0, -1.6), 0.45, 2, Vec3::new(1.0, 0.0, -4.4), prong);
    b.spike(Vec3::new(0.0, 0.8, 1.6), 0.5, 1, Vec3::new(0.0, 2.0, 2.6), hull);
    b.cuboid(Vec3::new(0.0, 0.0, 3.3), Vec3::new(1.6, 0.3, 0.3), prong);
    b.scaled(1.5)
}

/// The Shoal's heavy ship: a swollen body that bristles with spines.
pub fn gulper() -> Mesh {
    let mut b = Builder::default();
    let body = [120.0, 200.0, 90.0];
    let spine = [200.0, 240.0, 120.0];
    let (sx, sy, sz) = (3.2, 2.2, 4.0);
    let p = [
        b.v(sx, 0.0, 0.0),
        b.v(-sx, 0.0, 0.0),
        b.v(0.0, sy, 0.0),
        b.v(0.0, -sy, 0.0),
        b.v(0.0, 0.0, sz),
        b.v(0.0, 0.0, -sz),
    ];
    let faces = [(0, 2, 4), (2, 1, 4), (1, 3, 4), (3, 0, 4), (2, 0, 5), (1, 2, 5), (3, 1, 5), (0, 3, 5)];
    for (k, &(x, y, z)) in faces.iter().enumerate() {
        b.tri(p[x], p[y], p[z], if k % 2 == 0 { body } else { [100.0, 170.0, 80.0] });
    }
    for (base, tip) in [
        (Vec3::new(1.6, 1.1, 0.0), Vec3::new(3.8, 2.8, 0.5)),
        (Vec3::new(-1.6, 1.1, 0.0), Vec3::new(-3.8, 2.8, 0.5)),
        (Vec3::new(1.6, -1.1, 0.0), Vec3::new(3.8, -2.8, 0.5)),
        (Vec3::new(-1.6, -1.1, 0.0), Vec3::new(-3.8, -2.8, 0.5)),
    ] {
        b.spike(base, 0.35, 2, tip, spine);
    }
    // the mouth
    b.spike(Vec3::new(0.0, 0.0, -3.0), 0.9, 2, Vec3::new(0.0, 0.0, -5.2), [250.0, 220.0, 120.0]);
    b.scaled(1.5)
}

/// A starbase: a hub, four arms and a docking ring of panels.
pub fn starbase() -> Mesh {
    let mut b = Builder::default();
    let hub = [190.0, 205.0, 225.0];
    let arm = [120.0, 140.0, 170.0];
    let lamp = [255.0, 230.0, 140.0];
    b.cuboid(Vec3::new(0.0, 0.0, 0.0), Vec3::new(3.0, 3.0, 3.0), hub);
    b.spike(Vec3::new(0.0, 3.0, 0.0), 1.5, 1, Vec3::new(0.0, 7.0, 0.0), arm);
    b.spike(Vec3::new(0.0, -3.0, 0.0), 1.5, 1, Vec3::new(0.0, -7.0, 0.0), arm);
    b.cuboid(Vec3::new(8.0, 0.0, 0.0), Vec3::new(5.0, 0.8, 0.8), arm);
    b.cuboid(Vec3::new(-8.0, 0.0, 0.0), Vec3::new(5.0, 0.8, 0.8), arm);
    b.cuboid(Vec3::new(0.0, 0.0, 8.0), Vec3::new(0.8, 0.8, 5.0), arm);
    b.cuboid(Vec3::new(0.0, 0.0, -8.0), Vec3::new(0.8, 0.8, 5.0), arm);
    for (x, z) in [(13.5, 0.0), (-13.5, 0.0), (0.0, 13.5), (0.0, -13.5)] {
        b.cuboid(Vec3::new(x, 0.0, z), Vec3::new(1.6, 1.6, 1.6), lamp);
    }
    b.done()
}

pub struct Models {
    pub darter: Mesh,
    pub pike: Mesh,
    pub gulper: Mesh,
    pub starbase: Mesh,
}

impl Models {
    pub fn new() -> Models {
        Models { darter: darter(), pike: pike(), gulper: gulper(), starbase: starbase() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_point_at_real_vertices() {
        let m = Models::new();
        for mesh in [&m.darter, &m.pike, &m.gulper, &m.starbase] {
            assert!(!mesh.faces.is_empty());
            for (f, _) in &mesh.faces {
                assert!(f.iter().all(|&i| i < mesh.verts.len()));
            }
            assert!(mesh.radius > 1.0);
        }
    }
}
