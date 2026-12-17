//! The conversation between a coding agent and the person reviewing its changes.
//!
//! It goes through small files in `<git dir>/aftersight/`, next to the review marks, so the
//! window and the agent's side (`aftersight wait`, the MCP server) need no connection:
//!
//! - `reviewed`: the marks (see `review.rs`); written by the window.
//! - `request.json`: an agent is waiting, and what it says it did. Rewritten while it waits,
//!   so an old one means the agent is gone.
//! - `drafts.json`: comments not sent yet; only the window uses it, except that an agent
//!   is never told "approved" while there are some.
//! - `approved.json`: an agent was told that everything is reviewed, and the commit it was
//!   on: the window closes when the changes are committed.
//! - `feedback.json`: comments sent; the agent's side removes them once delivered.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::git;
use crate::review::{self, Reviews};

/// How often the agent's side looks at the repository.
const POLL: Duration = Duration::from_secs(1);
/// How often a waiting agent renews its request.
const RENEW: Duration = Duration::from_secs(10);
/// A request not renewed for this long is from an agent that is gone. Longer than `RENEW`
/// because MCP clients wait in several calls, with the model thinking in between.
const REQUEST_TTL: Duration = Duration::from_secs(60);
/// Failed looks in a row (git busy, for example) before giving up.
const MAX_ERRORS: u32 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub path: String,
    pub text: String,
}

// ---------- files ----------

fn read_comments(file: &Path) -> Vec<Comment> {
    let Some(Value::Array(items)) = read_json(file) else { return Vec::new() };
    let text = |v: &Value, key: &str| v[key].as_str().map(str::to_owned);
    items.iter().filter_map(|v| Some(Comment { path: text(v, "path")?, text: text(v, "text")? })).collect()
}

/// Write the comments, or remove the file if there are none.
fn write_comments(file: &Path, comments: &[Comment]) -> Result<(), String> {
    if comments.is_empty() {
        return remove(file);
    }
    write_json(file, &comments.iter().map(|c| json!({ "path": c.path, "text": c.text })).collect())
}

fn read_json(file: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

/// Written aside and renamed, so the other side never reads half a file.
fn write_json(file: &Path, value: &Value) -> Result<(), String> {
    let write = || {
        std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
        let tmp = file.with_extension(format!("tmp{}", std::process::id()));
        std::fs::write(&tmp, value.to_string())?;
        std::fs::rename(&tmp, file)
    };
    write().map_err(|e: std::io::Error| format!("could not write {}: {e}", file.display()))
}

fn remove(file: &Path) -> Result<(), String> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("could not remove {}: {e}", file.display())),
        _ => Ok(()),
    }
}

// ---------- the window's side ----------

/// What a window knows about the agent, and the comments being written for it.
#[derive(Default)]
pub struct Handoff {
    dir: Option<PathBuf>,
    /// An agent is waiting for the review: its summary of the changes (may be empty).
    pub request: Option<String>,
    /// Comments not sent yet, at most one per file.
    pub drafts: Vec<Comment>,
    /// Comments sent that no agent has picked up yet.
    pub undelivered: usize,
    /// An agent was told that everything is reviewed: the commit (if any) it was on.
    pub approved: Option<Option<String>>,
}

impl Handoff {
    pub fn load(git_dir: Option<PathBuf>) -> Self {
        let dir = git_dir.map(|d| d.join(review::DIR));
        let drafts = dir.as_ref().map(|d| read_comments(&d.join("drafts.json"))).unwrap_or_default();
        // An approval is for the window that was open then, not for one opened later.
        if let Some(d) = &dir {
            let _ = remove(&d.join("approved.json"));
        }
        let mut h = Handoff { dir, drafts, ..Default::default() };
        h.poll();
        h
    }

    /// Look again at what the agent's side changes.
    pub fn poll(&mut self) {
        let Some(dir) = &self.dir else { return };
        let file = dir.join("request.json");
        let age = std::fs::metadata(&file).and_then(|m| m.modified()).ok().map(|t| t.elapsed().unwrap_or_default());
        self.request = age
            .filter(|a| *a < REQUEST_TTL)
            .and_then(|_| read_json(&file))
            .map(|v| v["summary"].as_str().unwrap_or_default().to_owned());
        self.undelivered = read_comments(&dir.join("feedback.json")).len();
        self.approved = read_json(&dir.join("approved.json")).map(|v| v["head"].as_str().map(str::to_owned));
    }

