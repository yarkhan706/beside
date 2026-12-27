//! Draws text as a QR code. Only the one size that a pairing invitation needs: version 3 with the
//! lowest error correction, which holds up to 53 characters.

const VERSION: usize = 3;
pub const SIZE: usize = 17 + 4 * VERSION;
const DATA_BYTES: usize = 55;
const CORRECTION_BYTES: usize = 15;
const MAX_TEXT: usize = DATA_BYTES - 2;
const BYTE_MODE: u8 = 0b0100;
/// The middle of the small square near the last corner.
const ALIGNMENT: usize = SIZE - 7;
/// The column of the timing line, which the data skips.
const TIMING: usize = 6;
/// Lowest error correction (01) with mask 0 (000). Any mask can be read, so there is no search for the best.
const FORMAT: u32 = 0b01_000;
const FORMAT_GENERATOR: u32 = 0b101_0011_0111;
const FORMAT_MASK: u32 = 0b101_0100_0001_0010;
const FIELD_POLYNOMIAL: u16 = 0x11D;

pub type Modules = [[bool; SIZE]; SIZE];

/// Returns the dark squares by row and column, or nothing if the text is too long.
pub fn encode(text: &str) -> Option<Modules> {
    let mut bytes = data_bytes(text.as_bytes())?;
    bytes.extend(correction(&bytes));
    let mut code = Code::with_patterns();
    code.write(&bytes);
    Some(code.dark)
}

fn data_bytes(text: &[u8]) -> Option<Vec<u8>> {
    if text.len() > MAX_TEXT {
        return None;
    }
    // The mode takes half a byte, so everything after it is shifted by half a byte.
    let length = text.len() as u8;
    let mut bytes = vec![BYTE_MODE << 4 | length >> 4];
    let mut half = length << 4;
    for byte in text {
        bytes.push(half | byte >> 4);
        half = byte << 4;
    }
    bytes.push(half);
    bytes.extend([0xEC, 0x11].into_iter().cycle().take(DATA_BYTES - bytes.len()));
    Some(bytes)
}

fn multiply(a: u8, b: u8) -> u8 {
    let mut product: u16 = 0;
    for bit in (0..8).rev() {
        product = product << 1 ^ (product >> 7) * FIELD_POLYNOMIAL;
        product ^= u16::from(b >> bit & 1) * u16::from(a);
    }
    product as u8
}

/// Reed-Solomon error correction: the remainder of a division by (x - 1)(x - 2)(x - 4)…
fn correction(data: &[u8]) -> [u8; CORRECTION_BYTES] {
    let mut divisor = [0; CORRECTION_BYTES];
    divisor[CORRECTION_BYTES - 1] = 1;
    let mut root = 1;
    for _ in 0..CORRECTION_BYTES {
        for index in 0..CORRECTION_BYTES {
            let next = divisor.get(index + 1).copied().unwrap_or(0);
            divisor[index] = multiply(divisor[index], root) ^ next;
        }
        root = multiply(root, 2);
    }
    let mut remainder = [0; CORRECTION_BYTES];
    for byte in data {
        let factor = byte ^ remainder[0];
        remainder.rotate_left(1);
        remainder[CORRECTION_BYTES - 1] = 0;
        for (value, part) in remainder.iter_mut().zip(divisor) {
            *value ^= multiply(part, factor);
        }
    }
    remainder
}

struct Code {
    dark: Modules,
    /// Squares that are not for data.
    taken: Modules,
}

impl Code {
    fn with_patterns() -> Self {
        let mut code = Self { dark: [[false; SIZE]; SIZE], taken: [[false; SIZE]; SIZE] };
        for along in 0..SIZE {
            code.set(TIMING, along, along % 2 == 0);
            code.set(along, TIMING, along % 2 == 0);
        }
        for (row, column) in [(3, 3), (3, SIZE - 4), (SIZE - 4, 3)] {
            code.rings(row, column, 4, |ring| ring != 2 && ring != 4);
        }
        code.rings(ALIGNMENT, ALIGNMENT, 2, |ring| ring != 1);
        code.write_format();
        code
    }

    fn set(&mut self, row: usize, column: usize, dark: bool) {
        self.dark[row][column] = dark;
        self.taken[row][column] = true;
    }

    /// Squares around a middle. Rings beyond the edge are left out.
    fn rings(&mut self, row: usize, column: usize, reach: usize, is_dark: impl Fn(usize) -> bool) {
        for y in row.saturating_sub(reach)..=(row + reach).min(SIZE - 1) {
            for x in column.saturating_sub(reach)..=(column + reach).min(SIZE - 1) {
                self.set(y, x, is_dark(y.abs_diff(row).max(x.abs_diff(column))));
            }
        }
    }

