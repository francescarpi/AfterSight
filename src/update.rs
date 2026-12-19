//! Keeps the installed app up to date from its GitHub releases (macOS only, for now).
//!
//! It looks for a newer release and, only when the user asks, downloads it and checks that it
//! is signed by us. Then it waits until the user asks again to put it in place of the running
//! app and restart. The tools are the ones
//! that come with macOS: `curl`, `ditto` and `codesign`.
//!
//! What is updated is what is running (`Target`): the whole app when this binary is inside
//! `AfterSight.app`, or the binary alone when it was installed by itself (for the terminal).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui;
use serde_json::Value;

use crate::worker::Waker;

const LATEST: &str = "https://api.github.com/repos/francescarpi/aftersight/releases/latest";
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// What a download must be to be installed: our app, signed with our Developer ID.
const SIGNED_BY_US: &str = "=identifier \"dev.aftersight.app\" and anchor apple generic \
    and certificate 1[field.1.2.840.113635.100.6.2.6] exists \
    and certificate leaf[field.1.2.840.113635.100.6.1.13] exists \
    and certificate leaf[subject.OU] = \"47GGFX8TB6\"";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// Its page on GitHub, with the notes.
    pub page: String,
    /// The zip with the app.
    download: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    /// The user asked to look for updates.
    Checking,
    UpToDate,
    Available(Release),
    Downloading(Release),
    /// Downloaded and checked: installed when the user says so.
    Ready(Release),
    Installing(Release),
    /// In place: the app has to restart.
    Installed(Release),
    /// What went wrong, and the release that could not be installed, if it got that far.
    Failed(String, Option<Release>),
    /// This is the first run after an update.
    Updated,
}

/// What gets updated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// `AfterSight.app`, with this binary inside.
    App(PathBuf),
    /// This binary, installed by itself (for the terminal version).
    Binary(PathBuf),
}

impl Target {
    /// What is running, if it can be updated: not a build of `cargo` (in `target/debug` or
    /// `target/release`), nor one that `cargo install` or Homebrew look after, nor on systems
    /// without releases. Links are followed, so a link to
    /// the app's binary updates the app and stays a link.
    pub fn of_this() -> Option<Self> {
        let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then(|| Self::of(&exe)).flatten()
    }

    fn of(exe: &Path) -> Option<Self> {
        if let Some(bundle) = crate::cli::bundle_of(exe) {
            return Some(Target::App(bundle.to_owned()));
        }
        let dir = exe.parent()?;
        let built = dir.parent().is_some_and(|p| p.file_name().is_some_and(|n| n == "target"));
        let managed = dir.ends_with(".cargo/bin") || exe.components().any(|c| c.as_os_str() == "Cellar");
        (!built && !managed).then(|| Target::Binary(exe.to_owned()))
    }

    /// The file or folder replaced.
    fn path(&self) -> &Path {
        match self {
            Target::App(p) | Target::Binary(p) => p,
        }
    }

    /// The release asset with it.
    fn asset(&self, version: &str) -> String {
        match self {
            Target::App(_) => format!("AfterSight-{version}-macos-arm64.zip"),
            Target::Binary(_) => format!("aftersight-cli-{version}-macos-arm64.zip"),
        }
    }

    /// Where a download waits to be installed. Next to what it replaces: moving it into place
    /// is then a rename, all or nothing.
    fn staging(&self) -> PathBuf {
        match self {
            Target::App(p) => p.with_file_name(".AfterSight-update"),
            Target::Binary(p) => p.with_file_name(".aftersight-update"),
        }
    }

    /// The downloaded copy, inside `staging`.
    fn staged(&self) -> PathBuf {
        match self {
            Target::App(_) => self.staging().join("new/AfterSight.app"),
            Target::Binary(_) => self.staging().join("new/aftersight"),
        }
    }

    /// The binary that runs, inside what is replaced.
    fn binary(&self, at: &Path) -> PathBuf {
        match self {
            Target::App(_) => at.join("Contents/MacOS/aftersight"),
            Target::Binary(_) => at.to_owned(),
        }
    }
}

pub struct Updates {
    pub state: State,
    /// What is updated; `None` when there is nothing to update (`cargo run`, other systems).
    target: Option<Target>,
    next_check: Instant,
    /// The answer of the thread at work.
    work: Option<mpsc::Receiver<State>>,
    wake: Waker,
}

impl Updates {
    pub fn new(ctx: &egui::Context) -> Self {
        let ctx = ctx.clone();
        Self::with(Target::of_this(), std::sync::Arc::new(move || ctx.request_repaint()))
    }