    /// There are changes nobody approved: committing them does not finish the review.
    pub fn drop_approval(&mut self) {
        if self.approved.take().is_some()
            && let Some(dir) = &self.dir
        {
            let _ = remove(&dir.join("approved.json"));
        }
    }

    pub fn draft(&self, path: &str) -> Option<&str> {
        self.drafts.iter().find(|c| c.path == path).map(|c| c.text.as_str())
    }

    /// Keep `text` as the draft for `path`; an empty text removes it.
    pub fn set_draft(&mut self, path: &str, text: &str) -> Result<(), String> {
        let text = text.trim();
        match self.drafts.iter().position(|c| c.path == path) {
            Some(i) if text.is_empty() => drop(self.drafts.remove(i)),
            Some(i) => self.drafts[i].text = text.to_owned(),
            None if text.is_empty() => return Ok(()),
            None => self.drafts.push(Comment { path: path.to_owned(), text: text.to_owned() }),
        }
        self.save_drafts()
    }

    fn save_drafts(&self) -> Result<(), String> {
        self.dir.as_ref().map_or(Ok(()), |d| write_comments(&d.join("drafts.json"), &self.drafts))
    }

    /// Hand the drafts to the agent (the one waiting, or the next one that asks).
    pub fn send(&mut self) -> Result<(), String> {
        let Some(dir) = &self.dir else { return Ok(()) };
        let file = dir.join("feedback.json");
        let mut all = read_comments(&file);
        all.extend(self.drafts.iter().cloned());
        write_comments(&file, &all)?;
        self.undelivered = all.len();
        self.drafts.clear();
        self.save_drafts()
    }
}

// ---------- the agent's side ----------

/// How a review is going.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// The last commit.
    pub head: Option<String>,
    /// Files with changes.
    pub files: Vec<String>,
    /// The ones still to review.
    pub pending: Vec<String>,
    /// Comments sent and not delivered yet.
    pub feedback: Vec<Comment>,
    /// Comments the reviewer is still writing.
    pub drafts: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Approved,
    ChangesRequested,
    NothingToReview,
    Pending,
}

impl Status {
    pub fn outcome(&self) -> Outcome {
        if !self.feedback.is_empty() {
            Outcome::ChangesRequested
        } else if self.files.is_empty() {
            Outcome::NothingToReview
        } else if self.pending.is_empty() && self.drafts == 0 {
            Outcome::Approved
        } else {
            Outcome::Pending
        }
    }

    pub fn reviewed(&self) -> usize {
        self.files.len() - self.pending.len()
    }

    /// What to tell the agent.
    pub fn message(&self) -> String {
        let list = |files: &[String]| files.iter().map(|f| format!("- {f}\n")).collect::<String>();
        match self.outcome() {
            Outcome::Approved => format!(
                "Review complete: the user has reviewed every changed file ({}) in AfterSight.\n{}\
                 Suggest committing and pushing exactly these changes. Do not commit or push until the user \
                 agrees, unless they already told you to. If any file changes first, it needs a new review.",
                self.files.len(),
                list(&self.files)
            ),
            Outcome::ChangesRequested => {
                let comments: String =
                    self.feedback.iter().map(|c| format!("## {}\n{}\n\n", c.path, c.text)).collect();
                format!(
                    "The user reviewed the changes in AfterSight and has comments:\n\n{comments}\
                     Address them, then ask for a review again. Do not commit yet."
                )
            }
            Outcome::NothingToReview => "There is nothing to review: the repository has no uncommitted changes.".into(),
            Outcome::Pending => {
                let mut text = format!("{} of {} changed files reviewed.", self.reviewed(), self.files.len());
                if !self.pending.is_empty() {
                    text += &format!(" Still to review:\n{}", list(&self.pending));
                }
                if self.drafts > 0 {
                    text += "\nThe user is writing comments.";
                }
                text.trim_end().to_owned()
            }
        }
    }
}

