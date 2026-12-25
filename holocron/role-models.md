# Roles and model mapping

droid-foundry uses the **Athena OS built-in cyber security roles** as its canonical roles and
keeps the existing Star Wars droid prefixes (`ct-00`, `hk-##`, `ig-##`, `ig-11`, `id-##`,
`fx-##`, `r5-##`, `kx-##`, `tk-###`). No additional prefixes are introduced.

The machine-readable catalog is `config/roles.example.yaml`. Every role, built-in or custom,
uses the same declarative schema so the future admin control plane / portal can create,
update and delete custom roles and override any parameter without code changes.

## Built-in Athena OS roles

| Athena OS role | Display name | Droid prefix | Gateway alias | Everyday local | Dedicated local (unset) | Optional hosted / future GPU tier | Context | Reasoning |
|----------------|--------------|--------------|---------------|----------------|-----------------|-----------------------------------|---------|-----------|
| `red` | Red Teamer | `hk-##` | `runner-red` | Gemma 4 26B | unset | Claude Opus 5.5 / Kimi K3.1 Pro / GLM-5.4 / DeepSeek-V4.1-Flash-1214 | 64k | high |
| `web` | Web Pentester | `ig-##`, `ig-11` | `runner-web` | Gemma 4 26B | unset | Qwen4 Max / MiniMax M4 / Claude Opus 5.5 / GPT-6 Sol Daybreak / DeepSeek-V4.1-Flash-1214 | 64k | high |
| `bugbounty` | Bug Bounty Hunter | `ig-##` | `runner-bugbounty` | Gemma 4 26B | unset | DeepSeek-V4.1-Flash-1214 / GLM-5.3 Flash / Kimi K3.1 Pro | 64k | medium |
| `network` | Network Analyst | `hk-##` (alt. `id`) | `runner-network` | Gemma 4 26B | unset | DeepSeek-V4.1-Flash-1214 / GLM-5.3 Flash / Kimi K3.1 Pro | 64k | medium |
| `osint` | OSINT Specialist | `id-##` | `runner-osint` | Gemma 4 26B | unset | DeepSeek-V4.1-Flash-1214 / GLM-5.3 Flash / Gemma 4 26B | 32k | medium |
| `blue` | Blue Teamer | `kx-##` | `runner-blue` | Gemma 4 26B | unset | DeepSeek-V4.1-Flash-1214 / GLM-5.3 Flash / Kimi K3.1 Pro | 64k | medium |
| `forensic` | Forensic Analyst | `fx-##` | `runner-forensic` | Gemma 4 26B | unset | Claude Opus 5.5 / Qwen4 Max / DeepSeek-V4.1-Flash-1214 | 64k | medium-high |
| `malware` | Malware Analyst | `r5-##` | `runner-malware` | Gemma 4 26B | unset | Qwen4 Max / MiniMax M4 / Claude Opus 5.5 / GPT-6 Sol Daybreak / DeepSeek-V4.1-Flash-1214 | 64k | high |
| `mobile` | Mobile Analyst | `ig-##` (alt. `r5`) | `runner-mobile` | Gemma 4 26B | unset | Qwen4 Max / MiniMax M4 / Claude Opus 5.5 / GPT-6 Sol Daybreak / DeepSeek-V4.1-Flash-1214 | 64k | high |
| `cracker` | Cracker Specialist | `tk-###` (alt. `hk`) | `runner-cracker` | Gemma 4 26B | unset | Gemma 4 26B / DeepSeek-V4.1-Flash-1214 | 32k | low |
| `dos` | DoS Tester | `tk-###` | `runner-dos` | Gemma 4 26B | unset | Gemma 4 26B / DeepSeek-V4.1-Flash-1214 | 32k | low |
| `student` | Enthusiast Student | `tk-###` | `runner-student` | Gemma 4 26B | unset | Gemma 4 26B / DeepSeek-V4.1-Flash-1214 | 32k | low |
| Tasker (control plane) | - | - | `tasker-reasoning` | Gemma 4 26B | unset | Claude Opus 5.5 / Kimi K3.1 Pro / DeepSeek-V4.1-Flash-1214 | 64k | high |
| QA / reporting (control plane) | - | - | `qa-report` | Gemma 4 26B | unset | Claude Opus 5.5 / GPT-6 Sol Daybreak / DeepSeek-V4.1-Flash-1214 | 64k | medium-high |

Scope per role:

- `red`: Blackbox penetration testing, attack-path chaining, active red teaming.
- `web`: Web app and API testing, Burp Suite Pro (ig-11), whitebox web code review.
- `bugbounty`: Recon plus web and API exploitation within program scope.
- `network`: Network and infrastructure pentesting and vulnerability assessment.
- `osint`: Recon and intelligence gathering from public sources.
- `blue`: SOC, defensive operations, threat hunting, detection engineering.
- `forensic`: DFIR, forensic analysis, incident response.
- `malware`: Malware detonation and reverse engineering.
- `mobile`: Mobile app and binary testing.
- `cracker`: Credential and hash cracking, wordlist and rule generation.
- `dos`: Stress and resilience testing, strictly scoped and authorized.
- `student`: Lab, training and CTF practice.

