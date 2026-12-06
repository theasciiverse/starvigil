//! A small xorshift generator; nothing here needs more.

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        // stir the seed so small seeds still start far apart
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).max(1))
    }

    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// 0 to n-1
    pub fn below(&mut self, n: u32) -> u32 {
        (self.next() % n.max(1) as u64) as u32
    }

    /// 0.0 to 1.0
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// -1.0 to 1.0
    pub fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}
