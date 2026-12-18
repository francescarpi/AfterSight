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
    let exe = std::env::current_exe().ok().filter(|e| e.file_name().is_some_and(|n| n == "aftersight"));
    let on_path = exe.as_ref().is_some_and(|e| which("aftersight").as_deref() == Some(e.as_path()));
    let program = match exe {
        Some(exe) if !on_path => quote(&exe.to_string_lossy()),
        _ => "aftersight".to_owned(),
    };
    format!("{program} tui {}", quote(&root.to_string_lossy()))
}

/// `name` as found on the PATH.
fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file()).and_then(|p| p.canonicalize().ok())
}

/// Quoted for a POSIX shell if it needs it.
fn quote(s: &str) -> String {
    if s.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+:@".contains(c)) {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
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
    fn quotes_for_the_shell() {
        assert_eq!(quote("/a/b-c.d"), "/a/b-c.d");
        assert_eq!(quote("/Applications/My App/it's"), r"'/Applications/My App/it'\''s'");
        assert!(tui_command(Path::new("/my repo")).ends_with(" tui '/my repo'"));
    }
}