Prefix choices where more than one class could fit:

- `network`: `hk-##` (infrastructure pentesting); `id-##` can be used for discovery-only work.
- `mobile`: `ig-##` for dynamic app and API testing; `r5-##` for static binary analysis.
- `cracker`: `tk-###` workers for cracking jobs; `hk-##` when cracking is part of a red-team engagement.
- `dos` and `student`: `tk-###` interchangeable workers.

## Model tiers

| Tier | Model | When |
|------|-------|------|
| Everyday local | `gemma-4-26B-A4B-it-uncensored-heretic` (Gemma 4 26B) | Default while the model host also runs other services. Top self-hosted model in a Dec 2026 43-model pentesting benchmark (83/100, zero refusals). |
| Dedicated local | unset for now | DeepSeek-V4.1-Flash-1214 (UD-IQ2_XXS, about 300 GB) was pulled from this slot because it crashed and left too little memory headroom. 300 GB 2-bit models need more than 128 GiB unified RAM or multi-GPU hosts. The model is kept for other uses. |
| Secondary local fallback | `Dolphin3.0-Mistral-24B` (installed) or `Qwen4-35B-A3B` (recommended upgrade) | Every role, when the primary model host is unavailable and runners use a secondary host. |
| Optional hosted / future GPU tier | see table, including `DeepSeek-V4.1-Flash-1214` | Only when engagement policy allows data to leave the lab, or on a larger multi-GPU / high-RAM host that serves these models. |

## Role schema

| Field | Meaning |
|-------|---------|
| `id` | Stable role id; built-in ids match Athena OS `cyber.role` values |
| `display_name` | Human-readable name |
| `source` | `athena-nix` (built-in) or `custom` (user-defined) |
| `athena_module` | Athena OS role module, or `null` for custom roles |
| `droid_prefix` | Droid class for the role's VMs |
| `droid_instances` | Droid instances or templates that can run the role |
| `alternate_prefix` | Optional second droid class that can host the role |
| `scope` | Short description of the work |
| `model_alias` | Gateway capability alias requested by the role's runner |
| `everyday_local`, `dedicated_local`, `secondary_local` | Local model per tier |
| `hosted_optional` | Hosted / future GPU-host models, only if policy allows |
| `context_window` | Recommended context in tokens |
| `reasoning_effort` | `low`, `medium`, `medium-high`, `high` |
| `network_policy` | `segmented`, `internet-recon`, `management`, `isolated-evidence`, `none`, `scoped-target-only`, `lab-only` |
| `airgap` | `true` when the role's VMs have no network or model access by default |
| `payloads` | Payload / wordlist repositories the role expects |
| `prompt_profile` | Role prompt profile for the runner bot |
| `allowed_tools` | Representative tools the role may use |
| `enabled` | `false` hides the role from the portal and provisioning |

Custom roles are listed under `custom_roles` with `source: custom` and `athena_module: null`;
the catalog includes a disabled `cloud-audit` example.

## Gateway aliases

Each built-in role has its own alias (`runner-<role id>`). `runner-fast` stays the generic
default, and any role alias a deployment does not define falls back to `runner-fast`.
`tasker-reasoning` and `qa-report` remain the control-plane aliases.

## Isolation notes

- `malware` runs on `r5-##`, which stays air-gapped with no model access by default.
  `runner-malware` applies only to static analysis on an isolated analysis host that the
  operator explicitly connects to the gateway; detonated samples never get model or network access.
- `dos` is strictly scoped: only explicitly authorized targets, within agreed limits.
- Hosted models are used only when the engagement policy allows data to leave the lab.

## Gateway role routing

```mermaid
flowchart TD
  RUN["Role runner"] --> ALIAS["Request runner-role"]
  MAL["r5-## malware runner<br/>air-gapped, no model access by default"]
  ANA["Isolated analysis host<br/>connected by the operator"]
  ALIAS --> DEF{"Role alias defined<br/>in this deployment?"}
  DEF -->|"yes"| POL{"Engagement policy"}
  DEF -->|"no"| FAST["runner-fast fallback"]
  FAST --> POL
  POL -->|"local only"| E["Everyday local<br/>Gemma 4 26B"]
  POL -->|"data may leave the lab"| HO["Optional hosted models"]
  E -->|"primary host unavailable"| SEC["Secondary local fallback<br/>Dolphin3.0-Mistral-24B"]
  DED["Dedicated local: unset for now"]
  MAL -.->|"no gateway path"| ANA
  ANA -.->|"runner-malware, operator approved"| ALIAS
  TASK["Tasker"] --> TR["tasker-reasoning"]
  QA["QA / reporting"] --> QR["qa-report"]
  TR --> E
  QR --> E
```

Custom roles added through the planned admin portal get a `runner-<custom id>` alias the
same way and fall back to `runner-fast` when the deployment does not define it.
