//! A drop that moves like water: a small drop leaves the big one, pulls a neck behind it until that
//! breaks, and the rest follows and melts into it. Both together always hold the same amount.
//! The phone's Water.java moves the same way.

use crate::motion::{self, Pace, Spring};
use eframe::egui::{Context, Id};

/// The rest stays where it is until this much of the water has gone ahead.
const HOLDS_UNTIL: f32 = 0.6;
/// Closer than this, in sizes of the drop, the two still count as one.
const TOGETHER: f32 = 0.5;
const MOST_STRETCH: f32 = 0.24;
const STILL: f32 = 0.005;

#[derive(Clone, Copy)]
struct Water {
    front: Spring,
    back: Spring,
    /// How much of the water is in the front drop, from 0 to 1.
    share: Spring,
    /// Longer than round while it is pulled. It wobbles once the drops are one again.
    stretch: Spring,
    target: f32,
    frame: u64,
}

/// Places along one line. Sizes are parts of the whole drop's size.
#[derive(Clone, Copy, Debug)]
pub struct Drops {
    pub front: f32,
    pub back: f32,
    pub front_size: f32,
    pub back_size: f32,
    pub stretch: f32,
}

impl Water {
    fn resting(at: f32) -> Self {
        Self { front: Spring::at(at), back: Spring::at(at), share: Spring::at(1.0), stretch: Spring::at(0.0), target: at, frame: 0 }
    }

    fn aim(&mut self, target: f32, size: f32) {
        let is_one = self.share.value > 0.98 && self.gap(size) < 0.1;
        if is_one && (target - self.target).abs() > STILL {
            self.back = self.front;
            self.share = Spring::at(0.0);
        }
        self.target = target;
    }

    fn step(&mut self, seconds: f32, size: f32) {
        self.front.step(self.target, Pace::Quick, seconds);
        self.share.step(1.0, Pace::Trailing, seconds);
        if self.share.value > HOLDS_UNTIL {
            self.back.step(self.target, Pace::Trailing, seconds);
        }
        self.stretch.step((self.gap(size) * 0.2).min(MOST_STRETCH), Pace::Wobble, seconds);
    }

    fn gap(&self, size: f32) -> f32 {
        (self.front.value - self.back.value).abs() / size
    }

    fn is_still(&self) -> bool {
        let there = |spring: &Spring| spring.is_still(self.target);
        there(&self.front) && there(&self.back) && self.share.is_still(1.0) && self.stretch.is_still(0.0)
    }

    fn drops(&self, size: f32) -> Drops {
        let share = self.share.value.clamp(0.0, 1.0);
        let (mut front_size, mut back_size) = (share.sqrt(), (1.0 - share).sqrt());
        // Drops that lie on each other look like one, so the bigger one shows all of the water.
        let together = (1.0 - self.gap(size) / TOGETHER).max(0.0);
        let bigger = if front_size > back_size { &mut front_size } else { &mut back_size };
        *bigger += (1.0 - *bigger) * together;
        let stretch = self.stretch.value.clamp(-MOST_STRETCH, MOST_STRETCH);
        Drops { front: self.front.value, back: self.back.value, front_size, back_size, stretch }
    }
}

/// Follows the target, and redraws only until everything is still.
pub fn flow(context: &Context, id: Id, target: f32, size: f32) -> Drops {
    let frame = context.cumulative_pass_nr();
    let known = context.data(|data| data.get_temp::<Water>(id)).filter(|water| frame - water.frame <= 1);
    let mut water = known.unwrap_or(Water::resting(target));
    water.aim(target, size);
    if !motion::moves() || water.is_still() {
        water = Water::resting(target);
    } else {
        water.step(motion::frame_seconds(context), size);
        context.request_repaint();
    }
    water.frame = frame;
    context.data_mut(|data| data.insert_temp(id, water));
    water.drops(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: f32 = 21.0;
    /// From one tab to the next.
    const DISTANCE: f32 = 56.0;

    fn after(milliseconds: u32) -> Drops {
        let mut water = Water::resting(0.0);
        water.aim(DISTANCE, SIZE);
        for _ in 0..milliseconds {
            water.step(0.001, SIZE);
        }
        water.drops(SIZE)
    }

    fn space_between(drops: Drops) -> f32 {
        (drops.front - drops.back).abs() - (drops.front_size + drops.back_size) * SIZE
    }

    #[test]
    fn nothing_jumps_when_it_starts() {
        let start = after(0);
        assert_eq!((start.back, start.back_size, start.stretch), (0.0, 1.0, 0.0));
        assert_eq!(start.front_size, 0.0);
    }

    #[test]
    fn it_becomes_two_drops_and_then_one_again() {
        assert!((0..400).any(|time| space_between(after(time)) > 4.0));
        let end = after(900);
        assert!((end.front - DISTANCE).abs() < 0.1 && end.front_size > 0.99 && end.back_size < 0.1);
    }

    #[test]
    fn no_water_is_lost() {
        for time in 0..400 {
            let drops = after(time);
            let water = drops.front_size.powi(2) + drops.back_size.powi(2);
            assert!(water > 0.99, "{water} after {time} ms");
            if (drops.front - drops.back).abs() > SIZE * TOGETHER {
                assert!(water < 1.01, "{water} after {time} ms");
            }
        }
    }

    #[test]
    fn it_wobbles_a_little_when_it_lands() {
        let lowest = (150..700).map(|time| after(time).stretch).fold(0.0, f32::min);
        assert!((-0.15..-0.005).contains(&lowest), "{lowest}");
    }

    #[test]
    fn another_target_halfway_does_not_make_it_jump() {
        let mut water = Water::resting(0.0);
        water.aim(DISTANCE, SIZE);
        for _ in 0..90 {
            water.step(0.001, SIZE);
        }
        let before = water.drops(SIZE);
        water.aim(DISTANCE * 3.0, SIZE);
        let next = water.drops(SIZE);
        assert_eq!((before.front, before.back, before.front_size), (next.front, next.back, next.front_size));
    }
}
