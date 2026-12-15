# AGENTS.md

**AfterSight** (formerly "what-ia-did"; binary `aftersight`): desktop app in Rust that shows the git diff of a repository: which files changed and the
diff of each one. Built in small iterations.

## Language

**Everything in the project is in English**: UI text, code, identifiers, comments, docs
(this file included) and commit messages — even when the conversation with the user is in
Spanish.

## How to work

```sh
cargo run -- /path/to/repo   # open that repo (any subfolder works)
cargo run                    # no path: asks for a folder on start
cargo test                   # diff parser tests (src/diff.rs)
cargo test -q time_load -- --ignored --nocapture   # times git / parsing / highlighting
scripts/bundle-macos.sh      # builds target/bundle/AfterSight.app (--universal, --install)
```

- Commit messages: no `Co-Authored-By` trailer (or any other AI attribution).
- The global pre-commit hook asks to confirm the author; it is already approved in this
  repo (`.git/.name_and_email_approved`).
- Before calling something done: `cargo build` with no warnings, `cargo test` green and, if
  the UI changed, run it and look at it (screenshot).

## Layout

| File | What it does |
|---|---|
| `src/main.rs` | Startup: arguments, window (custom title bar on macOS). |
| `src/app.rs` | App state and non-drawing logic: selection, scope, diff cache, hunk jumps, shortcuts. |
| `src/worker.rs` | Background threads: repository status and diff loading/highlighting. |
| `src/git.rs` | Calls to the `git` CLI: status, numstat, branch, last commit, diff of one file. |
| `src/review.rs` | "Reviewed" marks: fingerprints, invalidation and persistence. Has tests. |
| `src/diff.rs` | Unified diff parser → hunks, lines, changed words and rows for the unified / side-by-side views. Has tests. |
| `src/highlight.rs` | Syntax highlighting with syntect and our own theme. |
| `src/theme.rs` | Color palette, fonts and egui style. |
| `src/widgets.rs`, `src/icons.rs` | Buttons, segmented control, status badges, +/− bars, hand-drawn icons. |
| `src/ui/` | Views: `mod.rs` (top and status bars), `sidebar.rs`, `diff_view.rs`. |
| `design/` | Visual reference (`ui-proposal-v1.png`, `logo-proposal-v1.png` and their HTML sources) and the app icon source `icon.svg`. |
| `assets/icon.png` | Window / Dock icon (1024 px, rendered from `design/icon.svg`); also the source of the `.icns`. |
| `scripts/bundle-macos.sh` | Builds the macOS `.app`: release binary, `.icns`, `Info.plist`, ad hoc signature. |
| `assets/fonts/` | Inter and Fira Code (variable fonts) with their OFL licenses; embedded in the binary. |

## Decisions

### Stack
- **GUI: eframe/egui** (0.38). Same as SolidCraft (which vendors its own egui 0.37). The 0.38
  API uses `App::ui(&mut self, ui, frame)` and `egui::Panel::{top,left,…}.show(ui, …)`.
- **Renderer: wgpu** (eframe's default; Metal/DX12/Vulkan). Not `glow` (OpenGL is deprecated
  on macOS).
