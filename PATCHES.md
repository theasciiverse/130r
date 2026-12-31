# Changes from upstream

This is the Asciiverse packaging of [130R](https://github.com/yashghogre/130R)
by Yash Ghogre, a formula racing game in Rust (MIT or Apache-2.0,
`LICENSE-MIT` and `LICENSE-APACHE`). Upstream is the `upstream` remote; this
build is `main` at 5d4ced8 (December 25, 2026), which is v0.1.3. The
`asciiverse` branch carries the changes below, so that updates merge easily.
The simulation is upstream's, unchanged. The circuits in `data/tracks/` are
made from OpenStreetMap data (© OpenStreetMap contributors, ODbL 1.0,
`npm/ODbL-1.0.txt`); two corner names in them are ours, see below.

## Code

- **3D view in block characters** (`crates/cli/src/cells.rs`, new; `caps.rs`,
  `view3d.rs`, `presenter.rs`, `showroom.rs`, `render/`): terminals that can't
  show pictures get the 3D view in quadrant blocks, two colors and four dots a
  cell, in 24-bit color or 256 colors. Only cells that changed are sent. The
  picture fills the width of the window, and the small map is larger there.
- **Display setting** (`crates/engine/src/profile.rs`, `main.rs`): Auto, 3D
  view, 3D blocks, Textmode. Auto takes pictures where the terminal can show
  them, else blocks, else the map. Without a graphics card, or with a software
  renderer that is too slow, the game goes to the map and says why in one line.
- **Status lines that fit** (`crates/cli/src/hud_fit.rs`, new;
  `session_ui.rs`, `race_ui.rs`): in windows narrower than 120 columns the
  most useful fields are kept whole instead of being cut at the edge.
- **Keys without key releases** (`crates/cli/src/keyboard.rs`): most terminals
  repeat only the last key pressed, so the throttle stays on until a brake
  key, and on the grid the clutch and half throttle stay on until the
  throttle. The hints say so. A console that reports each key as going up the
  moment it went down is treated the same way. Steering is as upstream made it.
- **Sound on Linux** (`crates/cli/src/alsa_out.rs`, new; `audio_out.rs`,
  `Cargo.toml`): the ALSA library is loaded when the game starts, not linked.
  Without it, or without a sound device, the game is silent.
- **Gamepad** (`crates/cli/src/gamepad.rs`, new; the session and menu loops):
  written as branch `gamepad` on upstream's `main`, meant to be offered there,
  and merged here. Ours on top: hints that fit narrow windows, a pedal pressed
  on the pad ends a throttle that a key left on, `R130_...` names and lines in
  the session log.
- **libudev at run time** (`crates/libudev`, new; `Cargo.toml`): gilrs finds
  gamepads on Linux with this library and would link it. Ours loads it when
  the game starts; without it there is no gamepad and all else works.
- **State folder** (`crates/engine/src/profile.rs`): the profile is in
  `$XDG_STATE_HOME/130r` (default `~/.local/state/130r`; Windows
  `%LOCALAPPDATA%\130r`) instead of the config folder. An old profile is
  copied there once and stays where it was.
- **Second names for settings** (`profile.rs`): a shell can't export a name
  that starts with a digit, so each `130R_...` can also be written `R130_...`.
- **Session log** (`crates/cli/src/debug_log.rs`): `LOG_LEVEL=debug 130r
  2>130r.log` has the screens, the keys and a line a second on the car.
- **Even motion** (`view3d.rs`, `race_source.rs`, `session_ui.rs`,
  `race_ui.rs`): cars and camera are drawn between the last two ticks.
  Upstream blends over all ticks since the last picture with a fraction of a
  single tick, so the view jerked, most at low picture rates. The camera takes
  its height and slope from the point where the car is drawn. For upstream too.
- **Test driver** (`crates/cli/src/bot.rs`, new): `R130_BOT=1` drives the
  player's car, for checks and the preview.
- **Names and texts** (`data/tracks/`, `crates/track-author/`, `main.rs`,
  `doctor.rs`): two corners named after companies are "Final Chicane" at
  Suzuka and "Hairpin" at Monaco. `130r --help` and the circuit list name
  OpenStreetMap and its license. `130r doctor` gives download addresses.
- **Tests** (`crates/cli/tests/`, `crates/engine/tests/`): upstream's terminal
  tests ask for the picture or the map (`130R_CELLS=0`), since Auto now means
  blocks there. The throttle test for plain terminals, the start guidance and
  key hints, the display setting, the doctor texts, the corner names and the
  settings test follow the changes above. New tests cover our parts.

## Packaging

- Upstream's workflows, which publish to npm, and `docs/releasing.md` are
  gone. `asciiverse-check.yml` runs formatter, clippy and tests,
  `asciiverse-release.yml` calls it and builds six archives; `asciiverse-smoke.yml` installs and plays them.
- `asciiverse/`: catalog drafts, preview, play-check and the script that
  collects the licenses of the crates (`LICENSES-DEPENDENCIES.txt`).
- `README.md`: install, requirements and folders of this edition.
- Known: two of upstream's full-race tests (`golden_adv_dry_grid1_seed130`,
  `golden_beg_heavy_grid20_seed131`) fail on Linux, also without our changes;
  they compare with numbers recorded on a Mac.
