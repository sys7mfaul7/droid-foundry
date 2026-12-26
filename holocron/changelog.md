# Changelog

## 2026-12-26 - Control plane v1

- Added the Rust workspace in [`control-plane/`](../control-plane/README.md): a single
  `foundry-cp` binary with `serve` (Axum HTTP/SSE daemon, default `127.0.0.1:8787`) and
  `tui` (Ratatui console).
- The daemon reads the existing runner inventory (`FOUNDRY_INVENTORY`, falling back to
  `orchestrator/runners.conf` then `runners.example.conf`), probes runners over SSH,
  switches `runner-mode`, dispatches `runner-exec -` with the task on stdin, streams parsed
  OpenCode `events.jsonl` over SSE, collects artifacts into the `foundry-ctl collect` layout,
  and starts/stops local QEMU VMs through `deploy/qemu/athena`.
- Embedded Web Portal (Fleet, Dispatch, Live Runs, Reports, Roles, Tasker, QA) and a
  Vim-friendly TUI. No Node/npm runtime is required to run the binary.
- Tasker loop uses gateway alias `tasker-reasoning` (fallback `local`) with staged approval
  or an autonomous multi-step loop. QA / reporting uses `qa-report` (fallback `local`) and
  implements the L2 to L3 promotion gate (`engagements/<engagement>/deliverables/`).
- Role catalog reads `config/roles.yaml` (falling back to `config/roles.example.yaml`) and
  can create, update and delete custom roles.
- Runner prefixes stay configurable through `config/naming.yaml` (falling back to
  `config/naming.example.yaml`); the control plane validates role `droid_prefix` values
  against that naming config rather than a hardcoded prefix list.
- Repository licensed under Apache-2.0 (`LICENSE`, copyright `sys7mfaul7`). README includes
  an Authorized Use disclaimer for authorized security testing and isolated labs.

## 2026-12-24 - Design docs and diagrams refresh

- Refreshed the ASCII and Mermaid architecture diagrams in [`README.md`](../README.md) to show
  the planned admin control plane / portal and its role catalog (`config/roles.yaml`, built-in
  Athena OS roles plus custom roles), Tasker and QA/reporting, the Athena OS role-based runners
  (`hk-##`, `ig-##` / `ig-11`, `id-##`, `fx-##`, `kx-##`, `tk-###`, and air-gapped `r5-##`),
  the LLM gateway (`runner-<role>`, `runner-fast` fallback, `tasker-reasoning`, `qa-report`)
  and L1 / L2 / promotion gate / L3 storage.
- Added an engagement and runner workflow diagram to [`README.md`](../README.md), covering the
  `human`, `assist` and `bot` modes and the promotion gate, and turned repository paths into
  links.
- Added Mermaid diagrams to [architecture.md](architecture.md) (components and control plane),
  [operations.md](operations.md) (end-to-end engagement sequence),
  [data-isolation.md](data-isolation.md) (L1 to L2 to L3 with the air-gapped `r5-##` boundary)
  and [role-models.md](role-models.md) (gateway role routing).
- Removed a duplicated heading in this changelog.

## 2026-12-24 - DeepSeek-V4.1-Flash-1214 pulled from the dedicated local slot

- Set `dedicated_local` to `null` for every role and the control-plane aliases in
  `config/roles.example.yaml`, and in the tier definitions in `llm-gateway/gateway.example.yaml`.
  DeepSeek-V4.1-Flash-1214 (UD-IQ2_XXS, about 300 GB) crashed and left too little memory headroom
  on the current model host; 300 GB 2-bit models need more than 128 GiB unified RAM or multi-GPU hosts.
- Kept DeepSeek-V4.1-Flash-1214 under `hosted_optional` for larger multi-GPU / high-RAM hosts.
- Updated `llm-gateway/README.md` and [role-models.md](role-models.md) to match.

## 2026-12-24 - Athena OS role names and custom-role schema

- Switched the role mapping to the Athena OS built-in role names (`red`, `web`, `bugbounty`,
  `network`, `osint`, `blue`, `forensic`, `malware`, `mobile`, `cracker`, `dos`, `student`).
- Removed vCISO, compliance auditing, the advisory plane and the added `bd-##`, `tc-##` and
  `ra-##` prefixes. The droid prefixes are the original `hk`, `ig`, `ig-11`, `id`, `fx`, `r5`,
  `kx` and `tk`.
- Added `config/roles.example.yaml`: one declarative schema for built-in and custom roles
  (id, display name, source, Athena module, droid prefix, model alias, model tiers, context,
  reasoning effort, network policy, air gap, payloads, prompt profile, allowed tools, enabled),
  intended for the future admin control plane / portal. Includes a disabled custom-role example.
- Replaced the earlier per-role gateway aliases with `runner-<role id>` aliases and updated
  role key placeholders and `runner-fast` fallbacks in `llm-gateway/gateway.example.yaml`.
- Rewrote [role-models.md](role-models.md) for the Athena OS roles.

## 2026-12-24 - Security roles and model mapping

- Mapped the ten security-service roles (blackbox penetration testing, whitebox code
  assessments, reverse engineering, forensic analysis, incident response, vulnerability
  assessment, threat hunter, exploit development, vCISO, compliance auditing) to droid
  classes and gateway aliases in `config/naming.example.yaml`.
- Added droid classes `bd-##` (vulnerability assessment), `tc-##` (compliance auditing) and
  `ra-##` (vCISO). Existing prefixes are unchanged.
- Added per-role gateway aliases, role key placeholders, `runner-fast` fallbacks and model
  tier / per-role model recommendations to `llm-gateway/gateway.example.yaml`.
- Added [role-models.md](role-models.md) with the full mapping, model tiers, context windows
  and reasoning hints.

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
