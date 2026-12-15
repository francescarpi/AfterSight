//! Thin wrapper over the `git` CLI.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Which changes to look at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    /// Working tree against HEAD (staged + unstaged).
    All,
    /// Index against HEAD.
    Staged,
    /// Working tree against the index (includes untracked files).
    Unstaged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
}

impl Kind {
    pub fn letter(self) -> &'static str {
        match self {
            Kind::Modified => "M",
            Kind::Added => "A",
            Kind::Deleted => "D",
            Kind::Renamed => "R",
            Kind::Untracked => "?",
        }
    }

    fn from_code(c: char) -> Option<Kind> {
        match c {
            'M' | 'T' | 'U' => Some(Kind::Modified),
            'A' => Some(Kind::Added),
            'D' => Some(Kind::Deleted),
            'R' | 'C' => Some(Kind::Renamed),
            '?' => Some(Kind::Untracked),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stats {
    pub added: u32,
    pub deleted: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileEntry {
    pub path: String,
    /// Original path for renames/copies.
    pub orig_path: Option<String>,
    /// Porcelain status letters: index (`x`) and working tree (`y`).
    pub x: char,
    pub y: char,
    stats_all: Option<Stats>,
    stats_staged: Option<Stats>,
    stats_unstaged: Option<Stats>,
}

impl FileEntry {
    pub fn is_untracked(&self) -> bool {
        self.x == '?'
    }

    pub fn in_scope(&self, scope: Scope) -> bool {
        match scope {
            Scope::All => true,
            Scope::Staged => !self.is_untracked() && self.x != ' ',
            Scope::Unstaged => self.y != ' ',
        }
    }

    pub fn kind(&self, scope: Scope) -> Kind {
        let code = match scope {
            Scope::Staged => self.x,
            Scope::Unstaged => self.y,
            Scope::All if self.x != ' ' => self.x,
            Scope::All => self.y,
        };
        Kind::from_code(code).unwrap_or(Kind::Modified)
    }

    /// Lines added/removed, `None` for binary files.
    pub fn stats(&self, scope: Scope) -> Option<Stats> {
        match scope {
            Scope::All => self.stats_all,
            Scope::Staged => self.stats_staged,
            Scope::Unstaged => self.stats_unstaged,
        }
    }

    /// Directory part of the path ("" for files at the root), with trailing slash.
    pub fn dir(&self) -> &str {
        match self.path.rfind('/') {
            Some(i) => &self.path[..=i],
            None => "",
        }
    }

    pub fn file_name(&self) -> &str {
        &self.path[self.dir().len()..]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Commit {
    pub hash: String,
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub branch: String,
    pub head: Option<Commit>,
    pub files: Vec<FileEntry>,
}

fn git(root: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not run git: {e}"))
}

fn git_ok(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = git(root, args)?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Resolve the top-level directory of the repository containing `path`.
pub fn repo_root(path: &Path) -> Result<PathBuf, String> {
    let out = git_ok(path, &["rev-parse", "--show-toplevel"])?;
    Ok(PathBuf::from(out.trim()))
}

/// HEAD, or the empty tree when the repository has no commits yet.
fn base(root: &Path) -> String {
    match git_ok(root, &["rev-parse", "--verify", "-q", "HEAD"]) {
        Ok(_) => "HEAD".to_string(),
        Err(_) => git_ok(root, &["hash-object", "-t", "tree", "--stdin"])
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "4b825dc642cb6eb9a060e54bf8d69288fbee4904".to_string()),
    }
}

pub fn snapshot(root: &Path) -> Result<Snapshot, String> {
    let status = git_ok(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    let base = base(root);
    let all = numstat(root, &["diff", "--numstat", "-z", "-M", &base]);
    let staged = numstat(root, &["diff", "--numstat", "-z", "-M", "--cached"]);
    let unstaged = numstat(root, &["diff", "--numstat", "-z"]);

    let mut files = Vec::new();
    let mut entries = status.split('\0').filter(|s| !s.is_empty());
    while let Some(entry) = entries.next() {
        if entry.len() < 4 {
            continue;
        }
        let mut chars = entry.chars();
        let x = chars.next().unwrap_or(' ');
        let y = chars.next().unwrap_or(' ');
        let path = entry[3..].to_string();
        // With -z, renames/copies are followed by the original path as a separate entry.
        let orig_path = if matches!(x, 'R' | 'C') || matches!(y, 'R' | 'C') {
            entries.next().map(str::to_string)
        } else {
            None
        };

        let (stats_all, stats_staged, stats_unstaged) = if x == '?' {
            let s = count_lines(&root.join(&path));
            (s, None, s)
        } else {
            (
                all.get(&path).copied().flatten(),
                staged.get(&path).copied().flatten(),
                unstaged.get(&path).copied().flatten(),
            )
        };
        files.push(FileEntry { path, orig_path, x, y, stats_all, stats_staged, stats_unstaged });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));

    let branch = match git_ok(root, &["branch", "--show-current"]) {
        Ok(b) if !b.trim().is_empty() => b.trim().to_string(),
        _ => git_ok(root, &["rev-parse", "--short", "HEAD"])
            .map(|h| format!("({})", h.trim()))
            .unwrap_or_else(|_| "?".to_string()),
    };
    let head = git_ok(root, &["log", "-1", "--format=%h%x00%s"]).ok().and_then(|s| {
        let (hash, subject) = s.trim_end().split_once('\0')?;
        Some(Commit { hash: hash.to_string(), subject: subject.to_string() })
    });

    Ok(Snapshot { branch, head, files })
}

/// Parse `git diff --numstat -z`. Binary files map to `None`.
fn numstat(root: &Path, args: &[&str]) -> HashMap<String, Option<Stats>> {
    let mut map = HashMap::new();
    let Ok(out) = git_ok(root, args) else { return map };
    let mut parts = out.split('\0');
    while let Some(record) = parts.next() {
        let mut fields = record.splitn(3, '\t');
        let (Some(a), Some(d), Some(path)) = (fields.next(), fields.next(), fields.next()) else {
            continue;
        };
        // Renames come as "a\td\t\0old\0new".
        let path = if path.is_empty() {
            let _old = parts.next();
            parts.next().unwrap_or_default()
        } else {
            path
        };
        let stats = match (a.parse(), d.parse()) {
            (Ok(added), Ok(deleted)) => Some(Stats { added, deleted }),
            _ => None,
        };
        map.insert(path.to_string(), stats);
    }
    map
}

fn count_lines(path: &Path) -> Option<Stats> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    let mut lines = bytes.iter().filter(|&&b| b == b'\n').count() as u32;
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        lines += 1;
    }
    Some(Stats { added: lines, deleted: 0 })
}

/// Unified diff of one file for the given scope.
pub fn file_diff(root: &Path, file: &FileEntry, scope: Scope) -> Result<String, String> {
    let common = ["diff", "--no-color", "--no-ext-diff", "-M"];
    if file.is_untracked() {
        // Diff against an empty file. Exit code 1 means "differences found".
        let mut args = common.to_vec();
        args.extend(["--no-index", "--", "/dev/null", &file.path]);
        let out = git(root, &args)?;
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }

    let base;
    let mut args = common.to_vec();
    match scope {
        Scope::All => {
            base = self::base(root);
            args.push(&base);
        }
        Scope::Staged => args.push("--cached"),
        Scope::Unstaged => {}
    }
    args.push("--");
    if let Some(orig) = &file.orig_path {
        args.push(orig);
    }
    args.push(&file.path);
    git_ok(root, &args)
}
