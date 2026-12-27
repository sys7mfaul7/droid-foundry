use crate::config::Config;
use crate::error::{CpError, Result};
use crate::inventory::Runner;
use crate::validate::{require_mode, require_remote_runs_path};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunnerLiveStatus {
    pub reachable: bool,
    pub hostname: Option<String>,
    pub mode: Option<String>,
    pub runs_dir: Option<String>,
    pub active_run: Option<String>,
    pub detail: String,
}

fn hostname_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Resolve the inventory SSH host, following OpenSSH config aliases (`Host` / `HostName`).
pub fn resolved_hostname(cfg: &Config, runner: &Runner) -> String {
    resolved_hostname_with_config(cfg, runner, None)
}

pub fn resolved_hostname_with_config(
    cfg: &Config,
    runner: &Runner,
    ssh_config: Option<&Path>,
) -> String {
    let literal = runner.host().to_string();
    if crate::validate::is_loopback_host(&literal) {
        return literal;
    }
    let cache_key = format!(
        "{}|{}|{}|{}",
        runner.target,
        runner.port,
        cfg.ssh_opts.join(" "),
        ssh_config
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    );
    if ssh_config.is_none() {
        if let Ok(guard) = hostname_cache().lock() {
            if let Some(hit) = guard.get(&cache_key) {
                return hit.clone();
            }
        }
    }
    let resolved = ssh_g_hostname(cfg, runner, ssh_config).unwrap_or_else(|| literal.clone());
    if ssh_config.is_none() {
        if let Ok(mut guard) = hostname_cache().lock() {
            guard.insert(cache_key, resolved.clone());
        }
    }
    resolved
}

pub fn parse_ssh_g_hostname(stdout: &str) -> Option<String> {
    stdout.lines().find_map(|line| {
        let line = line.trim();
        line.strip_prefix("hostname ")
            .or_else(|| line.strip_prefix("HostName "))
            .map(str::trim)
            .filter(|h| !h.is_empty())
            .map(str::to_string)
    })
}

