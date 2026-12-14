# S4 PNG goldens of the window and the plug-in editor

Gap row in `docs/gaps.md`: "PNG parity goldens | Planned". Today the `egui_kittest` tests find
controls by accessible name and click them, but no picture is compared (see the module comment
of `crates/organcraft-app/src/tests.rs`). A layout or colour regression, such as light grey on
white, a clipped label or an overlapping panel, passes every test. Goldens catch that.

## What exists

- `crates/organcraft-app/Cargo.toml` already has
  `egui_kittest = { version = "0.37", features = ["wgpu", "snapshot"] }` as a dev-dependency.
- `crates/organcraft-app/src/tests.rs`:
  - `demo()` builds a small `Snapshot` (two manuals and a pedal, one coupler, one tremulant,
    one enclosure).
  - `console_harness(skin)` draws `console::console` with `SKINS[skin]` at 1500x900.
- `crates/organcraft-clap/src/editor.rs` (tests at the bottom, around line 672) builds a harness
  for the plug-in editor's `View`.
- Skins: `crates/organcraft-app/src/skins.rs` (`SKINS`; find which index is light and which
  dark).
- CI (`.github/workflows/ci.yml`): `gate` and `test-windows` on windows-latest,
  `test-macos` runs the app tests too, `test-linux` excludes the app.

## Read first

The egui_kittest 0.37 documentation for `Harness::snapshot`, `try_snapshot`,
`SnapshotOptions` (threshold, failed-pixel count) and the `UPDATE_SNAPSHOTS` environment
variable. Use docs.rs for the exact version in `Cargo.lock`; do not assume the API from
memory.

## Work

1. Snapshots, each in a dark and a light skin, at a fixed size and `pixels_per_point = 1.0`:
   - Console with `demo()` (keys held, one stop drawn).
   - Console of the empty state, with no organ, as `main.rs` draws it around line 1261 (the
     tonewheel keyboard and its hint). If that drawing is not reachable as a function, factor
     the smallest piece out into a `pub(crate) fn` without changing what it draws.
   - The MIDI page with two fake ports and two bindings. If the page needs the whole
     `OrganCraftApp`, check how other tests in `tests.rs` or `voice_panel.rs` build one; if
     none can, snapshot the bindings section only and say so in your report.
   - The plug-in editor: the tonewheel view (no organ) and a view with the synthetic organ's
     stops. Put these in the clap crate, next to its existing harness.
   Name files `<area>_<state>_<skin>.png`, e.g. `console_demo_dark.png`. Store them where
   egui_kittest puts them by default (`tests/snapshots/` of each crate) and commit them.
2. **Platform.** Pixels differ between GPU drivers and operating systems. Compare goldens
   only on Windows. Gate the snapshot tests with `#[cfg(windows)]`, or keep them running
   elsewhere but call the variant that renders without comparing; pick one and write down why.
   On a machine with no usable wgpu adapter the test must not fail silently green. It either
   uses egui_kittest's software fallback or is `#[ignore]` with a reason, and the report says
   which. Check that `windows-latest` in GitHub Actions can render. If you cannot check it,
   say so: the lead agent will push and look at CI.
3. **Threshold.** Start from egui_kittest's default and loosen only with a measured reason. A
   threshold that would pass a swapped text colour is too loose. Prove it: temporarily change a
   text colour in one skin, see the snapshot fail, change it back, and put the failure message
   in your report.
4. **Contrast check.** The fleet rule is no light grey text on white in light mode.
   `shell::weakest_contrast(skin)` already exists (`pages.rs` uses it). Add a test that every
   skin's weakest text/background pair is at least 4.5:1 (WCAG AA). If a skin fails today, do
   not change its colours; report the pair and the ratio, mark the test `#[ignore]` with that
   reason, and list it in `gaps.md`.
5. **Docs.** `docs/DEVELOPMENT.md`: how to run and how to accept new goldens
   (`$env:UPDATE_SNAPSHOTS = "1"; cargo test -p organcraft-app`), and that a golden change in a
   pull request must be looked at, not just accepted. `docs/SCREENSHOTS.md`: the goldens are
   test fixtures, not README screenshots (those come from `scripts/screenshots.py`).

## Done means

- The snapshot tests pass on Goliath, and the colour experiment showed they fail on a real
  change.
- `cargo xtask ci` is green (it runs the app tests on Windows).
- `gaps.md` row rewritten with what is covered and what is not (pages without a golden).
- DEVELOPMENT, SCREENSHOTS and CHANGELOG are updated.
- The PNG files are listed in your report with their sizes. Keep each under about 300 KB; a
  1500x900 egui frame is usually far below that.
