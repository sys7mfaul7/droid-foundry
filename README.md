# droid-foundry

Self-contained security-services lab built from role-based **droid** VMs (Athena OS / Nix).
It is developed on existing infrastructure but is designed as its own application: portable
across hypervisors (QEMU/KVM, Proxmox) and clouds that provide QEMU-compatible virtualization
and segmented networking, with its own model tier, its own CLI control plane, and its own
documentation (`holocron/`).

Every droid can be driven by a **human**, a **human + bot assistant**, or a **bot** directed by
an operator or a tasker bot. Engagement data is isolated per engagement and per role.

## Architecture

```
                         +--------------------------------------+
   Human operator  <---> | Control plane                        |
   (CLI-first)           |  tasker (reasoning)  +  QA/reporting |
                         +----+--------------------+------------+
                              | dispatch (SSH)     | collect / review
                              v                    ^
        +---------------------+--------------------+---------------------+
        | Execution plane: role runners                                  |
        |  hk-##  ig-##  ig-11  id-##  fx-##  kx-##  r5-## (air-gapped)   |
        |  tk-### interchangeable workers                                |
        +-----------+----------------------------------+-----------------+
                    | OpenAI-compatible API            | artifacts
                    v                                  v
        +---------------------------+     +----------------------------------+
        | Modular LLM gateway       |     | Isolated storage                 |
        |  runner-fast              |     |  L1 per-engagement LUKS disks    |
        |  tasker-reasoning         |     |  L2 role-isolated artifact store |
        |  qa-report                |     |  L3 reporting promotion gate     |
        +---------------------------+     +----------------------------------+
```

```mermaid
flowchart LR
  H[Human operator] <-->|CLI| T[Tasker + QA/reporting<br/>control plane]
  T -->|dispatch: ssh runner-exec| R1[hk-## pentest]
  T -->|dispatch| R2[ig-## / ig-11 web]
  T -->|dispatch| R3[id / fx / kx]
  R1 & R2 & R3 -->|collect artifacts| T
  R1 & R2 & R3 --> G[LLM gateway<br/>runner-fast / tasker-reasoning / qa-report]
  T --> G
  G --> B[(llama.cpp / vLLM / remote)]
  R1 & R2 & R3 --> S1[(L1 per-engagement LUKS disk)]
  S1 --> S2[(L2 role-isolated artifact store)]
  S2 -->|promotion gate| S3[(L3 deliverables)]
```

- **Control plane** (tasker + QA/reporting) never runs inside a target-facing runner VM.
- **Execution plane** runners are role-scoped and stateless on the OS disk; engagement data
  lives on attached encrypted disks.
- **LLM gateway** is the foundry's own router; it does not share personal/companion-bot backends.
- **Storage** isolates each engagement and each security role (see `holocron/data-isolation.md`).

## Droid naming

Naming is configurable in `config/naming.example.yaml`; the default keeps the droid theme.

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
`config/roles.example.yaml` defines every role, built-in or custom, with the same parameter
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

```
config/            naming theme, droid prefixes and role catalog (examples)
nix/               shared runner-LLM module, role modules, apply-role.sh
deploy/qemu/       local QEMU/KVM launcher and engagement-disk guide
deploy/proxmox/    template import helper and Proxmox deployment notes
llm-gateway/       modular OpenAI-compatible gateway config (example) and notes
orchestrator/      CLI-first control plane design and foundry-ctl stub
holocron/          dedicated project documentation
```

## Quickstart (local QEMU/KVM)

1. Build or import the golden image `ct-00-golden.qcow2` and clone role images
   (see `deploy/qemu/README.md`).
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

## Status

Initial scaffold. Role modules `hk-00`, `ig-00`, `ig-11` and the runner module are carried
over from the prototype build; `id`, `fx`, `r5`, `kx` and `tk` roles are planned.
The gateway and orchestrator are design stubs plus a minimal CLI.
Role catalog with Athena OS role names, model mapping and custom-role schema added 2026-12-24 (see `holocron/role-models.md`).
