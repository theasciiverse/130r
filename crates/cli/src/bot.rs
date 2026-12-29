//! Asciiverse experiment: `130R_BOT=1` drives the car down the centreline.
use engine::car::SPEC_WHEELBASE_M;
use engine::input::ActionState;
use engine::session::SessionSnapshot;
use engine::track::TrackGeometry;
use std::sync::OnceLock;

pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("130R_BOT").is_some())
}

pub fn drive(track: &TrackGeometry, n: &SessionSnapshot, held: ActionState) -> ActionState {
    if !enabled() {
        return held;
    }
    let look = (0.45 * n.speed_kmh / 3.6).clamp(7.0, 24.0);
    let f = track.frame(n.s_m + look);
    let (dx, dz) = (f.x - n.x, f.z - n.z);
    let (sn, cs) = n.yaw.sin_cos();
    let eta = (-dx * sn + dz * cs).atan2(dx * cs + dz * sn);
    let k = 2.0 * eta.sin() / look;
    let want = ((SPEC_WHEELBASE_M * k).atan() / n.steer_lock_rad.max(1e-6)).clamp(-1.0, 1.0);
    let mut a = held.with(ActionState::THROTTLE, true);
    if want > n.steer_input + 0.03 {
        a = a.with(ActionState::STEER_LEFT, true);
    } else if want < n.steer_input - 0.03 {
        a = a.with(ActionState::STEER_RIGHT, true);
    }
    a
}
