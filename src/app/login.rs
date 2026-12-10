use anyhow::{Context as _, Result};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const LABEL: &str = "app.capsa";

fn agent_file() -> Result<PathBuf> {
    Ok(dirs::home_dir().context("no home folder")?.join("Library/LaunchAgents").join(format!("{LABEL}.plist")))
}

pub fn enabled() -> bool {
    agent_file().is_ok_and(|f| f.exists())
}

pub fn set(on: bool) -> Result<()> {
    let file = agent_file()?;
    if !on {
        return match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).with_context(|| format!("removing {}", file.display())),
            _ => Ok(()),
        };
    }
    let exe = std::env::current_exe().context("finding Capsa's own program")?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::write(&file, plist(&program(&exe))).with_context(|| format!("writing {}", file.display()))
}

fn program(exe: &Path) -> Vec<String> {
    let bundle = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"));
    match bundle {
        Some(app) => vec!["/usr/bin/open".to_string(), "-a".to_string(), app.display().to_string()],
        None => vec![exe.display().to_string()],
    }
}

fn plist(args: &[String]) -> String {
    let args: String = args.iter().fold(String::new(), |mut out, a| {
        let _ = write!(out, "<string>{}</string>", escape(a));
        out
    });
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key><string>{LABEL}</string>\n  <key>ProgramArguments</key><array>{args}</array>\n  <key>RunAtLoad</key><true/>\n</dict>\n</plist>\n"
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bundle_is_opened_and_a_bare_binary_run() {
        assert_eq!(program(Path::new("/Users/a/Applications/Capsa.app/Contents/MacOS/capsa")), ["/usr/bin/open", "-a", "/Users/a/Applications/Capsa.app"]);
        assert_eq!(program(Path::new("/x/target/debug/capsa")), ["/x/target/debug/capsa"]);
    }

    #[test]
    fn plist_escapes_paths() {
        assert!(plist(&["/a&b/c".to_string()]).contains("<string>/a&amp;b/c</string>"));
    }
}
