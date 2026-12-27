//! Shapes that flow like drops of liquid.

use crate::water::Drops;
use eframe::egui::epaint::EllipseShape;
use eframe::egui::{self, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, PI};

const NECK_STEPS: usize = 16;
/// How far water stretches before it breaks, in sums of the radii.
const WATER_REACH: f32 = 1.55;

#[derive(Clone, Copy)]
pub struct Drop {
    pub center: Pos2,
    pub radius: f32,
}

pub fn drop(x: f32, y: f32, radius: f32) -> Drop {
    Drop { center: egui::pos2(x, y), radius }
}

impl Drop {
    pub fn paint(&self, painter: &Painter, color: Color32) {
        if self.radius > 0.0 {
            painter.circle_filled(self.center, self.radius, color);
        }
    }

    fn at(&self, angle: f32) -> Pos2 {
        self.center + Vec2::angled(angle) * self.radius
    }
}

/// Two drops that join while they are close. `reach` says how far they stretch, in sums of their radii.
pub fn paint_pair(painter: &Painter, a: Drop, b: Drop, reach: f32, color: Color32) {
    a.paint(painter, color);
    b.paint(painter, color);
    if let Some(edges) = neck(a, b, reach) {
        paint_neck(painter, edges, color);
    }
}

/// Water on its way up or down between places, each with room for one drop of this radius.
/// Returns how much of a place it covers, from 0 to 1.
pub fn paint_column(painter: &Painter, x: f32, drops: Drops, radius: f32, color: Color32) -> impl Fn(f32) -> f32 {
    let front = drop(x, drops.front, radius * drops.front_size);
    let back = drop(x, drops.back, radius * drops.back_size);
    let longer = 1.0 + drops.stretch;
    let scale = egui::vec2(1.0 / longer, longer);
    let stretched = |point: Pos2| front.center + (point - front.center) * scale;
    for part in [front, back].into_iter().filter(|part| part.radius > 0.0) {
        painter.add(EllipseShape::filled(stretched(part.center), scale * part.radius, color));
    }
    if let Some(edges) = neck(front, back, WATER_REACH) {
        paint_neck(painter, edges.map(|edge| edge.into_iter().map(stretched).collect()), color);
    }
    move |place| [front, back].map(|part| ((part.radius - (part.center.y - place).abs()) / (radius * 0.6)).clamp(0.0, 1.0)).into_iter().fold(0.0, f32::max)
}

/// The same from side to side, for marks that are longer than they are high.
/// Returns the two marks, the one in front first.
pub fn paint_row(painter: &Painter, y: f32, drops: Drops, sizes: [Vec2; 2], color: Color32) -> [Rect; 2] {
    let extra = sizes[0].y * drops.stretch * 0.5;
    let mark = |x: f32, size: Vec2, part: f32| Rect::from_center_size(egui::pos2(x, y), (size + egui::vec2(extra, -extra)) * part);
    let marks = [mark(drops.front, sizes[0], drops.front_size), mark(drops.back, sizes[1], drops.back_size)];
    for mark in marks {
        painter.rect_filled(mark, mark.height() / 2.0, color);
    }
    let side = (drops.front - drops.back).signum();
    // The round ends that face each other.
    let end = |mark: Rect, side: f32| {
        let radius = mark.height() / 2.0;
        drop(mark.center().x + side * (mark.width() / 2.0 - radius), y, radius)
    };
    let (front, back) = (end(marks[0], -side), end(marks[1], side));
    if (front.center.x - back.center.x) * side > 0.0 {
        if let Some(edges) = neck(front, back, WATER_REACH) {
            paint_neck(painter, edges, color);
        }
    }
    marks
}

fn paint_neck(painter: &Painter, [left, right]: [Vec<Pos2>; 2], color: Color32) {
    let mut mesh = Mesh::default();
    for (left, right) in left.iter().zip(&right) {
        let next = mesh.vertices.len() as u32;
        mesh.colored_vertex(*left, color);
        mesh.colored_vertex(*right, color);
        if next > 0 {
            mesh.add_triangle(next - 2, next - 1, next);
            mesh.add_triangle(next - 1, next, next + 1);
        }
    }
    painter.add(mesh);
    // A mesh has hard edges. Thin lines along them are smoothed.
    for edge in [left, right] {
        painter.add(Shape::line(edge, Stroke::new(1.0_f32, color)));
    }
}

/// The two edges of the liquid between two drops, or nothing when they are too far apart.
fn neck(a: Drop, b: Drop, reach: f32) -> Option<[Vec<Pos2>; 2]> {
    let between = b.center - a.center;
    let distance = between.length();
    let both = a.radius + b.radius;
    let limit = both * reach;
    if a.radius <= 0.0 || b.radius <= 0.0 || distance >= limit || distance <= (a.radius - b.radius).abs() + 0.01 {
        return None;
    }
    // While the drops overlap, the neck starts where their outlines cross.
    let crossing = |near: f32, far: f32| ((near * near + distance * distance - far * far) / (2.0 * near * distance)).clamp(-1.0, 1.0).acos();
    let (cross_a, cross_b) = if distance < both { (crossing(a.radius, b.radius), crossing(b.radius, a.radius)) } else { (0.0, 0.0) };
    let width = 0.5 * ((limit - distance) / (limit * 0.3)).min(1.0);
    let toward = between.angle();
    let tangent = ((a.radius - b.radius) / distance).acos();
    let from_a = cross_a + (tangent - cross_a) * width;
    let from_b = PI - cross_b - (PI - cross_b - tangent) * width;
    let edge = |side: f32| {
        let (angle_a, angle_b) = (toward + side * from_a, toward + side * from_b);
        let (start, end) = (a.at(angle_a), b.at(angle_b));
        let pull = (width * 2.4).min(start.distance(end) / both) * (distance * 2.0 / both).min(1.0);
        let leave = start + Vec2::angled(angle_a - side * FRAC_PI_2) * a.radius * pull;
        let arrive = end + Vec2::angled(angle_b + side * FRAC_PI_2) * b.radius * pull;
        (0..=NECK_STEPS).map(|step| bezier([start, leave, arrive, end], step as f32 / NECK_STEPS as f32)).collect()
    };
    Some([edge(1.0), edge(-1.0)])
}

fn bezier(points: [Pos2; 4], t: f32) -> Pos2 {
    let u = 1.0 - t;
    let weights = [u * u * u, 3.0 * t * u * u, 3.0 * t * t * u, t * t * t];
    points.iter().zip(weights).fold(Vec2::ZERO, |sum, (point, weight)| sum + point.to_vec2() * weight).to_pos2()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_join_only_when_they_are_close() {
        let still = drop(0.0, 0.0, 10.0);
        assert!(neck(still, drop(30.0, 0.0, 10.0), 2.0).is_some());
        assert!(neck(still, drop(45.0, 0.0, 10.0), 2.0).is_none());
        assert!(neck(still, drop(0.0, 0.0, 10.0), 2.0).is_none());
    }

    #[test]
    fn neck_starts_and_ends_on_the_drops() {
        let (a, b) = (drop(0.0, 0.0, 10.0), drop(12.0, 9.0, 6.0));
        for edge in neck(a, b, 2.0).unwrap() {
            assert!((edge[0].distance(a.center) - a.radius).abs() < 0.01);
            assert!((edge[NECK_STEPS].distance(b.center) - b.radius).abs() < 0.01);
        }
    }
}
