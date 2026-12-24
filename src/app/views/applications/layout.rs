//! Where the folders, their icons and the grid go. Everything is relative to the content.
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

pub(super) const GAP: f32 = 10.;
/// Space above the first row and below the last one.
pub(super) const PAD: f32 = 12.;
const CARD: f32 = 142.;

/// Folders in rows. Those with more icons are wider, so the shelf never looks like a table.
pub(super) fn shelf(counts: &[usize], area: Vec2) -> Vec<Rect> {
    let n = counts.len();
    let most = (((area.x + GAP) / (180. + GAP)) as usize).max(1);
    let least = ((area.x / 430.).ceil() as usize).min(most);
    let fit = (((area.y + GAP) / (170. + GAP)) as usize).max(1);
    let rows = n.div_ceil(n.div_ceil(fit).clamp(least, most)).max(1);
    let height = ((area.y + GAP) / rows as f32 - GAP).clamp(CARD, 220.);
    let mut rects = Vec::with_capacity(n);
    for row in 0..rows {
        let members = &counts[n * row / rows..n * (row + 1) / rows];
        let weight = |count: usize| (count as f32).sqrt().clamp(1.4, 5.);
        let total: f32 = members.iter().map(|c| weight(*c)).sum();
        let free = area.x - GAP * (members.len() as f32 - 1.);
        // Three icons fit even on the narrowest one.
        let average = free / members.len() as f32;
        let base = (average * 0.62).max(182.).min(average);
        let mut x = 0.;
        for count in members {
            let width = base + (free - base * members.len() as f32) * weight(*count) / total;
            rects.push(Rect::from_min_size(
                pos2(x, row as f32 * (height + GAP)),
                vec2(width, height),
            ));
            x += width + GAP;
        }
    }
    rects
}

/// Centers and sizes of the icons on a folder: large ones, and small ones that share the last
/// place when they do not fit. The second value is the tray under the small ones.
pub(super) fn cluster(card: Rect, count: usize) -> (Vec<(Pos2, f32)>, Option<Rect>) {
    let size = 44. + (card.height() - CARD).max(0.) * 0.14;
    let step = size + 11.;
    let columns = (((card.width() - 28. + 11.) / step) as usize).max(1);
    let rows = (((card.height() - 14. - 58. + 11.) / step) as usize).max(1);
    let place = |i: usize| {
        card.min
            + vec2(14., 15.)
            + vec2((i % columns) as f32, (i / columns) as f32) * step
            + Vec2::splat(size / 2.)
    };
    let slots = columns * rows;
    if count <= slots {
        return ((0..count).map(|i| (place(i), size)).collect(), None);
    }
    let mut spots: Vec<_> = (0..slots - 1).map(|i| (place(i), size)).collect();
    let tray = Rect::from_center_size(place(slots - 1), Vec2::splat(size + 4.));
    let small = size * 0.4;
    for i in 0..(count - spots.len()).min(4) {
        let side = vec2((i % 2) as f32 - 0.5, (i / 2) as f32 - 0.5);
        spots.push((tray.center() + side * (small + 4.), small));
    }
    (spots, Some(tray))
}

/// The grid of a folder.
#[derive(Clone, Copy)]
pub(super) struct Grid {
    pub columns: usize,
    pub cell: Vec2,
    pub icon: f32,
}

impl Grid {
    pub fn new(width: f32) -> Self {
        let wide = width > 1100.;
        let inner = width - 2. * PAD;
        let columns = ((inner / if wide { 122. } else { 98. }) as usize).max(1);
        Self {
            columns,
            cell: vec2(inner / columns as f32, if wide { 126. } else { 116. }),
            icon: if wide { 58. } else { 52. },
        }
    }

    pub fn height(&self, count: usize) -> f32 {
        count.div_ceil(self.columns) as f32 * self.cell.y + 2. * PAD
    }

