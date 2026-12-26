# droid-foundry

Self-contained security-services lab built from role-based **droid** VMs (Athena OS / Nix).
It is developed on existing infrastructure but is designed as its own application: portable
across hypervisors (QEMU/KVM, Proxmox) and clouds that provide QEMU-compatible virtualization
and segmented networking, with its own model tier, its own CLI control plane, and its own
documentation ([holocron/](holocron/)).

Every droid can be driven by a **human**, a **human + bot assistant**, or a **bot** directed by
an operator or a tasker bot. Engagement data is isolated per engagement and per role.

## Authorized Use

droid-foundry is intended for **authorized security testing** and **isolated lab environments**
only. Use it solely against systems you own or have explicit written permission to assess,
within the declared engagement scope. Do not use this project for unauthorized access,
disruption, or any activity that violates applicable law or the rules of the target environment.

## Architecture

```
                          +--------------------------------------------+
   Human operator  <--->  | Control plane                              |
   (CLI / portal / TUI)   |  admin portal (foundry-cp v1)              |
                          |    config/roles.yaml: built-in + custom    |
                          |  tasker (tasker-reasoning)                 |
                          |  QA/reporting (qa-report)                  |
                          +-----+--------------------------+-----------+
                                | dispatch (SSH)           | collect / review
                                v                          ^
        +-----------------------+--------------------------+----------------------+
        | Execution plane: Athena OS role runners                                 |
        |  red, network              hk-##                                        |
        |  web, bugbounty, mobile    ig-## / ig-11                                |
        |  osint                     id-##                                        |
        |  forensic                  fx-##                                        |
        |  blue                      kx-##                                        |
        |  cracker, dos, student     tk-###                                       |
        |  malware                   r5-## (air-gapped, no model access)          |
        +-------------+----------------------------------------+------------------+
                      | OpenAI-compatible API                  | artifacts
                      v                                        v
        +---------------------------------+     +----------------------------------+
        | Modular LLM gateway             |     | Isolated storage                 |
        |  runner-<role>                  |     |  L1 per-engagement LUKS disks    |
        |  runner-fast (fallback)         |     |  L2 role-isolated artifact store |
        |  tasker-reasoning               |     |  promotion gate (QA review)      |
        |  qa-report                      |     |  L3 deliverables                 |
        |  everyday local: Gemma 4 26B    |     +----------------------------------+
        |  dedicated local: unset         |
        |  optional hosted (policy)       |
        +---------------------------------+
```

```mermaid
flowchart TB
  H["Human operator"]
  subgraph CP["Control plane (CLI-first)"]
    P["Admin portal (planned)<br/>config/roles.yaml<br/>built-in + custom roles"]
    T["Tasker<br/>tasker-reasoning"]
    Q["QA / reporting<br/>qa-report"]
  end
  subgraph EP["Execution plane: Athena OS role runners"]
    R1["hk-##<br/>red, network"]
    R2["ig-## / ig-11<br/>web, bugbounty, mobile"]
    R3["id-##<br/>osint"]
    R4["fx-##<br/>forensic"]
    R5["kx-##<br/>blue"]
    R6["tk-###<br/>cracker, dos, student"]
    R7["r5-##<br/>malware, air-gapped"]
  end
  subgraph GW["LLM gateway"]
    GA["runner-role aliases<br/>runner-fast fallback"]
    GC["tasker-reasoning<br/>qa-report"]
    GM["Everyday local: Gemma 4 26B<br/>dedicated local: unset<br/>optional hosted by policy"]
  end
  subgraph ST["Isolated storage"]
    L1["L1 per-engagement LUKS disks"]
    L2["L2 role-isolated artifact store"]
    PG{"Promotion gate<br/>QA review"}
    L3["L3 deliverables"]
  end
  H <--> T
  H -.-> P
  P -.->|"role catalog"| T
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
  GA --> GM
  GC --> GM
  R1 --> L1
  R2 --> L1
  R3 --> L1
  R4 --> L1
  R5 --> L1
  R6 --> L1
  R7 -.->|"exported analysis only"| L1
  L1 -->|"collect"| L2
  L2 --> PG
  Q -.->|"review"| PG
  PG -->|"approved"| L3
  L2 -->|"collect / review"| Q
```

