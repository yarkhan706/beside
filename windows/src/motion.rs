//! How things move. Springs instead of fixed times, so that a movement can change its mind halfway.

use eframe::egui::emath::TSTransform;
use eframe::egui::{self, Context, Id, Response, Ui, Vec2};
use std::sync::OnceLock;
use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};

/// After a longer pause a spring continues from here instead of jumping ahead.
const LONGEST_STEP: f32 = 0.1;
/// Closer than this to its target, in points, a spring counts as still.
const STILL: f32 = 0.005;
const FADE_IN: f32 = 0.14;
/// Things leave faster than they come.
pub const LEAVE: f32 = 0.13;
const LEAVE_DISTANCE: f32 = 28.0;
/// Every next row starts this much lower, so that a list unfolds without waiting for anything.
const ROW_DISTANCE: f32 = 7.0;
const MOST_ROW_STEPS: usize = 7;
const PRESSED_SMALLER: f32 = 0.05;

/// How a spring moves.
#[derive(Clone, Copy)]
pub enum Pace {
    /// The front of a flowing shape, and what answers a click.
    Quick,
    /// The part that is pulled along behind it, and larger things.
    Trailing,
    /// Colours and see-through things. These must never bounce.
    Fade,
    /// Water that has just landed. The only one that is meant to swing.
    Wobble,
}

