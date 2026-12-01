// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Desktop window resize bounds and 3:1 portrait aspect-ratio enforcement.
//!
//! Ensures the main desktop window never shrinks below the supported minimum logical dimensions
//! (`340x480`) and never stretches taller than a `3:1` portrait ratio (`height <= width * 3`),
//! while guarding against synchronous re-entrancy and OS rounding resize loops.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{PhysicalSize, Size, WebviewWindow, WindowEvent};
use tracing::warn;

/// Minimum logical desktop window width in DIPs (synchronized with `tauri.conf.json`).
pub(crate) const MIN_LOGICAL_WIDTH: u32 = 340;
/// Minimum logical desktop window height in DIPs (synchronized with `tauri.conf.json`).
pub(crate) const MIN_LOGICAL_HEIGHT: u32 = 480;
/// Maximum allowed portrait height-to-width ratio (`height <= width * 3`).
pub(crate) const MAX_PORTRAIT_ASPECT_RATIO: u32 = 3;

/// Minimum spacing between immediate `set_size` clamp calls during live drag.
const LIVE_CLAMP_INTERVAL: Duration = Duration::from_millis(16);
/// Trailing re-check delay when rapid resize events arrive inside `LIVE_CLAMP_INTERVAL`.
const TRAILING_CLAMP_DELAY: Duration = Duration::from_millis(24);
/// Suppression window for repeated identical `(incoming, target)` pairs to break OS resize loops.
const LOOP_SUPPRESSION_WINDOW: Duration = Duration::from_millis(150);
/// Pixel tolerance used only when detecting repeated OS DPI rounding bounce-backs.
const OS_ROUNDING_TOLERANCE_PX: u32 = 2;

/// Physical window dimensions in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WindowSize {
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl WindowSize {
    /// Creates a new physical window size.
    pub(crate) const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    const fn is_zero(self) -> bool {
        self.width == 0 || self.height == 0
    }

    const fn is_within_tolerance(self, other: Self, tolerance_px: u32) -> bool {
        self.width.abs_diff(other.width) <= tolerance_px
            && self.height.abs_diff(other.height) <= tolerance_px
    }
}

impl From<PhysicalSize<u32>> for WindowSize {
    fn from(size: PhysicalSize<u32>) -> Self {
        Self {
            width: size.width,
            height: size.height,
        }
    }
}

impl From<WindowSize> for PhysicalSize<u32> {
    fn from(size: WindowSize) -> Self {
        Self::new(size.width, size.height)
    }
}

/// Scales a logical pixel bound by the monitor's DPI `scale_factor`.
pub(crate) fn scale_logical_px(logical_px: u32, scale_factor: f64) -> u32 {
    let safe_scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor.clamp(0.5, 16.0)
    } else {
        1.0
    };
    round_positive_f64_to_u32(f64::from(logical_px) * safe_scale)
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "value is finite and clamped into [1.0, u32::MAX] before converting to u32"
)]
fn round_positive_f64_to_u32(value: f64) -> u32 {
    value.round().clamp(1.0, f64::from(u32::MAX)) as u32
}

/// Clamps `incoming` physical pixels against the scaled `340x480` minimum bounds and the `3:1`
/// maximum portrait ratio (`height <= width * 3`).
pub(crate) fn clamp_window_size(incoming: WindowSize, scale_factor: f64) -> WindowSize {
    let min_width = scale_logical_px(MIN_LOGICAL_WIDTH, scale_factor);
    let min_height = scale_logical_px(MIN_LOGICAL_HEIGHT, scale_factor);
    clamp_window_size_with_bounds(incoming, min_width, min_height, MAX_PORTRAIT_ASPECT_RATIO)
}

