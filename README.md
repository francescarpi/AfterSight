<p align="center">
  <img src="assets/icon.png" width="96" alt="AfterSight logo">
</p>

<h1 align="center">AfterSight</h1>

<p align="center">A fast desktop app to review the changes in a git repository, file by file.</p>

---

AfterSight shows which files changed in a repository and the diff of each one, with syntax
highlighting, unified or side-by-side views, and a way to mark files as **reviewed** so you
always know what is left to read. It is handy for going through what you (or an AI agent)
just changed before committing.

Written in Rust with [egui](https://github.com/emilk/egui). It talks to git through the `git`
command line, so what you see is exactly what `git diff` shows.

![AfterSight showing the changes of a small Rust project, with two files already reviewed](docs/screenshot.png)

## Features

- **Three scopes**: *All* (working tree vs `HEAD`), *Staged* and *Unstaged* (including
  untracked files, shown as fully added).
- **Unified and side-by-side views**, with the changed words highlighted inside each line.
- **Expandable context**: the arrows on each hunk header (and under the last hunk) show 20
  more unchanged lines above or below, like on GitHub; small gaps open in one click.
- **Syntax highlighting** for about 200 languages (syntect with bat's syntax set: TypeScript,
  TSX, TOML, Dockerfile, Swift, Kotlin, Zig, Vue, Terraform…), detected by extension, file name
  or shebang.
- **Reviewed marks**: mark a file as reviewed and it moves to its own section with a progress
  bar. If the file changes again, the mark is dropped and the file is flagged as *changed
  since review*. Marks are stored inside `.git`, so your working tree stays clean.
- **One window per repository**: open as many as you like (File → Open…, ⌘O), with
  File → Open Recent for the last 5. The last repository opens again on the next start.
- **Auto-refresh** every 2 seconds, in the background; the scroll position is kept.
- **Fast**: git and highlighting run on background threads, diffs are cached and the
  neighbouring files are prefetched.
- **Keyboard driven** (see below).
- **Themes**: AfterSight Dark and Light, Dracula, Nord, Catppuccin (Latte, Frappé,
  Macchiato, Mocha) and Solarized Dark and Light.
- **Fonts and sizes**: pick any installed font for the interface and any monospaced one for
  code; Inter and Fira Code are built in.

## Requirements

- `git` installed and on the `PATH`.
- To build: a recent stable Rust toolchain (edition 2024).

Tested on macOS so far; Windows and Linux should work but are not tested yet.

## Usage

```sh
cargo run --release -- /path/to/repo   # open a repository (any subfolder works)
cargo run --release                    # no path: reopens the last repository, or asks for one
```

### Keyboard shortcuts

| Key | Action |
|---|---|
| `Ctrl+N` / `Ctrl+P` | Next / previous file |
| `n` / `p` | Next / previous hunk |
| `j` / `k` (or `↓` / `↑`) | Scroll the diff down / up |
| `h` / `l` (or `←` / `→`) | Scroll the diff left / right |
| `r` | Mark the file as reviewed (and jump to the next one to review) |
| `v` | Toggle unified / side-by-side view |
| `⌘P` | Filter files (`Esc` leaves the filter) |
| `⌘R` | Refresh |
| `⌘O` | Open a repository (in a new window if this one already shows one) |
| `⌘W` | Close the window (macOS) |
| `⌘,` | Settings |

On Windows and Linux, `⌘` is `Ctrl`.

## macOS app

```sh
scripts/bundle-macos.sh              # builds target/bundle/AfterSight.app
scripts/bundle-macos.sh --universal  # Apple Silicon + Intel
scripts/bundle-macos.sh --install    # also copies it to /Applications
```

The bundle is signed ad hoc, which is fine for your own Mac. Sharing it with others would
need a Developer ID signature and notarization.

When opened from Finder, the app reopens the last repository (or asks for a folder).

## Development

```sh
cargo build
cargo test                                          # diff parser and review marks tests
cargo test -q time_load -- --ignored --nocapture    # times git / parsing / highlighting
```

See [`AGENTS.md`](AGENTS.md) for the code layout and the design decisions behind it.

## Roadmap

- Watch the file system instead of polling.
- Stage / unstage from the app.
- Test on Windows and Linux.

## Credits

Built-in fonts: [Inter](https://rsms.me/inter/) and
[Fira Code](https://github.com/tonsky/FiraCode), both under the SIL Open Font License
(see `assets/fonts/`).

## License

[MIT](LICENSE). The bundled fonts keep their own license (SIL Open Font License).
