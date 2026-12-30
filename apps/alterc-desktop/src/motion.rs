// SPDX-License-Identifier: AGPL-3.0-or-later
//! Motion tokens for the AlterC host.
//!
//! Every number here is the one written in `docs/design/TOKENS.md`. The module
//! is pure math so the timing, easing, spring and reduced-motion rules can be
//! unit tested without a window. The single frame ticker lives in `main.rs`
//! and only runs while something is actually animating.

use std::f32::consts::PI;

// --- Durations (ms) ----------------------------------------------------------

/// Initial dock content fade/scale, reduced-motion flight fade, peek/menu fade.
pub const D_MICRO_MS: u64 = 120;
/// Needle move to a planner step; also the wait before a finished report opens.
pub const D_STATE_MS: u64 = 160;
/// Composer width transition once, multiline height growth/collapse.
pub const D_LINE_MS: u64 = 180;
/// Dock content gathers into the mark before flight.
pub const D_COLLAPSE_MS: u64 = 180;
/// Mark flight to the puck corner.
pub const D_FLIGHT_MS: u64 = 320;
/// Report/live panel opening bloom, and closing duration.
pub const D_BLOOM_MS: u64 = 260;
/// Closing duration for report/live/peek panels.
pub const D_CLOSE_MS: u64 = 120;
/// Successful completion: gap fill, pulse and needle snap (all at once).
pub const D_SNAP_MS: u64 = 240;
/// Stopped: needle back to 45°.
pub const D_STOP_MS: u64 = 200;
/// Failed: needle to 135°.
pub const D_FAIL_MS: u64 = 240;
/// Peek closes this long after the pointer leaves.
pub const PEEK_CLOSE_MS: u64 = 200;
/// Hover dwell before the peek opens.
pub const PEEK_HOVER_MS: u64 = 120;
/// Press-and-hold before the peek opens.
pub const PEEK_HOLD_MS: u64 = 250;
/// Wait after the end animation before the report card opens.
pub const REPORT_WAIT_MS: u64 = 160;
/// Peel open time for the peek.
pub const PEEK_OPEN_MS: u64 = 160;
/// Single placeholder rotation timer. Instant swap, no fade.
pub const PROMPT_ROTATE_MS: u64 = 4200;

// --- Loops and sampling ------------------------------------------------------

/// Working puck with no steps yet: one linear turn per 2.4 s.
pub const ORBIT_PUCK_MS: u64 = 2400;
/// Transcribing: one linear turn per 1.4 s.
pub const ORBIT_TRANSCRIBE_MS: u64 = 1400;
/// VU helper emits `LV <level>` on stderr roughly every 33 ms.
pub const VU_INTERVAL_MS: u64 = 33;
/// VU smoothing window: 60 ms moving average.
pub const VU_WINDOW_MS: u64 = 60;
/// How many VU samples the five bars show.
pub const VU_BARS: usize = 5;

// --- Spring and overshoot ----------------------------------------------------

pub const FLIGHT_STIFFNESS: f32 = 320.0;
pub const FLIGHT_DAMPING: f32 = 26.0;
pub const FLIGHT_MASS: f32 = 1.0;
/// Overshoot on the flight path is clamped to this many pixels.
pub const FLIGHT_MAX_OVERSHOOT_PX: f64 = 4.0;
/// Needle snap overshoot on completion (inside the requested 6–8%).
pub const NEEDLE_OVERSHOOT: f32 = 0.07;
/// Mark pulse peak on completion.
pub const PULSE_PEAK: f32 = 1.06;

