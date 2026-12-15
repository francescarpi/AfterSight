//! Thin wrapper over the `git` CLI.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct FileChange {
    /// Two-letter porcelain status (e.g. " M", "A ", "??", "R ").
    pub status: String,
    pub path: String,
    /// Original path for renames/copies.
    pub orig_path: Option<String>,
}

fn git(root: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|e| format!("no se pudo ejecutar git: {e}"))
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

fn has_head(root: &Path) -> bool {
    git(root, &["rev-parse", "--verify", "-q", "HEAD"])
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Files changed in the working tree and index, relative to HEAD.
pub fn changed_files(root: &Path) -> Result<Vec<FileChange>, String> {
    let out = git_ok(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    let mut entries = out.split('\0').filter(|s| !s.is_empty());
    let mut files = Vec::new();
    while let Some(entry) = entries.next() {
        if entry.len() < 4 {
            continue;
        }
        let status = entry[..2].to_string();
        let path = entry[3..].to_string();
        // With -z, renames/copies are followed by the original path as a separate entry.
        let orig_path = if status.contains('R') || status.contains('C') {
            entries.next().map(str::to_string)
        } else {
            None
        };
        files.push(FileChange { status, path, orig_path });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// Unified diff of one file against HEAD (staged + unstaged changes together).
pub fn file_diff(root: &Path, file: &FileChange) -> Result<String, String> {
    if file.status == "??" {
        // Untracked: diff against an empty file. Exit code 1 means "differences found".
        let out = git(root, &["diff", "--no-color", "--no-index", "--", "/dev/null", &file.path])?;
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }

    let mut paths: Vec<&str> = Vec::new();
    if let Some(orig) = &file.orig_path {
        paths.push(orig);
    }
    paths.push(&file.path);

    let mut args = vec!["diff", "--no-color", "-M"];
    if has_head(root) {
        args.push("HEAD");
    } else {
        // No commits yet: show what is staged.
        args.push("--cached");
    }
    args.push("--");
    args.extend(paths);
    git_ok(root, &args)
}
