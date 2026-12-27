use crate::error::{CpError, Result};

/// Same rule as `foundry-ctl`: non-empty and only `[A-Za-z0-9._-]`.
pub fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

pub fn require_id(kind: &str, value: &str) -> Result<()> {
    if valid_id(value) {
        Ok(())
    } else {
        Err(CpError::validation(format!(
            "{kind} must be a simple identifier ([A-Za-z0-9._-])"
        )))
    }
}

pub fn require_mode(mode: &str) -> Result<&'static str> {
    match mode {
        "human" => Ok("human"),
        "assist" => Ok("assist"),
        "bot" => Ok("bot"),
        _ => Err(CpError::validation(
            "mode must be one of: human, assist, bot",
        )),
    }
}

pub fn require_port(port: u16) -> Result<u16> {
    if port == 0 {
        Err(CpError::validation("SSH port must be between 1 and 65535"))
    } else {
        Ok(port)
    }
}

/// Inventory target: `host`, `user@host`. Host is hostname or IPv4/IPv6 in brackets.
pub fn require_ssh_target(target: &str) -> Result<()> {
    if target.is_empty() || target.len() > 255 {
        return Err(CpError::validation("SSH target is empty or too long"));
    }
    let (user, host) = match target.split_once('@') {
        Some((u, h)) => (Some(u), h),
        None => (None, target),
    };
    if let Some(user) = user {
        if user.is_empty()
            || !user
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        {
            return Err(CpError::validation("SSH user must be a simple identifier"));
        }
    }
    if host.is_empty() {
        return Err(CpError::validation("SSH host is empty"));
    }
    let host_ok = if host.starts_with('[') && host.ends_with(']') {
        host[1..host.len() - 1]
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == ':')
    } else {
        host.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
    };
    if !host_ok {
        return Err(CpError::validation(
            "SSH host contains characters that are not allowed",
        ));
    }
    Ok(())
}

pub fn require_remote_runs_path(path: &str) -> Result<()> {
    if !path.starts_with('/') {
        return Err(CpError::validation("remote runs path must be absolute"));
    }
    if path.contains("..") {
        return Err(CpError::validation(
            "remote runs path must not contain '..'",
        ));
    }
    if !path
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
    {
        return Err(CpError::validation(
            "remote runs path contains unexpected characters",
        ));
    }
    Ok(())
}

pub fn require_artifact_name(name: &str) -> Result<&'static str> {
    match name {
        "task.md" => Ok("task.md"),
        "report.md" => Ok("report.md"),
        "result.json" => Ok("result.json"),
        "events.jsonl" => Ok("events.jsonl"),
        "stderr.log" => Ok("stderr.log"),
        "opencode.json" => Ok("opencode.json"),
        _ => Err(CpError::validation(
            "artifact must be one of: task.md, report.md, result.json, events.jsonl, stderr.log, opencode.json",
        )),
    }
}

pub fn is_loopback_host(host: &str) -> bool {
    let host = host.rsplit_once('@').map(|(_, h)| h).unwrap_or(host);
    let host = host.trim();
    let host = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    host.parse::<std::net::IpAddr>()
        .map(|ip| ip.is_loopback())
        .unwrap_or(false)
}

pub fn sanitize_ssh_opts(raw: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for tok in raw.split_whitespace() {
        if tok.is_empty() {
            continue;
        }
        if tok.chars().any(|c| {
            matches!(
                c,
                ';' | '|' | '&' | '$' | '`' | '\n' | '\r' | '<' | '>' | '(' | ')'
            )
        }) {
            return Err(CpError::validation(
                "FOUNDRY_SSH_OPTS contains disallowed characters",
            ));
        }
        out.push(tok.to_string());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_foundry_ids() {
        assert!(valid_id("hk-99-test"));
        assert!(valid_id("ig-11"));
        assert!(valid_id("e001"));
        assert!(valid_id("20251226T090000Z-hk-99-test-42"));
        assert!(valid_id("cloud-audit"));
    }

    #[test]
    fn rejects_injection_ids() {
        assert!(!valid_id(""));
        assert!(!valid_id("hk 99"));
        assert!(!valid_id("hk;rm"));
        assert!(!valid_id("../etc"));
        assert!(!valid_id("id$(reboot)"));
        assert!(!valid_id("a/b"));
        assert!(require_id("runner", "bad name").is_err());
    }

    #[test]
    fn mode_allowlist() {
        assert_eq!(require_mode("bot").unwrap(), "bot");
        assert!(require_mode("root").is_err());
        assert!(require_mode("BOT").is_err());
        assert!(require_mode("human;id").is_err());
    }

    #[test]
    fn ssh_target_validation() {
        assert!(require_ssh_target("opr@127.0.0.1").is_ok());
        assert!(require_ssh_target("127.0.0.1").is_ok());
        assert!(require_ssh_target("opr@runner-mgmt.example").is_ok());
        assert!(require_ssh_target("opr@127.0.0.1;id").is_err());
        assert!(require_ssh_target("opr@host$(id)").is_err());
        assert!(require_ssh_target("").is_err());
    }

    #[test]
    fn remote_path_and_artifacts() {
        assert!(require_remote_runs_path("/mnt/engagement/runs").is_ok());
        assert!(require_remote_runs_path("/var/lib/athena-runner/runs").is_ok());
        assert!(require_remote_runs_path("relative").is_err());
        assert!(require_remote_runs_path("/tmp/../etc").is_err());
        assert!(require_artifact_name("report.md").is_ok());
        assert!(require_artifact_name("../secret").is_err());
    }

    #[test]
    fn loopback_hosts_include_localhost_and_ipv4_loopback_range() {
        assert!(is_loopback_host("127.0.0.1"));
        assert!(is_loopback_host("opr@127.0.0.1"));
        assert!(is_loopback_host("localhost"));
        assert!(is_loopback_host("LOCALHOST"));
        assert!(is_loopback_host("::1"));
        assert!(is_loopback_host("[::1]"));
        assert!(is_loopback_host("127.0.0.2"));
        assert!(!is_loopback_host("10.0.0.8"));
        assert!(!is_loopback_host("runner-alias"));
    }

    #[test]
    fn ssh_opts_reject_metacharacters() {
        assert_eq!(
            sanitize_ssh_opts("-o StrictHostKeyChecking=accept-new").unwrap(),
            vec!["-o", "StrictHostKeyChecking=accept-new"]
        );
        assert!(sanitize_ssh_opts("-o Foo=1; rm -rf /").is_err());
    }
}