impl Pace {
    /// How strongly it pulls, and how much it brakes: 1 does not bounce at all.
    fn pull_and_brake(self) -> (f32, f32) {
        match self {
            Self::Quick => (560.0, 0.86),
            Self::Trailing => (210.0, 0.88),
            Self::Fade => (900.0, 0.99),
            Self::Wobble => (640.0, 0.34),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Spring {
    pub value: f32,
    speed: f32,
    frame: u64,
}

impl Spring {
    /// One that is still.
    pub fn at(value: f32) -> Self {
        Self { value, speed: 0.0, frame: 0 }
    }

    /// The exact movement of a spring, so it looks the same at every frame rate.
    pub fn step(&mut self, target: f32, pace: Pace, seconds: f32) {
        let (pull, brake) = pace.pull_and_brake();
        let pace = pull.sqrt();
        let swing = pace * (1.0 - brake * brake).sqrt();
        let away = self.value - target;
        let (sin, cos) = (swing * seconds).sin_cos();
        let calmed = (-brake * pace * seconds).exp();
        self.value = target + calmed * (away * cos + (self.speed + brake * pace * away) / swing * sin);
        self.speed = calmed * (self.speed * cos - (pull * away + brake * pace * self.speed) / swing * sin);
    }

    pub fn is_still(&self, target: f32) -> bool {
        (self.value - target).abs() < STILL && self.speed.abs() < STILL * 10.0
    }
}

/// How long the last frame took, for springs.
pub fn frame_seconds(context: &Context) -> f32 {
    context.input(|input| input.stable_dt).min(LONGEST_STEP)
}

/// Follows the target smoothly, and redraws only until it gets there.
/// It starts at the target when it was not on screen just before.
pub fn follow(context: &Context, id: Id, target: f32, pace: Pace) -> f32 {
    let frame = context.cumulative_pass_nr();
    let still = Spring { value: target, speed: 0.0, frame };
    let mut spring = context.data(|data| data.get_temp::<Spring>(id)).filter(|spring| frame - spring.frame <= 1).unwrap_or(still);
    if !moves() || spring.is_still(target) {
        spring = still;
    } else {
        spring.step(target, pace, frame_seconds(context));
        context.request_repaint();
    }
    spring.frame = frame;
    context.data_mut(|data| data.insert_temp(id, spring));
    spring.value
}

/// From 0 to 1 when something turns on, and back.
pub fn fade(context: &Context, id: Id, on: bool) -> f32 {
    follow(context, id, if on { 1.0 } else { 0.0 }, Pace::Fade).clamp(0.0, 1.0)
}

/// The size of something that gives way a little while it is pressed.
pub fn pressed_size(ui: &Ui, response: &Response) -> f32 {
    let pressed = if response.is_pointer_button_down_on() { 1.0 } else { 0.0 };
    1.0 - PRESSED_SMALLER * follow(ui.ctx(), response.id.with("pressed"), pressed, Pace::Quick)
}

/// How far a spring has come after this many seconds. It ends at 1.
pub fn settle(seconds: f32, pace: Pace) -> f32 {
    if !moves() {
        return 1.0;
    }
    let mut spring = Spring { value: 0.0, speed: 0.0, frame: 0 };
    spring.step(1.0, pace, seconds);
    if spring.is_still(1.0) { 1.0 } else { spring.value }
}

/// Draws the contents larger or smaller around a point.
pub fn scaled<R>(ui: &mut Ui, center: egui::Pos2, size: f32, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let transform = TSTransform::from_translation(center.to_vec2()) * TSTransform::from_scaling(size) * TSTransform::from_translation(-center.to_vec2());
    ui.with_visual_transform(transform, contents).inner
}

/// Moves what is drawn, in whole pixels, so that text and shapes stay together.
fn moved<R>(ui: &mut Ui, by: Vec2, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let pixels = ui.ctx().pixels_per_point();
    let by = (by * pixels).round() / pixels;
    ui.with_visual_transform(TSTransform::from_translation(by), contents).inner
}

#[derive(Clone, Copy)]
struct Seen {
    since: f64,
    frame: u64,
}

/// Seconds since this came on screen. It starts again when it was gone for a while.
fn seconds_shown(ui: &Ui, id: Id) -> f32 {
    let (frame, now) = (ui.ctx().cumulative_pass_nr(), ui.input(|input| input.time));
    let id = id.with("seen");
    let seen = ui.data(|data| data.get_temp::<Seen>(id)).filter(|seen| frame - seen.frame <= 1);
    let since = seen.map_or(now, |seen| seen.since);
    ui.data_mut(|data| data.insert_temp(id, Seen { since, frame }));
    (now - since) as f32
}

/// Lets something new fade in while it glides into place.
pub fn appear<R>(ui: &mut Ui, id: Id, from: Vec2, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let seconds = seconds_shown(ui, id);
    let come = settle(seconds, Pace::Trailing);
    if come != 1.0 {
        ui.ctx().request_repaint();
    }
    let opacity = if moves() { (seconds / FADE_IN).min(1.0) } else { 1.0 };
    moved(ui, from * (1.0 - come), |ui| {
        ui.multiply_opacity(opacity);
        // Moving gives every row the same id, and then only one of them could be clicked.
        ui.push_id(id, contents).inner
    })
}

/// A row of a list. It unfolds when it is new, and glides when the rows around it come and go.
/// `leaving` is for a row that is being removed: how far that is, from 0 to 1.
pub fn row(ui: &mut Ui, id: Id, index: usize, leaving: f32, contents: impl FnOnce(&mut Ui)) {
    // Measured inside the list, so that scrolling is not animated.
    let place = ui.cursor().top() - ui.min_rect().top();
    let glide = follow(ui.ctx(), id.with("place"), place, Pace::Trailing) - place;
    moved(ui, egui::vec2(LEAVE_DISTANCE * leaving * leaving, glide), |ui| {
        ui.multiply_opacity(1.0 - leaving);
        let from = egui::vec2(0.0, ROW_DISTANCE * (1 + index.min(MOST_ROW_STEPS)) as f32);
        appear(ui, id, from, contents);
    });
}

/// Whether the user lets Windows show animations.
pub fn moves() -> bool {
    static MOVES: OnceLock<bool> = OnceLock::new();
    *MOVES.get_or_init(|| {
        let mut on = windows::core::BOOL(1);
        let asked = unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
        };
        asked.is_err() || on.as_bool()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(steps: usize, seconds: f32, pace: Pace) -> f32 {
        let mut spring = Spring { value: 0.0, speed: 0.0, frame: 0 };
        for _ in 0..steps {
            spring.step(100.0, pace, seconds / steps as f32);
        }
        spring.value
    }

    #[test]
    fn springs_settle_without_a_visible_bounce() {
        for (pace, most) in [(Pace::Quick, 101.0), (Pace::Trailing, 101.0), (Pace::Fade, 100.01)] {
            assert!((after(1, 1.0, pace) - 100.0).abs() < 0.1);
            let highest = (1..100).map(|step| after(1, step as f32 / 100.0, pace)).fold(0.0, f32::max);
            assert!(highest < most, "went to {highest}");
        }
    }

    #[test]
    fn springs_move_the_same_at_every_frame_rate() {
        for pace in [Pace::Quick, Pace::Trailing, Pace::Fade] {
            let smooth = after(24, 0.1, pace);
            assert!((smooth - after(3, 0.1, pace)).abs() < 0.05);
            assert!((smooth - after(1, 0.1, pace)).abs() < 0.05);
        }
    }

    #[test]
    fn a_spring_keeps_its_speed_when_the_target_changes() {
        let mut spring = Spring { value: 0.0, speed: 0.0, frame: 0 };
        spring.step(100.0, Pace::Trailing, 0.08);
        let before = spring.value;
        spring.step(0.0, Pace::Trailing, 0.005);
        assert!(spring.value > before);
    }
}
