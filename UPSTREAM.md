# For upstream

What could go back to [yashghogre/130R](https://github.com/yashghogre/130R).
Only the gamepad has been sent; David decides on the rest.

- Gamepad support: offered 2026-12-29 as https://github.com/yashghogre/130R/pull/15,
  from branch `gamepad` (one commit on upstream's `main`; fork sandbranch/130R).

1. The 3D view in block characters, for terminals without pictures.
2. The throttle that stays on where the terminal reports no key releases.
3. Status lines that fit in 80 columns.
4. ALSA loaded at run time, so Linux builds start without it.
5. `R130_...` as a second name for the settings. One of upstream's own tests
   sets `130R_CONFIG_DIR` through `sh`; dash drops the name, so the test
   writes a profile into the real config folder on Debian and Ubuntu.
6. The two golden races that differ on Linux.
7. Builds for Linux, Intel Macs and Windows.