fn ssh_g_hostname(cfg: &Config, runner: &Runner, ssh_config: Option<&Path>) -> Option<String> {
    crate::validate::require_ssh_target(&runner.target).ok()?;
    crate::validate::require_port(runner.port).ok()?;
    let mut cmd = std::process::Command::new("ssh");
    cmd.arg("-G")
        .arg("-p")
        .arg(runner.port.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(path) = ssh_config {
        cmd.arg("-F").arg(path);
    } else if let Some(path) = ssh_config_from_opts(&cfg.ssh_opts) {
        cmd.arg("-F").arg(path);
    }
    if let Some(key) = &cfg.ssh_key {
        cmd.arg("-i").arg(key);
    }
    cmd.arg(&runner.target);
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    parse_ssh_g_hostname(&String::from_utf8_lossy(&output.stdout))
}

fn ssh_config_from_opts(opts: &[String]) -> Option<PathBuf> {
    let mut iter = opts.iter();
    while let Some(tok) = iter.next() {
        if tok == "-F" {
            return iter.next().map(PathBuf::from);
        }
        if let Some(path) = tok.strip_prefix("-F") {
            if !path.is_empty() {
                return Some(PathBuf::from(path));
            }
        }
    }
    None
}

pub fn ssh_base_args(cfg: &Config, runner: &Runner) -> Result<Vec<String>> {
    crate::validate::require_ssh_target(&runner.target)?;
    crate::validate::require_port(runner.port)?;
    let mut args = vec![
        "-o".into(),
        "BatchMode=yes".into(),
        "-o".into(),
        "ConnectTimeout=5".into(),
        "-o".into(),
        "StrictHostKeyChecking=accept-new".into(),
        "-p".into(),
        runner.port.to_string(),
    ];
    if let Some(key) = &cfg.ssh_key {
        args.push("-i".into());
        args.push(key.display().to_string());
    }
    args.extend(cfg.ssh_opts.iter().cloned());
    args.push(runner.target.clone());
    Ok(args)
}

async fn run_ssh(
    cfg: &Config,
    runner: &Runner,
    remote: &str,
    stdin_data: Option<&str>,
) -> Result<(i32, String, String)> {
    let mut args = ssh_base_args(cfg, runner)?;
    args.push(remote.to_string());
    let mut cmd = Command::new("ssh");
    cmd.args(&args)
        .stdin(if stdin_data.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = cmd
        .spawn()
        .map_err(|e| CpError::Other(format!("failed to spawn ssh: {e}")))?;
    if let Some(data) = stdin_data {
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(data.as_bytes()).await?;
            stdin.write_all(b"\n").await?;
        }
    }
    let output = child
        .wait_with_output()
        .await
        .map_err(|e| CpError::Other(format!("ssh wait failed: {e}")))?;
    Ok((
        output.status.code().unwrap_or(1),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    ))
}

const STATUS_REMOTE: &str = r#"printf "%s\n" "$(hostname)" "$(runner-mode 2>/dev/null || echo n/a)" "$(if mountpoint -q /mnt/engagement 2>/dev/null; then echo /mnt/engagement/runs; else echo /var/lib/athena-runner/runs; fi)"; runs="$(if mountpoint -q /mnt/engagement 2>/dev/null; then echo /mnt/engagement/runs; else echo /var/lib/athena-runner/runs; fi)"; if [ -d "$runs" ]; then newest="$(ls -1t "$runs" 2>/dev/null | head -1)"; if [ -n "$newest" ] && [ ! -f "$runs/$newest/result.json" ]; then echo "active:$newest"; else echo "idle"; fi; else echo "idle"; fi"#;

pub async fn probe_status(cfg: &Config, runner: &Runner) -> RunnerLiveStatus {
    match run_ssh(cfg, runner, STATUS_REMOTE, None).await {
        Ok((0, stdout, _)) => parse_status_output(&stdout),
        Ok((_, _, stderr)) => RunnerLiveStatus {
            reachable: false,
            hostname: None,
            mode: None,
            runs_dir: None,
            active_run: None,
            detail: if stderr.trim().is_empty() {
                "unreachable".into()
            } else {
                stderr.lines().next().unwrap_or("unreachable").to_string()
            },
        },
        Err(e) => RunnerLiveStatus {
            reachable: false,
            hostname: None,
            mode: None,
            runs_dir: None,
            active_run: None,
            detail: e.to_string(),
        },
    }
}

pub fn parse_status_output(stdout: &str) -> RunnerLiveStatus {
    let mut lines = stdout.lines();
    let hostname = lines
        .next()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let mode = lines
        .next()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let runs_dir = lines
        .next()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let active_line = lines.next().unwrap_or("idle").trim();
    let active_run = active_line
        .strip_prefix("active:")
        .map(str::to_string)
        .filter(|s| crate::validate::valid_id(s));
    RunnerLiveStatus {
        reachable: hostname.is_some(),
        hostname,
        mode,
        runs_dir,
        active_run,
        detail: "ok".into(),
    }
}

pub async fn set_mode(cfg: &Config, runner: &Runner, mode: &str) -> Result<String> {
    let mode = require_mode(mode)?;
    // Mode is allowlisted; remote command is a fixed prefix plus the validated token.
    let remote = format!("runner-mode {mode}");
    let (code, stdout, stderr) = run_ssh(cfg, runner, &remote, None).await?;
    if code != 0 {
        return Err(CpError::Upstream(format!(
            "runner-mode failed: {}",
            stderr.trim()
        )));
    }
    Ok(stdout)
}

pub async fn detect_runs_dir(cfg: &Config, runner: &Runner) -> Result<String> {
    if let Some(path) = &cfg.remote_runs_override {
        require_remote_runs_path(path)?;
        return Ok(path.clone());
    }
    let remote = r#"if mountpoint -q /mnt/engagement 2>/dev/null; then echo /mnt/engagement/runs; else echo /var/lib/athena-runner/runs; fi"#;
    let (code, stdout, stderr) = run_ssh(cfg, runner, remote, None).await?;
    if code != 0 {
        return Err(CpError::Upstream(format!(
            "could not detect runs dir: {}",
            stderr.trim()
        )));
    }
    let path = stdout.trim().to_string();
    require_remote_runs_path(&path)?;
    Ok(path)
}

pub async fn dispatch_task(
    cfg: &Config,
    runner: &Runner,
    task: &str,
) -> Result<(i32, String, String)> {
    if task.trim().is_empty() {
        return Err(CpError::validation("task text is empty"));
    }
    // Task text is written to ssh stdin; the remote command is the fixed `runner-exec -`.
    run_ssh(cfg, runner, "runner-exec -", Some(task)).await
}

pub async fn read_remote_file(
    cfg: &Config,
    runner: &Runner,
    runs_dir: &str,
    run_id: &str,
    artifact: &str,
) -> Result<String> {
    require_remote_runs_path(runs_dir)?;
    crate::validate::require_id("run id", run_id)?;
    let artifact = crate::validate::require_artifact_name(artifact)?;
    // All path components are validated identifiers / allowlisted names.
    let remote = format!("cat '{runs_dir}/{run_id}/{artifact}'");
    let (code, stdout, stderr) = run_ssh(cfg, runner, &remote, None).await?;
    if code != 0 {
        return Err(CpError::not_found(format!(
            "remote artifact missing: {}",
            stderr.trim()
        )));
    }
    Ok(stdout)
}

pub async fn list_remote_runs(
    cfg: &Config,
    runner: &Runner,
    runs_dir: &str,
) -> Result<Vec<String>> {
    require_remote_runs_path(runs_dir)?;
    let remote = format!("ls -1 '{runs_dir}' 2>/dev/null || true");
    let (code, stdout, stderr) = run_ssh(cfg, runner, &remote, None).await?;
    if code != 0 {
        return Err(CpError::Upstream(stderr));
    }
    Ok(stdout
        .lines()
        .map(str::trim)
        .filter(|s| crate::validate::valid_id(s))
        .map(str::to_string)
        .collect())
}

pub async fn newest_run_id(
    cfg: &Config,
    runner: &Runner,
    runs_dir: &str,
) -> Result<Option<String>> {
    require_remote_runs_path(runs_dir)?;
    let remote = format!("ls -1t '{runs_dir}' 2>/dev/null | head -1");
    let (code, stdout, _) = run_ssh(cfg, runner, &remote, None).await?;
    if code != 0 {
        return Ok(None);
    }
    let id = stdout.trim();
    if crate::validate::valid_id(id) {
        Ok(Some(id.to_string()))
    } else {
        Ok(None)
    }
}

/// Pull a run directory with tar over SSH. `run_id` of `all` copies the whole runs dir.
pub async fn collect_tar(
    cfg: &Config,
    runner: &Runner,
    runs_dir: &str,
    run_id: &str,
    dest: &std::path::Path,
) -> Result<()> {
    require_remote_runs_path(runs_dir)?;
    std::fs::create_dir_all(dest)?;
    let remote = if run_id == "all" {
        format!("tar -C '{runs_dir}' -cf - .")
    } else {
        crate::validate::require_id("run id", run_id)?;
        format!("tar -C '{runs_dir}' -cf - '{run_id}'")
    };

    let mut ssh_args = ssh_base_args(cfg, runner)?;
    ssh_args.push(remote);
    let mut ssh = Command::new("ssh")
        .args(&ssh_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| CpError::Other(format!("failed to spawn ssh: {e}")))?;
    let mut stdout = ssh
        .stdout
        .take()
        .ok_or_else(|| CpError::Other("ssh stdout missing".into()))?;
    let mut buf = Vec::new();
    tokio::io::AsyncReadExt::read_to_end(&mut stdout, &mut buf).await?;
    let ssh_status = ssh.wait().await?;
    if !ssh_status.success() {
        let mut err = String::new();
        if let Some(mut stderr) = ssh.stderr.take() {
            let _ = tokio::io::AsyncReadExt::read_to_string(&mut stderr, &mut err).await;
        }
        return Err(CpError::Upstream(format!("collect ssh failed: {err}")));
    }
    let dest_s = dest.display().to_string();
    let mut tar = Command::new("tar")
        .args(["-C", &dest_s, "-xf", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| CpError::Other(format!("failed to spawn tar: {e}")))?;
    if let Some(mut stdin) = tar.stdin.take() {
        stdin.write_all(&buf).await?;
    }
    let tar_out = tar.wait_with_output().await?;
    if !tar_out.status.success() {
        return Err(CpError::Other(format!(
            "collect tar failed: {}",
            String::from_utf8_lossy(&tar_out.stderr)
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ssh_g_hostname() {
        let out = "user opr\nhostname 127.0.0.1\nport 2226\n";
        assert_eq!(parse_ssh_g_hostname(out).as_deref(), Some("127.0.0.1"));
    }

    #[test]
    fn resolves_ssh_config_alias_to_loopback() {
        let dir = tempfile::tempdir().unwrap();
        let cfg_path = dir.path().join("ssh_config");
        std::fs::write(
            &cfg_path,
            "Host lab-runner\n  HostName 127.0.0.1\n  Port 2226\n  User opr\n",
        )
        .unwrap();
        let cfg =
            Config::load_from(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
                .unwrap();
        let runner = Runner {
            name: "hk-99-test".into(),
            target: "lab-runner".into(),
            port: 2226,
            role: "red".into(),
            notes: String::new(),
        };
        let host = resolved_hostname_with_config(&cfg, &runner, Some(&cfg_path));
        assert_eq!(host, "127.0.0.1");
        assert!(crate::validate::is_loopback_host(&host));
    }

    #[test]
    fn parses_probe_output() {
        let st = parse_status_output(
            "hk-99-test\nbot\n/mnt/engagement/runs\nactive:20251226T090000Z-hk-99-test-9\n",
        );
        assert!(st.reachable);
        assert_eq!(st.hostname.as_deref(), Some("hk-99-test"));
        assert_eq!(st.mode.as_deref(), Some("bot"));
        assert_eq!(st.runs_dir.as_deref(), Some("/mnt/engagement/runs"));
        assert_eq!(
            st.active_run.as_deref(),
            Some("20251226T090000Z-hk-99-test-9")
        );
    }
}