/// Clamps `incoming` against explicit physical minimum bounds and a maximum `height / width` ratio.
///
/// If clamping height to `width * max_portrait_ratio` would violate `min_height`, width is
/// widened just enough to satisfy both constraints simultaneously.
pub(crate) fn clamp_window_size_with_bounds(
    incoming: WindowSize,
    min_width: u32,
    min_height: u32,
    max_portrait_ratio: u32,
) -> WindowSize {
    let ratio = max_portrait_ratio.max(1);
    let mut width = incoming.width.max(min_width.max(1));
    let mut height = incoming.height.max(min_height.max(1));

    let max_height = width.saturating_mul(ratio);
    if height > max_height {
        if max_height >= min_height {
            height = max_height;
        } else {
            height = min_height;
            width = width.max(min_height.div_ceil(ratio));
        }
    }

    WindowSize::new(width, height)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GuardDecision {
    ApplyNow,
    ScheduleTrailing,
    Skip,
}

#[derive(Debug, Default)]
struct ResizeGuard {
    applying: bool,
    trailing_scheduled: bool,
    last_applied: Option<(WindowSize, WindowSize, Instant)>,
    same_target_hits: u8,
}

impl ResizeGuard {
    fn decide(&mut self, incoming: WindowSize, target: WindowSize, now: Instant) -> GuardDecision {
        if incoming == target || self.applying {
            return GuardDecision::Skip;
        }

        if let Some((prev_in, prev_target, prev_at)) = self.last_applied {
            let elapsed = now.saturating_duration_since(prev_at);

            // OS rejected our resize or bounced back the exact same out-of-bounds dimensions.
            if prev_in == incoming && prev_target == target && elapsed < LOOP_SUPPRESSION_WINDOW {
                return GuardDecision::Skip;
            }

            // OS applied a 1-2px DPI rounding jitter around our clamped target repeatedly.
            if prev_target == target
                && elapsed < LOOP_SUPPRESSION_WINDOW
                && incoming.is_within_tolerance(target, OS_ROUNDING_TOLERANCE_PX)
                && self.same_target_hits >= 2
            {
                return GuardDecision::Skip;
            }

            // Inside the per-frame debounce budget: coalesce into a single trailing check.
            if elapsed < LIVE_CLAMP_INTERVAL {
                if self.trailing_scheduled {
                    return GuardDecision::Skip;
                }
                self.trailing_scheduled = true;
                return GuardDecision::ScheduleTrailing;
            }

            if prev_target == target && elapsed < LOOP_SUPPRESSION_WINDOW {
                self.same_target_hits = self.same_target_hits.saturating_add(1);
            } else {
                self.same_target_hits = 1;
            }
        } else {
            self.same_target_hits = 1;
        }

        self.applying = true;
        self.last_applied = Some((incoming, target, now));
        GuardDecision::ApplyNow
    }

    fn finish_applying(&mut self) {
        self.applying = false;
    }

    fn clear_trailing(&mut self) {
        self.trailing_scheduled = false;
    }
}

/// RAII drop guard that guarantees `ResizeGuard::applying` is cleared even on early return/unwind,
/// without holding the mutex across `WebviewWindow::set_size` (which can re-enter synchronously).
struct ApplyingGuard {
    state: Arc<Mutex<ResizeGuard>>,
}

impl Drop for ApplyingGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.finish_applying();
        }
    }
}

/// Attaches the desktop resize guard to `window` to enforce minimum bounds and the `3:1` portrait
/// ratio clamp in real time without jitter or infinite resize loops.
pub(crate) fn attach_resize_guard(window: &WebviewWindow) {
    let state = Arc::new(Mutex::new(ResizeGuard::default()));
    let win = window.clone();

    window.on_window_event(move |event| {
        if let WindowEvent::Resized(size) = event {
            enforce_resize(&win, &state, WindowSize::from(*size));
        }
    });
}

