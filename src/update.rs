//! Keeps the installed app up to date from its GitHub releases (macOS only, for now).
//!
//! It looks for a newer release, and only when the user asks, downloads it, checks that it
//! is signed by us, puts it in place of the running app and restarts. The tools are the ones
//! that come with macOS: `curl`, `ditto` and `codesign`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui;
use serde_json::Value;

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
    /// In place: the app has to restart.
    Installed(Release),
    /// What went wrong, and the release that could not be installed, if it got that far.
    Failed(String, Option<Release>),
    /// This is the first run after an update.
    Updated,
}

pub struct Updates {
    pub state: State,
    /// The app on disk; `None` when there is nothing to update (`cargo run`, other systems).
    bundle: Option<PathBuf>,
    next_check: Instant,
    /// The answer of the thread at work.
    work: Option<mpsc::Receiver<State>>,
    ctx: egui::Context,
}

impl Updates {
    pub fn new(ctx: &egui::Context) -> Self {
        let bundle = std::env::current_exe().ok().and_then(|exe| crate::cli::bundle_of(&exe).map(Path::to_owned));
        Updates { state: State::Idle, bundle, next_check: Instant::now(), work: None, ctx: ctx.clone() }
    }

    /// Whether this copy of the app can be updated.
    pub fn possible(&self) -> bool {
        self.bundle.is_some()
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
        if !self.possible() || self.work.is_some() || matches!(self.state, State::Installed(_)) {
            return;
        }
        let before = self.state.clone();
        if asked {
            self.state = State::Checking;
        }
        self.start(move || match latest() {
            Ok(Some(release)) => State::Available(release),
            Ok(None) if asked => State::UpToDate,
            Err(e) if asked => State::Failed(e, None),
            _ => before,
        });
    }

    /// Download and install the release on offer.
    pub fn install(&mut self) {
        let (State::Available(release), Some(bundle), None) = (&self.state, &self.bundle, &self.work) else { return };
        let (release, bundle) = (release.clone(), bundle.clone());
        self.state = State::Downloading(release.clone());
        self.start(move || match install(&release, &bundle) {
            Ok(()) => State::Installed(release),
            Err(e) => State::Failed(e, Some(release)),
        });
    }

    fn start(&mut self, job: impl FnOnce() -> State + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
        self.work = Some(rx);
    }

    /// Open the app again once this process has ended.
    pub fn reopen_after_exit(&self) {
        let Some(bundle) = &self.bundle else { return };
        let script = "pid=$1; shift; while kill -0 \"$pid\" 2>/dev/null; do sleep 0.1; done; exec open -n \"$@\"";
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script, "sh", &std::process::id().to_string()]);
        // Tests run with their own settings and socket: the new app must get them too.
        if cfg!(debug_assertions) {
            for name in ["HOME", "AFTERSIGHT_SOCKET"] {
                if let Ok(value) = std::env::var(name) {
                    command.arg("--env").arg(format!("{name}={value}"));
                }
            }
        }
        command.arg(bundle).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // Its own process group: it must outlive us.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let _ = command.spawn();
    }
}

/// The latest release, if it is newer than this app and has a download for it.
fn latest() -> Result<Option<Release>, String> {
    let url = match std::env::var("AFTERSIGHT_RELEASES") {
        Ok(url) if cfg!(debug_assertions) => url,
        _ => LATEST.to_owned(),
    };
    let json = run(curl(&url).args(["--max-time", "30"]), "could not reach GitHub")?;
    parse(&json, CURRENT)
}

fn parse(json: &str, current: &str) -> Result<Option<Release>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("unexpected answer from GitHub: {e}"))?;
    let tag = v["tag_name"].as_str().ok_or("unexpected answer from GitHub: no version")?;
    let version = tag.strip_prefix('v').unwrap_or(tag);
    if !newer(version, current) {
        return Ok(None);
    }
    let name = format!("AfterSight-{version}-macos-arm64.zip");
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

/// Replace `bundle` with the app of `release`. If anything fails, `bundle` stays as it was.
fn install(release: &Release, bundle: &Path) -> Result<(), String> {
    let parent = bundle.parent().ok_or("the app has no folder")?;
    // Next to the app: moving it into place is then a rename, all or nothing.
    let work = parent.join(format!(".AfterSight-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir(&work).map_err(|e| format!("cannot write in {}: {e}", parent.display()))?;
    let result = download(release, &work).and_then(|new| swap(&new, bundle, &work.join("old.app")));
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// Download `release` into `dir` and check it. Returns the new app.
fn download(release: &Release, dir: &Path) -> Result<PathBuf, String> {
    let zip = dir.join("app.zip");
    run(curl(&release.download).args(["--max-time", "900", "--output"]).arg(&zip), "could not download it")?;
    let out = dir.join("new");
    run(Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(&zip).arg(&out), "could not unpack it")?;
    let app = out.join("AfterSight.app");
    run(
        Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict", "-R", SIGNED_BY_US]).arg(&app),
        "the download is not signed by AfterSight's developer",
    )?;
    // Signed by us, but is it what the release says? Also proves that it runs here.
    let version = run(Command::new(app.join("Contents/MacOS/aftersight")).arg("--version"), "the new version does not run")?;
    if version.trim() != format!("aftersight {}", release.version) {
        return Err(format!("the download is not version {} but \"{}\"", release.version, version.trim()));
    }
    Ok(app)
}

/// Put `new` where `bundle` is, which goes to `old`; undone if the second half fails.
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
        let ours = json("AfterSight-0.3.0-macos-arm64.zip");
        let release = Release { version: "0.3.0".into(), page: "https://p".into(), download: "https://d".into() };
        assert_eq!(parse(&ours, "0.2.0"), Ok(Some(release)));
        assert_eq!(parse(&ours, "0.3.0"), Ok(None));
        assert_eq!(parse(&json("AfterSight-0.3.0-linux.tar.gz"), "0.2.0"), Ok(None));
        assert!(parse("<html>", "0.2.0").is_err());
        assert!(parse(r#"{"message":"rate limit"}"#, "0.2.0").is_err());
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
        let error = install(&release(&zip), &installed).unwrap_err();
        assert!(error.contains("not signed"), "{error}");
        let error = install(&release(&dir.path().join("missing.zip")), &installed).unwrap_err();
        assert!(error.contains("could not download"), "{error}");
        assert!(std::fs::read_to_string(exe).unwrap().contains("old"));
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
