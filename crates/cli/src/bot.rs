//! Drives the car down the centreline for tests and recordings that cannot
//! steer: `130R_BOT=1` holds the throttle and turns the wheel through the same
//! input bits as the keys, and the braking assist of Beginner does the rest.

use std::sync::OnceLock;

use engine::car::SPEC_WHEELBASE_M;
use engine::input::ActionState;
use engine::session::SessionSnapshot;
use engine::track::TrackGeometry;

/// Seconds the driver looks ahead along the centreline, and the nearest and
/// farthest such point in metres.
const LOOK_AHEAD_S: f64 = 0.45;
const LOOK_AHEAD_M: (f64, f64) = (7.0, 24.0);
/// Steering error that is left alone, as a fraction of full lock.
const STEER_SLACK: f64 = 0.03;

/// True when `130R_BOT` asks for the driver.
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| engine::profile::env_setting("130R_BOT").is_some())
}

/// [`drive`] from the last snapshot shown, when there is one yet.
pub fn drive_seen(
    track: &TrackGeometry,
    seen: Option<&SessionSnapshot>,
    held: ActionState,
) -> ActionState {
    match seen {
        Some(snapshot) => drive(track, snapshot, held),
        None => held,
    }
}

/// The keys the driver holds in place of `held`, which comes back unchanged
/// when nobody asked for the driver.
pub fn drive(track: &TrackGeometry, now: &SessionSnapshot, held: ActionState) -> ActionState {
    if !enabled() {
        return held;
    }
    steer_to_centreline(track, now, held.with(ActionState::THROTTLE, true))
}

/// Adds the steering key that turns the car to a point ahead on the
/// centreline (pure pursuit).
pub fn steer_to_centreline(
    track: &TrackGeometry,
    now: &SessionSnapshot,
    held: ActionState,
) -> ActionState {
    let ahead = (LOOK_AHEAD_S * now.speed_kmh / 3.6).clamp(LOOK_AHEAD_M.0, LOOK_AHEAD_M.1);
    let target = track.frame(now.s_m + ahead);
    let (dx, dz) = (target.x - now.x, target.z - now.z);
    let (sin, cos) = now.yaw.sin_cos();
    let bearing = (-dx * sin + dz * cos).atan2(dx * cos + dz * sin);
    let curvature = 2.0 * bearing.sin() / ahead;
    let wanted =
        ((SPEC_WHEELBASE_M * curvature).atan() / now.steer_lock_rad.max(1e-6)).clamp(-1.0, 1.0);
    if wanted > now.steer_input + STEER_SLACK {
        held.with(ActionState::STEER_LEFT, true)
    } else if wanted < now.steer_input - STEER_SLACK {
        held.with(ActionState::STEER_RIGHT, true)
    } else {
        held
    }
}