/// Clamp progress to `0..=1`.
pub fn progress(elapsed_ms: u64, duration_ms: u64) -> f32 {
    if duration_ms == 0 {
        return 1.0;
    }
    (elapsed_ms as f32 / duration_ms as f32).clamp(0.0, 1.0)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn lerp_f64(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Standard easing `cubic-bezier(0.2, 0.8, 0.2, 1)`.
pub fn ease_standard(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    cubic_bezier(t, 0.2, 0.8, 0.2, 1.0).clamp(0.0, 1.0)
}

/// Evaluate y of a cubic bezier for x = `x` using bisection on the parameter.
fn cubic_bezier(x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let bez = |a: f32, b: f32, u: f32| {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * a + 3.0 * inv * u * u * b + u * u * u
    };
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..18 {
        let mid = (lo + hi) * 0.5;
        if bez(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let u = (lo + hi) * 0.5;
    bez(y1, y2, u)
}

/// Standard ease between two values.
pub fn tween(from: f32, to: f32, elapsed_ms: u64, duration_ms: u64) -> f32 {
    lerp(from, to, ease_standard(progress(elapsed_ms, duration_ms)))
}

/// Linear angle orbit starting at `base` and advancing clockwise.
pub fn orbit(base: f32, elapsed_ms: u64, period_ms: u64) -> f32 {
    let period = period_ms.max(1) as f32;
    base + 360.0 * ((elapsed_ms as f32) % period) / period
}

/// Shortest-path tween between two angles, clockwise positive. Keeps the
/// needle from spinning the long way around when a step tick is just behind it.
pub fn tween_angle(from: f32, to: f32, elapsed_ms: u64, duration_ms: u64) -> f32 {
    let mut delta = (to - from).rem_euclid(360.0);
    if delta > 180.0 {
        delta -= 360.0;
    }
    from + delta * ease_standard(progress(elapsed_ms, duration_ms))
}

/// Angle covered by the completion snap: ease to `1 + overshoot` by 70%, then
/// settle back to exactly 1.0 by the end. Peak overshoot equals `overshoot`.
pub fn ease_overshoot(t: f32, overshoot: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.7 {
        ease_standard(t / 0.7) * (1.0 + overshoot)
    } else {
        lerp(1.0 + overshoot, 1.0, ease_standard((t - 0.7) / 0.3))
    }
}

/// Completion snap to an absolute angle with `NEEDLE_OVERSHOOT` (7%).
pub fn snap_angle(from: f32, to: f32, elapsed_ms: u64, duration_ms: u64) -> f32 {
    let mut delta = (to - from).rem_euclid(360.0);
    if delta > 180.0 {
        delta -= 360.0;
    }
    from + delta * ease_overshoot(progress(elapsed_ms, duration_ms), NEEDLE_OVERSHOOT)
}

/// Success mark pulse: 1.0 → 1.06 → 1.0 over the 240 ms snap.
pub fn success_pulse(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let amount = if t < 0.5 {
        ease_standard(t / 0.5)
    } else {
        ease_standard((1.0 - t) / 0.5)
    };
    lerp(1.0, PULSE_PEAK, amount)
}

/// Normalised underdamped spring step response for the flight spring
/// (`k = 320`, `c = 26`, `m = 1`).
///
/// The raw step response is still ~2.3% past the target at 320 ms, so it is
/// normalised to land exactly on the target at `t = 1`. The result starts at
/// 0, rises fast, overshoots slightly and ends at 1.
pub fn spring_step(t: f32) -> f32 {
    spring_step_f64(t.clamp(0.0, 1.0) as f64) as f32
}

fn spring_step_f64(t: f64) -> f64 {
    let k = FLIGHT_STIFFNESS as f64;
    let c = FLIGHT_DAMPING as f64;
    let m = FLIGHT_MASS as f64;
    let w0 = (k / m).sqrt();
    let zeta = c / (2.0 * (k * m).sqrt());
    let wd = w0 * (1.0 - zeta * zeta).max(0.0).sqrt();
    let elapsed = t * (D_FLIGHT_MS as f64 / 1000.0);
    let raw = |secs: f64| -> f64 {
        1.0 - (-zeta * w0 * secs).exp() * ((wd * secs).cos() + (zeta * w0 / wd) * (wd * secs).sin())
    };
    // Normalise so step(1) is exactly 1.
    raw(elapsed) + (1.0 - raw(D_FLIGHT_MS as f64 / 1000.0)) * t
}

/// Flight position at `elapsed_ms`. With Reduce Motion the mark is already at
/// the destination (the caller fades it in instead of moving it). The per-axis
/// overshoot is clamped so it never exceeds `FLIGHT_MAX_OVERSHOOT_PX`.
pub fn spring_flight(
    from: (f64, f64),
    to: (f64, f64),
    elapsed_ms: u64,
    reduced_motion: bool,
) -> (f64, f64) {
    if reduced_motion {
        return to;
    }
    let t = progress(elapsed_ms, D_FLIGHT_MS) as f64;
    let s = spring_step_f64(t);
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist < 0.001 {
        return to;
    }
    // Clamp overshoot along the path while keeping the shape of the spring.
    let mut effective = s;
    if s > 1.0 {
        let max_frac = FLIGHT_MAX_OVERSHOOT_PX / dist;
        effective = 1.0 + (s - 1.0).min(max_frac);
    }
    (from.0 + dx * effective, from.1 + dy * effective)
}

/// Recording needle angle: centre 90°, ±50° for level 0..1.
pub fn vu_angle(level: f32) -> f32 {
    90.0 + (level.clamp(0.0, 1.0) * 2.0 - 1.0) * 50.0
}

/// Five-bar meter height for one smoothed level.
pub fn bar_height(level: f32) -> f32 {
    4.0 + 14.0 * level.clamp(0.0, 1.0)
}

/// Mean of the most recent `VU_WINDOW_MS` samples (the 60 ms moving average).
pub fn average_level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let take = samples.len().min(3); // 3 samples at 30 Hz ≈ 60 ms window
    let sum: f32 = samples[samples.len() - take..].iter().sum();
    (sum / take as f32).clamp(0.0, 1.0)
}

/// Bootstrap 5-bar heights from recent smoothed samples, oldest first.
/// Missing samples sit at 0 so a fresh meter is honest and flat.
pub fn bar_heights(samples: &[f32]) -> [f32; VU_BARS] {
    let mut out = [4.0; VU_BARS];
    let start = samples.len().saturating_sub(VU_BARS);
    let count = samples.len() - start;
    let offset = VU_BARS - count;
    for (slot, sample) in out[offset..].iter_mut().zip(samples[start..].iter()) {
        *slot = bar_height(*sample);
    }
    out
}

/// `deg` expressed as radians for trig helpers.
pub fn to_radians(deg: f32) -> f32 {
    deg * PI / 180.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_tokens_match_the_brief() {
        assert_eq!(D_MICRO_MS, 120);
        assert_eq!(D_STATE_MS, 160);
        assert_eq!(D_LINE_MS, 180);
        assert_eq!(D_COLLAPSE_MS, 180);
        assert_eq!(D_FLIGHT_MS, 320);
        assert_eq!(D_BLOOM_MS, 260);
        assert_eq!(D_SNAP_MS, 240);
        assert_eq!(PEEK_CLOSE_MS, 200);
        assert_eq!(PEEK_HOVER_MS, 120);
        assert_eq!(PEEK_HOLD_MS, 250);
        assert_eq!(PROMPT_ROTATE_MS, 4200);
        assert_eq!(ORBIT_PUCK_MS, 2400);
        assert_eq!(ORBIT_TRANSCRIBE_MS, 1400);
        assert_eq!(VU_INTERVAL_MS, 33);
        assert_eq!(VU_WINDOW_MS, 60);
        assert_eq!(VU_BARS, 5);
        assert_eq!(FLIGHT_STIFFNESS, 320.0);
        assert_eq!(FLIGHT_DAMPING, 26.0);
        assert_eq!(FLIGHT_MASS, 1.0);
        assert_eq!(FLIGHT_MAX_OVERSHOOT_PX, 4.0);
    }

    #[test]
    fn standard_easing_endpoints_and_midpoint() {
        assert!((ease_standard(0.0) - 0.0).abs() < 1e-4);
        assert!((ease_standard(1.0) - 1.0).abs() < 1e-4);
        // Symmetric curve around its midpoint y.
        let mid = ease_standard(0.5);
        assert!(mid > 0.6 && mid <= 1.0, "mid = {mid}");
        let mut last = 0.0;
        for i in 0..=20 {
            let v = ease_standard(i as f32 / 20.0);
            assert!(v >= last - 1e-5, "not monotonic at {i}: {v} < {last}");
            last = v;
        }
        assert_eq!(tween(10.0, 20.0, 0, D_STATE_MS), 10.0);
        assert!((tween(10.0, 20.0, D_STATE_MS, D_STATE_MS) - 20.0).abs() < 1e-4);
    }

    #[test]
    fn orbit_is_linear_and_wraps() {
        assert_eq!(orbit(0.0, 0, ORBIT_PUCK_MS), 0.0);
        assert!((orbit(0.0, 600, ORBIT_PUCK_MS) - 90.0).abs() < 1e-3);
        assert!((orbit(0.0, 1200, ORBIT_PUCK_MS) - 180.0).abs() < 1e-3);
        assert!((orbit(0.0, 2400, ORBIT_PUCK_MS) - 0.0).abs() < 1e-3);
        assert!((orbit(45.0, 700, ORBIT_TRANSCRIBE_MS) - 225.0).abs() < 1e-3);
    }

    #[test]
    fn needle_moves_use_shortest_path() {
        // Tick 1 → tick 2 moves forward 20° clockwise.
        assert!((tween_angle(20.0, 40.0, D_STATE_MS, D_STATE_MS) - 40.0).abs() < 1e-3);
        // Tick 17 (340°) → tick 18 (360° ≡ 0°) continues forward.
        let a = tween_angle(340.0, 0.0, D_STATE_MS / 2, D_STATE_MS);
        assert!(a > 340.0 && a < 360.0, "a = {a}");
        // Complete at 360° is the same as 0°.
        let b = tween_angle(340.0, 360.0, D_STATE_MS, D_STATE_MS);
        assert!((b - 360.0).abs() < 1e-3);
    }

    #[test]
    fn snap_overshoot_stays_within_six_to_eight_percent() {
        let mut peak = 0.0f32;
        for i in 0..=100 {
            let v = ease_overshoot(i as f32 / 100.0, NEEDLE_OVERSHOOT);
            peak = peak.max(v - 1.0);
        }
        assert!(
            (0.06..=0.08).contains(&peak),
            "peak overshoot {peak} outside 6–8%"
        );
        assert!((ease_overshoot(0.0, NEEDLE_OVERSHOOT) - 0.0).abs() < 1e-5);
        assert!((ease_overshoot(1.0, NEEDLE_OVERSHOOT) - 1.0).abs() < 1e-4);
        // Snapping from 90° to 45° lands exactly on 45°.
        assert!((snap_angle(90.0, 45.0, D_SNAP_MS, D_SNAP_MS) - 45.0).abs() < 1e-3);
    }

    #[test]
    fn pulse_peaks_at_six_percent() {
        assert!((success_pulse(0.0) - 1.0).abs() < 1e-5);
        assert!((success_pulse(0.5) - 1.06).abs() < 1e-5);
        assert!((success_pulse(1.0) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn spring_flight_lands_and_clamps_overshoot() {
        let from = (0.0, 0.0);
        let to = (600.0, 400.0);
        assert_eq!(spring_flight(from, to, 0, false), from);
        let end = spring_flight(from, to, D_FLIGHT_MS, false);
        assert!((end.0 - to.0).abs() < 0.001 && (end.1 - to.1).abs() < 0.001);
        let mut max_x = 0.0f64;
        let mut max_y = 0.0f64;
        for ms in 0..=D_FLIGHT_MS {
            let p = spring_flight(from, to, ms, false);
            max_x = max_x.max(p.0 - to.0);
            max_y = max_y.max(p.1 - to.1);
        }
        assert!(max_x <= 4.0001, "x overshoot {max_x}");
        assert!(max_y <= 4.0001, "y overshoot {max_y}");
        // It does overshoot at least a little: the spring is not critically damped.
        assert!(max_x > 0.5, "expected a visible settle, got {max_x}");
        // Reduce Motion lands instantly at the destination.
        assert_eq!(spring_flight(from, to, 0, true), to);
        assert_eq!(spring_flight(from, to, 120, true), to);
    }

    #[test]
    fn vu_and_bars_are_bounded_and_smooth() {
        assert_eq!(vu_angle(0.0), 40.0);
        assert_eq!(vu_angle(0.5), 90.0);
        assert_eq!(vu_angle(1.0), 140.0);
        assert_eq!(vu_angle(-3.0), 40.0);
        assert_eq!(vu_angle(9.0), 140.0);
        assert_eq!(bar_height(0.0), 4.0);
        assert_eq!(bar_height(0.5), 11.0);
        assert_eq!(bar_height(1.0), 18.0);
        assert_eq!(bar_heights(&[]), [4.0; 5]);
        let samples = [0.2, 0.4, 0.6, 0.8, 1.0];
        assert!((average_level(&samples) - 0.8).abs() < 1e-5);
        assert_eq!(bar_heights(&[0.0, 0.5, 1.0]), [4.0, 4.0, 4.0, 11.0, 18.0]);
    }
}
