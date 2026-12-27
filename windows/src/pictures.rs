//! Hands decoded pictures to the window, one per screen refresh.

use eframe::egui::ColorImage;
use std::collections::VecDeque;
use std::sync::Mutex;

/// Pictures arrive over Wi-Fi in bursts. Holding up to this many evens them out for at most 50 ms of delay.
const MAX_WAITING: usize = 3;

#[derive(Default)]
pub struct PictureQueue(Mutex<State>);

#[derive(Default)]
struct State {
    waiting: VecDeque<ColorImage>,
    counts: Counts,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub decoded: u32,
    pub shown: u32,
    pub dropped: u32,
}

impl PictureQueue {
    pub fn push(&self, picture: ColorImage) {
        let mut state = self.0.lock().unwrap();
        if state.waiting.len() == MAX_WAITING {
            state.waiting.pop_front();
            state.counts.dropped += 1;
        }
        state.waiting.push_back(picture);
        state.counts.decoded += 1;
    }

    /// Returns the next picture and whether more are waiting.
    pub fn next(&self) -> Option<(ColorImage, bool)> {
        let mut state = self.0.lock().unwrap();
        let picture = state.waiting.pop_front()?;
        state.counts.shown += 1;
        Some((picture, !state.waiting.is_empty()))
    }

    pub fn clear(&self) {
        self.0.lock().unwrap().waiting.clear();
    }

    pub fn take_counts(&self) -> Counts {
        std::mem::take(&mut self.0.lock().unwrap().counts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;

    fn picture(shade: u8) -> ColorImage {
        ColorImage::new([1, 1], Color32::from_gray(shade))
    }

    #[test]
    fn pictures_come_out_in_order() {
        let queue = PictureQueue::default();
        queue.push(picture(1));
        queue.push(picture(2));
        let (first, more) = queue.next().unwrap();
        assert_eq!((first.pixels[0], more), (Color32::from_gray(1), true));
        let (second, more) = queue.next().unwrap();
        assert_eq!((second.pixels[0], more), (Color32::from_gray(2), false));
        assert!(queue.next().is_none());
    }

    #[test]
    fn the_oldest_picture_is_dropped_when_full() {
        let queue = PictureQueue::default();
        (0..4).for_each(|shade| queue.push(picture(shade)));
        assert_eq!(queue.next().unwrap().0.pixels[0], Color32::from_gray(1));
        assert_eq!(queue.take_counts(), Counts { decoded: 4, shown: 1, dropped: 1 });
    }
}