fn enforce_resize(window: &WebviewWindow, state: &Arc<Mutex<ResizeGuard>>, incoming: WindowSize) {
    if incoming.is_zero() {
        return;
    }
    if window.is_minimized().unwrap_or(false) || window.is_fullscreen().unwrap_or(false) {
        return;
    }

    let scale_factor = window.scale_factor().unwrap_or(1.0);
    let target = clamp_window_size(incoming, scale_factor);
    if target == incoming {
        return;
    }

    let decision = {
        let Ok(mut guard) = state.lock() else {
            return;
        };
        guard.decide(incoming, target, Instant::now())
    };

    match decision {
        GuardDecision::ApplyNow => {
            let _applying_guard = ApplyingGuard {
                state: Arc::clone(state),
            };
            if let Err(err) = window.set_size(Size::Physical(PhysicalSize::from(target))) {
                warn!(%err, ?target, "failed to clamp desktop window size");
            }
        }
        GuardDecision::ScheduleTrailing => {
            let win_clone = window.clone();
            let state_clone = Arc::clone(state);
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(TRAILING_CLAMP_DELAY).await;
                if let Ok(mut guard) = state_clone.lock() {
                    guard.clear_trailing();
                }
                if let Ok(current) = win_clone.inner_size() {
                    enforce_resize(&win_clone, &state_clone, WindowSize::from(current));
                }
            });
        }
        GuardDecision::Skip => {}
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{
        GuardDecision, LIVE_CLAMP_INTERVAL, LOOP_SUPPRESSION_WINDOW, MAX_PORTRAIT_ASPECT_RATIO,
        MIN_LOGICAL_HEIGHT, MIN_LOGICAL_WIDTH, ResizeGuard, WindowSize, clamp_window_size,
        clamp_window_size_with_bounds, scale_logical_px,
    };

    #[test]
    fn preserves_normal_desktop_and_portrait_sizes() {
        let normal = WindowSize::new(1200, 820);
        assert_eq!(
            clamp_window_size(normal, 1.0),
            normal,
            "standard desktop window should not be altered"
        );

        let narrow_portrait = WindowSize::new(340, 800);
        assert_eq!(
            clamp_window_size(narrow_portrait, 1.0),
            narrow_portrait,
            "narrow portrait within 3:1 ratio should not be altered"
        );

        let wide_short = WindowSize::new(1920, 480);
        assert_eq!(
            clamp_window_size(wide_short, 1.0),
            wide_short,
            "wide window at min height should not be altered"
        );
    }

    #[test]
    fn preserves_exact_three_to_one_boundary() {
        let exact_min_width = WindowSize::new(
            MIN_LOGICAL_WIDTH,
            MIN_LOGICAL_WIDTH * MAX_PORTRAIT_ASPECT_RATIO,
        );
        assert_eq!(
            clamp_window_size(exact_min_width, 1.0),
            exact_min_width,
            "exact 3:1 boundary at min width (340x1020) must be accepted without clamping"
        );

        let exact_wider = WindowSize::new(400, 1200);
        assert_eq!(
            clamp_window_size(exact_wider, 1.0),
            exact_wider,
            "exact 3:1 boundary (400x1200) must be accepted without clamping"
        );
    }

    #[test]
    fn clamps_tall_portrait_exceeding_three_to_one() {
        assert_eq!(
            clamp_window_size(WindowSize::new(340, 1021), 1.0),
            WindowSize::new(340, 1020),
            "height 1px above 3:1 at min width must clamp to 1020"
        );

        assert_eq!(
            clamp_window_size(WindowSize::new(360, 1500), 1.0),
            WindowSize::new(360, 1080),
            "tall portrait 360x1500 must clamp height to 3 * 360 = 1080"
        );

        assert_eq!(
            clamp_window_size(WindowSize::new(500, 2200), 1.0),
            WindowSize::new(500, 1500),
            "tall portrait 500x2200 must clamp height to 3 * 500 = 1500"
        );
    }

    #[test]
    fn enforces_minimum_dimensions_and_dpi_scaling() {
        assert_eq!(
            clamp_window_size(WindowSize::new(200, 300), 1.0),
            WindowSize::new(MIN_LOGICAL_WIDTH, MIN_LOGICAL_HEIGHT),
            "below-min width and height must clamp to 340x480 at 1.0 scale"
        );

        assert_eq!(
            clamp_window_size(WindowSize::new(200, 1600), 1.0),
            WindowSize::new(340, 1020),
            "below-min width with extreme height must raise width to 340 and clamp height to 1020"
        );

        assert_eq!(
            clamp_window_size(WindowSize::new(900, 320), 1.0),
            WindowSize::new(900, 480),
            "below-min height must raise height to 480 while preserving width"
        );

        // 1.5x DPI scaling => min physical bounds 510x720, max 3:1 at min width = 510x1530.
        assert_eq!(
            scale_logical_px(MIN_LOGICAL_WIDTH, 1.5),
            510,
            "340 logical px at 1.5x scale should equal 510 physical px"
        );
        assert_eq!(
            scale_logical_px(MIN_LOGICAL_HEIGHT, 1.5),
            720,
            "480 logical px at 1.5x scale should equal 720 physical px"
        );
        assert_eq!(
            clamp_window_size(WindowSize::new(400, 600), 1.5),
            WindowSize::new(510, 720),
            "below-min physical size at 1.5x DPI must clamp to 510x720"
        );
        assert_eq!(
            clamp_window_size(WindowSize::new(510, 1800), 1.5),
            WindowSize::new(510, 1530),
            "tall portrait at 1.5x DPI must clamp height to 3 * 510 = 1530"
        );

        // Invalid scale factors fall back cleanly to 1.0.
        assert_eq!(
            clamp_window_size(WindowSize::new(200, 300), f64::NAN),
            WindowSize::new(340, 480),
            "NaN scale factor must safely fall back to 1.0"
        );
        assert_eq!(
            clamp_window_size(WindowSize::new(200, 300), -2.0),
            WindowSize::new(340, 480),
            "negative scale factor must safely fall back to 1.0"
        );
    }

    #[test]
    fn widens_when_min_height_exceeds_portrait_ratio_of_min_width() {
        let clamped = clamp_window_size_with_bounds(WindowSize::new(100, 500), 100, 500, 3);
        assert_eq!(
            clamped,
            WindowSize::new(167, 500),
            "width must widen to ceil(500 / 3) = 167 so both min_height and 3:1 ratio hold"
        );
        assert!(
            clamped.height <= clamped.width * 3,
            "widened result must satisfy 3:1 portrait ratio"
        );
    }

    #[test]
    fn clamp_is_always_idempotent() {
        let cases = [
            (WindowSize::new(100, 100), 1.0),
            (WindowSize::new(340, 1400), 1.0),
            (WindowSize::new(425, 1900), 1.25),
            (WindowSize::new(510, 2000), 1.5),
            (WindowSize::new(1280, 720), 2.0),
        ];

        for (size, scale) in cases {
            let once = clamp_window_size(size, scale);
            let twice = clamp_window_size(once, scale);
            assert_eq!(
                once, twice,
                "clamping must be idempotent for input {size:?} at scale {scale}"
            );
        }
    }

    #[test]
    fn resize_guard_blocks_reentrancy_and_oscillation_loops() {
        let mut guard = ResizeGuard::default();
        let t0 = Instant::now();
        let incoming = WindowSize::new(340, 1300);
        let target = WindowSize::new(340, 1020);

        assert_eq!(
            guard.decide(incoming, target, t0),
            GuardDecision::ApplyNow,
            "first out-of-bounds resize must apply immediately"
        );

        // Synchronous re-entrancy while `applying == true` must be skipped.
        assert_eq!(
            guard.decide(WindowSize::new(340, 1250), target, t0),
            GuardDecision::Skip,
            "synchronous re-entrant resize must be skipped"
        );
        guard.finish_applying();

        // Identical rejected `(incoming, target)` immediately after must be skipped.
        assert_eq!(
            guard.decide(incoming, target, t0 + Duration::from_millis(5)),
            GuardDecision::Skip,
            "identical bounced-back resize within suppression window must be skipped"
        );

        // Different incoming size within live clamp interval schedules one trailing check.
        assert_eq!(
            guard.decide(
                WindowSize::new(340, 1350),
                target,
                t0 + Duration::from_millis(4)
            ),
            GuardDecision::ScheduleTrailing,
            "rapid drag event inside 16ms frame interval should schedule one trailing check"
        );
        assert_eq!(
            guard.decide(
                WindowSize::new(340, 1400),
                target,
                t0 + Duration::from_millis(8)
            ),
            GuardDecision::Skip,
            "subsequent rapid drag events while trailing is armed should coalesce"
        );
        guard.clear_trailing();

        // After interval elapses, new drag size applies cleanly.
        let t1 = t0 + LIVE_CLAMP_INTERVAL + Duration::from_millis(5);
        assert_eq!(
            guard.decide(WindowSize::new(340, 1400), target, t1),
            GuardDecision::ApplyNow,
            "resize after debounce interval must apply cleanly"
        );
        guard.finish_applying();

        // After loop suppression window passes, even identical incoming size can be clamped again.
        let t2 = t1 + LOOP_SUPPRESSION_WINDOW + Duration::from_millis(5);
        assert_eq!(
            guard.decide(WindowSize::new(340, 1400), target, t2),
            GuardDecision::ApplyNow,
            "resize after loop suppression window expires must apply again"
        );
    }
}