    pub fn rect(&self, i: usize) -> Rect {
        let at = vec2((i % self.columns) as f32, (i / self.columns) as f32);
        Rect::from_min_size(pos2(PAD, PAD) + at * self.cell, self.cell)
    }

    /// The part to draw, with a hidden row at each side so the arrow keys can reach it.
    pub fn visible(&self, top: f32, bottom: f32, count: usize) -> std::ops::Range<usize> {
        let row = |y: f32| ((y - PAD) / self.cell.y).floor().max(0.) as usize;
        let first = row(top).saturating_sub(1) * self.columns;
        first.min(count)..((row(bottom) + 2) * self.columns).min(count)
    }
}

/// Widths in proportion to `weights` that fill `width`, never below `least`.
pub(super) fn spans(weights: &[f32], width: f32, least: f32) -> Vec<f32> {
    let n = weights.len();
    let least = least.min(width / n.max(1) as f32);
    let mut small = vec![false; n];
    loop {
        let floor = small.iter().filter(|s| **s).count() as f32 * least;
        let total: f32 = (0..n).filter(|i| !small[*i]).map(|i| weights[i]).sum();
        let span = |i: usize| {
            if small[i] || total <= 0. {
                least
            } else {
                (width - floor) * weights[i] / total
            }
        };
        // Raising one to the minimum takes width from the rest, which may then need it too.
        match (0..n).find(|i| !small[*i] && total > 0. && span(*i) < least) {
            Some(i) => small[i] = true,
            None if total <= 0. => return vec![width / n.max(1) as f32; n],
            None => return (0..n).map(span).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_fill_every_row_without_overlaps() {
        let counts = [14, 22, 7, 12, 9, 3, 2, 21, 18, 300, 1];
        for n in 1..=counts.len() {
            for area in [vec2(622., 260.), vec2(822., 490.), vec2(1640., 740.)] {
                let rects = shelf(&counts[..n], area);
                assert_eq!(rects.len(), n);
                for (i, r) in rects.iter().enumerate() {
                    assert!(r.left() >= 0. && r.right() <= area.x + 0.1);
                    assert!(r.width() >= 100. && r.height() >= CARD);
                    assert!(rects[..i].iter().all(|other| !other.intersects(*r)));
                    let end = rects.get(i + 1).is_none_or(|next| next.left() == 0.);
                    assert!(!end || (r.right() - area.x).abs() < 0.1);
                    let (spots, tray) = cluster(*r, counts[i]);
                    assert!(spots.len() <= counts[i] && !spots.is_empty());
                    assert_eq!(tray.is_some(), spots.last().unwrap().1 < 40.);
                    for (at, size) in spots {
                        assert!(r.contains_rect(Rect::from_center_size(at, Vec2::splat(size))));
                    }
                }
            }
        }
    }

    #[test]
    fn the_grid_only_draws_what_is_near_the_window() {
        let grid = Grid::new(622.);
        assert_eq!(grid.columns, 6);
        assert_eq!(grid.visible(0., 260., 300), 0..24);
        let range = grid.visible(2000., 2260., 300);
        assert!(range.len() <= 36 && grid.rect(range.start).bottom() < 2000.);
        assert!(grid.rect(range.end - 1).top() > 2260.);
        assert_eq!(grid.visible(0., 260., 0), 0..0);
        assert!(grid.rect(299).bottom() + PAD <= grid.height(300) + 0.1);
        assert!(Grid::new(1640.).columns > 10);
    }

    #[test]
    fn proportions_keep_a_minimum_and_the_total() {
        let widths = spans(&[1000., 1., 30., 0.], 400., 24.);
        assert!((widths.iter().sum::<f32>() - 400.).abs() < 0.01);
        assert!(widths.iter().all(|w| *w >= 24.));
        assert!(widths[0] > 300. && widths[1] == 24.);
        assert_eq!(spans(&[0., 0.], 100., 10.), [50., 50.]);
        assert_eq!(spans(&[1.; 10], 100., 24.), [10.; 10]);
        assert!(spans(&[], 100., 10.).is_empty());
    }
}
