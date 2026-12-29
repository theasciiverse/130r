//! Shared keyboard helpers for the terminal views: held-key tracking for the
//! canonical action bits and the Kitty keyboard enhancement guard.

use std::io;
use std::time::{Duration, Instant};

use crossterm::event::KeyboardEnhancementFlags;
use crossterm::event::{
    DisableFocusChange, EnableFocusChange, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use engine::input::ActionState;

/// Time a held key stays active after its last press or repeat event when the
/// terminal does not report key releases, s.
pub const HOLD_TTL: Duration = Duration::from_millis(250);
/// Longest a held key stays active in release-reporting mode without a fresh
/// press, repeat or release, s (tuned safety cap: longer than any straight or
/// corner hold, short enough that a lost Release clears within a minute; pause,
/// quit and focus loss also clear held keys).
pub const HOLD_SAFETY_CAP: Duration = Duration::from_secs(60);

/// A release this soon after its press, several times in a row, comes from a
/// console that makes releases up: a finger needs at least 40 ms.
const INSTANT_RELEASE: Duration = Duration::from_millis(3);
const INSTANT_RELEASES: u32 = 4;

/// How the terminal reports a key that is being held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldMode {
    /// The terminal reports key Release events (Kitty keyboard protocol): a
    /// held key stays active until its Release arrives, bounded by
    /// `HOLD_SAFETY_CAP` in case a Release is lost.
    ReleaseEvents,
    /// The terminal only sends press and auto-repeat events: a held key stays
    /// active until `HOLD_TTL` after its last press or repeat.
    AutoRepeat,
}

impl HoldMode {
    /// Picks the mode from the per-session key-release probe result.
    pub fn from_release_reporting(reports_release: bool) -> Self {
        if reports_release {
            Self::ReleaseEvents
        } else {
            Self::AutoRepeat
        }
    }
}

/// How long a held key stays active after its last press, repeat or release
/// event in `mode`. One helper so `HeldKeys` and `HoldLatch` cannot drift.
fn hold_window(mode: HoldMode) -> Duration {
    match mode {
        HoldMode::ReleaseEvents => HOLD_SAFETY_CAP,
        HoldMode::AutoRepeat => HOLD_TTL,
    }
}

/// Tracks held keys by canonical action bit. Press and Repeat refresh the
/// timestamp; Release clears it immediately. In release-reporting mode a key
/// stays active until Release (or `HOLD_SAFETY_CAP`), so holding one key while
/// another auto-repeats does not expire the first key. In auto-repeat mode a
/// key expires `HOLD_TTL` after its last press or repeat event.
pub struct HeldKeys {
    mode: HoldMode,
    slots: [(u32, Option<Instant>); 7],
    /// Bits that stay on without key releases until another key ends them.
    latched: ActionState,
    /// True on the race grid with a manual launch, where the brake key is the
    /// clutch and has to be held together with a throttle key.
    grid: bool,
    /// When the last key went down, and how many keys in a row came up again
    /// at once: see [`HeldKeys::key_up`].
    last_press: Option<Instant>,
    instant_releases: u32,
    /// Bits held on the gamepad. It reports every release, so no window
    /// applies.
    gamepad: ActionState,
}

impl HeldKeys {
    pub fn new(mode: HoldMode) -> Self {
        Self {
            mode,
            latched: ActionState::default(),
            grid: false,
            last_press: None,
            instant_releases: 0,
            slots: [
                (ActionState::THROTTLE, None),
                (ActionState::BRAKE, None),
                (ActionState::STEER_LEFT, None),
                (ActionState::STEER_RIGHT, None),
                (ActionState::HALF_THROTTLE, None),
                (ActionState::HALF_BRAKE, None),
                (ActionState::BOOST, None),
            ],
            gamepad: ActionState::default(),
        }
    }

    pub fn mode(&self) -> HoldMode {
        self.mode
    }

    /// Tells whether the car waits on the grid for a manual launch.
    pub fn set_grid(&mut self, grid: bool) {
        self.grid = grid;
    }

    /// Without key releases the throttle stays on until a brake key: such a
    /// terminal repeats only the last key pressed, so steering would lift. On
    /// the grid the clutch and half throttle stay on too, and the throttle key
    /// lets the clutch go.
    pub fn press(&mut self, bit: u32, now: Instant) {
        if self.mode == HoldMode::AutoRepeat {
            match bit {
                ActionState::BRAKE if self.grid => self.latch(bit),
                ActionState::HALF_THROTTLE if self.grid => {
                    self.unlatch(ActionState::THROTTLE);
                    self.latch(bit);
                }
                ActionState::THROTTLE => {
                    self.unlatch(ActionState::BRAKE);
                    self.unlatch(ActionState::HALF_THROTTLE);
                    self.latch(bit);
                }
                ActionState::BRAKE | ActionState::HALF_BRAKE | ActionState::HALF_THROTTLE => {
                    self.latched = ActionState::default();
                    self.release_slot(ActionState::THROTTLE);
                }
                _ => {}
            }
        }
        self.last_press = Some(now);
        for (slot_bit, seen) in &mut self.slots {
            if *slot_bit == bit {
                *seen = Some(now);
            }
        }
    }

