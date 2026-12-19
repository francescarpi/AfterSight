//! Where a coding agent's review requests are shown: in the app's window, or in the terminal
//! (`aftersight tui`). The user's choice is a small file next to eframe's storage, read by the
//! agent's side (`aftersight mcp`, `aftersight wait`), which runs without the app. Not in
//! eframe's `app.ron`: the app writes that file whole and would undo a change made meanwhile.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReviewIn {
    #[default]
    Window,
    Terminal,
}

const FILE: &str = "review-in";

impl ReviewIn {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "window" | "app" => Some(ReviewIn::Window),
            "terminal" | "tui" => Some(ReviewIn::Terminal),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ReviewIn::Window => "window",
            ReviewIn::Terminal => "terminal",
        }
    }

    fn dir() -> Option<PathBuf> {
        eframe::storage_dir("aftersight")
    }

    /// The user's choice (the window if none was made).
    pub fn load() -> Self {
        Self::dir().map(|d| Self::load_from(&d)).unwrap_or_default()
    }

    pub fn save(self) -> Result<(), String> {
        let dir = Self::dir().ok_or("no folder for the settings")?;
        self.save_to(&dir)
    }

    fn load_from(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(FILE)).ok().and_then(|s| Self::parse(s.trim())).unwrap_or_default()
    }

    fn save_to(self, dir: &Path) -> Result<(), String> {
        let write = || {
            std::fs::create_dir_all(dir)?;
            std::fs::write(dir.join(FILE), format!("{}\n", self.name()))
        };
        write().map_err(|e: std::io::Error| format!("could not save the setting: {e}"))
    }
}

/// The command the user runs to review `root` in the terminal: this same binary, so it works
/// when `aftersight` is not on the PATH (as in the macOS bundle).
pub fn tui_command(root: &Path) -> String {
    let file = binary_file();
    let exe = crate::cli::own_path().ok().filter(|e| e.file_name().is_some_and(|n| *n == *file));
    format!("{} tui {}", program(exe, which(&file)), quote(&root.to_string_lossy()))
}

/// The binary's file name: `aftersight`, or `aftersight.exe` on Windows.
fn binary_file() -> String {
    format!("aftersight{}", std::env::consts::EXE_SUFFIX)
}

/// How to call `exe`: by name when it is the `aftersight` on the PATH (`found`), however
/// either was reached; else by its path.
fn program(exe: Option<PathBuf>, found: Option<PathBuf>) -> String {
    let same = |exe: &Path| exe.canonicalize().ok().is_some_and(|e| found.as_deref() == Some(e.as_path()));
    match exe {
        // PowerShell runs a quoted path only after `&`.
        Some(exe) if !same(&exe) => match quote(&exe.to_string_lossy()) {
            quoted if cfg!(windows) && quoted.starts_with('"') => format!("& {quoted}"),
            plain => plain,
        },
        _ => "aftersight".to_owned(),
    }
}

/// `name` as found on the PATH.
fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file()).and_then(|p| p.canonicalize().ok())
}

/// Quoted for the shell if it needs it: a POSIX shell, or on Windows PowerShell and `cmd`
/// (double quotes, which a Windows path cannot contain).
fn quote(s: &str) -> String {
    let plain = if cfg!(windows) { r"/\._-+:@~" } else { "/._-+:@" };
    if s.chars().all(|c| c.is_ascii_alphanumeric() || plain.contains(c)) {
        s.to_owned()
    } else if cfg!(windows) {
        format!("\"{s}\"")
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    /// The binary on the PATH is named as `aftersight`, however it was reached.
    #[test]
    fn the_binary_on_the_path_is_called_by_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(binary_file());
        std::fs::write(&exe, "").unwrap();
        let found = Some(exe.canonicalize().unwrap());
        let reached = PathBuf::from(format!("{}//{}", dir.path().display(), binary_file()));
        assert_eq!(program(Some(reached), found.clone()), "aftersight");
        let other = dir.path().join("elsewhere").join(binary_file());
        assert_eq!(program(Some(other.clone()), found), other.to_string_lossy());
        assert_eq!(program(Some(exe), None), dir.path().join(binary_file()).to_string_lossy());
    }

    use super::*;

    #[test]
    fn saved_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(ReviewIn::load_from(dir.path()), ReviewIn::Window, "the window by default");
        ReviewIn::Terminal.save_to(&dir.path().join("new")).unwrap();
        assert_eq!(ReviewIn::load_from(&dir.path().join("new")), ReviewIn::Terminal);
        std::fs::write(dir.path().join(FILE), "nonsense").unwrap();
        assert_eq!(ReviewIn::load_from(dir.path()), ReviewIn::Window);
    }

    #[test]
    fn names() {
        for r in [ReviewIn::Window, ReviewIn::Terminal] {
            assert_eq!(ReviewIn::parse(r.name()), Some(r));
        }
        assert_eq!(ReviewIn::parse("tui"), Some(ReviewIn::Terminal));
        assert_eq!(ReviewIn::parse("x"), None);
    }

    #[test]
    #[cfg(unix)]
    fn quotes_for_the_shell() {
        assert_eq!(quote("/a/b-c.d"), "/a/b-c.d");
        assert_eq!(quote("/Applications/My App/it's"), r"'/Applications/My App/it'\''s'");
        assert!(tui_command(Path::new("/my repo")).ends_with(" tui '/my repo'"));
    }

    #[test]
    #[cfg(windows)]
    fn quotes_for_powershell() {
        assert_eq!(quote(r"C:\Users\RUNNER~1\a-b.d"), r"C:\Users\RUNNER~1\a-b.d");
        assert_eq!(quote(r"C:\Program Files\it's"), r#""C:\Program Files\it's""#);
        assert_eq!(program(Some(r"C:\Program Files\aftersight.exe".into()), None), r#"& "C:\Program Files\aftersight.exe""#);
        assert!(tui_command(Path::new(r"C:\my repo")).ends_with(r#" tui "C:\my repo""#));
    }
}
