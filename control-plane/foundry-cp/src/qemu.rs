use crate::config::Config;
use crate::error::{CpError, Result};
use crate::inventory::Runner;
use crate::validate::require_id;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VmState {
    Running,
    Stopped,
    Remote,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VmStatus {
    pub state: VmState,
    pub vm_name: String,
    pub detail: String,
    pub pid: Option<u32>,
}

pub fn vm_name_for(runner: &Runner) -> &str {
    &runner.name
}

pub fn image_dir(cfg: &Config) -> PathBuf {
    if let Some(dir) = &cfg.athena_dir {
        dir.clone()
    } else {
        cfg.athena_launcher
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

pub fn local_status(cfg: &Config, runner: &Runner) -> VmStatus {
    let vm_name = vm_name_for(runner).to_string();
    if !runner.is_local_qemu_with_config(cfg) {
        return VmStatus {
            state: VmState::Remote,
            vm_name,
            detail: "runner is not a local QEMU VM (SSH host is not loopback)".into(),
            pid: None,
        };
    }
    if require_id("vm name", &vm_name).is_err() {
        return VmStatus {
            state: VmState::Unavailable,
            vm_name,
            detail: "invalid VM name".into(),
            pid: None,
        };
    }
    if !cfg.athena_launcher.is_file() {
        return VmStatus {
            state: VmState::Unavailable,
            vm_name,
            detail: format!("launcher not found: {}", cfg.athena_launcher.display()),
            pid: None,
        };
    }
    let pidfile = image_dir(cfg).join(format!("{vm_name}.pid"));
    if let Ok(text) = std::fs::read_to_string(&pidfile) {
        if let Ok(pid) = text.trim().parse::<u32>() {
            if process_alive(pid) {
                return VmStatus {
                    state: VmState::Running,
                    vm_name,
                    detail: format!("running pid {pid}"),
                    pid: Some(pid),
                };
            }
        }
    }
    VmStatus {
        state: VmState::Stopped,
        vm_name,
        detail: "stopped".into(),
        pid: None,
    }
}

fn process_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

pub async fn start_vm(cfg: &Config, runner: &Runner) -> Result<VmStatus> {
    invoke(cfg, runner, "run").await
}

pub async fn stop_vm(cfg: &Config, runner: &Runner) -> Result<VmStatus> {
    invoke(cfg, runner, "stop").await
}

async fn invoke(cfg: &Config, runner: &Runner, action: &str) -> Result<VmStatus> {
    if action != "run" && action != "stop" && action != "status" {
        return Err(CpError::validation("unsupported VM action"));
    }
    if !runner.is_local_qemu_with_config(cfg) {
        return Err(CpError::Unavailable(
            "VM controls are only available for local QEMU runners on loopback".into(),
        ));
    }
    let vm = vm_name_for(runner);
    require_id("vm name", vm)?;
    if !cfg.athena_launcher.is_file() {
        return Err(CpError::Unavailable(format!(
            "QEMU launcher not found: {}",
            cfg.athena_launcher.display()
        )));
    }
    let mut cmd = Command::new(&cfg.athena_launcher);
    cmd.arg("--vm")
        .arg(vm)
        .arg(action)
        .env("ATHENA_HEADLESS", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(dir) = &cfg.athena_dir {
        cmd.env("ATHENA_DIR", dir);
    }
    let output = cmd
        .output()
        .await
        .map_err(|e| CpError::Other(format!("failed to invoke athena launcher: {e}")))?;
    if !output.status.success() && action != "stop" {
        return Err(CpError::Upstream(format!(
            "athena {action} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    Ok(local_status(cfg, runner))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::Runner;

    #[test]
    fn remote_runner_reports_remote() {
        let cfg =
            Config::load_from(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
        let runner = Runner {
            name: "hk-01".into(),
            target: "opr@10.0.0.8".into(),
            port: 22,
            role: "red".into(),
            notes: String::new(),
        };
        let st = local_status(&cfg, &runner);
        assert_eq!(st.state, VmState::Remote);
    }

    #[test]
    fn ssh_alias_with_loopback_hostname_is_local() {
        let dir = tempfile::tempdir().unwrap();
        let ssh_config = dir.path().join("ssh_config");
        std::fs::write(
            &ssh_config,
            "Host lab-runner\n  HostName 127.0.0.1\n  Port 2226\n",
        )
        .unwrap();
        let mut cfg =
            Config::load_from(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
        cfg.ssh_opts = vec!["-F".into(), ssh_config.display().to_string()];
        let runner = Runner {
            name: "hk-99-test".into(),
            target: "lab-runner".into(),
            port: 2226,
            role: "red".into(),
            notes: String::new(),
        };
        assert!(!runner.is_local_qemu());
        assert!(runner.is_local_qemu_with_config(&cfg));
        let st = local_status(&cfg, &runner);
        assert_ne!(st.state, VmState::Remote);
    }
}
