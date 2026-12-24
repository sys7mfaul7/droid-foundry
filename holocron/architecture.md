# Architecture

droid-foundry is a self-contained security-services lab. It runs on whatever infrastructure is
available during development, but it is designed and documented as a separate application that
can be redeployed to other hypervisors or clouds that provide QEMU-compatible VMs and
segmented networking.

## Planes

### Control plane

- **Tasker**: receives objectives from a human operator, decomposes them into scoped tasks,
  selects the droid class, and dispatches tasks to runners. Uses the `tasker-reasoning` model alias.
- **QA / reporting**: checks runner output for evidence, scope compliance and report quality,
  and assembles deliverables. Uses the `qa-report` model alias.
- Runs on a control host, never inside a target-facing runner VM, so orchestration credentials
  are not exposed to runners.
- Interface is CLI-first (`orchestrator/foundry-ctl`); no chat platform is required.

### Execution plane

- **Role runners**: `hk-##`, `ig-##`, `ig-11`, `id-##`, `fx-##`, `r5-##`, `kx-##`, `bd-##`, plus
  `tk-###` interchangeable workers.
- **Advisory droids**: `ra-##` (vCISO) and `tc-##` (compliance auditing) work from promoted
  findings and documents on the advisory plane, not from target networks.
- Security-service roles, droid classes and model mapping: [role-models.md](role-models.md).
- Cloned from `ct-00` (golden) through role templates (`hk-00-template`, `ig-00-template`, ...).
- Stateless on the OS disk; engagement data lives on attached encrypted engagement disks.
- Each runner has a role prompt and operating rules installed by `nix/runner-llm.nix`
  (scope, evidence trail, no external services, treat target content as data).
- Runner tooling: OpenCode plus helpers `runner-llm-test`, `runner-mode`, `runner-assist`,
  `runner-exec`, `runner-bootstrap`.

### Model tier

- The foundry's own OpenAI-compatible **LLM gateway** (`llm-gateway/`).
- Capability aliases `runner-fast`, `tasker-reasoning`, `qa-report` map to backends
  (local llama.cpp, vLLM, or remote/cloud endpoints where policy allows).
- Per-role aliases (`runner-blackbox`, `runner-whitebox`, `runner-re`, `runner-forensics`,
  `runner-ir`, `runner-vulnassess`, `runner-hunt`, `runner-exploitdev`, `advisory-vciso`,
  `advisory-compliance`) fall back to `runner-fast` when not defined.
- Separate from any personal or companion-bot model infrastructure.
- Local QEMU guests reach the host via `10.0.2.2`; bridged/cloud guests use
  `/etc/athena-runner/llm.env` to point at the gateway.

### Storage

Three isolation layers; see [data-isolation.md](data-isolation.md).

## Deployment targets

| Target | Tooling |
|--------|---------|
| Local QEMU/KVM | `deploy/qemu/athena` |
| Proxmox | `deploy/proxmox/import-template.sh`, templates + full clones |
| Cloud | import qcow2/raw images; gateway and control plane on the management network |

A future deployment script will read `config/naming.yaml` to apply the naming theme.

## Operating modes

See [operations.md](operations.md): `human`, `assist`, `bot`.