    /// Updates of `target`, for any frontend: `wake` is called when an answer arrives.
    pub fn with(target: Option<Target>, wake: Waker) -> Self {
        // Downloaded by a run that ended without installing it.
        if let Some(target) = &target {
            let _ = std::fs::remove_dir_all(target.staging());
        }
        Updates { state: State::Idle, target, next_check: Instant::now(), work: None, wake }
    }

    /// Whether this copy of the app can be updated.
    pub fn possible(&self) -> bool {
        self.target.is_some()
    }

    /// The binary to run after an update: the one in place of this one.
    pub fn binary(&self) -> Option<PathBuf> {
        self.target.as_ref().map(|t| t.binary(t.path()))
    }

    /// Take the answers, and look for updates when it is time (if `automatic`).
    pub fn tick(&mut self, automatic: bool) {
        if let Some(state) = self.work.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.work = None;
            self.state = state;
        }
        if automatic && self.next_check <= Instant::now() {
            self.check(false);
        }
    }

    /// Look for a newer release. Unless the user `asked`, only finding one shows.
    pub fn check(&mut self, asked: bool) {
        self.next_check = Instant::now() + CHECK_EVERY;
        if !self.possible() || self.work.is_some() || matches!(self.state, State::Ready(_) | State::Installed(_)) {
            return;
        }
        let before = self.state.clone();
        if asked {
            self.state = State::Checking;
        }
        let target = self.target.clone().expect("checked above");
        self.start(move || match latest(&target) {
            Ok(Some(release)) => State::Available(release),
            Ok(None) if asked => State::UpToDate,
            Err(e) if asked => State::Failed(e, None),
            _ => before,
        });
    }

    /// Download the release on offer.
    pub fn download(&mut self) {
        let (State::Available(release), Some(target), None) = (&self.state, &self.target, &self.work) else { return };
        let (release, target) = (release.clone(), target.clone());
        self.state = State::Downloading(release.clone());
        self.start(move || match download(&release, &target) {
            Ok(()) => State::Ready(release),
            Err(e) => State::Failed(e, Some(release)),
        });
    }

    /// Install the downloaded release; the app restarts right after.
    pub fn install(&mut self) {
        let (State::Ready(release), Some(target), None) = (&self.state, &self.target, &self.work) else { return };
        let (release, target) = (release.clone(), target.clone());
        self.state = State::Installing(release.clone());
        self.start(move || match install(&release, &target) {
            Ok(()) => State::Installed(release),
            Err(e) => State::Failed(e, Some(release)),
        });
    }

    fn start(&mut self, job: impl FnOnce() -> State + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let wake = self.wake.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            wake();
        });
        self.work = Some(rx);
    }

    /// Open the app again once this process has ended.
    pub fn reopen_after_exit(&self) {
        let Some(target) = &self.target else { return };
        let script = "pid=$1; shift; while kill -0 \"$pid\" 2>/dev/null; do sleep 0.1; done; exec \"$@\"";
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script, "sh", &std::process::id().to_string()]);
        match target {
            Target::App(bundle) => {
                command.args(["open", "-n"]);
                // Tests run with their own settings and socket: the new app must get them too.
                if cfg!(debug_assertions) {
                    for name in ["HOME", "AFTERSIGHT_SOCKET"] {
                        if let Ok(value) = std::env::var(name) {
                            command.arg("--env").arg(format!("{name}={value}"));
                        }
                    }
                }
                command.arg(bundle);
            }
            // The binary by itself; with no path, it opens the repositories saved to reopen.
            Target::Binary(binary) => {
                command.arg(binary);
            }
        }
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // Its own process group: it must outlive us.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let _ = command.spawn();
    }
}

impl Drop for Updates {
    /// Closed without installing what was downloaded.
    fn drop(&mut self) {
        if let Some(target) = &self.target {
            let _ = std::fs::remove_dir_all(target.staging());
        }
    }
}

/// The latest release, if it is newer than this app and has a download for `target`.
fn latest(target: &Target) -> Result<Option<Release>, String> {
    let url = match std::env::var("AFTERSIGHT_RELEASES") {
        Ok(url) if cfg!(debug_assertions) => url,
        _ => LATEST.to_owned(),
    };
    let json = run(curl(&url).args(["--max-time", "30"]), "could not reach GitHub")?;
    parse(&json, CURRENT, target)
}

fn parse(json: &str, current: &str, target: &Target) -> Result<Option<Release>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("unexpected answer from GitHub: {e}"))?;
    let tag = v["tag_name"].as_str().ok_or("unexpected answer from GitHub: no version")?;
    let version = tag.strip_prefix('v').unwrap_or(tag);
    if !newer(version, current) {
        return Ok(None);
    }
    let name = target.asset(version);
    let asset = v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == name.as_str());
    // Released, but not for this system (or still uploading).
    let Some(download) = asset.and_then(|a| a["browser_download_url"].as_str()) else { return Ok(None) };
    Ok(Some(Release {
        version: version.to_owned(),
        page: v["html_url"].as_str().unwrap_or("https://github.com/francescarpi/aftersight/releases").to_owned(),
        download: download.to_owned(),
    }))
}

