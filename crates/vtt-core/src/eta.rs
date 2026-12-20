//! Remaining-time estimates for the pipeline stages.
//!
//! Before a stage has made measurable progress its time is guessed from the video's
//! duration (rough costs per second of video, scaled by how fast this machine did the
//! previous stages); then it's extrapolated from the measured throughput (elapsed time
//! / fraction done), blending from the guess to the measure as progress grows.

use std::time::Instant;

/// Rough seconds of work per second of video for page detection (one decoding pass of
/// a 1080p video) on a recent laptop.
pub const PAGES_PER_VIDEO_SECOND: f64 = 0.04;
/// Rough seconds of OCR per tab page.
pub const OCR_PER_PAGE: f64 = 0.15;
/// Rough seconds of OCR whatever the number of pages (templates, vote).
pub const OCR_BASE: f64 = 0.5;
/// Rough seconds for Typst (PDF + SVG previews).
pub const PDF_SECONDS: f64 = 1.0;

/// Remaining seconds of a stage `elapsed` seconds in, `fraction` done, with an
/// optional prior guess of its total duration. `None` when there's nothing to go on.
pub fn remaining(elapsed: f64, fraction: f64, prior: Option<f64>) -> Option<f64> {
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction >= 1.0 {
        return Some(0.0);
    }
    // the first instants say little about the throughput
    let measured = if fraction >= 0.01 && elapsed >= 0.5 {
        Some(elapsed * (1.0 - fraction) / fraction)
    } else {
        None
    };
    let guessed = prior.map(|p| (p - elapsed).max(0.0));
    match (measured, guessed) {
        (Some(m), Some(g)) => {
            // trust the measure fully from 20 % on
            let w = (fraction / 0.2).min(1.0);
            Some(w * m + (1.0 - w) * g)
        }
        (m, g) => m.or(g),
    }
}

/// Times one stage and estimates what's left of it.
#[derive(Debug, Clone)]
pub struct StageEta {
    start: Instant,
    prior: Option<f64>,
}

impl StageEta {
    /// Starts timing now; `prior`: guessed total duration of the stage, in seconds.
    pub fn start(prior: Option<f64>) -> Self {
        Self {
            start: Instant::now(),
            prior: prior.filter(|p| p.is_finite() && *p > 0.0),
        }
    }

    pub fn elapsed(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// Remaining seconds at `fraction` done, rounded to 0.1 s.
    pub fn at(&self, fraction: f64) -> Option<f64> {
        remaining(self.elapsed(), fraction, self.prior).map(|s| (s * 10.0).round() / 10.0)
    }

    /// How long this stage took compared to its prior (> 1: slower machine), if it had
    /// one and took long enough to tell.
    pub fn speed_factor(&self) -> Option<f64> {
        let (elapsed, prior) = (self.elapsed(), self.prior?);
        if elapsed >= 1.0 {
            Some((elapsed / prior).clamp(0.25, 8.0))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::remaining;

    #[test]
    fn estimates() {
        assert_eq!(remaining(0.0, 0.0, None), None);
        assert_eq!(remaining(5.0, 1.0, None), Some(0.0));
        // no prior: measured throughput only
        assert_eq!(remaining(2.0, 0.5, None), Some(2.0));
        assert_eq!(remaining(0.1, 0.5, None), None);
        // prior only, at the start
        assert_eq!(remaining(0.0, 0.0, Some(10.0)), Some(10.0));
        assert_eq!(remaining(4.0, 0.0, Some(10.0)), Some(6.0));
        // past 20 %: measured
        assert_eq!(remaining(3.0, 0.5, Some(100.0)), Some(3.0));
        // in between: a blend
        let r = remaining(1.0, 0.1, Some(20.0)).unwrap();
        assert!(r > 9.0 && r < 18.0, "{r}");
    }
}
