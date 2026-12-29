use glam::{DQuat, DVec3};

pub use libm::{atan2, cos, exp, sin};

pub fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 0 to 1 with rounded ends that take the share `e` each, and a straight middle.
pub fn ease_ends(t: f64, e: f64) -> f64 {
    let top = 1.0 / (1.0 - e);
    if t < e {
        top * t * t / (2.0 * e)
    } else if t > 1.0 - e {
        1.0 - top * (1.0 - t) * (1.0 - t) / (2.0 * e)
    } else {
        top * (t - e / 2.0)
    }
}

pub fn approach(from: f64, to: f64, step: f64) -> f64 {
    from + (to - from).clamp(-step, step)
}

pub fn turn(axis: DVec3, angle: f64) -> DQuat {
    let (s, c) = (sin(angle / 2.0), cos(angle / 2.0));
    DQuat::from_xyzw(axis.x * s, axis.y * s, axis.z * s, c)
}

/// The rotation whose -Z looks along `fwd` and whose Y is as close to `up` as possible.
pub fn look(fwd: DVec3, up: DVec3) -> DQuat {
    let right = fwd.cross(up).normalize();
    let up = right.cross(fwd);
    let back = -fwd;
    // From a rotation matrix, always through the largest component.
    let (m00, m11, m22) = (right.x, up.y, back.z);
    let q = if m00 + m11 + m22 > 0.0 {
        let s = (m00 + m11 + m22 + 1.0).sqrt() * 2.0;
        DQuat::from_xyzw(
            (up.z - back.y) / s,
            (back.x - right.z) / s,
            (right.y - up.x) / s,
            s / 4.0,
        )
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        DQuat::from_xyzw(
            s / 4.0,
            (right.y + up.x) / s,
            (back.x + right.z) / s,
            (up.z - back.y) / s,
        )
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        DQuat::from_xyzw(
            (right.y + up.x) / s,
            s / 4.0,
            (up.z + back.y) / s,
            (back.x - right.z) / s,
        )
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        DQuat::from_xyzw(
            (back.x + right.z) / s,
            (up.z + back.y) / s,
            s / 4.0,
            (right.y - up.x) / s,
        )
    };
    q.normalize()
}

/// SplitMix64: small, and the same everywhere.
pub struct Dice(pub u64);

impl Dice {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[(self.next() % from.len() as u64) as usize]
    }

    /// 0 to 1.
    pub fn share(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}
