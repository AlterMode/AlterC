// SPDX-License-Identifier: AGPL-3.0-or-later
//! The AlterC mark drawn as a live dial.
//!
//! Master grid 64 × 64, centre (32, 32): open ring r = 21 stroke 4.2 with
//! `stroke-dasharray="98 35"` rotated -60°, hub r = 4, needle from the centre
//! toward (43.5, 20.5) (length 16.25, stroke 4.2, round caps).
//!
//! Sizes:
//! - 20–32 px (dock 24, recording 28): optical variant, 24-unit viewBox scaled,
//!   ring stroke 2, hub r 2.5, needle stroke 2.
//! - 48 px (puck): master × 48/64 plus the 18-tick scale.
//! - 64 px (About): master 1:1.
//!
//! Angles are measured clockwise from the top (0° = up). The dial is never
//! mirrored in RTL.

use crate::motion;
use crate::palette::{Palette, alpha};
use freya::prelude::*;

pub const GRID: f32 = 64.0;
pub const CENTER: f32 = 32.0;
pub const RING_RADIUS: f32 = 21.0;
pub const RING_STROKE: f32 = 4.2;
pub const RING_DASH: &str = "98 35";
pub const RING_ROTATE_DEG: f32 = -60.0;
pub const HUB_RADIUS: f32 = 4.0;
pub const NEEDLE_LENGTH: f32 = 16.25;
pub const NEEDLE_STROKE: f32 = 4.2;

/// Optical variant constants (24-unit viewBox).
pub const OPTICAL_SIZE: f32 = 24.0;
pub const OPTICAL_RING_STROKE: f32 = 2.0;
pub const OPTICAL_HUB_RADIUS: f32 = 2.5;
pub const OPTICAL_NEEDLE_STROKE: f32 = 2.0;

/// The 18-tick step scale (puck only).
pub const TICK_COUNT: usize = 18;
pub const TICK_STEP_DEG: f32 = 20.0;
pub const TICK_RADIUS: f32 = 20.5;
pub const TICK_WIDTH: f32 = 1.5;
pub const TICK_HEIGHT: f32 = 2.0;
/// Unfilled tick: bone @ 20%.
pub const TICK_OFF_ALPHA: u8 = 51;

// --- Angles (clockwise from top) ---------------------------------------------

/// Orbit origin and tick 0.
pub const ANGLE_TOP: f32 = 0.0;
/// Rest / Keys / completed task.
pub const ANGLE_REST: f32 = 45.0;
/// Recording centre; VU swings ±50° around it.
pub const ANGLE_RECORDING: f32 = 90.0;
/// Failed task.
pub const ANGLE_ERROR: f32 = 135.0;
/// Reserved Voice mode.
pub const ANGLE_VOICE: f32 = 120.0;
/// Reserved Recipe mode.
pub const ANGLE_RECIPE: f32 = 195.0;
/// Reserved Agents mode.
pub const ANGLE_AGENTS: f32 = 270.0;

/// Visible ring opacity for a failed task.
pub const FAILED_RING_ALPHA: f32 = 0.4;

/// Needle angle for a completed planner step count `k` (clamped to 0..=18).
/// `k = 0` is the top; `k = 18` completes the circle.
pub fn step_angle(step: usize) -> f32 {
    TICK_STEP_DEG * step.min(TICK_COUNT) as f32
}

/// Fill state of the 18 tick marks for a completed step count `k`.
pub fn tick_filled(index: usize, completed: usize) -> bool {
    index < completed.min(TICK_COUNT)
}

/// Centre of tick `index` in a square mark box of `size` px (puck: 48).
/// Tick 0 is at the top, each next tick is 20° clockwise.
pub fn tick_center(index: usize, size: f32) -> (f32, f32) {
    let scale = size / 48.0;
    let radius = TICK_RADIUS * scale;
    let angle = motion::to_radians(TICK_STEP_DEG * (index % TICK_COUNT) as f32);
    let c = size / 2.0;
    (c + radius * angle.sin(), c - radius * angle.cos())
}