/// A repository as seen from the agent's side.
pub struct Review {
    root: PathBuf,
    git_dir: PathBuf,
}

impl Review {
    /// `path` is the repository or any folder inside it.
    pub fn of(path: &Path) -> Result<Self, String> {
        let root =
            git::repo_root(path).map_err(|e| format!("{} is not a git repository: {e}", path.display()))?;
        Ok(Review { git_dir: git::git_dir(&root)?, root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn file(&self, name: &str) -> PathBuf {
        self.git_dir.join(review::DIR).join(name)
    }

    /// Read everything again. Marks only count for the exact content that was reviewed.
    pub fn status(&self) -> Result<Status, String> {
        let snapshot = git::snapshot(&self.root)?;
        let reviews = Reviews::load(Some(self.git_dir.clone()));
        let paths = |pending_only: bool| {
            snapshot
                .files
                .iter()
                .filter(|f| !pending_only || !reviews.is_reviewed(f))
                .map(|f| f.path.clone())
                .collect::<Vec<_>>()
        };
        Ok(Status {
            head: snapshot.head.as_ref().map(|c| c.hash.clone()),
            files: paths(false),
            pending: paths(true),
            feedback: read_comments(&self.file("feedback.json")),
            drafts: read_comments(&self.file("drafts.json")).len(),
        })
    }

    /// Tell the window that an agent is waiting. Without a summary, the last one stays.
    pub fn request(&self, summary: Option<&str>) -> Result<(), String> {
        let file = self.file("request.json");
        let summary = match summary {
            Some(s) => s.to_owned(),
            None => read_json(&file).and_then(|v| v["summary"].as_str().map(str::to_owned)).unwrap_or_default(),
        };
        let _ = remove(&self.file("approved.json"));
        write_json(&file, &json!({ "summary": summary }))
    }

    /// The agent is no longer waiting.
    pub fn withdraw(&self) {
        let _ = remove(&self.file("request.json"));
    }

    /// `status` reached the agent. If it was the approval, the window is told; if it had
    /// comments, they are not delivered again (any sent in the meantime stay for next time).
    pub fn delivered(&self, status: &Status) {
        if status.outcome() == Outcome::Approved {
            let _ = write_json(&self.file("approved.json"), &json!({ "head": status.head }));
        }
        let file = self.file("feedback.json");
        let now = read_comments(&file);
        let _ = write_comments(&file, now.get(status.feedback.len()..).unwrap_or_default());
    }

    /// Wait until there is something to tell the agent, `timeout` passes or `cancelled`
    /// says so; then the outcome is still `Pending`. `progress` is called when it moves.
    pub fn wait(
        &self,
        timeout: Option<Duration>,
        cancelled: impl Fn() -> bool,
        mut progress: impl FnMut(&Status),
    ) -> Result<Status, String> {
        let start = Instant::now();
        let mut renewed = None::<Instant>;
        let mut last = None::<Status>;
        let mut errors = 0;
        loop {
            match self.status() {
                Ok(status) => {
                    errors = 0;
                    if status.outcome() != Outcome::Pending {
                        self.withdraw();
                        return Ok(status);
                    }
                    if last.as_ref() != Some(&status) {
                        progress(&status);
                    }
                    last = Some(status);
                }
                Err(e) => {
                    errors += 1;
                    if errors >= MAX_ERRORS {
                        self.withdraw();
                        return Err(e);
                    }
                }
            }
            if renewed.is_none_or(|t| t.elapsed() >= RENEW) {
                self.request(None)?;
                renewed = Some(Instant::now());
            }
            let left = timeout.map(|t| t.saturating_sub(start.elapsed()));
            if let Some(status) = last.as_ref().filter(|_| cancelled() || left == Some(Duration::ZERO)) {
                return Ok(status.clone());
            }
            std::thread::sleep(left.map_or(POLL, |l| l.min(POLL)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempRepo;

    fn repo() -> (TempRepo, Review) {
        let repo = TempRepo::new();
        repo.write("a.txt", "a\n");
        repo.write("b.txt", "b\n");
        repo.commit_all("init");
        repo.write("a.txt", "a2\n");
        repo.write("b.txt", "b2\n");
        let review = Review::of(repo.path()).unwrap();
        (repo, review)
    }

    /// What pressing `r` on each file does.
    fn mark(review: &Review, paths: &[&str]) {
        let mut reviews = Reviews::load(Some(review.git_dir.clone()));
        for f in git::snapshot(&review.root).unwrap().files.iter().filter(|f| paths.contains(&f.path.as_str())) {
            reviews.set(f, true);
        }
    }

    fn window(review: &Review) -> Handoff {
        Handoff::load(Some(review.git_dir.clone()))
    }

    #[test]
    fn approved_only_for_the_reviewed_content() {
        let (repo, review) = repo();
        assert_eq!(review.status().unwrap().outcome(), Outcome::Pending);
        mark(&review, &["a.txt"]);
        assert_eq!(review.status().unwrap().pending, ["b.txt"]);
        mark(&review, &["b.txt"]);
        assert_eq!(review.status().unwrap().outcome(), Outcome::Approved);

        // Any later edit needs a new review; so does a new file.
        repo.write("a.txt", "a3\n");
        assert_eq!(review.status().unwrap().pending, ["a.txt"]);
        mark(&review, &["a.txt"]);
        repo.write("c.txt", "c\n");
        assert_eq!(review.status().unwrap().pending, ["c.txt"]);

        repo.commit_all("all");
        assert_eq!(review.status().unwrap().outcome(), Outcome::NothingToReview);
    }

    #[test]
    fn comments_reach_the_agent_once() {
        let (_repo, review) = repo();
        let mut w = window(&review);
        w.set_draft("a.txt", " rename this ").unwrap();
        mark(&review, &["a.txt", "b.txt"]);
        // Everything is reviewed, but there is a comment still to send.
        assert_eq!(review.status().unwrap().outcome(), Outcome::Pending);
        assert_eq!(window(&review).draft("a.txt"), Some("rename this"), "drafts survive a restart");

        w.send().unwrap();
        let status = review.status().unwrap();
        assert_eq!(status.outcome(), Outcome::ChangesRequested);
        assert!(status.message().contains("## a.txt\nrename this"));

        // One more sent while the first is being delivered is not lost.
        w.set_draft("b.txt", "and this").unwrap();
        w.send().unwrap();
        review.delivered(&status);
        let next = review.status().unwrap();
        assert_eq!(next.feedback, [Comment { path: "b.txt".into(), text: "and this".into() }]);
        review.delivered(&next);
        w.poll();
        assert_eq!(w.undelivered, 0);
    }

    #[test]
    fn empty_draft_is_removed() {
        let (_repo, review) = repo();
        let mut w = window(&review);
        w.set_draft("a.txt", "x").unwrap();
        w.set_draft("a.txt", "  ").unwrap();
        assert!(w.drafts.is_empty());
        assert_eq!(review.status().unwrap().drafts, 0);
    }

    #[test]
    fn waiting_shows_in_the_window_until_it_ends() {
        let (_repo, review) = repo();
        review.request(Some("Did things")).unwrap();
        let status = review.wait(Some(Duration::ZERO), || false, |_| {}).unwrap();
        assert_eq!(status.outcome(), Outcome::Pending);
        // It timed out, but the agent may ask again: the request and its summary stay.
        let mut w = window(&review);
        assert_eq!(w.request.as_deref(), Some("Did things"));

        let seen = std::cell::RefCell::new(Vec::new());
        let status = review
            .wait(None, || false, |s| {
                seen.borrow_mut().push(s.reviewed());
                mark(&review, if s.reviewed() == 0 { &["a.txt"] } else { &["b.txt"] });
            })
            .unwrap();
        assert_eq!(status.outcome(), Outcome::Approved);
        assert_eq!(*seen.borrow(), [0, 1]);
        w.poll();
        assert_eq!(w.request, None);
    }

    #[test]
    fn old_requests_are_ignored() {
        let (_repo, review) = repo();
        review.request(Some("gone")).unwrap();
        let file = std::fs::File::options().write(true).open(review.file("request.json")).unwrap();
        file.set_modified(std::time::SystemTime::now() - REQUEST_TTL * 2).unwrap();
        assert_eq!(window(&review).request, None);
    }
}
