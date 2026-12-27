//! Beside's icon. design/icon.py draws it.

use image::imageops::{resize, FilterType};

/// The size it is drawn in.
pub const SIZE: u32 = 256;

/// RGBA, row by row from the top.
pub fn pixels(size: u32) -> Vec<u8> {
    let picture = image::load_from_memory(include_bytes!("../icon.png")).expect("the icon is part of the program").into_rgba8();
    if size == SIZE { picture.into_raw() } else { resize(&picture, size, size, FilterType::Lanczos3).into_raw() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_has_the_wanted_size_and_clear_corners() {
        for size in [SIZE, 20] {
            let pixels = pixels(size);
            assert_eq!(pixels.len(), (size * size * 4) as usize);
            assert!(pixels[3] < 40);
        }
    }
}
