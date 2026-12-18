<p align="center">
  <img src="assets/icon.png" width="96" alt="AfterSight logo">
</p>

<h1 align="center">AfterSight</h1>

<p align="center">A fast desktop app to review the changes in a git repository, file by file.</p>

<p align="center">
  <a href="https://github.com/francescarpi/aftersight/releases/latest"><img src="https://img.shields.io/github/v/release/francescarpi/aftersight" alt="Latest release"></a>
  <a href="https://github.com/francescarpi/aftersight/releases/latest"><img src="https://img.shields.io/github/downloads/francescarpi/aftersight/latest/total?label=latest%20release%20downloads" alt="Downloads of the latest release"></a>
  <a href="https://github.com/francescarpi/aftersight/releases"><img src="https://img.shields.io/github/downloads/francescarpi/aftersight/total?label=total%20downloads" alt="Total downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/francescarpi/aftersight" alt="MIT license"></a>
</p>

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
- **Works with coding agents**: an agent asks for a review, waits until you have reviewed
  every file or sent it comments, and only then suggests committing (see below).
- **One window per repository**: open as many as you like (File → Open…, ⌘O), with
  File → Open Recent for the last 5. The last repository opens again on the next start.
- **Auto-refresh** every 2 seconds, in the background; the scroll position is kept.
- **Fast**: git and highlighting run on background threads, diffs are cached and the
  neighbouring files are prefetched.
- **Keyboard driven** (see below).
- **Updates itself** (macOS app): it tells you when there is a new version, and installs it
  when you click.