- **Folder dialog: `rfd`** (native on each platform), always the **async** one
  (`AsyncFileDialog`, awaited with `pollster` on a helper thread; a sheet on macOS). The
  blocking `FileDialog` runs a nested modal loop inside the winit event handler, and quitting
  while it is open aborts the process (winit: "tried to handle event while another event is
  currently being handled").
- **Git through the `git` CLI**, not `git2`/`gix`: no native dependencies to build, and the
  output is exactly what the user sees in a terminal. Requirement: `git` installed.
- **Syntax highlighting: `syntect` with `default-fancy`** (pure-Rust regex, no oniguruma).
  Own theme in `highlight.rs` with the proposal's palette. Diffs over 5,000 lines are not
  highlighted.
- **Dependencies are optimized in debug builds too** (`[profile.dev.package."*"] opt-level = 3`):
  without it syntect takes 150–370 ms per file; with it, 15–40 ms.

### Performance
- **The UI thread never runs git nor highlights code.** `worker.rs` has two threads: one reads
  the repository status, the other loads, parses and highlights diffs. They send events over
  a channel and request a repaint.
- On the diff thread the selected file always goes first, and a new selection drops older
  pending ones (pressing `j` ten times does not queue ten loads).
- **Cache of highlighted diffs** per (file, scope) in `app.rs`: going back to a file is
  instant. It is still re-requested in the background and only replaced if the hash of the
  `git diff` output changed.
- **Prefetch** of the 2 files before and after the selection.
- Each file's scroll position is remembered.
- "Loading…" only shows if loading takes over 150 ms, to avoid flicker.

### Behavior
- The path can be passed as an argument; otherwise a folder is asked for on start. It is
  resolved to the repository root (`git rev-parse --show-toplevel`).
- Three scopes (sidebar tabs):
  - **All**: working tree against `HEAD` (or against the empty tree if there are no commits yet).
  - **Staged**: `git diff --cached`.
  - **Unstaged**: working tree against the index, plus untracked files.
- Untracked files show as fully added (`git diff --no-index /dev/null <f>`).
- **Auto-refresh every 2 s** (`REFRESH_EVERY` in `app.rs`), by polling, in the background. If
  the selected file's diff did not change, it is not re-parsed and the scroll is kept.
- If the selected file disappears, the first visible one gets selected.
- **Settings kept between runs** use eframe's `persistence` feature (`App::save` in `app.rs`,
  stored in eframe's `app.ron`: `~/Library/Application Support/aftersight/` on macOS). For now:
  the diff view mode (unified / side by side). eframe also restores the window size and position.
- Shortcuts: `⌘R` refresh, `⌘O` open, `⌘P` filter, `j/k` (or arrows) file, `n/p` hunk, `r`
  reviewed, `v` toggle view, `Esc` leaves the filter. On Windows/Linux `⌘` is `Ctrl`.

### Reviewed files
- Every changed file can be marked as **reviewed**: `r`, the "Reviewed" button in the file
  header, or the round check box on each sidebar row. Marking the selected file (any of the
  three ways) selects the next file still to review (or the previous one if it was the last).
  Marking another file from the sidebar leaves the selection alone.
- The sidebar splits files into **TO REVIEW** and **REVIEWED** sections (each with its own
  folder tree, both collapsible), with an "N of M reviewed" progress bar above. `j/k` follows
  that order, so pending files come first.
- A mark stores the file's **fingerprint**: hash of the file's blob in the base commit
  (`git diff --raw`) plus its current content (size + mtime above 16 MB). If the fingerprint
  changes, the mark is dropped and the file goes back to TO REVIEW with an amber "changed
  since review" dot. Marks of files that are no longer changed are dropped too.
- Marks are per file, not per scope, and are saved in `<git dir>/aftersight/reviewed`
  (inside `.git`, so the working tree stays clean). The "changed since review" flag is kept in
  memory only.

### Visual design
- Reference: `design/ui-proposal-v1.png`. Dark theme, violet accent `#a78bfa`, green/red for
  added/deleted, amber for modified, blue for untracked. All colors live in `theme.rs`.
- **Typography: Inter (UI) + Fira Code (code)**, embedded in the binary so the app looks the
  same on every platform. Chosen by comparing real screenshots of the app with SF Pro/Mono,
  Inter + JetBrains Mono, Geist and IBM Plex. Fira Code shows ligatures (`->` as `→`).
- **Sizes**: 14 px UI / 13.5 px code. In code, sizes are written for a 13 px base and
  `theme::FONT_SCALE` scales them; to change the overall size, change only that constant (and
  `ROW_H` if code size changes a lot). Always use `theme::ui_font` / `theme::mono`.
- **Logo: an eye** on the violet → blue gradient tile (proposal A in `design/logo-proposal-v1.png`).
  `logo()` in `ui/mod.rs` paints it on the same 100×100 grid as `design/icon.svg`; change both
  together and re-render `assets/icon.png`.
- On macOS the content also covers the (transparent) title bar; the top bar leaves room for
  the traffic lights and is the window's drag area (double click maximizes). The traffic
  lights are centered in the 52 pt top bar with `Frame::set_traffic_lights_position`, called
  every frame (AppKit resets them on each layout); see `TOP_BAR_H` / `TRAFFIC_LIGHTS_LEFT`.
- In egui, `ui.vertical` inside a centered horizontal layout still sticks to the top. To
  center a multi-line block (like the repo name over its path), allocate its exact size and
  paint it (`repo_title` in `ui/mod.rs`).
- The diff is painted with `ScrollArea::show_rows` and fixed-height rows (`ROW_H`), so only
  what is visible gets drawn and jumping to a hunk is arithmetic (`row × ROW_H`).
- Side-by-side view: runs of deleted and added lines are paired row by row; the changed word
  is highlighted by stripping the common prefix and suffix of each pair.

### Packaging
- **macOS: `scripts/bundle-macos.sh`**, only with tools that ship with macOS (`sips`, `iconutil`,
  `lipo`, `codesign`). Bundle id `dev.aftersight.app`; version from `Cargo.toml`. Signed ad hoc:
  good for this Mac; sharing it needs a Developer ID signature + notarization (not done).
- Opened from Finder there is no path argument, so the app asks for a folder.

## Pending / ideas
- Watch the file system (`notify`) instead of polling.
- Horizontal scroll in the side-by-side view (long lines are clipped now).
- Stage / unstage from the app.
- Test on Windows and Linux (only tested on macOS so far).
