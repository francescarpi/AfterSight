//! One running app for everyone: later launches and agents ask it, through a local socket,
//! to show a repository instead of starting another process.

use std::path::PathBuf;

use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// Show this repository. `quiet`: if a window already does, only call for attention
    /// (an agent asked) instead of taking the focus (the user did).
    Open { path: PathBuf, quiet: bool },
    /// Launched again with no repository: come to the front.
    Activate,
}

// Without a socket (only on Unix) nothing sends or reads messages.
#[cfg_attr(not(unix), allow(dead_code))]
impl Message {
    fn encode(&self) -> String {
        match self {
            Message::Open { path, quiet } => json!({ "open": path.to_string_lossy(), "quiet": quiet }),
            Message::Activate => json!({ "activate": true }),
        }
        .to_string()
    }

    fn decode(line: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(line).ok()?;
        match v["open"].as_str() {
            Some(path) => Some(Message::Open { path: path.into(), quiet: v["quiet"] == true }),
            None => (v["activate"] == true).then_some(Message::Activate),
        }
    }
}

/// `AFTERSIGHT_SOCKET`, or next to the app's settings. Debug builds have their own, so
/// `cargo run` does not end up in the installed app.
fn socket_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("AFTERSIGHT_SOCKET") {
        return Some(path.into());
    }
    let name = if cfg!(debug_assertions) { "app-debug.sock" } else { "app.sock" };
    eframe::storage_dir("aftersight").map(|d| d.join(name))
}

/// Send to the running app. False if there is none.
pub fn send(message: &Message) -> bool {
    socket_path().is_some_and(|p| imp::send(&p, message))
}

/// Receive messages from now on, on a background thread.
pub fn listen(on_message: impl Fn(Message) + Send + 'static) {
    let Some(path) = socket_path() else { return };
    if let Err(e) = imp::listen(&path, on_message) {
        eprintln!("other launches cannot reach this window ({}: {e})", path.display());
    }
}

#[cfg(unix)]
mod imp {
    use std::io::{self, BufRead, BufReader, Read, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;
    use std::time::Duration;

    use super::Message;

    const TIMEOUT: Duration = Duration::from_secs(2);
    const MAX_LINE: u64 = 64 * 1024;

    pub fn send(path: &Path, message: &Message) -> bool {
        let ask = || -> io::Result<bool> {
            let mut stream = UnixStream::connect(path)?;
            stream.set_read_timeout(Some(TIMEOUT))?;
            stream.set_write_timeout(Some(TIMEOUT))?;
            writeln!(stream, "{}", message.encode())?;
            let mut reply = String::new();
            BufReader::new(stream).read_line(&mut reply)?;
            Ok(reply.trim() == "ok")
        };
        ask().unwrap_or(false)
    }

    pub fn listen(path: &Path, on_message: impl Fn(Message) + Send + 'static) -> io::Result<()> {
        if UnixStream::connect(path).is_ok() {
            return Err(io::Error::new(io::ErrorKind::AddrInUse, "another instance is listening"));
        }
        // Left behind by a previous run.
        let _ = std::fs::remove_file(path);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        std::thread::Builder::new().name("ipc".into()).spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(TIMEOUT));
                let mut line = String::new();
                let read = BufReader::new((&stream).take(MAX_LINE)).read_line(&mut line);
                if let Some(message) = read.ok().and_then(|_| Message::decode(&line)) {
                    on_message(message);
                    let _ = stream.write_all(b"ok\n");
                }
            }
        })?;
        Ok(())
    }
}

/// No socket elsewhere yet: every launch is its own process.
#[cfg(not(unix))]
mod imp {
    use std::path::Path;

    use super::Message;

    pub fn send(_: &Path, _: &Message) -> bool {
        false
    }

    pub fn listen(_: &Path, _: impl Fn(Message) + Send + 'static) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn messages_arrive_and_stale_sockets_are_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.sock");
        assert!(!imp::send(&path, &Message::Activate), "nobody is listening");

        // A socket file nobody listens on, as after a crash.
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        // Processes other tests are starting may hold a copy of it for a moment.
        while std::os::unix::net::UnixStream::connect(&path).is_ok() {
            std::thread::yield_now();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        imp::listen(&path, move |m| tx.send(m).unwrap()).unwrap();
        for message in [Message::Open { path: "/a b/ñ".into(), quiet: true }, Message::Activate] {
            assert!(imp::send(&path, &message));
            assert_eq!(rx.recv().unwrap(), message);
        }
        assert!(imp::listen(&path, |_| {}).is_err(), "one listener only");
    }
}