- **Control plane** (tasker + QA/reporting, plus the v1 admin portal in `control-plane/`) never
  runs inside a target-facing runner VM. The portal manages the deployment role catalog
  [`config/roles.yaml`](config/roles.example.yaml) (built-in Athena OS roles and custom roles).
- **Execution plane** runners are role-scoped and stateless on the OS disk; engagement data
  lives on attached encrypted disks. The `r5-##` malware runner stays air-gapped.
- **LLM gateway** ([`llm-gateway/`](llm-gateway/README.md)) is the foundry's own router; it does
  not share personal/companion-bot backends. Runners request `runner-<role>`, which falls back
  to `runner-fast`; the control plane uses `tasker-reasoning` and `qa-report`.
- **Storage** isolates each engagement and each security role (see
  [holocron/data-isolation.md](holocron/data-isolation.md)).

## Engagement workflow

```mermaid
flowchart TD
  A["1. Provision engagement LUKS disk (L1)"] --> B["2. Start assigned role droids and attach the disk"]
  B --> C["3. Tasker scopes objectives and dispatches role tasks"]
  C --> M{"Operating mode"}
  M -->|"human"| MH["human: operator works by hand<br/>runner bot stays idle"]
  M -->|"assist"| MA["assist: human plus runner-assist<br/>OpenCode in tmux"]
  M -->|"bot"| MB["bot: operator or tasker runs<br/>runner-exec over SSH"]
  MH --> ART["Artifacts written on the engagement disk"]
  MA --> ART
  MB --> ART
  ART --> COL["foundry-ctl collect"]
  COL --> L2["L2 role-isolated artifact store<br/>eng-id / role prefix"]
  L2 --> G{"Promotion gate<br/>QA / reporting review"}
  G -->|"rework"| C
  G -->|"approved"| L3["L3 deliverables"]
  L3 --> TD["Teardown: unmount, detach disk,<br/>destroy disposable runners or roll back ig-11"]
```

Details: [holocron/operations.md](holocron/operations.md) (lifecycle and sequence diagram),
[holocron/architecture.md](holocron/architecture.md) (components and control plane) and
[holocron/role-models.md](holocron/role-models.md) (roles and LLM routing).

## Droid naming

Naming is configurable in [`config/naming.example.yaml`](config/naming.example.yaml); the default keeps the droid theme.

| Name | Role |
|------|------|
| `ct-00` | Golden base template (clone source, never used for work) |
| `hk-##` | Pentest and red team |
| `ig-##` | Exploitation and web apps |
| `ig-11` | Persistent Burp Suite Pro web VM (fixed hostname/MAC/machine-id; swaps engagement disks) |
| `id-##` | OSINT and recon |
| `fx-##` | DFIR and forensics |
| `r5-##` | Malware detonation and reverse engineering (air-gapped) |
| `kx-##` | Blue team and SOC |
| `tk-###` | Interchangeable concurrency workers |

## Security roles

Roles use the Athena OS built-in role names: `red`, `web`, `bugbounty`, `network`, `osint`,
`blue` (including threat hunting), `forensic`, `malware`, `mobile`, `cracker`, `dos` and
`student`. Each role maps onto the existing droid prefixes above. The role catalog
[`config/roles.example.yaml`](config/roles.example.yaml) defines every role, built-in or custom, with the same parameter
schema (droid prefix, gateway alias, model tiers, context, reasoning, network policy,
payloads, prompt profile, tools), so a future admin control plane or portal can add custom
roles and override parameters without code changes. See
[holocron/role-models.md](holocron/role-models.md).

Role templates are named `<prefix>-00-template` (e.g. `hk-00-template`); disposable test
clones use `9x` numbers (e.g. `hk-99-test`).

## Operating modes

| Mode | Who drives | How |
|------|------------|-----|
| `human` | Operator by hand | SPICE/RDP console or SSH; runner bot stays idle |
| `assist` | Human + bot assistant | `runner-assist` opens OpenCode in tmux beside the operator |
| `bot` | Bot, directed by operator or tasker | `runner-exec` runs headless tasks and writes structured artifacts |

