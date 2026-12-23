# Operations

## Operating modes

Set per user inside a guest with `runner-mode [human|assist|bot]`; `runner-mode` alone shows
the current mode and `runner-mode --reset` returns to the default (`human`).

### human

- Operator works by hand through the SPICE/RDP console or SSH.
- The runner bot stays idle and is not launched automatically.

### assist (human + bot assistant)

- `runner-mode assist`, then `runner-assist` opens OpenCode (TUI) in a tmux session next to the operator.
- The operator drives GUI tools; the assistant shares `/mnt/engagement`, parses output, runs CLI
  checks and drafts notes.

### bot (operator- or tasker-directed)

- `runner-mode bot`.
- Tasks are dispatched over SSH: `orchestrator/foundry-ctl dispatch <runner> "<task>"`, which runs
  `runner-exec -` in the guest.
- Artifacts: `task.md`, `events.jsonl`, `report.md`, `stderr.log`, `result.json`, `opencode.json`.
- `orchestrator/foundry-ctl collect <runner>` pulls them back.

## Remote piloting

- Console: SPICE (`remote-viewer spice://127.0.0.1:<port>`) for local QEMU; the hypervisor console
  or RDP for remote hypervisors.
- Shell: SSH, over the management network or VPN for remote deployments.
- Bot tasks: `foundry-ctl` from the control host.

## Golden template updates

1. Clone `ct-00-golden` to a working copy; never boot the golden image for work
   (the QEMU launcher refuses unless `ATHENA_ALLOW_GOLDEN=1`).
2. Apply updates in the working copy, verify, shut down cleanly.
3. Snapshot/export the working copy as the new `ct-00-golden` (keep the previous golden for rollback).
4. Rebuild role templates (`hk-00-template`, `ig-00-template`, ...) from the new golden and
   re-apply role modules with `nix/roles/apply-role.sh`.
5. `ig-11`: update carefully; keep hostname, MAC and machine-id unchanged so the Burp Suite Pro
   activation survives, and keep the post-activation snapshot.

## Engagement lifecycle

1. Create the engagement LUKS disk (see `deploy/qemu/README.md`).
2. Deploy or start the assigned droids; attach the engagement disk.
3. First use: `cryptsetup luksFormat`, open, `mkfs.ext4`, close, `engagement-mount`.
4. Work in the chosen mode; collect artifacts.
5. Teardown: `engagement-umount`, shut down, detach the disk.
   - Disposable instances: destroy the VM; keep the encrypted disk.
   - `ig-11`: roll back to the clean post-activation snapshot.
   - Archive or lock the engagement dataset after reporting.
