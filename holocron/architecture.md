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
- v1 also ships `control-plane/` (`foundry-cp serve` / `foundry-cp tui`): an Axum daemon,
  embedded Web Portal and Ratatui TUI that reuse the same inventory, SSH dispatch and
  collect layout. Tasker and QA / reporting run on the control host and call the LLM
  gateway aliases `tasker-reasoning` and `qa-report`.

### Execution plane

- **Role runners**: `hk-##`, `ig-##`, `ig-11`, `id-##`, `fx-##`, `r5-##`, `kx-##`, plus
  `tk-###` interchangeable workers.
- **Roles** use the Athena OS built-in role names (`red`, `web`, `bugbounty`, `network`,
  `osint`, `blue`, `forensic`, `malware`, `mobile`, `cracker`, `dos`, `student`), each mapped
  to an existing droid prefix. Custom roles can be added with the same schema.
- Role catalog, droid mapping, model mapping and schema: [role-models.md](role-models.md),
  `config/roles.example.yaml`.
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
- Per-role aliases (`runner-<role id>`, e.g. `runner-red`, `runner-blue`) fall back to
  `runner-fast` when not defined.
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

## Component and control-plane diagram

The planned admin control plane / portal manages the deployment role catalog
(`config/roles.yaml`, copied from [`config/roles.example.yaml`](../config/roles.example.yaml)).
Built-in Athena OS roles and custom roles share one schema, so the portal can add custom
roles (for example the disabled `cloud-audit` example) and override parameters without code
changes. Each role resolves to a droid prefix and a `runner-<role id>` gateway alias.

```mermaid
flowchart TB
  H["Human operator"]
  subgraph CP["Control plane (never inside a runner VM)"]
    P["Admin portal (planned)<br/>manages config/roles.yaml"]
    CAT["Role catalog<br/>12 built-in Athena OS roles<br/>+ custom roles"]
    T["Tasker<br/>tasker-reasoning"]
    Q["QA / reporting<br/>qa-report"]
  end
  subgraph EP["Execution plane: role runners"]
    R1["hk-##<br/>red, network"]
    R2["ig-## / ig-11<br/>web, bugbounty, mobile"]
    R3["id-##<br/>osint"]
    R4["fx-##<br/>forensic"]
    R5["kx-##<br/>blue"]
    R6["tk-###<br/>cracker, dos, student"]
    R7["r5-##<br/>malware, air-gapped"]
  end
  subgraph GW["LLM gateway"]
    GA["runner-role<br/>runner-fast fallback"]
    GC["tasker-reasoning<br/>qa-report"]
    BE["Everyday local: Gemma 4 26B<br/>dedicated local: unset<br/>optional hosted by policy"]
  end
  subgraph ST["Storage"]
    L1["L1 per-engagement LUKS"]
    L2["L2 role-isolated artifacts"]
    L3["L3 deliverables"]
  end
  H <--> T
  H -.-> P
  P --> CAT
  CAT -.->|"prefix, alias, policy"| T
  T -->|"dispatch over SSH"| R1
  T --> R2
  T --> R3
  T --> R4
  T --> R5
  T --> R6
  R1 --> GA
  R2 --> GA
  R3 --> GA
  R4 --> GA
  R5 --> GA
  R6 --> GA
  T --> GC
  Q --> GC
  GA --> BE
  GC --> BE
  R1 --> L1
  R2 --> L1
  R3 --> L1
  R4 --> L1
  R5 --> L1
  R6 --> L1
  R7 -.->|"exported analysis only"| L1
  L1 --> L2
  L2 -->|"promotion gate"| L3
  L2 --> Q
  Q -->|"approved findings"| L3
```