Switch or show the mode inside a guest with `runner-mode [human|assist|bot]`.

## Repository layout

| Path | Contents |
|------|----------|
| [`config/`](config/roles.example.yaml) | Naming theme, droid prefixes ([`naming.example.yaml`](config/naming.example.yaml)) and role catalog ([`roles.example.yaml`](config/roles.example.yaml)) |
| [`nix/`](nix/runner-llm.nix) | Shared runner-LLM module, [role modules](nix/roles/apply-role.sh), `apply-role.sh` |
| [`deploy/qemu/`](deploy/qemu/README.md) | Local QEMU/KVM [launcher](deploy/qemu/athena) and engagement-disk guide |
| [`deploy/proxmox/`](deploy/proxmox/README.md) | Template [import helper](deploy/proxmox/import-template.sh) and Proxmox deployment notes |
| [`llm-gateway/`](llm-gateway/README.md) | Modular OpenAI-compatible gateway [config example](llm-gateway/gateway.example.yaml) and notes |
| [`orchestrator/`](orchestrator/README.md) | CLI-first control plane design and [`foundry-ctl`](orchestrator/foundry-ctl) stub |
| [`control-plane/`](control-plane/README.md) | v1 Rust control plane: Axum daemon, embedded Web Portal, Ratatui TUI, Tasker and QA loops |
| [`holocron/`](holocron/architecture.md) | Dedicated project documentation: [architecture](holocron/architecture.md), [operations](holocron/operations.md), [data isolation](holocron/data-isolation.md), [roles and models](holocron/role-models.md), [changelog](holocron/changelog.md) |

## Quickstart (local QEMU/KVM)

1. Build or import the golden image `ct-00-golden.qcow2` and clone role images
   (see [`deploy/qemu/README.md`](deploy/qemu/README.md)).
2. Copy `nix/` into the guest (e.g. `/tmp/nix`) and apply a role as root:
   ```sh
   sudo bash /tmp/nix/roles/apply-role.sh ig-11     # or hk-00 / ig-00
   ```
3. Start the VM, optionally with an engagement disk:
   ```sh
   ATHENA_DIR=$HOME/foundry-images deploy/qemu/athena --vm ig-11 run
   ATHENA_DIR=$HOME/foundry-images ATHENA_DATA_DISK=$HOME/foundry-images/engagements/eng-e001-ig-11.qcow2 \
     deploy/qemu/athena --vm ig-11 run
   ```
4. Inside the guest: `runner-llm-test`, then `runner-mode assist` or `runner-mode bot`.
5. From the control host: `orchestrator/foundry-ctl status`, `dispatch`, `collect`.
6. Optional v1 portal / TUI (see [`control-plane/README.md`](control-plane/README.md)):
   ```sh
   cd control-plane && cargo build --release
   ./target/release/foundry-cp serve          # http://127.0.0.1:8787
   ./target/release/foundry-cp tui            # Ratatui console against the local API
   ```

## Status

Initial scaffold. Role modules `hk-00`, `ig-00`, `ig-11` and the runner module are carried
over from the prototype build; `id`, `fx`, `r5`, `kx` and `tk` roles are planned.
The gateway remains a design stub. The v1 control plane (`control-plane/`) adds an Axum
daemon, embedded Web Portal, Ratatui TUI, Tasker loop (`tasker-reasoning`) and QA /
reporting loop (`qa-report`) with the L2 to L3 promotion gate.
Role catalog with Athena OS role names, model mapping and custom-role schema added 2026-12-24 (see [holocron/role-models.md](holocron/role-models.md)).
Architecture and workflow diagrams refreshed 2026-12-24 (see [holocron/changelog.md](holocron/changelog.md)).
Control plane v1 added 2026-12-26 (see [holocron/changelog.md](holocron/changelog.md)).

## License

Copyright 2026 sys7mfaul7. Licensed under the [Apache License, Version 2.0](LICENSE).
