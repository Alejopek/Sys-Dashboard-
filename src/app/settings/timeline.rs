//! Real sample times keep chart spacing accurate when the refresh rate changes.
use std::{cell::RefCell, collections::VecDeque, time::Instant};

thread_local! {
    static TIMES:RefCell<VecDeque<Instant>>=RefCell::default();
}
pub fn record_times(times: &VecDeque<Instant>) {
    TIMES.with_borrow_mut(|t| t.clone_from(times));
}
pub fn time_fraction(i: usize, n: usize, interval: u64) -> f32 {
    TIMES.with_borrow(|t| {
        if interval == 1 && n <= t.len() && n > 1 {
            let first = t[t.len() - n];
            let duration = (*t.back().unwrap() - first).as_secs_f32();
            if duration > 0. {
                return (t[t.len() - n + i] - first).as_secs_f32() / duration;
            }
        }
        i as f32 / (n - 1).max(1) as f32
    })
}
pub fn span(n: usize, interval: u64) -> u64 {
    let fallback = n.saturating_sub(1) as u64 * interval;
    if interval != 1 || n < 2 {
        return fallback;
    }
    TIMES.with_borrow(|t| {
        if n <= t.len() {
            t.back()
                .unwrap()
                .duration_since(t[t.len() - n])
                .as_secs_f32()
                .round() as u64
        } else {
            fallback
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn live_graph_span_includes_changes_of_rate() {
        let now = Instant::now();
        record_times(
            &[
                now,
                now + Duration::from_secs(3),
                now + Duration::from_millis(3500),
                now + Duration::from_secs(4),
            ]
            .into(),
        );
        assert_eq!(span(4, 1), 4);
        assert_eq!(time_fraction(1, 4, 1), 0.75);
        assert_eq!(span(3, 1), 1);
        assert_eq!(span(4, 60), 180);
    }
}
