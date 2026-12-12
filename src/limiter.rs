//! Algorithme de limitation, indépendant du matériel.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(1);

/// Limiteur d'un bouton.
///
/// Deux règles se combinent :
/// - jamais plus de `limit` clics sur une seconde glissante : c'est la garantie ;
/// - un espacement moyen de `1/limit`, avec un clic d'avance toléré. Sans lui,
///   les clics en trop seraient tous bloqués d'un coup en fin de seconde.
#[derive(Debug, Default)]
pub struct ButtonLimiter {
    limit: Option<u32>,
    /// Instant théorique du prochain clic à cadence parfaite.
    next: Option<Instant>,
    received: VecDeque<Instant>,
    sent: VecDeque<Instant>,
}

impl ButtonLimiter {
    /// `None` laisse passer tous les clics.
    pub fn set_limit(&mut self, limit: Option<u32>) {
        let limit = limit.map(|l| l.max(1));
        if self.limit != limit {
            self.limit = limit;
            self.next = None;
        }
    }

    /// Enregistre un appui et indique s'il doit être transmis.
    pub fn press(&mut self, now: Instant) -> bool {
        prune(&mut self.received, now);
        prune(&mut self.sent, now);
        self.received.push_back(now);

        if let Some(limit) = self.limit {
            let interval = WINDOW / limit;
            let next = self.next.map_or(now, |n| n.max(now));
            if self.sent.len() >= limit as usize || next - now > interval {
                return false;
            }
            self.next = Some(next + interval);
        }
        self.sent.push_back(now);
        true
    }

    /// Clics (reçus, transmis) pendant la dernière seconde.
    pub fn rates(&self, now: Instant) -> (usize, usize) {
        let count = |q: &VecDeque<Instant>| q.iter().filter(|t| is_recent(**t, now)).count();
        (count(&self.received), count(&self.sent))
    }
}

fn is_recent(t: Instant, now: Instant) -> bool {
    now.saturating_duration_since(t) < WINDOW
}

fn prune(queue: &mut VecDeque<Instant>, now: Instant) {
    while queue.front().is_some_and(|t| !is_recent(*t, now)) {
        queue.pop_front();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Simule des clics réguliers et renvoie les instants transmis (en ms).
    fn simulate(limit: u32, cps: u64, seconds: u64) -> Vec<u64> {
        let start = Instant::now();
        let mut limiter = ButtonLimiter::default();
        limiter.set_limit(Some(limit));
        (0..cps * seconds)
            .map(|i| i * 1000 / cps)
            .filter(|ms| limiter.press(start + Duration::from_millis(*ms)))
            .collect()
    }

    #[test]
    fn never_exceeds_limit_on_any_sliding_second() {
        for limit in 1..=30 {
            for cps in [5, 12, 17, 33, 100] {
                let sent = simulate(limit, cps, 10);
                for (i, t) in sent.iter().enumerate() {
                    let n = sent[i..].iter().take_while(|u| **u < t + 1000).count();
                    assert!(n <= limit as usize, "limite {limit}, {cps} CPS : {n}");
                }
            }
        }
    }

    #[test]
    fn average_stays_close_to_limit() {
        for (limit, cps) in [(10, 15), (10, 11), (12, 20), (7, 100)] {
            let sent = simulate(limit, cps, 10).len() as f64 / 10.0;
            assert!(
                sent >= f64::from(limit) * 0.9,
                "limite {limit}, {cps} CPS : {sent}"
            );
        }
    }

    #[test]
    fn slower_clicks_all_pass() {
        assert_eq!(simulate(10, 8, 10).len(), 80);
        assert_eq!(simulate(10, 10, 10).len(), 100);
    }

    #[test]
    fn double_click_passes() {
        let now = Instant::now();
        let mut l = ButtonLimiter::default();
        l.set_limit(Some(5));
        assert!(l.press(now));
        assert!(l.press(now + Duration::from_millis(50)));
        assert!(!l.press(now + Duration::from_millis(100)));
        assert_eq!(l.rates(now + Duration::from_millis(100)), (3, 2));
    }

    #[test]
    fn no_limit_passes_everything() {
        let now = Instant::now();
        let mut l = ButtonLimiter::default();
        assert!((0..500).all(|_| l.press(now)));
    }
}
