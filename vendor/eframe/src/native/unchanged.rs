//! SysDash patch: do not draw a frame that is already on the screen.
//!
//! Every pointer move runs the interface, and most of them change nothing. The interface still
//! runs, but tessellating and presenting the same picture again is skipped.
//! Remove this file once egui ships <https://github.com/emilk/egui/pull/8716>.

use crate::egui::{Event, epaint::ClippedShape};
use std::time::{Duration, Instant};

/// How long a picture may go without a real paint while the pointer keeps moving.
/// If the system ever loses one, the window heals by itself after this time.
pub const REFRESH: Duration = Duration::from_secs(1);

/// Skipped frames do not wait for the screen, so without this they would run without pause.
const FRAME: Duration = Duration::from_millis(16);

/// The picture that the window shows.
#[derive(Default)]
pub struct OnScreen {
    shapes: Vec<ClippedShape>,
    pixels_per_point: f32,
    size: [u32; 2],
    /// Paints of this same picture in a row, up to two. The first one can be lost while the
    /// window changes size or its surface is created again.
    paints: u8,
    painted_at: Option<Instant>,
    frame_at: Option<Instant>,
    /// Frames, counting this one, that exist only because the pointer moved.
    pointer: u8,
}

impl OnScreen {
    /// Call before the interface runs, with what the window received since the last frame.
    pub fn begin(&mut self, events: &[Event]) {
        let moved = |event: &Event| {
            matches!(
                event,
                Event::PointerMoved(_) | Event::MouseMoved(_) | Event::PointerGone
            )
        };
        self.pointer = if events.is_empty() {
            // egui asks for up to two more frames after a move.
            self.pointer.saturating_sub(1)
        } else if events.iter().all(moved) {
            3
        } else {
            0
        };
    }

    /// Whether the window already shows these shapes. Otherwise the caller has to paint them.
    pub fn skip(
        &mut self,
        shapes: &[ClippedShape],
        pixels_per_point: f32,
        size: [u32; 2],
        must_paint: bool,
        now: Instant,
    ) -> bool {
        // Anything else may be the system asking for the window again, so it always paints.
        if must_paint || self.pointer == 0 {
            self.paints = 0;
            return false;
        }
        let same = self.paints > 0
            && self.pixels_per_point == pixels_per_point
            && self.size == size
            && self.shapes == shapes;
        if !same {
            self.shapes.clear();
            self.shapes.extend_from_slice(shapes);
            self.pixels_per_point = pixels_per_point;
            self.size = size;
            self.paints = 0;
        }
        let recent = self
            .painted_at
            .is_some_and(|at| now.duration_since(at) < REFRESH);
        if !recent {
            self.paints = 0;
        }
        if self.paints == 2 {
            return true;
        }
        self.paints += 1;
        self.painted_at = Some(now);
        false
    }

    /// Call once per frame. Returns how long a skipped one still has to wait.
    pub fn rest(&mut self, skipped: bool, now: Instant) -> Duration {
        let wait = match self.frame_at {
            Some(last) if skipped => FRAME.saturating_sub(now.duration_since(last)),
            _ => Duration::ZERO,
        };
        self.frame_at = Some(now + wait);
        wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui::{Color32, Pos2, Rect, Shape, Vec2};

    const SIZE: [u32; 2] = [1100, 820];

    fn picture(x: f32) -> Vec<ClippedShape> {
        let rect = Rect::from_min_size(Pos2::new(x, 0.0), Vec2::splat(10.0));
        let shape = Shape::rect_filled(rect, 2.0, Color32::WHITE);
        vec![ClippedShape::new(rect, shape)]
    }

    fn pointer() -> Vec<Event> {
        vec![Event::PointerMoved(Pos2::ZERO)]
    }

    /// A window that has shown `picture(0.)` twice while the pointer moved.
    fn settled(now: Instant) -> OnScreen {
        let mut screen = OnScreen::default();
        for _ in 0..2 {
            screen.begin(&pointer());
            assert!(!screen.skip(&picture(0.0), 1.0, SIZE, false, now));
        }
        screen
    }

    #[test]
    fn a_pointer_that_changes_nothing_is_not_painted() {
        let now = Instant::now();
        let mut screen = settled(now);
        screen.begin(&pointer());
        assert!(screen.skip(&picture(0.0), 1.0, SIZE, false, now));
        // The two frames that egui adds after the move are not painted either.
        for _ in 0..2 {
            screen.begin(&[]);
            assert!(screen.skip(&picture(0.0), 1.0, SIZE, false, now));
        }
        // The next one has another reason, for example a window that was uncovered.
        screen.begin(&[]);
        assert!(!screen.skip(&picture(0.0), 1.0, SIZE, false, now));
    }

    #[test]
    fn every_visible_change_is_painted_twice() {
        let now = Instant::now();
        for (x, scale, size) in [(5.0, 1.0, SIZE), (0.0, 1.5, SIZE), (0.0, 1.0, [900, 700])] {
            let mut screen = settled(now);
            for painted in [true, true, false] {
                screen.begin(&pointer());
                assert_eq!(!screen.skip(&picture(x), scale, size, false, now), painted);
            }
        }
    }

    #[test]
    fn other_events_textures_and_time_force_a_paint() {
        let now = Instant::now();
        let mut screen = settled(now);
        screen.begin(&[Event::PointerMoved(Pos2::ZERO), Event::WindowFocused(true)]);
        assert!(!screen.skip(&picture(0.0), 1.0, SIZE, false, now));

        let mut screen = settled(now);
        screen.begin(&pointer());
        assert!(!screen.skip(&picture(0.0), 1.0, SIZE, true, now));

        let mut screen = settled(now);
        for painted in [true, true, false] {
            screen.begin(&pointer());
            let skip = screen.skip(&picture(0.0), 1.0, SIZE, false, now + REFRESH);
            assert_eq!(!skip, painted);
        }
    }

    #[test]
    fn skipped_frames_keep_the_pace_of_the_screen() {
        let now = Instant::now();
        let ms = Duration::from_millis;
        let mut screen = OnScreen::default();
        assert_eq!(screen.rest(true, now), Duration::ZERO);
        assert_eq!(screen.rest(true, now + ms(6)), ms(10));
        // A painted frame already waited for the screen.
        assert_eq!(screen.rest(false, now + ms(20)), Duration::ZERO);
        assert_eq!(screen.rest(true, now + ms(60)), Duration::ZERO);
    }
}
