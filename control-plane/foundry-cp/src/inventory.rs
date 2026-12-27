use crate::error::{CpError, Result};
use crate::validate::{require_id, require_port, require_ssh_target};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Runner {
    pub name: String,
    pub target: String,
    pub port: u16,
    pub role: String,
    pub notes: String,
}

impl Runner {
    pub fn host(&self) -> &str {
        self.target
            .rsplit_once('@')
            .map(|(_, h)| h)
            .unwrap_or(&self.target)
    }

    pub fn is_local_qemu(&self) -> bool {
        crate::validate::is_loopback_host(&self.target)
    }

    pub fn is_local_qemu_with_config(&self, cfg: &crate::config::Config) -> bool {
        if self.is_local_qemu() {
            return true;
        }
        crate::validate::is_loopback_host(&crate::ssh::resolved_hostname(cfg, self))
    }
}

pub fn parse_inventory(text: &str) -> Result<Vec<Runner>> {
    let mut runners = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let name = parts.next().ok_or_else(|| {
            CpError::validation(format!("inventory line {}: missing name", idx + 1))
        })?;
        let target = parts.next().ok_or_else(|| {
            CpError::validation(format!("inventory line {}: missing target", idx + 1))
        })?;
        let port_s = parts.next().unwrap_or("22");
        let role = parts.next().unwrap_or("-");
        let notes = parts.collect::<Vec<_>>().join(" ");

        require_id("runner name", name)?;
        require_ssh_target(target)?;
        let port: u16 = port_s.parse().map_err(|_| {
            CpError::validation(format!("inventory line {}: invalid port {port_s}", idx + 1))
        })?;
        require_port(port)?;
        if role != "-" {
            require_id("role", role)?;
        }

        runners.push(Runner {
            name: name.to_string(),
            target: target.to_string(),
            port,
            role: role.to_string(),
            notes,
        });
    }
    Ok(runners)
}

pub fn load_inventory(path: &Path) -> Result<Vec<Runner>> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        CpError::not_found(format!("cannot read inventory {}: {e}", path.display()))
    })?;
    parse_inventory(&text)
}

pub fn find_runner<'a>(runners: &'a [Runner], name: &str) -> Result<&'a Runner> {
    require_id("runner name", name)?;
    runners
        .iter()
        .find(|r| r.name == name)
        .ok_or_else(|| CpError::not_found(format!("unknown runner: {name}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = r#"
# droid-foundry runner inventory (example)
# name  [user@]host  ssh_port  role  [notes...]
hk-00-template   opr@127.0.0.1   2223   red
ig-00-template   opr@127.0.0.1   2224   web
ig-11            opr@127.0.0.1   2225   web-pro
hk-99-test       opr@127.0.0.1   2226   red      disposable
"#;

    #[test]
    fn parses_example_inventory() {
        let runners = parse_inventory(EXAMPLE).unwrap();
        assert_eq!(runners.len(), 4);
        assert_eq!(runners[0].name, "hk-00-template");
        assert_eq!(runners[0].port, 2223);
        assert_eq!(runners[0].role, "red");
        assert_eq!(runners[2].name, "ig-11");
        assert_eq!(runners[2].role, "web-pro");
        assert_eq!(runners[3].notes, "disposable");
        assert!(runners[3].is_local_qemu());
    }

    #[test]
    fn rejects_bad_inventory_name() {
        let err = parse_inventory("bad;name opr@127.0.0.1 22 red\n").unwrap_err();
        assert!(err.to_string().contains("simple identifier"));
    }
}
