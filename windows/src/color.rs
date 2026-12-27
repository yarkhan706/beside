//! Converts decoded NV12 video into the pixels the window draws.

use eframe::egui::{Color32, ColorImage};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Matrix {
    Bt601,
    Bt709,
}

/// An NV12 picture: a full-size brightness plane, then a half-size interleaved colour plane.
pub struct Nv12<'a> {
    pub data: &'a [u8],
    pub stride: usize,
    pub plane_height: usize,
    pub width: usize,
    pub height: usize,
    pub matrix: Matrix,
}

/// Limited-range YUV to RGB factors, scaled by 256.
struct Factors {
    red_v: i32,
    green_u: i32,
    green_v: i32,
    blue_u: i32,
}

const LUMA_FACTOR: i32 = 298;
const ROUNDING: i32 = 128;

impl Matrix {
    fn factors(self) -> Factors {
        match self {
            Matrix::Bt601 => Factors { red_v: 409, green_u: -100, green_v: -208, blue_u: 516 },
            Matrix::Bt709 => Factors { red_v: 459, green_u: -55, green_v: -136, blue_u: 541 },
        }
    }
}

/// Returns None if the buffer is too small for the size it claims.
pub fn to_image(picture: &Nv12) -> Option<ColorImage> {
    let chroma_start = picture.stride * picture.plane_height;
    let needed = chroma_start + picture.stride * picture.height.div_ceil(2);
    if picture.width > picture.stride || picture.height > picture.plane_height || picture.data.len() < needed {
        return None;
    }
    let factors = picture.matrix.factors();
    let mut pixels = Vec::with_capacity(picture.width * picture.height);
    for row in 0..picture.height {
        let luma = &picture.data[row * picture.stride..][..picture.width];
        let chroma = &picture.data[chroma_start + (row / 2) * picture.stride..][..picture.stride];
        for (luma_pair, uv) in luma.chunks(2).zip(chroma.chunks_exact(2)) {
            let u = uv[0] as i32 - 128;
            let v = uv[1] as i32 - 128;
            let red = factors.red_v * v + ROUNDING;
            let green = factors.green_u * u + factors.green_v * v + ROUNDING;
            let blue = factors.blue_u * u + ROUNDING;
            pixels.extend(luma_pair.iter().map(|&y| {
                let light = LUMA_FACTOR * (y as i32 - 16);
                Color32::from_rgb(channel(light + red), channel(light + green), channel(light + blue))
            }));
        }
    }
    Some(ColorImage { size: [picture.width, picture.height], pixels })
}

fn channel(scaled: i32) -> u8 {
    (scaled >> 8).clamp(0, 255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(y: u8, u: u8, v: u8) -> Color32 {
        let data = [y, y, 0, 0, y, y, 0, 0, u, v, 0, 0];
        let picture = Nv12 { data: &data, stride: 4, plane_height: 2, width: 2, height: 2, matrix: Matrix::Bt709 };
        let image = to_image(&picture).unwrap();
        assert_eq!(image.size, [2, 2]);
        assert!(image.pixels.iter().all(|pixel| *pixel == image.pixels[0]));
        image.pixels[0]
    }

    #[test]
    fn black_and_white_use_the_full_range() {
        assert_eq!(solid(16, 128, 128), Color32::BLACK);
        assert_eq!(solid(235, 128, 128), Color32::WHITE);
    }

    #[test]
    fn red_is_red() {
        let red = solid(63, 102, 240);
        assert!(red.r() > 245 && red.g() < 10 && red.b() < 10, "{red:?}");
    }

    #[test]
    fn short_buffer_is_refused() {
        let picture = Nv12 { data: &[0; 5], stride: 4, plane_height: 2, width: 2, height: 2, matrix: Matrix::Bt601 };
        assert!(to_image(&picture).is_none());
    }
}