    /// A key came up. A console that only forwards characters (Windows over
    /// SSH, for one) reports every key as going up the moment it went down;
    /// after a few of those the keys are treated as auto-repeating.
    pub fn key_up(&mut self, bit: u32, now: Instant) {
        let at_once = self
            .last_press
            .is_some_and(|down| now.saturating_duration_since(down) < INSTANT_RELEASE);
        self.instant_releases = if at_once {
            self.instant_releases + 1
        } else {
            0
        };
        if self.mode == HoldMode::ReleaseEvents && self.instant_releases >= INSTANT_RELEASES {
            crate::debug_log::log("keys: releases come with the presses; using key repeat");
            self.mode = HoldMode::AutoRepeat;
        }
        if at_once && self.mode == HoldMode::AutoRepeat {
            return;
        }
        self.release(bit);
    }

    /// Drops one held key.
    pub fn release(&mut self, bit: u32) {
        self.unlatch(bit);
    }

    fn latch(&mut self, bit: u32) {
        self.latched = self.latched.with(bit, true);
    }

    fn unlatch(&mut self, bit: u32) {
        self.latched = self.latched.with(bit, false);
        self.release_slot(bit);
    }

    fn release_slot(&mut self, bit: u32) {
        for (slot_bit, seen) in &mut self.slots {
            if *slot_bit == bit {
                *seen = None;
            }
        }
    }

    pub fn clear(&mut self) {
        self.latched = ActionState::default();
        for (_, seen) in &mut self.slots {
            *seen = None;
        }
        self.gamepad = ActionState::default();
    }

    /// Replaces the bits held on the gamepad; they add to the held keys. A
    /// pedal pressed there ends the throttle or clutch that a key left on: the
    /// player drives with the pad now.
    pub fn set_gamepad(&mut self, actions: ActionState) {
        const PEDALS: u32 = ActionState::THROTTLE
            | ActionState::HALF_THROTTLE
            | ActionState::BRAKE
            | ActionState::HALF_BRAKE;
        if actions.bits() & !self.gamepad.bits() & PEDALS != 0 {
            self.latched = ActionState::default();
        }
        self.gamepad = actions;
    }

    pub fn apply(&self, now: Instant, actions: ActionState) -> ActionState {
        let window = hold_window(self.mode);
        let mut result = ActionState::from_bits(actions.bits() | self.gamepad.bits());
        for (bit, _) in &self.slots {
            if self.latched.contains(*bit) {
                result = result.with(*bit, true);
            }
        }
        for (bit, seen) in &self.slots {
            if let Some(stamp) = seen
                && now.saturating_duration_since(*stamp) < window
            {
                result = result.with(*bit, true);
            }
        }
        result
    }
}

/// Render-only held latch for one key (the 3D view's Look back camera). It
/// never becomes an `ActionState` bit, so it never enters the simulation,
/// input logs, replays or multiplayer input messages.
pub struct HoldLatch {
    mode: HoldMode,
    seen: Option<Instant>,
}

impl HoldLatch {
    pub fn new(mode: HoldMode) -> Self {
        Self { mode, seen: None }
    }

    /// A press or repeat refreshes the active window.
    pub fn press(&mut self, now: Instant) {
        self.seen = Some(now);
    }

    /// A release reports that the key is no longer held.
    pub fn release(&mut self) {
        self.seen = None;
    }

    /// Drops the held state without a release event (pause, dialog, focus).
    pub fn clear(&mut self) {
        self.seen = None;
    }

    /// True while held or inside the mode's hold window.
    pub fn active(&self, now: Instant) -> bool {
        self.seen
            .is_some_and(|stamp| now.saturating_duration_since(stamp) < hold_window(self.mode))
    }
}

pub struct KeyboardEnhancement {
    active: bool,
}

impl KeyboardEnhancement {
    pub fn enable() -> Self {
        let flags = KeyboardEnhancementFlags::REPORT_EVENT_TYPES
            | KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES;
        // Focus reporting lets a session clear held keys when the window loses
        // focus, so a lost key Release cannot leave a key stuck.
        let active = crossterm::execute!(
            io::stdout(),
            PushKeyboardEnhancementFlags(flags),
            EnableFocusChange
        )
        .is_ok();
        Self { active }
    }
}

