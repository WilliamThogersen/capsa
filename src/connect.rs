use anyhow::{Context as _, Result, bail, ensure};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

const SERVER: &str = "capsa";
const CLAUDE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    ClaudeCode,
    ClaudeDesktop,
    Cursor,
}

impl Target {
    pub const ALL: [Target; 3] = [Target::ClaudeCode, Target::ClaudeDesktop, Target::Cursor];

    pub fn label(self) -> &'static str {
        match self {
            Target::ClaudeCode => "Claude Code",
            Target::ClaudeDesktop => "Claude Desktop",
            Target::Cursor => "Cursor",
        }
    }

    fn config_file(self, home: &Path) -> PathBuf {
        match self {
            Target::ClaudeCode => home.join(".claude.json"),
            Target::ClaudeDesktop => home.join("Library/Application Support/Claude/claude_desktop_config.json"),
            Target::Cursor => home.join(".cursor/mcp.json"),
        }
    }
}

fn home() -> Result<PathBuf> {
    dirs::home_dir().context("no home folder")
}

pub fn is_connected(target: Target) -> bool {
    home().is_ok_and(|h| has_server(&target.config_file(&h)))
}

fn has_server(file: &Path) -> bool {
    std::fs::read(file).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).is_some_and(|v| v.get("mcpServers").and_then(|s| s.get(SERVER)).is_some())
}

pub fn connect(target: Target, token: &str, exe: &Path) -> Result<()> {
    match target {
        Target::ClaudeCode => claude_code(token, exe),
        Target::ClaudeDesktop | Target::Cursor => {
            let file = target.config_file(&home()?);
            let entry = json!({ "command": exe.to_string_lossy(), "args": ["mcp"], "env": { "CAPSA_TOKEN": token } });
            set_server(&file, Some(entry))
        }
    }
}

pub fn disconnect(target: Target) -> Result<()> {
    match target {
        Target::ClaudeCode => run_claude(&["mcp", "remove", SERVER, "-s", "user"]),
        Target::ClaudeDesktop | Target::Cursor => set_server(&target.config_file(&home()?), None),
    }
}

pub fn set_server(file: &Path, entry: Option<Value>) -> Result<()> {
    let mut config = match std::fs::read(file) {
        Ok(bytes) if !bytes.iter().all(u8::is_ascii_whitespace) => {
            serde_json::from_slice::<Value>(&bytes).with_context(|| format!("{} is not valid JSON; fix it first, Capsa will not overwrite it", file.display()))?
        }
        Ok(_) => json!({}),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(e).with_context(|| format!("reading {}", file.display())),
    };
    let root = config.as_object_mut().with_context(|| format!("{} does not hold a JSON object", file.display()))?;
    let servers = root.entry("mcpServers").or_insert_with(|| json!({}));
    let servers = servers.as_object_mut().with_context(|| format!("mcpServers in {} is not an object", file.display()))?;
    match entry {
        Some(entry) => {
            servers.insert(SERVER.to_string(), entry);
        }
        None => {
            servers.remove(SERVER);
        }
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("capsa-tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&config)?)?;
    std::fs::rename(&tmp, file).with_context(|| format!("writing {}", file.display()))
}

fn claude_code(token: &str, exe: &Path) -> Result<()> {
    let _ = run_claude(&["mcp", "remove", SERVER, "-s", "user"]);
    let env = format!("CAPSA_TOKEN={token}");
    let exe = exe.to_string_lossy();
    run_claude(&["mcp", "add", SERVER, "-s", "user", "-e", &env, "--", &exe, "mcp"])
}

fn claude_binary() -> Result<PathBuf> {
    let home = home()?;
    let candidates = [home.join(".local/bin/claude"), home.join(".claude/local/claude"), PathBuf::from("/opt/homebrew/bin/claude"), PathBuf::from("/usr/local/bin/claude")];
    let on_path = std::env::var_os("PATH").map_or_default(|p| std::env::split_paths(&p).map(|d| d.join("claude")).collect::<Vec<_>>());
    candidates.into_iter().chain(on_path).find(|p| p.is_file()).context("Claude Code (claude) was not found; install it first")
}

fn run_claude(args: &[&str]) -> Result<()> {
    let mut child = std::process::Command::new(claude_binary()?).args(args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn()?;
    let deadline = std::time::Instant::now() + CLAUDE_TIMEOUT;
    while child.try_wait()?.is_none() {
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            bail!("claude {} took longer than {} s", args.join(" "), CLAUDE_TIMEOUT.as_secs());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let output = child.wait_with_output()?;
    ensure!(output.status.success(), "claude {} failed: {}", args.first().copied().unwrap_or_default(), String::from_utf8_lossy(&output.stderr).trim());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("capsa-connect-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("config.json")
    }

    #[test]
    fn the_server_is_added_next_to_the_others_and_removed_again() {
        let file = temp("merge");
        std::fs::write(&file, r#"{"theme":"dark","mcpServers":{"other":{"command":"x"}}}"#).unwrap();
        set_server(&file, Some(json!({ "command": "/bin/capsa", "args": ["mcp"] }))).unwrap();
        let config: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(config["theme"], "dark");
        assert_eq!(config["mcpServers"]["other"]["command"], "x");
        assert_eq!(config["mcpServers"]["capsa"]["command"], "/bin/capsa");
        assert!(has_server(&file));
        set_server(&file, None).unwrap();
        assert!(!has_server(&file));
        std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_missing_file_is_made_and_a_broken_one_is_left_alone() {
        let file = temp("new");
        let _ = std::fs::remove_file(&file);
        set_server(&file, Some(json!({}))).unwrap();
        assert!(has_server(&file));
        std::fs::write(&file, "{ broken").unwrap();
        assert!(set_server(&file, Some(json!({}))).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ broken");
        std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }
}
