//! A QR code for a short web address: always version 3 with medium error correction, so up to 42 characters fit.

/// Squares along one side.
pub const SIZE: usize = 29;
const DATA: usize = 44;
const CHECK: usize = 26;

struct Grid {
    dark: [[bool; SIZE]; SIZE],
    fixed: [[bool; SIZE]; SIZE],
}

impl Grid {
    fn set(&mut self, x: usize, y: usize, dark: bool) {
        self.dark[y][x] = dark;
        self.fixed[y][x] = true;
    }

    /// Rings around a dark middle, for the corners and the small square that shows how the picture is bent.
    fn rings(&mut self, x: i32, y: i32, reach: i32, dark: fn(i32) -> bool) {
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (x, y) = (x + dx, y + dy);
                let inside = 0..SIZE as i32;
                if inside.contains(&x) && inside.contains(&y) {
                    self.set(x as usize, y as usize, dark(dx.abs().max(dy.abs())));
                }
            }
        }
    }
}

/// Rows of squares, true is dark. The caller leaves a light border of four squares around it.
pub fn code(text: &str) -> [[bool; SIZE]; SIZE] {
    let mut g = Grid { dark: [[false; SIZE]; SIZE], fixed: [[false; SIZE]; SIZE] };
    for i in 0..SIZE {
        g.set(6, i, i % 2 == 0);
        g.set(i, 6, i % 2 == 0);
    }
    let far = SIZE as i32 - 4;
    for (x, y) in [(3, 3), (far, 3), (3, far)] {
        g.rings(x, y, 4, |d| d != 2 && d != 4);
    }
    g.rings(22, 22, 2, |d| d != 1);
    // "Medium error correction, mask 0", with its own check bits.
    let format = |i: usize| 0b101010000010010 >> i & 1 == 1;
    for i in 0..15 {
        let (x, y) = match i {
            0..=5 => (8, i),
            6 | 7 => (8, i + 1),
            8 => (7, 8),
            _ => (14 - i, 8),
        };
        g.set(x, y, format(i));
        let (x, y) = if i < 8 { (SIZE - 1 - i, 8) } else { (8, SIZE - 15 + i) };
        g.set(x, y, format(i));
    }
    g.set(8, SIZE - 8, true);

    let words = words(text.as_bytes());
    let mut bits = words.iter().flat_map(|w| (0..8).rev().map(move |i| w >> i & 1 == 1));
    // Two columns at a time from the right, up and down in turns.
    let mut right = SIZE - 1;
    let mut up = true;
    loop {
        for step in 0..SIZE {
            let y = if up { SIZE - 1 - step } else { step };
            for x in [right, right - 1] {
                if !g.fixed[y][x] {
                    g.dark[y][x] = bits.next().unwrap_or(false) != ((x + y) % 2 == 0);
                }
            }
        }
        up = !up;
        right = match right {
            8 => 5,
            1 => break,
            _ => right - 2,
        };
    }
    g.dark
}

/// The text with its length in front, filled up, and the check words after it.
fn words(text: &[u8]) -> Vec<u8> {
    assert!(text.len() <= DATA - 2, "the address is too long for the code");
    let mut half = vec![4, text.len() as u8 >> 4, text.len() as u8 & 15];
    half.extend(text.iter().flat_map(|b| [b >> 4, b & 15]));
    half.push(0);
    let mut words: Vec<u8> = half.chunks(2).map(|h| h[0] << 4 | h[1]).collect();
    words.extend([0xEC, 0x11].into_iter().cycle().take(DATA - words.len()));

    let mut divisor = vec![1u8];
    let mut root = 1;
    for _ in 0..CHECK {
        let mut next = divisor.clone();
        next.push(0);
        for (i, &d) in divisor.iter().enumerate() {
            next[i + 1] ^= times(d, root);
        }
        divisor = next;
        root = times(root, 2);
    }
    let mut rest = words.clone();
    rest.resize(DATA + CHECK, 0);
    for i in 0..DATA {
        let lead = rest[i];
        for (k, &d) in divisor.iter().enumerate() {
            rest[i + k] ^= times(d, lead);
        }
    }
    words.extend(&rest[DATA..]);
    words
}

/// Multiplies in the field of 256 numbers that the check words use.
fn times(a: u8, b: u8) -> u8 {
    let mut out = 0u16;
    for i in (0..8).rev() {
        out = out << 1 ^ (out >> 7) * 0x11D;
        out ^= (b as u16 >> i & 1) * a as u16;
    }
    out as u8
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "prints a code for a reader to check"]
    fn print() {
        let text = std::env::var("QR_TEXT").unwrap();
        for row in super::code(&text) {
            println!("QR {}", row.map(|d| if d { '#' } else { '.' }).iter().collect::<String>());
        }
    }
}