impl Drop for KeyboardEnhancement {
    fn drop(&mut self) {
        if self.active {
            let _ = crossterm::execute!(
                io::stdout(),
                DisableFocusChange,
                PopKeyboardEnhancementFlags
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{HOLD_SAFETY_CAP, HOLD_TTL, HeldKeys, HoldLatch, HoldMode};
    use engine::input::ActionState;
    use std::time::{Duration, Instant};

    #[test]
    fn auto_repeat_mode_expires_a_key_after_the_hold_timeout() {
        let t0 = Instant::now();
        let mut held = HeldKeys::new(HoldMode::AutoRepeat);
        held.press(ActionState::STEER_LEFT, t0);
        assert!(
            held.apply(t0 + Duration::from_millis(249), ActionState::default())
                .steer_left(),
            "the key stays active inside the 250 ms window"
        );
        assert!(
            !held
                .apply(t0 + HOLD_TTL, ActionState::default())
                .steer_left(),
            "the key expires at the 250 ms timeout without a repeat"
        );

        // A repeat refreshes the timestamp.
        held.press(ActionState::STEER_LEFT, t0 + Duration::from_millis(200));
        assert!(
            held.apply(t0 + Duration::from_millis(400), ActionState::default())
                .steer_left(),
            "a repeat event keeps the key held"
        );
        assert!(
            !held
                .apply(t0 + Duration::from_millis(450), ActionState::default())
                .steer_left(),
            "the key expires 250 ms after the repeat"
        );

        // Release clears the key at once.
        held.press(ActionState::THROTTLE, t0);
        held.release(ActionState::THROTTLE);
        assert!(
            !held.apply(t0, ActionState::default()).throttle(),
            "release clears the key immediately"
        );
    }

    #[test]
    fn without_releases_the_throttle_stays_on_until_the_brake() {
        let t0 = Instant::now();
        let later = t0 + Duration::from_secs(20);
        let mut held = HeldKeys::new(HoldMode::AutoRepeat);
        held.press(ActionState::THROTTLE, t0);
        held.press(ActionState::STEER_LEFT, t0 + Duration::from_secs(1));
        assert!(held.apply(later, ActionState::default()).throttle());
        held.press(ActionState::BRAKE, later);
        let braking = held.apply(later, ActionState::default());
        assert!(braking.brake() && !braking.throttle());
        let coasting = held.apply(later + HOLD_TTL, ActionState::default());
        assert!(!coasting.brake() && !coasting.throttle());
    }

    #[test]
    fn without_releases_the_grid_holds_clutch_and_revs_until_the_throttle() {
        let t0 = Instant::now();
        let later = t0 + Duration::from_secs(5);
        let mut held = HeldKeys::new(HoldMode::AutoRepeat);
        held.set_grid(true);
        held.press(ActionState::BRAKE, t0);
        held.press(ActionState::HALF_THROTTLE, t0 + Duration::from_secs(1));
        let waiting = held.apply(later, ActionState::default());
        assert!(waiting.brake() && waiting.half_throttle() && !waiting.throttle());
        held.set_grid(false);
        assert!(held.apply(later, ActionState::default()).brake());
        held.press(ActionState::THROTTLE, later);
        let away = held.apply(later, ActionState::default());
        assert!(away.throttle() && !away.brake() && !away.half_throttle());
    }

    #[test]
    fn made_up_releases_switch_to_key_repeat_and_real_taps_do_not() {
        let mut t = Instant::now();
        let mut held = HeldKeys::new(HoldMode::ReleaseEvents);
        for _ in 0..20 {
            held.press(ActionState::STEER_LEFT, t);
            held.key_up(ActionState::STEER_LEFT, t + Duration::from_millis(45));
            t += Duration::from_millis(100);
        }
        assert_eq!(held.mode(), HoldMode::ReleaseEvents);
        for _ in 0..4 {
            held.press(ActionState::STEER_LEFT, t);
            held.key_up(ActionState::STEER_LEFT, t);
            t += Duration::from_millis(33);
        }
        assert_eq!(held.mode(), HoldMode::AutoRepeat);
    }

    #[test]
    fn release_mode_keeps_a_key_held_until_release_without_repeats() {
        let t0 = Instant::now();
        let mut held = HeldKeys::new(HoldMode::ReleaseEvents);
        held.press(ActionState::THROTTLE, t0);
        // Another key auto-repeats for over a second; W is never repeated.
        for step in 1..=60u64 {
            held.press(
                ActionState::STEER_LEFT,
                t0 + Duration::from_millis(step * 20),
            );
            let actions = held.apply(
                t0 + Duration::from_millis(step * 20),
                ActionState::default(),
            );
            assert!(
                actions.throttle(),
                "throttle must stay active while steering repeats without a W release"
            );
            assert!(actions.steer_left(), "the repeating key stays active");
        }
        assert!(
            held.apply(t0 + Duration::from_secs(10), ActionState::default())
                .throttle(),
            "a held key does not expire after the auto-repeat timeout"
        );

        held.release(ActionState::THROTTLE);
        let after = held.apply(t0 + Duration::from_secs(10), ActionState::default());
        assert!(!after.throttle(), "release clears the key immediately");
        assert!(after.steer_left(), "the other key is unaffected");
    }

    #[test]
    fn release_mode_clears_a_key_at_the_safety_cap_and_on_clear() {
        let t0 = Instant::now();
        let mut held = HeldKeys::new(HoldMode::ReleaseEvents);
        held.press(ActionState::THROTTLE, t0);
        assert!(
            held.apply(
                t0 + HOLD_SAFETY_CAP - Duration::from_millis(1),
                ActionState::default()
            )
            .throttle(),
            "the key stays held just below the safety cap"
        );
        assert!(
            !held
                .apply(t0 + HOLD_SAFETY_CAP, ActionState::default())
                .throttle(),
            "a lost release cannot keep the key held past the safety cap"
        );
        // A repeat refreshes the safety cap.
        held.press(ActionState::THROTTLE, t0 + Duration::from_secs(30));
        assert!(
            held.apply(
                t0 + HOLD_SAFETY_CAP + Duration::from_secs(1),
                ActionState::default()
            )
            .throttle(),
            "a fresh event restarts the safety cap"
        );
        held.clear();
        assert!(
            !held
                .apply(t0 + Duration::from_secs(31), ActionState::default())
                .throttle(),
            "clear drops every held key"
        );
        assert_eq!(
            HoldMode::from_release_reporting(true),
            HoldMode::ReleaseEvents
        );
        assert_eq!(
            HoldMode::from_release_reporting(false),
            HoldMode::AutoRepeat
        );
    }

    #[test]
    fn look_back_latch_uses_the_same_release_and_repeat_windows() {
        let t0 = Instant::now();
        let mut release_latch = HoldLatch::new(HoldMode::ReleaseEvents);
        assert!(!release_latch.active(t0), "a fresh latch is inactive");
        release_latch.press(t0);
        assert!(release_latch.active(t0));
        assert!(
            release_latch.active(t0 + HOLD_SAFETY_CAP - Duration::from_millis(1)),
            "release mode keeps the latch active until the safety cap"
        );
        assert!(
            !release_latch.active(t0 + HOLD_SAFETY_CAP),
            "a lost release cannot hold look back past the safety cap"
        );
        release_latch.press(t0 + Duration::from_secs(30));
        assert!(
            release_latch.active(t0 + HOLD_SAFETY_CAP - Duration::from_millis(1)),
            "a repeat refreshes the release-mode window"
        );
        release_latch.release();
        assert!(
            !release_latch.active(t0 + Duration::from_secs(30)),
            "release clears the latch immediately"
        );
        release_latch.press(t0 + Duration::from_secs(30));
        release_latch.clear();
        assert!(
            !release_latch.active(t0 + Duration::from_secs(31)),
            "clear drops the latch without a release event"
        );

        let mut repeat_latch = HoldLatch::new(HoldMode::AutoRepeat);
        repeat_latch.press(t0);
        assert!(
            repeat_latch.active(t0 + HOLD_TTL - Duration::from_millis(1)),
            "auto-repeat mode keeps the latch active inside the 250 ms window"
        );
        assert!(
            !repeat_latch.active(t0 + HOLD_TTL),
            "auto-repeat mode expires the latch at the 250 ms timeout"
        );
        repeat_latch.press(t0 + Duration::from_millis(200));
        assert!(
            repeat_latch.active(t0 + Duration::from_millis(449)),
            "a repeat refreshes the auto-repeat window"
        );
        assert!(
            !repeat_latch.active(t0 + Duration::from_millis(450)),
            "the latch expires 250 ms after the last repeat"
        );
        repeat_latch.release();
        assert!(!repeat_latch.active(t0 + Duration::from_millis(200)));
    }

    #[test]
    fn a_pedal_on_the_gamepad_ends_the_throttle_a_key_left_on() {
        let t0 = Instant::now();
        let later = t0 + Duration::from_secs(1);
        let none = ActionState::default();
        let mut held = HeldKeys::new(HoldMode::AutoRepeat);
        held.press(ActionState::THROTTLE, t0);
        held.set_gamepad(none.with(ActionState::STEER_LEFT, true));
        assert!(held.apply(later, none).throttle(), "steering leaves it on");
        held.set_gamepad(none.with(ActionState::HALF_BRAKE, true));
        assert!(!held.apply(later, none).throttle(), "the brake ends it");
        held.set_gamepad(none.with(ActionState::THROTTLE, true));
        assert!(held.apply(later, none).throttle());
        held.set_gamepad(none);
        assert!(
            !held.apply(later, none).throttle(),
            "the trigger never stays on"
        );
    }
}
