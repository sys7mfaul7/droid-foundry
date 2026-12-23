# Changelog

## 2026-12-23 - Initial scaffold

- Created the standalone private `droid-foundry` repository.
- Added `nix/runner-llm.nix` (shared runner-bot / LLM module) and role modules
  `nix/roles/role-hk-00.nix`, `role-ig-00.nix`, `role-ig-11.nix`, plus `apply-role.sh`
  (looks for the shared module beside the role files or in the parent `nix/` directory).
  Host-specific comments in the runner module were replaced with generic wording.
- Added portable QEMU/KVM launcher `deploy/qemu/athena` (new `ATHENA_DIR` image-directory override)
  and engagement-disk guide.
- Added Proxmox `import-template.sh` (dry-run by default) and deployment notes.
- Added LLM gateway example config and notes (capability aliases, per-role key placeholders).
- Added orchestrator design and `foundry-ctl` CLI stub (`status`, `dispatch`, `collect`).
- Added configurable naming example and dedicated `holocron/` documentation.