/// Angle of a tick in degrees (0° = up).
pub fn tick_angle(index: usize) -> f32 {
    TICK_STEP_DEG * (index % TICK_COUNT) as f32
}

// --- Geometry ----------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkGeometry {
    /// Rendered square box in logical px.
    pub size: f32,
    /// Use the optical 24-unit ring SVG.
    pub optical: bool,
    pub ring_radius: f32,
    pub ring_stroke: f32,
    pub hub_radius: f32,
    pub needle_length: f32,
    pub needle_stroke: f32,
}

impl MarkGeometry {
    /// Geometry for a rendered size. 20–32 px use the optical variant, 48 px
    /// the puck scaling and 64 px the master grid 1:1.
    pub fn for_size(size: f32) -> Self {
        if size <= 32.0 {
            let s = size / OPTICAL_SIZE;
            Self {
                size,
                optical: true,
                ring_radius: RING_RADIUS * OPTICAL_SIZE / GRID * s,
                ring_stroke: OPTICAL_RING_STROKE * s,
                hub_radius: OPTICAL_HUB_RADIUS * s,
                needle_length: NEEDLE_LENGTH * OPTICAL_SIZE / GRID * s,
                needle_stroke: OPTICAL_NEEDLE_STROKE * s,
            }
        } else {
            let s = size / GRID;
            Self {
                size,
                optical: false,
                ring_radius: RING_RADIUS * s,
                ring_stroke: RING_STROKE * s,
                hub_radius: HUB_RADIUS * s,
                needle_length: NEEDLE_LENGTH * s,
                needle_stroke: NEEDLE_STROKE * s,
            }
        }
    }
}

// --- Ring SVG sources --------------------------------------------------------

/// Master open ring, 64-unit viewBox, `currentColor`.
const RING_OPEN_MASTER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="none"><circle cx="32" cy="32" r="21" stroke="currentColor" stroke-width="4.2" stroke-dasharray="98 35" transform="rotate(-60 32 32)"/></svg>"##;
/// Master full ring (success gap fill), 64-unit viewBox.
const RING_FULL_MASTER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="none"><circle cx="32" cy="32" r="21" stroke="currentColor" stroke-width="4.2"/></svg>"##;
/// Optical open ring, 24-unit viewBox (r 7.875, stroke 2, dash scaled).
const RING_OPEN_OPTICAL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="7.875" stroke="currentColor" stroke-width="2" stroke-dasharray="36.75 13.125" transform="rotate(-60 12 12)"/></svg>"##;
/// Optical full ring, 24-unit viewBox.
const RING_FULL_OPTICAL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="7.875" stroke="currentColor" stroke-width="2"/></svg>"##;

/// Everything the mark needs to draw one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkView {
    /// Rendered box in logical px (24, 28, 48, 64).
    pub size: f32,
    /// Needle angle, clockwise degrees from top.
    pub angle: f32,
    /// Ring opacity (1.0 normally, 0.4 for failed tasks).
    pub ring_alpha: f32,
    /// 0..1 gap fill in signal colour (completion).
    pub success: f32,
    /// Uniform scale pulse (1.0 normally, up to 1.06 on completion).
    pub pulse: f32,
    /// `Some(k)` draws the 18-tick scale with the first `k` ticks filled.
    /// Only the 48 px puck passes `Some`.
    pub ticks: Option<usize>,
}

impl MarkView {
    pub fn static_at(size: f32, angle: f32) -> Self {
        Self {
            size,
            angle,
            ring_alpha: 1.0,
            success: 0.0,
            pulse: 1.0,
            ticks: None,
        }
    }
}

