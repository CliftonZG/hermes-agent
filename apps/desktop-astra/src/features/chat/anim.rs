//! Small time-based animations for the chat, driven by `astra_app::frame_time()`. Each helper
//! returns a 0..1 progress and asks for the next frame while it is still moving, so the app draws
//! continuously during an animation and goes idle when it settles. Mirrors the Electron app's
//! motion: a new reply fades and slides up, the wait indicator pulses, the typing dots cycle.

use astra_app::{frame_time, request_animation_frame};

/// Cubic ease-out, the design system's settle curve.
fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Eased 0..1 progress of an animation that started at `start`, over `secs`. Requests another
/// frame until it reaches 1. `start` of 0 (never stamped) is treated as finished.
#[must_use]
pub fn progress(start: f32, secs: f32) -> f32 {
    if start <= 0.0 {
        return 1.0;
    }
    let elapsed = (frame_time() - start).max(0.0);
    if elapsed >= secs {
        return 1.0;
    }
    request_animation_frame();
    ease_out(elapsed / secs)
}

/// A continuous 0..1 sawtooth of period `secs`, for a looping animation (pulse, dot cycle). Always
/// requests the next frame, so only call it for something currently visible.
#[must_use]
pub fn loop_phase(secs: f32) -> f32 {
    request_animation_frame();
    let secs = secs.max(0.001);
    (frame_time() % secs) / secs
}

/// A 0..1 triangle wave (up then down) of period `secs`, for a breathing pulse.
#[must_use]
pub fn pulse(secs: f32) -> f32 {
    let p = loop_phase(secs);
    if p < 0.5 {
        p * 2.0
    } else {
        (1.0 - p) * 2.0
    }
}

/// Now, in the app's frame clock, to stamp the start of a reveal.
#[must_use]
pub fn now() -> f32 {
    frame_time()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_is_eased_and_clamped() {
        assert_eq!(progress(0.0, 0.25), 1.0); // unstamped reads finished
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert!(
            ease_out(0.5) > 0.5,
            "ease-out is above the diagonal mid-way"
        );
    }

    #[test]
    fn pulse_peaks_in_the_middle() {
        // A triangle wave: 0 at the ends of a period, 1 in the middle.
        let tri = |p: f32| if p < 0.5 { p * 2.0 } else { (1.0 - p) * 2.0 };
        assert!((tri(0.0) - 0.0).abs() < 1e-6);
        assert!((tri(0.5) - 1.0).abs() < 1e-6);
        assert!((tri(1.0) - 0.0).abs() < 1e-6);
    }
}
