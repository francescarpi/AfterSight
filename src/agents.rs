//! `aftersight mcp install`: adds our MCP server to the coding agents on this computer.
//!
//! Agents with a command for that are configured with it; for the others we edit their JSON.

use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

const NAME: &str = "aftersight";

enum Setup {
    /// Commands to run, without the program itself: `remove` first (it may fail: there is
    /// nothing to remove the first time), then `add`. "{exe}" stands for our binary.
    Cli { remove: &'static [&'static str], add: &'static [&'static str] },
    /// A JSON file in the home folder with our entry under `mcpServers`.
    Json { file: &'static str, extra: fn(&mut Value) },
}

struct Agent {
    /// What is typed to choose it.
    id: &'static str,
    name: &'static str,
    /// Its program; having it in the PATH means the agent is installed.
    program: &'static str,
    setup: Setup,
}

const AGENTS: &[Agent] = &[
    Agent {
        id: "claude",
        name: "Claude Code",
        program: "claude",
        setup: Setup::Cli {
            remove: &["mcp", "remove", "--scope", "user", NAME],
            add: &["mcp", "add", "--scope", "user", NAME, "--", "{exe}", "mcp"],
        },
    },
    Agent {
        id: "opencode",
        name: "opencode",
        program: "opencode",
        // Adding it again replaces it.
        setup: Setup::Cli { remove: &[], add: &["mcp", "add", NAME, "--global", "--", "{exe}", "mcp"] },
    },
    Agent {
        id: "codex",
        name: "Codex CLI",
        program: "codex",
        setup: Setup::Cli { remove: &["mcp", "remove", NAME], add: &["mcp", "add", NAME, "--", "{exe}", "mcp"] },
    },
    Agent {
        id: "gemini",
        name: "Gemini CLI",
        program: "gemini",
        setup: Setup::Cli {
            remove: &["mcp", "remove", "--scope", "user", NAME],
            add: &["mcp", "add", "--scope", "user", NAME, "{exe}", "mcp"],
        },
    },
    Agent {
        id: "copilot",
        name: "GitHub Copilot CLI",
        program: "copilot",
        setup: Setup::Json {
            file: ".copilot/mcp-config.json",
            extra: |entry| {
                entry["type"] = json!("local");
                entry["tools"] = json!(["*"]);
            },
        },
    },
    Agent {
        id: "cursor",
        name: "Cursor",
        program: "cursor",
        setup: Setup::Json { file: ".cursor/mcp.json", extra: |_| {} },
    },
];

fn in_path(program: &str) -> bool {
    let names = if cfg!(windows) { vec![format!("{program}.exe"), format!("{program}.cmd")] } else { vec![program.into()] };
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|dir| names.iter().any(|n| dir.join(n).is_file())))
}

impl Agent {
    fn install(&self, exe: &str, home: &Path) -> Result<(), String> {
        match &self.setup {
            Setup::Cli { remove, add } => {
                if !remove.is_empty() {
                    let _ = self.run(remove, exe);
                }
                self.run(add, exe)
            }
            Setup::Json { file, extra } => {
                let mut entry = json!({ "command": exe, "args": ["mcp"] });
                extra(&mut entry);
                add_to_json(&home.join(file), entry)
            }
        }
    }

    fn run(&self, args: &[&str], exe: &str) -> Result<(), String> {
        let out = Command::new(self.program)
            .args(args.iter().map(|a| if *a == "{exe}" { exe } else { a }))
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("could not run {}: {e}", self.program))?;
        if out.status.success() {
            return Ok(());
        }
        let text = [out.stderr, out.stdout].map(|b| String::from_utf8_lossy(&b).trim().to_owned());
        let text = text.into_iter().find(|t| !t.is_empty()).unwrap_or_else(|| out.status.to_string());
        Err(format!("`{} {}` failed: {text}", self.program, args[..2].join(" ")))
    }
}

/// Set `mcpServers.aftersight` in `file`, leaving everything else as it is. A file we
/// cannot read as plain JSON is not touched.
fn add_to_json(file: &Path, entry: Value) -> Result<(), String> {
    let problem = |what: &str| format!("{}: {what}", file.display());
    let mut config = match std::fs::read_to_string(file) {
        Ok(text) if text.trim().is_empty() => json!({}),
        Ok(text) => serde_json::from_str(&text).map_err(|e| problem(&format!("not plain JSON, left as it was ({e})")))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(problem(&e.to_string())),
    };
    let servers = config.as_object_mut().map(|c| c.entry("mcpServers").or_insert_with(|| json!({})));
    let Some(servers) = servers.and_then(Value::as_object_mut) else {
        return Err(problem("not what we expected, left as it was"));
    };
    servers.insert(NAME.into(), entry);

    // Follow a symlink (dotfiles) instead of replacing it, and never leave half a file.
    let target = file.canonicalize().unwrap_or_else(|_| file.to_owned());
    let tmp = target.with_extension(format!("tmp{}", std::process::id()));
    let write = || {
        std::fs::create_dir_all(target.parent().unwrap_or(Path::new(".")))?;
        std::fs::write(&tmp, format!("{config:#}\n"))?;
        if let Ok(meta) = std::fs::metadata(&target) {
            std::fs::set_permissions(&tmp, meta.permissions())?;
        }
        std::fs::rename(&tmp, &target)
    };
    write().map_err(|e: std::io::Error| problem(&e.to_string()))
}

