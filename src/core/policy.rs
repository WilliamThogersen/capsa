use crate::core::vault::Key;
use anyhow::{Result, bail, ensure};

pub const METHOD_OVERRIDES: [&str; 3] = ["x-http-method-override", "x-http-method", "x-method-override"];
const ENCODED_FORBIDDEN: [&str; 4] = ["%2e", "%2f", "%5c", "%25"];

pub fn split_target(target: &str) -> (&str, Option<&str>) {
    match target.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (target, None),
    }
}

pub fn check_path(path: &str) -> Result<()> {
    ensure!(path.starts_with('/'), "the path must start with /");
    let lower = path.to_ascii_lowercase();
    ensure!(!ENCODED_FORBIDDEN.iter().any(|e| lower.contains(e)), "the path holds an encoded '.', '/', '\\' or '%'");
    ensure!(!path.contains('\\'), "the path holds a backslash");
    ensure!(!path.split('/').any(|s| s == ".." || s == "."), "the path holds a . or .. segment");
    Ok(())
}

pub fn path_allowed(path: &str, prefixes: &[String]) -> bool {
    prefixes.is_empty()
        || prefixes.iter().any(|p| {
            let p = p.trim_end_matches('/');
            p.is_empty() || path == p || path.strip_prefix(p).is_some_and(|rest| rest.starts_with('/'))
        })
}

pub fn method_allowed(method: &str, methods: &[String]) -> bool {
    methods.is_empty() || methods.iter().any(|m| m.eq_ignore_ascii_case(method))
}

pub fn check(key: &Key, method: &str, path: &str, query: Option<&str>, headers: &[(String, String)]) -> Result<()> {
    check_path(path)?;
    if !path_allowed(path, &key.paths) {
        bail!("key {} may not be used for path {path}", key.name);
    }
    if !method_allowed(method, &key.methods) {
        bail!("key {} may not be used for {method}", key.name);
    }
    if key.has_rules() {
        let overridden = headers.iter().any(|(name, _)| METHOD_OVERRIDES.iter().any(|o| name.eq_ignore_ascii_case(o)));
        ensure!(!overridden, "a method override header is not allowed with key {}", key.name);
        let in_query = query.is_some_and(|q| q.split('&').any(|pair| pair.split('=').next().is_some_and(|n| n.eq_ignore_ascii_case("_method"))));
        ensure!(!in_query, "a _method query parameter is not allowed with key {}", key.name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::vault::Confirm;

    fn key() -> Key {
        Key {
            name: "gh".into(),
            upstream: "https://api.github.com".into(),
            secret: "s".into(),
            header: "Authorization".into(),
            format: "Bearer {}".into(),
            query: None,
            methods: vec!["GET".into()],
            paths: vec!["/repos/acme".into()],
            confirm: Confirm::Never,
            auth: crate::core::vault::Auth::Static,
            created_at: 0,
        }
    }

    #[test]
    fn prefixes_match_whole_segments() {
        let prefixes = vec!["/repos/acme".to_string()];
        assert!(path_allowed("/repos/acme", &prefixes));
        assert!(path_allowed("/repos/acme/pulls", &prefixes));
        assert!(!path_allowed("/repos/acme-evil", &prefixes));
        assert!(!path_allowed("/user", &prefixes));
        assert!(path_allowed("/anything", &[]));
        assert!(path_allowed("/anything", &["/".to_string()]));
    }

    #[test]
    fn traversal_and_encoded_tricks_are_refused() {
        assert!(check_path("/repos/acme/../../user").is_err());
        assert!(check_path("/repos/acme/%2e%2e/user").is_err());
        assert!(check_path("/repos/acme%2Fx").is_err());
        assert!(check_path("/repos/acme/%252e").is_err());
        assert!(check_path("/repos\\acme").is_err());
        assert!(check_path("/repos/acme/a%20b").is_ok());
    }

    #[test]
    fn methods_and_overrides_follow_the_key() {
        let k = key();
        assert!(check(&k, "GET", "/repos/acme", None, &[]).is_ok());
        assert!(check(&k, "DELETE", "/repos/acme", None, &[]).is_err());
        assert!(check(&k, "GET", "/repos/acme", None, &[("X-HTTP-Method-Override".into(), "DELETE".into())]).is_err());
        assert!(check(&k, "GET", "/repos/acme", Some("a=1&_method=DELETE"), &[]).is_err());
        let mut open = key();
        open.methods.clear();
        assert!(check(&open, "GET", "/repos/acme", None, &[("X-HTTP-Method-Override".into(), "DELETE".into())]).is_ok());
    }
}
