# Dryline

An original real-time strategy game in Rust and Bevy 0.20, for PC and browser (WebGPU).
Read `DESIGN.md` first: the world, the rules, the look, and which crate holds what.

## Commands
```
cargo run -p dryline                          # the PC version
cargo test -p dryline-sim                     # the rules: half a minute, no dependencies
cargo test -p dryline-hud                     # the same for any other crate, slow the first time
cargo clippy -p dryline-hud
node tools/build_web.mjs [folder] [target]    # browser version into dist, or into the folder
node tools/serve.mjs [folder] [port]          # shows it at http://localhost:8080
```
- `build_web.mjs` needs `trunk` and the `wasm32-unknown-unknown` target. The first build into an
  empty target folder can take most of an hour, so give it the same one again.
- Build with it, not with `trunk` itself: it keeps the home folder out of the published file.
- Tests marked `#[ignore]` are measurements, or need minutes or the internet. After changing
  numbers: `cargo test -p dryline-sim balance -- --ignored --nocapture` prints who beats whom.
- `two_hundred_units_crossing_a_real_map_arrive_without_stalls` watches the clock and fails on a
  starved processor. Repeat it alone before looking for a bug.

## Seeing a change
The PC version takes its own pictures, without anybody playing. `DRYLINE_MUTE=1` keeps it quiet.
```
cargo run -p dryline -- --shot target/menu.png --menu
```
- `--shot PATH --minutes 8`: eight minutes in, the computer plays both sides
- `--view base` with it looks at our own base, `--view battle` plays on to the next big fight
- `--shot PATH --storm 2`: in the middle of the second storm
- `--shot PATH --minutes 8 --sun 12`: 12 seconds after the launch of a Small Sun
- `--bench --minutes 8`: frame times instead of a picture
- `--lang en`: in English

The pictures of the README in `docs/screens` were made this way, 1600 × 900, JPEG.

All options are at the top of `crates/game/src/capture.rs`, matches over the network in
`rehearsal.rs` beside it. The browser version takes the same words after `#`, joined by `&`, but
only when built with the feature `capture`, which is meant for tests. `fx`, `hud`, `models` and
`world` each have an example `preview` for one effect, screen, model or view.

## What is easy to break
- **Two machines have to compute the same match.** In `crates/sim`: no `sin`, `powf` or the like
  from the library, only `exact.rs` (a test looks for them); no hash maps, whose order varies; no
  clock; no randomness but `World::rng`. Outside, nothing changes the world but a `Command`.
- **A new field in the world** has to be named for the digest, or it does not compile. Skip it
  there only if it is just for show.
- **New rules part old and new versions**: a PC version from before cannot play online with the
  new page. Say so when you change them.
- **A new material or gizmo stops the picture** in a browser when it first appears in a match.
  Draw it once behind the menu, see `DESIGN.md`. A PC does not show this problem.
- **Whatever arrives from another player** is a stranger's data: `wire.rs` and `code.rs` never
  trust a length or a value, and the world decides whether a command is legal.
- **The engine stays out of `crates/sim`**, and `crates/sim/src/api.rs` is shared by all crates.

## Conventions
- Everything is our own work: no names, designs, sounds or files from other games, films or
  books. Models and icons come from the scripts in `tools/blender`, sounds from code.
- Text for players is in `crates/hud/src/strings.rs`, always in both languages.
- No key both moves the camera and gives orders.
- `cargo fmt` only for `crates/sim`. Most other crates are laid out by hand with longer lines,
  and it would rewrite them.
- Tests are named by what they promise: `storms_never_cross_both_bases_and_favour_neither`.
- Comments say why, in plain words. Code, comments and commit messages are in English.
- The repository is public: no names, e-mails, local paths, keys or server details in it.
