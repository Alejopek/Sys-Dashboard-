//! Springs, and the icons that travel between the folders, the grid and the hero.
use crate::app::settings;
use eframe::egui::{Pos2, Rect, TextureId, Vec2};
use std::{collections::BTreeMap, f32::consts::TAU};

/// How a spring moves: seconds of one oscillation, damping (1 never overshoots) and the
/// distance that nobody can see, where it rests.
#[derive(Clone, Copy)]
pub(super) struct Feel(pub f32, pub f32, pub f32);

const FLIGHT: Feel = Feel(0.44, 0.8, 0.15);
const INK: Feel = Feel(0.26, 0.99, 0.006);
pub(super) const OPEN: Feel = Feel(0.42, 0.92, 0.002);

/// Damped springs that always start from what is on screen, with its velocity.
#[derive(Clone, Copy)]
pub(super) struct Spring<const N: usize> {
    pub at: [f32; N],
    speed: [f32; N],
}

impl<const N: usize> Default for Spring<N> {
    fn default() -> Self {
        Self::rest([0.; N])
    }
}

impl<const N: usize> Spring<N> {
    pub fn rest(at: [f32; N]) -> Self {
        Self { at, speed: [0.; N] }
    }

    /// Returns whether it is still moving.
    pub fn advance(&mut self, to: [f32; N], dt: f32, Feel(period, damping, grain): Feel) -> bool {
        if settings::current().reduce {
            // What was painted before the jump still needs one more frame.
            let moved = self.at != to;
            *self = Self::rest(to);
            return moved;
        }
        let free = TAU / period * damping;
        let turn = TAU / period * (1. - damping * damping).sqrt();
        let (sin, cos) = (turn * dt).sin_cos();
        let decay = (-free * dt).exp();
        let mut moving = false;
        for ((at, speed), to) in self.at.iter_mut().zip(&mut self.speed).zip(to) {
            let offset = *at - to;
            let b = (*speed + free * offset) / turn;
            let left = decay * (offset * cos + b * sin);
            *speed = decay * turn * (b * cos - offset * sin) - free * left;
            *at = to + left;
            if left.abs() < grain && speed.abs() < grain * 20. {
                (*at, *speed) = (to, 0.);
            } else {
                moving = true;
            }
        }
        moving
    }
}

/// Where an icon belongs right now.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    pub app: usize,
    pub center: Pos2,
    pub size: f32,
    /// Its place in the grid. Icons on a folder have no cell and no label.
    pub cell: Option<Rect>,
    pub hover: f32,
    pub pressed: bool,
    /// Opacity near the edge of the window.
    pub fade: f32,
}

pub(super) struct Sprite {
    place: Spring<3>,
    /// Opacity of the icon and of its label.
    ink: Spring<2>,
    wait: f32,
    pub born: f64,
    pub texture: Option<(TextureId, f64)>,
    pub spot: Option<Spot>,
    /// Opacity from the edge of the window, kept while it flies.
    pub fade: f32,
    /// It left the hero and has not landed yet, so nothing covers or cuts it.
    pub aloft: bool,
}

impl Sprite {
    pub fn center(&self) -> Pos2 {
        Pos2::new(self.place.at[0], self.place.at[1])
    }
    pub fn size(&self) -> f32 {
        self.place.at[2].max(0.)
    }
    /// Distance to its spot.
    pub fn away(&self) -> f32 {
        self.spot
            .map_or(0., |spot| spot.center.distance(self.center()))
    }
    pub fn ink(&self) -> [f32; 2] {
        self.ink.at.map(|a| a.clamp(0., 1.))
    }
}

/// Where a new icon comes from.
pub(super) struct Entry {
    pub center: Pos2,
    pub size: f32,
    pub wait: f32,
}

/// Every icon on screen by its position in the library.
#[derive(Default)]
pub(super) struct Flock(pub BTreeMap<usize, Sprite>);

impl Flock {
    pub fn shift(&mut self, by: Vec2) {
        for sprite in self.0.values_mut() {
            sprite.place.at[0] += by.x;
            sprite.place.at[1] += by.y;
        }
    }

    /// Follow the wheel, except for the icon that sits in the hero.
    pub fn scroll(&mut self, by: f32, still: Option<usize>) {
        for (app, sprite) in &mut self.0 {
            if still != Some(*app) {
                sprite.place.at[1] += by;
            }
        }
    }