/// Build the mark as a Freya element.
pub fn mark(view: MarkView, p: Palette) -> Rect {
    let geo = MarkGeometry::for_size(view.size);
    let s = geo.size;
    let c = s / 2.0;
    let mut root = rect()
        .width(Size::px(s))
        .height(Size::px(s))
        .scale(view.pulse.clamp(0.5, 1.2));

    // 18-tick scale sits outside the ring, under the needle.
    if let Some(completed) = view.ticks {
        let scale = s / 48.0;
        let tw = TICK_WIDTH * scale;
        let th = TICK_HEIGHT * scale;
        for i in 0..TICK_COUNT {
            let (tx, ty) = tick_center(i, s);
            let color = if tick_filled(i, completed) {
                alpha(p.host_signal, 255)
            } else {
                alpha(p.bone, TICK_OFF_ALPHA)
            };
            root = root.child(
                rect()
                    .position(
                        Position::new_absolute()
                            .left(tx - tw / 2.0)
                            .top(ty - th / 2.0),
                    )
                    .width(Size::px(tw))
                    .height(Size::px(th))
                    .corner_radius(th / 2.0)
                    .rotate(tick_angle(i))
                    .background(color),
            );
        }
    }

    // Open ring.
    let (open_svg, full_svg) = if geo.optical {
        (RING_OPEN_OPTICAL, RING_FULL_OPTICAL)
    } else {
        (RING_OPEN_MASTER, RING_FULL_MASTER)
    };
    // Open ring. During the completion snap it cross-fades out while the full
    // signal ring fades in, so at success = 1 only the full signal ring is drawn.
    let success = view.success.clamp(0.0, 1.0);
    if success < 0.999 {
        let open_a = view.ring_alpha.clamp(0.0, 1.0) * (1.0 - success);
        let ring_color = alpha(p.bone, (open_a * 255.0).round() as u8);
        root = root.child(
            SvgViewer::new(open_svg)
                .key("alterc-ring-open")
                .width(Size::px(s))
                .height(Size::px(s))
                .color(ring_color)
                .show_loader(false),
        );
    }
    if success > 0.001 {
        let a = (success * 255.0).round() as u8;
        root = root.child(
            SvgViewer::new(full_svg)
                .key("alterc-ring-success")
                .width(Size::px(s))
                .height(Size::px(s))
                .color(alpha(p.host_signal, a))
                .show_loader(false),
        );
    }

    // Needle: a round-capped bar centred at `needle_length / 2` from the hub.
    // Height includes one cap radius at each end, matching the SVG line.
    let rad = motion::to_radians(view.angle);
    let mid_dist = geo.needle_length / 2.0;
    let nx = c + mid_dist * rad.sin();
    let ny = c - mid_dist * rad.cos();
    let nw = geo.needle_stroke;
    let nh = geo.needle_length + geo.needle_stroke;
    root = root.child(
        rect()
            .position(
                Position::new_absolute()
                    .left(nx - nw / 2.0)
                    .top(ny - nh / 2.0),
            )
            .width(Size::px(nw))
            .height(Size::px(nh))
            .corner_radius(nw / 2.0)
            .rotate(view.angle)
            .background(alpha(p.host_signal, 255)),
    );

    // Hub.
    let hr = geo.hub_radius;
    root = root.child(
        rect()
            .position(Position::new_absolute().left(c - hr).top(c - hr))
            .width(Size::px(hr * 2.0))
            .height(Size::px(hr * 2.0))
            .corner_radius(hr)
            .background(alpha(p.bone, 255)),
    );

    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_geometry_matches_the_brand_mark() {
        let master = MarkGeometry::for_size(64.0);
        assert!(!master.optical);
        assert_eq!(master.ring_radius, 21.0);
        assert_eq!(master.ring_stroke, 4.2);
        assert_eq!(master.hub_radius, 4.0);
        assert_eq!(master.needle_length, 16.25);
        assert_eq!(master.needle_stroke, 4.2);
        // Grid constants: needle tip at (43.5, 20.5) from (32, 32).
        let dx = 43.5 - CENTER;
        let dy = 20.5 - CENTER;
        assert!(((dx * dx + dy * dy).sqrt() - 16.25).abs() < 0.02);
        assert_eq!(RING_DASH, "98 35");
        assert_eq!(RING_ROTATE_DEG, -60.0);
    }

    #[test]
    fn puck_and_optical_sizes_match_the_brief() {
        let puck = MarkGeometry::for_size(48.0);
        assert!(!puck.optical);
        assert!((puck.ring_radius - 15.75).abs() < 1e-4);
        assert!((puck.ring_stroke - 3.15).abs() < 1e-4);
        assert!((puck.hub_radius - 3.0).abs() < 1e-4);
        assert!((puck.needle_length - 12.1875).abs() < 1e-3);
        assert!((puck.needle_stroke - 3.15).abs() < 1e-4);

        let optical = MarkGeometry::for_size(24.0);
        assert!(optical.optical);
        assert_eq!(optical.ring_stroke, 2.0);
        assert_eq!(optical.hub_radius, 2.5);
        assert_eq!(optical.needle_stroke, 2.0);
        assert!((optical.needle_length - 6.09375).abs() < 1e-4);

        // Recording uses the 24-unit optical variant scaled to 28 px.
        let rec = MarkGeometry::for_size(28.0);
        assert!(rec.optical);
        assert!((rec.ring_stroke - 2.0 * 28.0 / 24.0).abs() < 1e-4);
        assert!((rec.hub_radius - 2.5 * 28.0 / 24.0).abs() < 1e-4);
        assert!((rec.needle_stroke - 2.0 * 28.0 / 24.0).abs() < 1e-4);
    }

    #[test]
    fn angles_are_clockwise_from_top() {
        assert_eq!(ANGLE_TOP, 0.0);
        assert_eq!(ANGLE_REST, 45.0);
        assert_eq!(ANGLE_RECORDING, 90.0);
        assert_eq!(ANGLE_ERROR, 135.0);
        assert_eq!(ANGLE_VOICE, 120.0);
        assert_eq!(ANGLE_RECIPE, 195.0);
        assert_eq!(ANGLE_AGENTS, 270.0);
        // 0° is up and clockwise is positive: 45° puts the tip north-east.
        let rad = motion::to_radians(ANGLE_REST);
        assert!((rad.sin() - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3);
        assert!((rad.cos() - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3);
    }

    #[test]
    fn eighteen_ticks_step_twenty_degrees_and_clamp() {
        assert_eq!(TICK_COUNT, 18);
        assert_eq!(step_angle(0), 0.0);
        assert_eq!(step_angle(1), 20.0);
        assert_eq!(step_angle(9), 180.0);
        assert_eq!(step_angle(18), 360.0);
        assert_eq!(step_angle(19), 360.0);
        assert_eq!(step_angle(usize::MAX), 360.0);
        assert_eq!(tick_angle(18), 0.0);
        assert_eq!(tick_filled(0, 0), false);
        assert_eq!(tick_filled(0, 1), true);
        assert_eq!(tick_filled(17, 18), true);
        assert_eq!(tick_filled(17, 19), true);
        assert_eq!(tick_filled(17, 17), false);

        // Tick 0 sits at the top; ticks step 20° clockwise, so tick 3 is 60°.
        let (x0, y0) = tick_center(0, 48.0);
        assert!((x0 - 24.0).abs() < 1e-4);
        assert!((y0 - (24.0 - 20.5)).abs() < 1e-4);
        let (x3, y3) = tick_center(3, 48.0);
        let a = 60.0_f32.to_radians();
        assert!((x3 - (24.0 + 20.5 * a.sin())).abs() < 1e-3);
        assert!((y3 - (24.0 - 20.5 * a.cos())).abs() < 1e-3);
        // A horizontal step (90°) is 4.5 ticks in; tick 4 is just above it.
        assert!(tick_center(4, 48.0).1 < 24.0);
        assert!(tick_center(5, 48.0).1 > 24.0);
        // No two ticks share a centre, and all stay inside the 48 px tile.
        for i in 0..TICK_COUNT {
            let (xi, yi) = tick_center(i, 48.0);
            assert!(xi > 0.0 && xi < 48.0 && yi > 0.0 && yi < 48.0);
            for j in i + 1..TICK_COUNT {
                let (xj, yj) = tick_center(j, 48.0);
                assert!((xi - xj).abs() + (yi - yj).abs() > 0.1);
            }
        }
        assert_eq!(tick_center(0, 48.0), tick_center(18, 48.0));
    }
}
