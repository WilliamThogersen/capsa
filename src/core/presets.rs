use crate::core::vault::{Auth, Key, TokenFormat};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Probe {
    pub method: &'static str,
    pub path: &'static str,
    pub body: Option<&'static str>,
    pub headers: &'static [(&'static str, &'static str)],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetAuth {
    Header,
    ClientCredentials,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    pub label: &'static str,
    pub name: &'static str,
    pub upstream: &'static str,
    pub header: &'static str,
    pub format: &'static str,
    pub auth: PresetAuth,
    pub hint: &'static str,
    pub probe: Probe,
}

const JSON: (&str, &str) = ("Content-Type", "application/json");

pub const PRESETS: [Preset; 11] = [
    Preset {
        label: "GitHub",
        name: "github",
        upstream: "https://api.github.com",
        header: "Authorization",
        format: "Bearer {}",
        auth: PresetAuth::Header,
        hint: "ghp_... or github_pat_...",
        probe: Probe { method: "GET", path: "/user", body: None, headers: &[("Accept", "application/vnd.github+json"), ("User-Agent", "Capsa")] },
    },
    Preset {
        label: "GitLab",
        name: "gitlab",
        upstream: "https://gitlab.com/api/v4",
        header: "PRIVATE-TOKEN",
        format: "{}",
        auth: PresetAuth::Header,
        hint: "glpat-...",
        probe: Probe { method: "GET", path: "/user", body: None, headers: &[] },
    },
    Preset {
        label: "Anthropic",
        name: "anthropic",
        upstream: "https://api.anthropic.com",
        header: "x-api-key",
        format: "{}",
        auth: PresetAuth::Header,
        hint: "sk-ant-...",
        probe: Probe { method: "GET", path: "/v1/models", body: None, headers: &[("anthropic-version", "2023-06-01")] },
    },
    Preset {
        label: "OpenAI",
        name: "openai",
        upstream: "https://api.openai.com",
        header: "Authorization",
        format: "Bearer {}",
        auth: PresetAuth::Header,
        hint: "sk-...",
        probe: Probe { method: "GET", path: "/v1/models", body: None, headers: &[] },
    },
    Preset {
        label: "Gemini",
        name: "gemini",
        upstream: "https://generativelanguage.googleapis.com",
        header: "x-goog-api-key",
        format: "{}",
        auth: PresetAuth::Header,
        hint: "AIza...",
        probe: Probe { method: "GET", path: "/v1beta/models", body: None, headers: &[] },
    },
    Preset {
        label: "Linear",
        name: "linear",
        upstream: "https://api.linear.app",
        header: "Authorization",
        format: "{}",
        auth: PresetAuth::Header,
        hint: "lin_api_...",
        probe: Probe { method: "POST", path: "/graphql", body: Some("{\"query\":\"{ viewer { name } }\"}"), headers: &[JSON] },
    },
    Preset {
        label: "monday.com",
        name: "monday",
        upstream: "https://api.monday.com",
        header: "Authorization",
        format: "{}",
        auth: PresetAuth::Header,
        hint: "eyJ...",
        probe: Probe { method: "POST", path: "/v2", body: Some("{\"query\":\"{ me { name } }\"}"), headers: &[JSON] },
    },
    Preset {
        label: "Stripe",
        name: "stripe",
        upstream: "https://api.stripe.com",
        header: "Authorization",
        format: "Bearer {}",
        auth: PresetAuth::Header,
        hint: "sk_live_... or rk_live_...",
        probe: Probe { method: "GET", path: "/v1/balance", body: None, headers: &[] },
    },
    Preset {
        label: "Slack",
        name: "slack",
        upstream: "https://slack.com/api",
        header: "Authorization",
        format: "Bearer {}",
        auth: PresetAuth::Header,
        hint: "xoxb-...",
        probe: Probe { method: "POST", path: "/auth.test", body: None, headers: &[] },
    },
    Preset {
        label: "Notion",
        name: "notion",
        upstream: "https://api.notion.com",
        header: "Authorization",
        format: "Bearer {}",
        auth: PresetAuth::Header,
        hint: "ntn_... or secret_...",
        probe: Probe { method: "GET", path: "/v1/users/me", body: None, headers: &[("Notion-Version", "2022-06-28")] },
    },
    SHOPWARE,
];

const SHOPWARE: Preset = Preset {
    label: "Shopware",
    name: "shopware",
    upstream: "https://your-shop.example/api",
    header: "Authorization",
    format: "Bearer {}",
    auth: PresetAuth::ClientCredentials,
    hint: "Settings > System > Integrations: Access key ID and Secret access key",
    probe: Probe { method: "GET", path: "/_info/version", body: None, headers: &[("Accept", "application/json")] },
};

const ROOT: Probe = Probe { method: "GET", path: "/", body: None, headers: &[] };

pub fn token_url_for(upstream: &str) -> String {
    let trimmed = upstream.trim().trim_end_matches('/');
    let shop = trimmed.strip_suffix("/api").unwrap_or(trimmed);
    format!("{shop}/api/oauth/token")
}

#[cfg_attr(not(test), expect(dead_code, reason = "the key form uses it once it offers client credentials"))]
pub fn auth_for(preset: &Preset, upstream: &str, client_id: &str) -> Auth {
    match preset.auth {
        PresetAuth::Header => Auth::Static,
        PresetAuth::ClientCredentials => Auth::ClientCredentials { token_url: token_url_for(upstream), client_id: client_id.trim().to_string(), token_format: TokenFormat::Json },
    }
}

fn is_shopware(key: &Key) -> bool {
    matches!(&key.auth, Auth::ClientCredentials { token_url, .. } if *token_url == token_url_for(&key.upstream))
}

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
    if is_shopware(key) {
        return SHOPWARE.probe;
    }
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

    #[test]
    fn shopware_gets_its_token_url_from_the_upstream_and_its_own_probe() {
        assert_eq!(SHOPWARE.auth, PresetAuth::ClientCredentials);
        assert_eq!(token_url_for("https://shop.example.dk/api/"), "https://shop.example.dk/api/oauth/token");
        assert_eq!(token_url_for("https://shop.example.dk"), "https://shop.example.dk/api/oauth/token");
        let auth = auth_for(&SHOPWARE, "https://shop.example.dk/api", " SWIAABC ");
        assert_eq!(auth, Auth::ClientCredentials { token_url: "https://shop.example.dk/api/oauth/token".into(), client_id: "SWIAABC".into(), token_format: TokenFormat::Json });
        let key = Key {
            name: "shopware".into(),
            upstream: "https://shop.example.dk/api".into(),
            secret: "s".into(),
            header: SHOPWARE.header.into(),
            format: SHOPWARE.format.into(),
            query: None,
            methods: Vec::new(),
            paths: Vec::new(),
            confirm: crate::core::vault::Confirm::Never,
            auth,
            created_at: 0,
        };
        assert!(key.validate().is_ok());
        assert_eq!(probe_for(&key).path, "/_info/version");
        assert_eq!(auth_for(&PRESETS[0], "https://api.github.com", "x"), Auth::Static);
    }
}