/// The agents named in `answer` by id or by number in `offered`: separated by spaces or
/// commas, all of them if empty or "all".
fn choose<'a>(answer: &str, offered: &[&'a Agent]) -> Result<Vec<&'a Agent>, String> {
    let words: Vec<String> =
        answer.split(|c: char| c == ',' || c.is_whitespace()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    if words.is_empty() || words == ["all"] {
        return Ok(offered.to_vec());
    }
    let mut chosen: Vec<&Agent> = Vec::new();
    for word in &words {
        let by_number = word.parse::<usize>().ok().and_then(|n| offered.get(n.checked_sub(1)?));
        let agent = by_number.or_else(|| offered.iter().find(|a| a.id == word)).ok_or(format!("no such agent: {word}"))?;
        if !chosen.iter().any(|a| a.id == agent.id) {
            chosen.push(agent);
        }
    }
    Ok(chosen)
}

/// Ask which of the agents found to set up. `None`: the user changed their mind.
fn ask(found: &[&'static Agent]) -> Result<Option<Vec<&'static Agent>>, String> {
    println!("Coding agents found:\n");
    for (i, a) in found.iter().enumerate() {
        println!("  {}. {} ({})", i + 1, a.name, a.id);
    }
    println!();
    loop {
        print!("Add AfterSight to which ones? Numbers or names, Enter for all, q to cancel: ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())? == 0 || line.trim() == "q" {
            println!();
            return Ok(None);
        }
        match choose(&line, found) {
            Ok(chosen) => return Ok(Some(chosen)),
            Err(e) => println!("{e}"),
        }
    }
}

/// `names`: the agents to set up ("all" for every one found); empty to ask.
pub fn install(names: &[String]) -> Result<(), String> {
    let found: Vec<&Agent> = AGENTS.iter().filter(|a| in_path(a.program)).collect();
    if found.is_empty() {
        let known: Vec<&str> = AGENTS.iter().map(|a| a.name).collect();
        return Err(format!("no coding agents found (looked for {})", known.join(", ")));
    }
    let ids = || found.iter().map(|a| a.id).collect::<Vec<_>>().join(", ");
    let chosen = if !names.is_empty() {
        choose(&names.join(" "), &found).map_err(|e| format!("{e} (found: {})", ids()))?
    } else if std::io::stdin().is_terminal() {
        match ask(&found)? {
            Some(chosen) => chosen,
            None => return Ok(()),
        }
    } else {
        return Err(format!("say which agents, or all (found: {})", ids()));
    };

    let exe = std::env::current_exe().map_err(|e| format!("could not find our own path: {e}"))?;
    let exe = exe.to_str().ok_or("our own path is not valid text")?;
    let home = std::env::home_dir().unwrap_or_else(PathBuf::new);
    let mut failed = 0;
    for agent in chosen {
        match agent.install(exe, &home) {
            Ok(()) => println!("✓ {}", agent.name),
            Err(e) => {
                failed += 1;
                println!("✗ {}: {e}", agent.name);
            }
        }
    }
    println!("\nThey will run: {exe} mcp");
    if cfg!(debug_assertions) {
        println!("That is a development build: run this again from the installed app to use that one.");
    }
    println!("Restart the agents that are open to load it.");
    if failed > 0 { Err(format!("{failed} could not be set up")) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing() {
        let all: Vec<&Agent> = AGENTS.iter().collect();
        let ids = |answer: &str| choose(answer, &all).map(|c| c.iter().map(|a| a.id).collect::<Vec<_>>());
        assert_eq!(ids("\n").unwrap().len(), AGENTS.len());
        assert_eq!(ids("all").unwrap().len(), AGENTS.len());
        assert_eq!(ids("2, Claude 2\n").unwrap(), ["opencode", "claude"]);
        assert!(ids("0").is_err());
        assert!(ids("99").is_err());
        assert!(ids("claude nope").is_err());
    }

    #[test]
    fn json_keeps_everything_else() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("new/mcp.json");
        add_to_json(&file, json!({ "command": "x" })).unwrap();
        let read = || serde_json::from_str::<Value>(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(read(), json!({ "mcpServers": { "aftersight": { "command": "x" } } }));

        std::fs::write(&file, r#"{"z": 1, "mcpServers": {"other": {"command": "o"}, "aftersight": {"old": true}}, "a": 2}"#).unwrap();
        add_to_json(&file, json!({ "command": "y" })).unwrap();
        assert_eq!(
            read().to_string(),
            r#"{"z":1,"mcpServers":{"other":{"command":"o"},"aftersight":{"command":"y"}},"a":2}"#
        );
    }

    #[test]
    fn json_we_do_not_understand_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mcp.json");
        for text in ["{ // comment\n}", "[]", r#"{"mcpServers": []}"#] {
            std::fs::write(&file, text).unwrap();
            assert!(add_to_json(&file, json!({})).is_err());
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
    }

    #[cfg(unix)]
    #[test]
    fn json_behind_a_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let (real, link) = (dir.path().join("real.json"), dir.path().join("link.json"));
        std::fs::write(&real, "{}").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        add_to_json(&link, json!({})).unwrap();
        assert!(link.is_symlink());
        assert!(std::fs::read_to_string(&real).unwrap().contains("aftersight"));
    }
}
