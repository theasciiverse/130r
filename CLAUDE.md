# 130R (Asciiverse packaging)

Yash Ghogre's terminal racing game (Rust, wgpu, MIT or Apache-2.0; circuits
ODbL), packaged for the Asciiverse catalog (id `130r`, kind `game`, genre
`racing`). Not our code: keep our changes small and list every one in
PATCHES.md. `AGENTS.md`, `STYLEGUIDE.md` and `GLOSSARY.md` are upstream's
rules for the code; follow them in code. The engine is left alone.

- `upstream` is github.com/yashghogre/130R (branch `main`, tags `v*`, which we
  never push); ours is branch `asciiverse`, `origin`
  github.com/theasciiverse/130r.
- Needs Rust 1.97. On rover: `RUSTC=rustc-1.97 cargo-1.97 ...`; clippy for it
  is missing there, `asciiverse-check.yml` runs it.
- Test: `env 130R_NO_AUDIO=1 cargo test --workspace -- --skip ...` with the
  names in `scripts/full-race-tests.regex` (five minutes).
- Whole game by script: `python3 asciiverse/play-check.py PATH/TO/130r
  --need-3d` (80 seconds; needs pyte and ptyprocess).
- Scripts use the `R130_...` names: dash drops names that start with a digit.
  Scripted runs set `R130_CONFIG_DIR` or a scratch `HOME` in the same command.
- Gamepad code: change it on branch `gamepad` first (upstream's code only, no
  Asciiverse wording), then merge that into `asciiverse`. Tests write pad
  changes to the file named in `130R_TEST_GAMEPAD` (debug builds).
- Tags: `v<upstream's version>-av.<n>`; push it, then run the smoke workflow
  with `-f tag=...`. CI has no graphics card: Linux uses Mesa's software
  renderer, macOS and Windows check whatever they have.
- After a merge: look for new corner names of companies, new `130R_` settings
  read without `env_setting`, and workflows that came back.
- No names of racing series, real teams or sponsors on our page.
- Preview: `asciiverse/record-preview.sh target/release/130r`.
- Catalog drafts: `asciiverse/130r.toml` and `.md`, copied to hub.
