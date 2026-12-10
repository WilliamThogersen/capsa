use crate::core::vault::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Probe {
    pub method: &'static str,
    pub path: &'static str,
    pub body: Option<&'static str>,
    pub headers: &'static [(&'static str, &'static str)],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    pub label: &'static str,
    pub name: &'static str,
    pub upstream: &'static str,
    pub header: &'static str,
    pub format: &'static str,
    pub hint: &'static str,
    pub probe: Probe,
}

const JSON: (&str, &str) = ("Content-Type", "application/json");

pub const PRESETS: [Preset; 10] = [
    Preset {
        label: "GitHub",
        name: "github",
        upstream: "https://api.github.com",
        header: "Authorization",
        format: "Bearer {}",
        hint: "ghp_... or github_pat_...",
        probe: Probe { method: "GET", path: "/user", body: None, headers: &[("Accept", "application/vnd.github+json"), ("User-Agent", "Capsa")] },
    },
    Preset {
        label: "GitLab",
        name: "gitlab",
        upstream: "https://gitlab.com/api/v4",
        header: "PRIVATE-TOKEN",
        format: "{}",
        hint: "glpat-...",
        probe: Probe { method: "GET", path: "/user", body: None, headers: &[] },
    },
    Preset {
        label: "Anthropic",
        name: "anthropic",
        upstream: "https://api.anthropic.com",
        header: "x-api-key",
        format: "{}",
        hint: "sk-ant-...",
        probe: Probe { method: "GET", path: "/v1/models", body: None, headers: &[("anthropic-version", "2023-06-01")] },
    },
    Preset {
        label: "OpenAI",
        name: "openai",
        upstream: "https://api.openai.com",
        header: "Authorization",
        format: "Bearer {}",
        hint: "sk-...",
        probe: Probe { method: "GET", path: "/v1/models", body: None, headers: &[] },
    },
    Preset {
        label: "Gemini",
        name: "gemini",
        upstream: "https://generativelanguage.googleapis.com",
        header: "x-goog-api-key",
        format: "{}",
        hint: "AIza...",
        probe: Probe { method: "GET", path: "/v1beta/models", body: None, headers: &[] },
    },
    Preset {
        label: "Linear",
        name: "linear",
        upstream: "https://api.linear.app",
        header: "Authorization",
        format: "{}",
        hint: "lin_api_...",
        probe: Probe { method: "POST", path: "/graphql", body: Some("{\"query\":\"{ viewer { name } }\"}"), headers: &[JSON] },
    },
    Preset {
        label: "monday.com",
        name: "monday",
        upstream: "https://api.monday.com",
        header: "Authorization",
        format: "{}",
        hint: "eyJ...",
        probe: Probe { method: "POST", path: "/v2", body: Some("{\"query\":\"{ me { name } }\"}"), headers: &[JSON] },
    },
    Preset {
        label: "Stripe",
        name: "stripe",
        upstream: "https://api.stripe.com",
        header: "Authorization",
        format: "Bearer {}",
        hint: "sk_live_... or rk_live_...",
        probe: Probe { method: "GET", path: "/v1/balance", body: None, headers: &[] },
    },
    Preset {
        label: "Slack",
        name: "slack",
        upstream: "https://slack.com/api",
        header: "Authorization",
        format: "Bearer {}",
        hint: "xoxb-...",
        probe: Probe { method: "POST", path: "/auth.test", body: None, headers: &[] },
    },
    Preset {
        label: "Notion",
        name: "notion",
        upstream: "https://api.notion.com",
        header: "Authorization",
        format: "Bearer {}",
        hint: "ntn_... or secret_...",
        probe: Probe { method: "GET", path: "/v1/users/me", body: None, headers: &[("Notion-Version", "2022-06-28")] },
    },
];

const ROOT: Probe = Probe { method: "GET", path: "/", body: None, headers: &[] };

fn host(upstream: &str) -> &str {
    let rest = upstream.split_once("://").map_or(upstream, |(_, r)| r);
    rest.split('/').next().unwrap_or(rest)
}

pub fn for_upstream(upstream: &str) -> Option<&'static Preset> {
    let wanted = host(upstream).to_ascii_lowercase();
    let by_host = PRESETS.iter().find(|p| host(p.upstream) == wanted);
    by_host.or_else(|| PRESETS.iter().find(|p| p.name == "gitlab" && upstream.trim_end_matches('/').ends_with("/api/v4")))
}

pub fn probe_for(key: &Key) -> Probe {
    for_upstream(&key.upstream).map_or(ROOT, |p| p.probe)
}

pub fn example_path(key: &Key) -> &'static str {
    probe_for(key).path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_valid_keys_and_have_unique_names() {
        let mut names: Vec<&str> = PRESETS.iter().map(|p| p.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PRESETS.len());
        for p in PRESETS {
            assert!(crate::core::vault::check_name(p.name).is_ok(), "{}", p.name);
            assert!(crate::core::vault::check_upstream(p.upstream).is_ok(), "{}", p.upstream);
            assert!(p.format.contains("{}"), "{}", p.label);
            assert!(p.probe.path.starts_with('/'), "{}", p.label);
        }
    }

    #[test]
    fn upstreams_find_their_preset_by_host() {
        assert_eq!(for_upstream("https://api.github.com/").map(|p| p.name), Some("github"));
        assert_eq!(for_upstream("https://gitlab.example.dk/api/v4").map(|p| p.name), Some("gitlab"));
        assert_eq!(for_upstream("https://stage.example.dk/api"), None);
    }
}