    /// Send every icon to its spot. `enter` is `None` for icons that just scrolled into view,
    /// and `leave` tells where an icon without a spot vanishes.
    pub fn fly(
        &mut self,
        spots: &[Spot],
        now: f64,
        dt: f32,
        enter: impl Fn(usize, &Spot) -> Option<Entry>,
        leave: impl Fn(usize, Pos2) -> Option<(Pos2, f32)>,
    ) -> bool {
        for sprite in self.0.values_mut() {
            sprite.spot = None;
        }
        for (i, spot) in spots.iter().enumerate() {
            let sprite = self.0.entry(spot.app).or_insert_with(|| {
                let entry = enter(i, spot);
                let ink = if entry.is_some() { 0. } else { 1. };
                let from = entry.unwrap_or(Entry {
                    center: spot.center,
                    size: spot.size,
                    wait: 0.,
                });
                Sprite {
                    place: Spring::rest([from.center.x, from.center.y, from.size]),
                    ink: Spring::rest([ink, ink * f32::from(spot.cell.is_some())]),
                    wait: from.wait,
                    born: now,
                    texture: None,
                    spot: None,
                    fade: spot.fade,
                    aloft: false,
                }
            });
            sprite.spot = Some(*spot);
            // An icon that was hidden beyond the edge shows up on the way, not in one frame.
            sprite.fade = if sprite.away() > 4. && !settings::current().reduce {
                spot.fade.min(sprite.fade + dt / 0.15)
            } else {
                spot.fade
            };
        }
        let mut moving = false;
        self.0.retain(|app, sprite| {
            if sprite.wait > 0. && !settings::current().reduce {
                sprite.wait -= dt;
                moving = true;
                return sprite.spot.is_some();
            }
            let (center, size, ink) = match sprite.spot {
                Some(spot) => (spot.center, spot.size, [1., f32::from(spot.cell.is_some())]),
                None => {
                    let (center, size) = leave(*app, sprite.center())
                        .unwrap_or((sprite.center(), sprite.size() * 0.9));
                    (center, size, [0., 0.])
                }
            };
            let going = sprite.place.advance([center.x, center.y, size], dt, FLIGHT);
            let fading = sprite.ink.advance(ink, dt, INK);
            moving |= going || fading;
            sprite.spot.is_some() || fading
        });
        moving
    }

    /// Land every icon at once, for example while the window changes its size.
    pub fn land(&mut self) {
        for sprite in self.0.values_mut() {
            if let Some(spot) = sprite.spot {
                sprite.place = Spring::rest([spot.center.x, spot.center.y, spot.size]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_reverse_from_where_they_are_and_rest() {
        let mut spring = Spring::<1>::default();
        for _ in 0..6 {
            assert!(spring.advance([1.], 1. / 60., OPEN));
        }
        let middle = spring.at[0];
        assert!(middle > 0.1 && middle < 0.9, "{middle}");
        // The momentum carries it a little further before it returns.
        assert!(spring.advance([0.], 1. / 60., OPEN));
        assert!((spring.at[0] - middle).abs() < 0.1);
        let frames = (0..120)
            .take_while(|_| spring.advance([0.], 1. / 60., OPEN))
            .count();
        assert!(frames < 60, "{frames}");
        assert_eq!(spring.at, [0.]);
        assert!(!spring.advance([0.], 0.5, OPEN));
    }

    #[test]
    fn icons_keep_their_position_when_the_destination_changes() {
        let spot = |x: f32| Spot {
            app: 3,
            center: Pos2::new(x, 0.),
            size: 40.,
            cell: None,
            hover: 0.,
            pressed: false,
            fade: 1.,
        };
        let mut flock = Flock::default();
        let fly = |flock: &mut Flock, spots: &[Spot]| {
            flock.fly(
                spots,
                0.,
                1. / 60.,
                |_, _| None,
                |_, _| Some((Pos2::ZERO, 4.)),
            )
        };
        fly(&mut flock, &[spot(0.)]);
        for _ in 0..8 {
            fly(&mut flock, &[spot(100.)]);
        }
        let half = flock.0[&3].center().x;
        assert!(half > 5. && half < 100., "{half}");
        fly(&mut flock, &[spot(0.)]);
        assert!((flock.0[&3].center().x - half).abs() < 15.);
        // Without a spot it fades and leaves.
        while fly(&mut flock, &[]) {}
        assert!(flock.0.is_empty());
    }
}
