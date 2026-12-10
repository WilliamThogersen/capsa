use crate::cli::client::{Gateway, KeyInfo};
use anyhow::{Context as _, Result, bail};
use std::process::ExitCode;

struct Preset {
    host: &'static str,
    base_var: &'static str,
    key_var: &'static str,
    suffix: &'static str,
}

const PRESETS: [Preset; 2] = [
    Preset { host: "api.anthropic.com", base_var: "ANTHROPIC_BASE_URL", key_var: "ANTHROPIC_API_KEY", suffix: "" },
    Preset { host: "api.openai.com", base_var: "OPENAI_BASE_URL", key_var: "OPENAI_API_KEY", suffix: "/v1" },
];

pub fn env_name(key: &str) -> String {
    format!("CAPSA_{}_URL", key.to_ascii_uppercase().replace('-', "_"))
}

pub fn env_for(keys: &[KeyInfo], token: &str, gateway: &str) -> Vec<(String, String)> {
    let mut env = vec![("CAPSA_URL".to_string(), gateway.to_string()), ("CAPSA_TOKEN".to_string(), token.to_string())];
    for key in keys {
        env.push((env_name(&key.name), key.base_url.clone()));
        let Ok(uri) = key.upstream.parse::<ureq::http::Uri>() else { continue };
        let bare = matches!(uri.path(), "" | "/");
        for preset in PRESETS.iter().filter(|p| uri.host() == Some(p.host)) {
            let suffix = if bare { preset.suffix } else { "" };
            env.push((preset.base_var.to_string(), format!("{}{suffix}", key.base_url)));
            env.push((preset.key_var.to_string(), token.to_string()));
        }
    }
    env
}

pub fn run(gateway: &Gateway, words: &[&str]) -> Result<ExitCode> {
    let split = words.iter().position(|w| *w == "--").context("usage: capsa run [--only key,key] -- <command> [args]")?;
    let (options, command) = (words.get(..split).unwrap_or_default(), words.get(split + 1..).unwrap_or_default());
    let Some((program, args)) = command.split_first() else { bail!("give the command to run after --") };
    let only: Option<Vec<&str>> = match options {
        [] => None,
        ["--only", list] => Some(list.split(',').map(str::trim).collect()),
        _ => bail!("usage: capsa run [--only key,key] -- <command> [args]"),
    };
    let keys: Vec<KeyInfo> = gateway.keys()?.into_iter().filter(|k| only.as_ref().is_none_or(|o| o.contains(&k.name.as_str()))).collect();
    let env = env_for(&keys, gateway.token()?, &gateway.url());
    let status = std::process::Command::new(program).args(args).envs(env).status().with_context(|| format!("starting {program}"))?;
    Ok(ExitCode::from(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str, upstream: &str) -> KeyInfo {
        KeyInfo { name: name.into(), base_url: format!("http://127.0.0.1:7878/{name}"), upstream: upstream.into() }
    }

    #[test]
    fn sdks_get_their_own_variables() {
        let env = env_for(&[key("anthropic", "https://api.anthropic.com"), key("openai", "https://api.openai.com"), key("my-api", "https://x.example.com")], "capsa_t", "http://127.0.0.1:7878");
        let get = |name: &str| env.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
        assert_eq!(get("ANTHROPIC_BASE_URL"), Some("http://127.0.0.1:7878/anthropic"));
        assert_eq!(get("ANTHROPIC_API_KEY"), Some("capsa_t"));
        assert_eq!(get("OPENAI_BASE_URL"), Some("http://127.0.0.1:7878/openai/v1"));
        assert_eq!(get("CAPSA_MY_API_URL"), Some("http://127.0.0.1:7878/my-api"));
        assert_eq!(get("CAPSA_TOKEN"), Some("capsa_t"));
        assert!(!env.iter().any(|(_, v)| v.contains("sk-")));
    }

    #[test]
    fn an_upstream_with_a_path_keeps_it() {
        let env = env_for(&[key("oa", "https://api.openai.com/v1")], "t", "g");
        assert!(env.contains(&("OPENAI_BASE_URL".to_string(), "http://127.0.0.1:7878/oa".to_string())));
    }
}