- **Themes**: AfterSight Dark and Light, Dracula, Nord, Catppuccin (Latte, Frappé,
  Macchiato, Mocha), Solarized and Gruvbox (Dark and Light), Tokyo Night, One Dark, High Contrast
  and Amber Phosphor.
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
aftersight tui [PATH]                  # the terminal version (default: the current folder)
```

### In the terminal

`aftersight tui` shows the same review in the terminal, with the theme chosen in the app: the
files to review and reviewed, the diff with its syntax colors, and the same marks and comments
(they are shared with the app). It works with coding agents just like the window, and closes by
itself once the agent knows how the review ended.

![aftersight tui reviewing the same project: an agent waiting, two files reviewed and a comment on two lines](docs/screenshot-tui.png)

It is the same `aftersight` binary as the app's. To use only the terminal, each release also has
the binary by itself (`aftersight-cli-<version>-macos-arm64.zip`, Apple Silicon): unzip it
somewhere on your `PATH`, such as `~/.local/bin`. Either way it looks for new versions like the
app does, and a bar tells you when there is one: `U` downloads it, and `U` again puts it in
place and starts it with the same review open.

| Key | Action |
|---|---|
| `n` / `p` | Next / previous file |
| `j` / `k` (or `↓` / `↑`) | Move the line cursor (`g` / `G` first / last) |
| `Space`, `Ctrl+D` / `Ctrl+U`, `PageDown` / `PageUp` | Scroll by a page or half |
| `h` / `l` (or `←` / `→`) | Scroll sideways |
| `1` / `2` / `3`, `Tab` | Scope: All, Staged, Unstaged |
| `v` | Toggle unified / side-by-side view |
| `e` / `E` | On a hunk header: show 20 more unchanged lines / all of them |
| `/` | Filter files (`↑`/`↓` move between them, `Enter` done, `Esc` later clears it) |
| `r` | Mark the file as reviewed |
| `V` | Pick lines from the cursor (move it to take more, `Esc` to cancel) |
| `c` | Comment on the picked lines, or on the file |
| `Shift+C` | Comment on the whole change |
| `L` | List the comments, to open one again |
| `Esc` | Close a comment (it is kept; an empty one is removed) |
| `s` | Reduce the sidebar to the progress and a mark per file, or expand it |
| `t` | Theme: try them with `j`/`k`, keep one with `Enter` |
| `U` | Update AfterSight, when a new version is out |
| `?` | Every key |
| `Ctrl+R`, `q` | Refresh, quit |

The mouse scrolls the diff, picks files, and a drag over the diff picks lines (side by side, on
the half you click); a click on a section or folder folds it. The view, theme and sidebar you
choose in the terminal are kept for next time; until you choose them, it uses the app's. It needs a
terminal with 24-bit color.

### Keyboard shortcuts

| Key | Action |
|---|---|
| `n` / `p` (or `Ctrl+N` / `Ctrl+P`) | Next / previous file |
| `j` / `k` (or `↓` / `↑`) | Scroll the diff down / up |
| `h` / `l` (or `←` / `→`) | Scroll the diff left / right |
| `r` | Mark the file as reviewed (and jump to the next one to review) |
| `c` | Comment on the file, to request changes from a coding agent |
| `Shift+C` | Comment on the whole change |
| `v` | Toggle unified / side-by-side view |
| `⌘S` | Reduce the sidebar to a strip with the progress, or expand it |
| `⌘P` | Filter files (`Esc` leaves the filter) |
| `⌘R` | Refresh |
| `⌘O` | Open a repository (in a new window if this one already shows one) |
| `⌘W` | Close the window (macOS) |
| `⌘,` | Settings |

On Windows and Linux, `⌘` is `Ctrl`.

## Reviewing what a coding agent did

Add AfterSight's MCP server to the agents you have installed (Claude Code, opencode, Codex
CLI, Gemini CLI, GitHub Copilot CLI, Cursor). It asks which ones:

```sh
/Applications/AfterSight.app/Contents/MacOS/aftersight mcp install
```

Or name them: `aftersight mcp install claude opencode` (`all` for every one found). Run it
from the app you will keep using, since the agents are given its path, and restart them.

From then on, when an agent finishes its changes:

1. It opens the repository in AfterSight (in the app already running, if there is one) and
   waits. A bar in the window says so, with a summary of what it did.
2. You review. `r` marks a file as reviewed. To request changes, click the `+` next to a line
   (drag over the line numbers for several), or comment on the file (`c`) or on the whole
   change (`Shift+C`). Until the review is complete you can still edit or delete them.
3. When every file is marked as reviewed, the window closes by itself and the agent gets all
   your comments, with the code they are on. It makes the changes and opens the app again: the
   files you commented on and the ones it touched are back in *to review*.
4. When everything is reviewed and there are no comments, the agent suggests committing and
   pushing.

To review in the terminal instead of the window, choose it under *Agents' reviews open in* in
the settings (`⌘,`), or run `aftersight review-in terminal` (`window` to go back). The agent
then does not open the window: it asks you to run `aftersight tui`, and if that is already open
on the repository the request shows up there by itself. You can also just tell an agent "I
review in the terminal" for one conversation: it passes that to `request_review`.

Agents cannot mark files as reviewed: only you can. To make sure an agent always asks, add
something like this to your `AGENTS.md` or `CLAUDE.md`:

> After changing files, call AfterSight's `request_review` and then `wait_for_review` until
> the review is complete. Do not suggest a commit before that.

Agents without MCP, and scripts, can use the command line:

```sh
aftersight wait -m "What I changed"   # opens the repository, waits, prints the result
aftersight status                     # how the review is going, without waiting
```

Both exit with 0 when everything is reviewed, 2 if you left comments and 3 if files are still
to review, so `aftersight status` also works as a check before a commit.

## macOS app

Download it from the [latest release](https://github.com/francescarpi/aftersight/releases/latest)
(Apple Silicon), or build it:

```sh
scripts/bundle-macos.sh            # builds target/bundle/AfterSight.app
scripts/bundle-macos.sh --install  # also copies it to /Applications
```

The bundle is signed ad hoc, which is fine for your own Mac. The ones to share are made with
`scripts/release.sh` (see below).

The app looks for new versions on GitHub when it starts and once a day (you can turn that off
in the settings). It downloads one only when you click *Update*, and installs it when you click
*Close and install*, after checking that it is signed by AfterSight's developer. Then restart
the coding agents you have open, so they use the new version too.

When opened from Finder, the app reopens the last repository (or asks for a folder).

## Development

```sh
cargo build
cargo test                                          # unit, git and headless UI tests
cargo test -q time_load -- --ignored --nocapture    # times git / parsing / highlighting
```

To publish a version (maintainer only: it needs the signing certificate), write what changed
under *Unreleased* in [`CHANGELOG.md`](CHANGELOG.md) and run:

```sh
scripts/release.sh 0.2.0 --dry-run   # builds and signs, sends nothing
scripts/release.sh 0.2.0             # tests, signs, notarizes, asks, then tags and publishes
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
