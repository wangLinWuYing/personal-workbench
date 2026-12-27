use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Trend {
    pub(super) points: VecDeque<(u64, Option<f64>, Option<u64>)>,
    high_since: Option<u64>,
}
impl Trend {
    pub(super) fn sample(
        &mut self,
        at: u64,
        cpu: Option<f64>,
        bytes: Option<u64>,
        threshold: u64,
    ) -> bool {
        if let Some(&(last, ..)) = self.points.back() {
            if at < last {
                self.points.clear();
            }
            if last == at {
                self.points.pop_back();
            }
            if at < last || at - last > 20 {
                self.high_since = None;
            }
        }
        while self
            .points
            .front()
            .is_some_and(|p| at.saturating_sub(p.0) >= 3600)
        {
            self.points.pop_front();
        }
        self.points.push_back((at, cpu, bytes));
        if bytes.is_some_and(|n| n >= threshold) {
            at.saturating_sub(*self.high_since.get_or_insert(at)) >= 60
        } else {
            self.high_since = None;
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rolling_hour_and_sustained_pressure() {
        let mut t = Trend::default();
        for at in 0..=3900 {
            assert_eq!(t.sample(at, Some(15.), Some(500), 500), at >= 60);
        }
        assert_eq!(t.points.len(), 3600);
        assert_eq!(t.points.front().unwrap().0, 301);
        assert!(!t.sample(3901, None, None, 500));
        assert!(!t.sample(3902, None, Some(600), 500));
        assert!(!t.sample(4050, None, Some(600), 500));
        assert!(!t.sample(1, None, Some(600), 500));
        assert_eq!(t.points.len(), 1);
    }
}