    /// Written twice, so that one damaged corner does not matter.
    fn write_format(&mut self) {
        let mut remainder = FORMAT;
        for _ in 0..10 {
            remainder = remainder << 1 ^ (remainder >> 9) * FORMAT_GENERATOR;
        }
        let bits = (FORMAT << 10 | remainder) ^ FORMAT_MASK;
        let bit = |index: usize| bits >> index & 1 == 1;
        for index in 0..15 {
            let row = match index {
                0..=5 => index,
                6..=7 => index + 1,
                _ => SIZE - 15 + index,
            };
            self.set(row, 8, bit(index));
            let column = match index {
                0..=7 => SIZE - 1 - index,
                8 => 7,
                _ => 14 - index,
            };
            self.set(8, column, bit(index));
        }
        self.set(SIZE - 8, 8, true);
    }

    /// Fills pairs of columns from the right, going up and down in turn.
    fn write(&mut self, bytes: &[u8]) {
        let mut bits = bytes.iter().flat_map(|byte| (0..8).rev().map(move |bit| byte >> bit & 1 == 1));
        let rights = (1..SIZE).rev().step_by(2).map(|right| if right <= TIMING { right - 1 } else { right });
        for (pair, right) in rights.enumerate() {
            for step in 0..SIZE {
                let row = if pair % 2 == 0 { SIZE - 1 - step } else { step };
                for column in [right, right - 1] {
                    if !self.taken[row][column] {
                        let mask = (row + column) % 2 == 0;
                        self.dark[row][column] = bits.next().unwrap_or(false) ^ mask;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correction_makes_the_message_divisible() {
        let mut message = data_bytes(b"WIFI:T:ADB;S:beside-ABCDEFGH;P:ABCDEFGHIJKL;;").unwrap();
        assert_eq!(message.len(), DATA_BYTES);
        message.extend(correction(&message));
        let mut root = 1;
        for _ in 0..CORRECTION_BYTES {
            assert_eq!(message.iter().fold(0, |sum, byte| multiply(sum, root) ^ byte), 0);
            root = multiply(root, 2);
        }
    }

    #[test]
    fn there_is_room_for_exactly_the_data() {
        let taken = Code::with_patterns().taken;
        let free = taken.iter().flatten().filter(|taken| !**taken).count();
        // Version 3 has 7 squares left over.
        assert_eq!(free, (DATA_BYTES + CORRECTION_BYTES) * 8 + 7);
    }

    #[test]
    fn text_that_is_too_long_is_refused() {
        assert!(encode(&"a".repeat(MAX_TEXT)).is_some());
        assert!(encode(&"a".repeat(MAX_TEXT + 1)).is_none());
    }

    /// Another generator (qrcode-terminal) makes exactly this.
    const KNOWN: [&str; SIZE] = [
        "#######...#...#...#...#######",
        "#.....#..#....###..#..#.....#",
        "#.###.#.#..#..#....##.#.###.#",
        "#.###.#..#..####.###..#.###.#",
        "#.###.#..#..#.#...#...#.###.#",
        "#.....#...###.##.####.#.....#",
        "#######.#.#.#.#.#.#.#.#######",
        "........#..#.#####.#.........",
        "###.#####...#...#...###...#..",
        "#...##.#.#.##..###.##.##.###.",
        "#..#..##..###.#........#.####",
        ".#.##..#.##.##...#######.#.##",
        "#.#.#.#.#.##....#..#######.##",
        ".#......#.##...###...##..###.",
        "####.##.#.....#.##....##...##",
        "###.#.....##.##..#.######....",
        "#.###.#...#.#...#...####.##..",
        ".##.##.##.###..###..####...#.",
        "#.#...#..######..#..###...###",
        ".##.##.#.##.##.#.####..#.#..#",
        "#.##.##..#.##...#...######.##",
        "........#..#...##..##...###..",
        "#######.#.#..##.#.###.#.#..##",
        "#.....#.##...##..#..#...#....",
        "#.###.#.####...#.##.#####.##.",
        "#.###.#...........#....#.#.##",
        "#.###.#.###.....###..#.####.#",
        "#.....#.#.#..#.#.#####.#...#.",
        "#######.##.#.##....###.##.###",
    ];

    #[test]
    fn it_matches_another_generator() {
        let code = encode("WIFI:T:ADB;S:beside-ABCDEFGH;P:ABCDEFGHIJKL;;").unwrap();
        for (row, known) in code.iter().zip(KNOWN) {
            let row: String = row.iter().map(|dark| if *dark { '#' } else { '.' }).collect();
            assert_eq!(row, known);
        }
    }
}
