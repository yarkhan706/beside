//! Pictures for the apps in the list. The phone app sends them once, and they are kept on disk.

use crate::companion::icon_path;
use crate::theme;
use eframe::egui::{self, Align2, Color32, ColorImage, FontId, Rect, TextureHandle, TextureOptions, Ui};
use image::imageops::{resize, FilterType};
use image::RgbaImage;
use std::collections::HashMap;

#[derive(Default)]
pub struct AppIcons {
    /// By app and width in pixels. Holds nothing for an app whose icon is not on disk.
    textures: HashMap<(String, u32), Option<TextureHandle>>,
    version: u32,
}

impl AppIcons {
    /// Looks on disk again when the phone has sent new icons.
    pub fn refresh(&mut self, version: u32) {
        if self.version != version {
            self.version = version;
            self.textures.clear();
        }
    }

    pub fn paint(&mut self, ui: &Ui, package: &str, name: &str, area: Rect) {
        let (area, pixels) = on_whole_pixels(area, ui.ctx().pixels_per_point());
        let icon = self.textures.entry((package.to_string(), pixels)).or_insert_with(|| load(ui.ctx(), package, pixels));
        match icon {
            Some(icon) => {
                let whole = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().image(icon.id(), area, whole, Color32::WHITE);
            }
            None => paint_letter(ui, name, area),
        }
    }
}

/// A picture is only sharp when each of its pixels falls on exactly one of the screen.
fn on_whole_pixels(area: Rect, per_point: f32) -> (Rect, u32) {
    let pixels = (area.width() * per_point).round().max(1.0);
    let corner = (area.min.to_vec2() * per_point).round() / per_point;
    (Rect::from_min_size(corner.to_pos2(), egui::Vec2::splat(pixels / per_point)), pixels as u32)
}

fn paint_letter(ui: &Ui, name: &str, area: Rect) {
    let letter = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    ui.painter().circle_filled(area.center(), area.width() / 2.0, theme::colors().raised);
    ui.painter().text(area.center(), Align2::CENTER_CENTER, letter, FontId::proportional(area.height() * 0.5), theme::colors().muted);
}

fn load(context: &egui::Context, package: &str, pixels: u32) -> Option<TextureHandle> {
    let bytes = std::fs::read(icon_path(package)?).ok()?;
    let picture = fitted(image::load_from_memory(&bytes).ok()?.into_rgba8(), pixels);
    let picture = ColorImage::from_rgba_premultiplied([pixels as usize; 2], &picture);
    Some(context.load_texture(package, picture, TextureOptions::LINEAR))
}

/// Resized once and carefully, because the graphics card would blur it.
fn fitted(mut picture: RgbaImage, pixels: u32) -> RgbaImage {
    // Otherwise the clear corners would darken the edges next to them.
    for pixel in picture.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        for channel in 0..3 {
            pixel[channel] = (u16::from(pixel[channel]) * alpha / 255) as u8;
        }
    }
    let mut picture = resize(&picture, pixels, pixels, FilterType::Lanczos3);
    for pixel in picture.pixels_mut() {
        for channel in 0..3 {
            pixel[channel] = pixel[channel].min(pixel[3]);
        }
    }
    picture
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_lie_on_whole_pixels() {
        let (area, pixels) = on_whole_pixels(Rect::from_min_size(egui::pos2(10.3, 7.7), egui::Vec2::splat(28.0)), 1.25);
        assert_eq!(pixels, 35);
        assert!((area.min.x * 1.25).fract().abs() < 0.001 && (area.width() * 1.25 - 35.0).abs() < 0.001);
    }

    #[test]
    fn resizing_keeps_a_sharp_edge_sharp() {
        let half = RgbaImage::from_fn(96, 96, |x, _| image::Rgba(if x < 48 { [255, 255, 255, 255] } else { [0, 0, 0, 0] }));
        let small = fitted(half, 36);
        assert_eq!(small.dimensions(), (36, 36));
        assert!(small.get_pixel(15, 18)[3] > 240 && small.get_pixel(20, 18)[3] < 15);
        assert!(small.pixels().all(|pixel| pixel[0] <= pixel[3]));
    }
}