/// Both like "1.2.3"; anything else is never newer.
fn newer(version: &str, than: &str) -> bool {
    let numbers = |v: &str| -> Option<[u64; 3]> {
        let n: Vec<u64> = v.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
        n.try_into().ok()
    };
    matches!((numbers(version), numbers(than)), (Some(a), Some(b)) if a > b)
}

/// Download `release` next to what `target` replaces and check it. If anything fails, nothing
/// is left.
fn download(release: &Release, target: &Target) -> Result<(), String> {
    let dir = target.staging();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).map_err(|e| format!("cannot write in {}: {e}", dir.with_file_name("").display()))?;
    let zip = dir.join("download.zip");
    let result = run(curl(&release.download).args(["--max-time", "900", "--output"]).arg(&zip), "could not download it")
        .and_then(|_| run(Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(&zip).arg(dir.join("new")), "could not unpack it"))
        .and_then(|_| check(&target.staged(), target, release));
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result
}

/// Replace what `target` is with the copy downloaded before. If anything fails, it stays as
/// it was.
fn install(release: &Release, target: &Target) -> Result<(), String> {
    let dir = target.staging();
    let new = target.staged();
    // Again: it may have been waiting for days.
    let result = check(&new, target, release).and_then(|_| swap(&new, target.path(), &dir.join("old")));
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// Whether `new` (the app or the binary) is signed by us and is the version of `release`.
fn check(new: &Path, target: &Target, release: &Release) -> Result<(), String> {
    run(
        Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict", "-R", SIGNED_BY_US]).arg(new),
        "the download is not signed by AfterSight's developer",
    )?;
    // Signed by us, but is it what the release says? Also proves that it runs here.
    let version = run(Command::new(target.binary(new)).arg("--version"), "the new version does not run")?;
    if version.trim() != format!("aftersight {}", release.version) {
        return Err(format!("the download is not version {} but \"{}\"", release.version, version.trim()));
    }
    Ok(())
}

/// Put `new` where `bundle` (the app or the binary) is, which goes to `old`; undone if the
/// second half fails.
fn swap(new: &Path, bundle: &Path, old: &Path) -> Result<(), String> {
    let failed = |e| format!("could not replace {}: {e}", bundle.display());
    std::fs::rename(bundle, old).map_err(failed)?;
    std::fs::rename(new, bundle).map_err(|e| {
        let _ = std::fs::rename(old, bundle);
        failed(e)
    })
}

fn curl(url: &str) -> Command {
    let protocols = if cfg!(debug_assertions) { "=https,file" } else { "=https" };
    let mut c = Command::new("/usr/bin/curl");
    c.args(["--fail", "--silent", "--show-error", "--location", "--proto", protocols, "--proto-redir", "=https"]);
    c.args(["--user-agent", "AfterSight", "--url", url]);
    c
}

/// The output of `command`, or `problem` and what it said.
fn run(command: &mut Command, problem: &str) -> Result<String, String> {
    let out = command.stdin(Stdio::null()).output().map_err(|e| format!("{problem}: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let error = String::from_utf8_lossy(&out.stderr);
    Err(format!("{problem}: {}", error.trim().lines().last().unwrap_or("unknown error")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("0.3.0", "0.2.9"));
        assert!(newer("0.10.0", "0.9.0"));
        assert!(newer("1.0.0", "0.99.99"));
        for v in ["0.2.0", "0.1.9", "", "0.3", "0.3.0-beta", "x.y.z", "0.3.0.1"] {
            assert!(!newer(v, "0.2.0"), "{v}");
        }
    }

    #[test]
    fn reads_the_release() {
        let json = |asset: &str| {
            format!(r#"{{"tag_name":"v0.3.0","html_url":"https://p","assets":[{{"name":"{asset}","browser_download_url":"https://d"}}]}}"#)
        };
        let app = Target::App("/Applications/AfterSight.app".into());
        let binary = Target::Binary("/usr/local/bin/aftersight".into());
        let ours = json("AfterSight-0.3.0-macos-arm64.zip");
        let release = Release { version: "0.3.0".into(), page: "https://p".into(), download: "https://d".into() };
        assert_eq!(parse(&ours, "0.2.0", &app), Ok(Some(release.clone())));
        assert_eq!(parse(&ours, "0.3.0", &app), Ok(None));
        assert_eq!(parse(&ours, "0.2.0", &binary), Ok(None), "the app is not the binary");
        assert_eq!(parse(&json("aftersight-cli-0.3.0-macos-arm64.zip"), "0.2.0", &binary), Ok(Some(release)));
        assert_eq!(parse(&json("AfterSight-0.3.0-linux.tar.gz"), "0.2.0", &app), Ok(None));
        assert!(parse("<html>", "0.2.0", &app).is_err());
        assert!(parse(r#"{"message":"rate limit"}"#, "0.2.0", &app).is_err());
    }

    #[test]
    fn what_is_updated() {
        // Bundles exist on macOS only; elsewhere that path is a binary like any other.
        let in_bundle = Path::new("/Applications/AfterSight.app/Contents/MacOS/aftersight");
        let bundle = if cfg!(target_os = "macos") { Target::App("/Applications/AfterSight.app".into()) } else { Target::Binary(in_bundle.into()) };
        assert_eq!(Target::of(in_bundle), Some(bundle));
        assert_eq!(Target::of(Path::new("/Users/me/.local/bin/aftersight")), Some(Target::Binary("/Users/me/.local/bin/aftersight".into())));
        for built in [
            "/code/aftersight/target/debug/aftersight",
            "/code/aftersight/target/release/aftersight",
            "/Users/me/.cargo/bin/aftersight",
            "/opt/homebrew/Cellar/aftersight/0.6.0/bin/aftersight",
        ] {
            assert_eq!(Target::of(Path::new(built)), None, "{built}");
        }
    }

    /// An app that anybody could have made is not installed, and the one there stays.
    #[test]
    #[cfg(target_os = "macos")]
    fn refuses_what_is_not_ours() {
        let dir = tempfile::tempdir().unwrap();
        let app = |at: &Path, says: &str| {
            let exe = at.join("Contents/MacOS/aftersight");
            std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
            std::fs::write(&exe, format!("#!/bin/sh\necho {says}\n")).unwrap();
            exe
        };
        let installed = dir.path().join("Apps/AfterSight.app");
        let target = Target::App(installed.clone());
        let exe = app(&installed, "old");
        let fake = dir.path().join("AfterSight.app");
        app(&fake, "aftersight 9.9.9");
        let zip = dir.path().join("app.zip");
        run(Command::new("/usr/bin/ditto").args(["-c", "-k", "--keepParent"]).arg(&fake).arg(&zip), "zip").unwrap();

        let release = |file: &Path| Release {
            version: "9.9.9".into(),
            page: String::new(),
            download: format!("file://{}", file.display()),
        };
        let error = download(&release(&zip), &target).unwrap_err();
        assert!(error.contains("not signed"), "{error}");
        // Nor one changed after it was downloaded.
        app(&target.staged(), "aftersight 9.9.9");
        let error = install(&release(&zip), &target).unwrap_err();
        assert!(error.contains("not signed"), "{error}");
        let error = download(&release(&dir.path().join("missing.zip")), &target).unwrap_err();
        assert!(error.contains("could not download"), "{error}");
        assert!(std::fs::read_to_string(exe).unwrap().contains("old"));
        assert_eq!(std::fs::read_dir(installed.parent().unwrap()).unwrap().count(), 1, "nothing left behind");
    }

    /// The same for a binary installed by itself.
    #[test]
    #[cfg(target_os = "macos")]
    fn refuses_a_binary_that_is_not_ours() {
        let dir = tempfile::tempdir().unwrap();
        let installed = dir.path().join("bin/aftersight");
        std::fs::create_dir_all(installed.parent().unwrap()).unwrap();
        std::fs::write(&installed, "old").unwrap();
        let fake = dir.path().join("aftersight");
        std::fs::write(&fake, "#!/bin/sh\necho aftersight 9.9.9\n").unwrap();
        let zip = dir.path().join("cli.zip");
        run(Command::new("/usr/bin/ditto").args(["-c", "-k"]).arg(&fake).arg(&zip), "zip").unwrap();
        let release = Release { version: "9.9.9".into(), page: String::new(), download: format!("file://{}", zip.display()) };
        let target = Target::Binary(installed.clone());
        let error = download(&release, &target).unwrap_err();
        assert!(error.contains("not signed"), "{error}");
        assert_eq!(std::fs::read_to_string(&installed).unwrap(), "old");
        assert_eq!(std::fs::read_dir(installed.parent().unwrap()).unwrap().count(), 1, "nothing left behind");
    }

    #[test]
    fn a_failed_swap_is_undone() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = dir.path().join("A.app");
        std::fs::create_dir(&bundle).unwrap();
        assert!(swap(&dir.path().join("missing"), &bundle, &dir.path().join("old")).is_err());
        assert!(bundle.is_dir());
    }
}
