use crate::error::{CpError, Result};
use crate::validate::sanitize_ssh_opts;
use std::env;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Config {
    pub repo_root: PathBuf,
    pub inventory_path: PathBuf,
    pub roles_path: PathBuf,
    pub roles_write_path: PathBuf,
    pub naming_path: PathBuf,
    pub collect_dir: PathBuf,
    pub engagement: String,
    pub ssh_key: Option<PathBuf>,
    pub ssh_opts: Vec<String>,
    pub remote_runs_override: Option<String>,
    pub athena_dir: Option<PathBuf>,
    pub athena_launcher: PathBuf,
    pub llm_base_url: String,
    pub llm_api_key: Option<String>,
    pub bind: String,
}

impl Config {
    pub fn load() -> Result<Self> {
        let repo_root = find_repo_root();
        Self::load_from(repo_root)
    }

    pub fn load_from(repo_root: PathBuf) -> Result<Self> {
        let inventory_path = match env::var("FOUNDRY_INVENTORY") {
            Ok(p) if !p.is_empty() => PathBuf::from(p),
            _ => {
                let primary = repo_root.join("orchestrator/runners.conf");
                if primary.is_file() {
                    primary
                } else {
                    repo_root.join("orchestrator/runners.example.conf")
                }
            }
        };

        let roles_write_path = repo_root.join("config/roles.yaml");
        let roles_path = if roles_write_path.is_file() {
            roles_write_path.clone()
        } else {
            repo_root.join("config/roles.example.yaml")
        };
        let naming_path = crate::naming::resolve_naming_path(&repo_root);

        let collect_dir = env::var("FOUNDRY_COLLECT_DIR")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| repo_root.join("engagements"));

        let engagement = env::var("FOUNDRY_ENGAGEMENT")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "default".to_string());
        crate::validate::require_id("FOUNDRY_ENGAGEMENT", &engagement)?;

        let ssh_key = env::var("FOUNDRY_SSH_KEY")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);

        let ssh_opts = match env::var("FOUNDRY_SSH_OPTS") {
            Ok(raw) if !raw.is_empty() => sanitize_ssh_opts(&raw)?,
            _ => Vec::new(),
        };

        let remote_runs_override = env::var("FOUNDRY_REMOTE_RUNS")
            .ok()
            .filter(|s| !s.is_empty());
        if let Some(path) = &remote_runs_override {
            crate::validate::require_remote_runs_path(path)?;
        }

        let athena_dir = env::var("ATHENA_DIR")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);

        let athena_launcher = env::var("FOUNDRY_ATHENA_LAUNCHER")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| repo_root.join("deploy/qemu/athena"));

        let llm_base_url = env::var("FOUNDRY_LLM_BASE_URL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "http://127.0.0.1:8080/v1".to_string());

        let llm_api_key = env::var("FOUNDRY_LLM_API_KEY")
            .ok()
            .filter(|s| !s.is_empty());

        let bind = env::var("FOUNDRY_BIND")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "127.0.0.1:8787".to_string());

        Ok(Self {
            repo_root,
            inventory_path,
            roles_path,
            roles_write_path,
            naming_path,
            collect_dir,
            engagement,
            ssh_key,
            ssh_opts,
            remote_runs_override,
            athena_dir,
            athena_launcher,
            llm_base_url,
            llm_api_key,
            bind,
        })
    }
}

pub fn find_repo_root() -> PathBuf {
    if let Ok(explicit) = env::var("FOUNDRY_ROOT") {
        if !explicit.is_empty() {
            return PathBuf::from(explicit);
        }
    }
    if let Some(root) = walk_for_repo(env::current_dir().unwrap_or_else(|_| PathBuf::from("."))) {
        return root;
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(parent) = exe.parent() {
            if let Some(root) = walk_for_repo(parent.to_path_buf()) {
                return root;
            }
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn walk_for_repo(mut dir: PathBuf) -> Option<PathBuf> {
    loop {
        if looks_like_repo(&dir) {
            return Some(dir);
        }
        if !dir.pop() {
            return None;
        }
    }
}

fn looks_like_repo(dir: &Path) -> bool {
    dir.join("orchestrator/runners.example.conf").is_file()
        || dir.join("config/roles.example.yaml").is_file()
}

pub fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

pub fn require_existing_file(path: &Path, label: &str) -> Result<()> {
    if path.is_file() {
        Ok(())
    } else {
        Err(CpError::not_found(format!(
            "{label} not found: {}",
            path.display()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_repo_from_crate_directory() {
        let start = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let root = walk_for_repo(start).expect("repo root");
        assert!(root.join("orchestrator/runners.example.conf").is_file());
        assert!(root.join("config/roles.example.yaml").is_file());
    }
}
