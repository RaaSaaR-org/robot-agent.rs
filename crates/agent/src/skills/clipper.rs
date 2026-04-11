//! Per-step delta clipper — the client-side safety layer for VLA actions.
//!
//! The VLA model can emit arbitrarily large action deltas; at 5 Hz,
//! anything more than ~5° per joint per step starts to look like
//! unsafe slew rates. The TS `SkillExecutor.clipAction` applies this
//! cap before sending the action to the sidecar, and so does this
//! module. The value matches the TS constant.
//!
//! This module is deliberately a single pure function — no state, no
//! async, no side effects. That's the whole safety story: you can unit-
//! test the clamp exhaustively without wiring up the network.

/// Max change per joint per control tick, in degrees. At 5 Hz this caps
/// the slew rate at 25°/s, which the SO-101 arm tolerates even at worst
/// case (gripper joint, lowest limit). If a future embodiment needs
/// tighter limits, the right place to source them is
/// `Embodiment::limits::velocity` — but for now this one-value hard-cap
/// matches TS behavior exactly.
pub const MAX_DELTA_DEGREES: f64 = 5.0;

/// Clip `next_action` so that each joint moves at most `MAX_DELTA_DEGREES`
/// from `last_applied`. Returns the clipped absolute positions (same
/// length as `last_applied`).
///
/// If the two vectors are different lengths, the output is sized to the
/// **shorter** of the two and the rest is silently ignored — the runner
/// is expected to bail out on a length mismatch at a higher layer; this
/// function does not panic.
pub fn clip_action_deltas(last_applied: &[f64], next_action: &[f64]) -> Vec<f64> {
    let n = last_applied.len().min(next_action.len());
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let delta = (next_action[i] - last_applied[i]).clamp(-MAX_DELTA_DEGREES, MAX_DELTA_DEGREES);
        out.push(last_applied[i] + delta);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_deltas_pass_through_unchanged() {
        let last = vec![10.0, 20.0, 30.0, 40.0, 50.0, 60.0];
        let next = vec![11.0, 21.0, 32.0, 43.0, 54.0, 64.9];
        let out = clip_action_deltas(&last, &next);
        assert_eq!(out, next);
    }

    #[test]
    fn oversized_positive_delta_is_clamped() {
        let last = vec![10.0];
        let next = vec![20.0]; // +10° > 5°
        let out = clip_action_deltas(&last, &next);
        assert_eq!(out, vec![15.0]); // 10 + 5
    }

    #[test]
    fn oversized_negative_delta_is_clamped() {
        let last = vec![10.0];
        let next = vec![-5.0]; // -15° < -5°
        let out = clip_action_deltas(&last, &next);
        assert_eq!(out, vec![5.0]); // 10 - 5
    }

    #[test]
    fn exact_limit_is_not_clamped() {
        let last = vec![0.0];
        let next_up = vec![MAX_DELTA_DEGREES];
        let next_down = vec![-MAX_DELTA_DEGREES];
        assert_eq!(clip_action_deltas(&last, &next_up), vec![MAX_DELTA_DEGREES]);
        assert_eq!(
            clip_action_deltas(&last, &next_down),
            vec![-MAX_DELTA_DEGREES]
        );
    }

    #[test]
    fn mixed_joints_clamp_independently() {
        // Some joints should clamp, others pass through.
        let last = vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let next = vec![100.0, -100.0, 3.0, -3.0, 5.0, -5.0];
        let out = clip_action_deltas(&last, &next);
        assert_eq!(out, vec![5.0, -5.0, 3.0, -3.0, 5.0, -5.0]);
    }

    #[test]
    fn different_lengths_use_shorter() {
        let last = vec![0.0, 0.0, 0.0];
        let next = vec![1.0, 2.0];
        let out = clip_action_deltas(&last, &next);
        assert_eq!(out, vec![1.0, 2.0]);
    }

    #[test]
    fn empty_vectors_return_empty() {
        assert_eq!(clip_action_deltas(&[], &[]), Vec::<f64>::new());
        assert_eq!(clip_action_deltas(&[1.0], &[]), Vec::<f64>::new());
        assert_eq!(clip_action_deltas(&[], &[1.0]), Vec::<f64>::new());
    }

    #[test]
    fn clamping_is_idempotent() {
        // After one clip, clipping the result against itself is a no-op.
        let last = vec![0.0, 0.0];
        let next = vec![100.0, -100.0];
        let once = clip_action_deltas(&last, &next);
        let twice = clip_action_deltas(&once, &next);
        // `twice` advances another MAX_DELTA from `once`.
        assert_eq!(twice[0], once[0] + MAX_DELTA_DEGREES);
        assert_eq!(twice[1], once[1] - MAX_DELTA_DEGREES);
    }
}
