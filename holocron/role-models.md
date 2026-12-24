# Security roles and model mapping

Ten security-service roles are mapped onto the droid naming scheme and onto LLM gateway
capability aliases. The naming itself lives in `config/naming.example.yaml`; the gateway
configuration lives in `llm-gateway/gateway.example.yaml`. This page explains both.

Existing prefixes are unchanged: `ct-00`, `hk-##`, `ig-##`, `ig-11`, `id-##`, `fx-##`,
`r5-##`, `kx-##`, `tk-###`. Three new classes extend the same taxonomy for roles that had no
droid class yet:

| New class | Droid basis | Role |
|-----------|-------------|------|
| `bd-##` | BD explorer droids (small, methodical scanners) | Vulnerability assessment |
| `tc-##` | TC protocol droids (etiquette, rules and records) | Compliance auditing (GRC) |
| `ra-##` | RA-7 protocol / advisor droids | vCISO (advisory, GRC) |

`ra-##` and `tc-##` are advisory droids on the **advisory plane**: they work from promoted
findings and documents, not from target networks.

## Role to droid class

| # | Security role | Droid class | Plane | Notes |
|---|---------------|-------------|-------|-------|
| 1 | Blackbox penetration testing | `hk-##` | execution | Existing "pentest and red team" class |
| 2 | Whitebox code assessments | `ig-##` (`ig-11` for web apps with Burp Suite Pro) | execution | Existing "exploitation and web apps" class, extended to source review |
| 3 | Reverse engineering | `r5-##` | execution | Existing class; air-gapped |
| 4 | Forensic analysis | `fx-##` | execution | Existing "DFIR and forensics" class |
| 5 | Incident response | `fx-##` | execution | Shares the DFIR class |
| 6 | Vulnerability assessment | `bd-##` (new) | execution | Scanning, validation and prioritisation without exploitation |
| 7 | Threat hunter | `kx-##` | execution | Existing "blue team and SOC" class |
| 8 | Exploit development | `ig-##` | execution | Existing "exploitation" class |
| 9 | vCISO | `ra-##` (new) | advisory | Security strategy, risk and executive reporting |
| 10 | Compliance auditing | `tc-##` (new) | advisory | Framework mapping and audit evidence |

Role templates follow the existing rule (`bd-00-template`, `tc-00-template`, `ra-00-template`);
disposable test clones use `9x` numbers. Nix role modules for the new classes are not written yet.

## Gateway aliases

Runners and the control plane keep requesting capability aliases, never backend hosts.
Each role gets its own runner alias so its model can be tuned without touching other roles;
`runner-fast` stays as the generic default and as the fallback for any role alias that a
deployment does not define.

| Role | Gateway alias |
|------|---------------|
| Blackbox penetration testing | `runner-blackbox` |
| Whitebox code assessments | `runner-whitebox` |
| Reverse engineering | `runner-re` |
| Forensic analysis | `runner-forensics` |
| Incident response | `runner-ir` |
| Vulnerability assessment | `runner-vulnassess` |
| Threat hunter | `runner-hunt` |
| Exploit development | `runner-exploitdev` |
| vCISO | `advisory-vciso` |
| Compliance auditing | `advisory-compliance` |
| Tasker (control plane) | `tasker-reasoning` |
| QA / reporting (control plane) | `qa-report` |
| Any runner without a role alias | `runner-fast` |

## Model tiers

| Tier | Model | When |
|------|-------|------|
| Everyday local | `gemma-4-26B-A4B-it-uncensored-heretic` (Gemma 4 26B) | Default while the model host also runs other services. Top self-hosted model in a Dec 2026 43-model pentesting benchmark (83/100, zero refusals). |
| Dedicated local | `DeepSeek-V4.1-Flash-1214` (UD-IQ2_XXS, 65536 ctx) | When the model host is dedicated to the foundry and other local models are stopped. 92/100 in the same benchmark; #2 black-box F1 (0.729, 74.5% recall) in a Dec 2026 security-research benchmark. |
| Secondary local fallback | `Dolphin3.0-Mistral-24B` (installed) or `Qwen4-35B-A3B` (recommended upgrade) | When the primary model host is unavailable and runners use a secondary host. |
| Optional hosted / future GPU tier | see per-role table | Only when engagement policy allows data to leave the lab, or once a larger GPU host serves these models. |

Benchmarks: Sn1per local LLM pentesting benchmark (Dec 2026) and Escape "benchmarking AI
models for security research" (Dec 2026).

## Recommended models per role

| Role | Everyday local | Dedicated local | Optional hosted / future GPU tier | Context | Reasoning hint |
|------|----------------|-----------------|-----------------------------------|---------|----------------|
| Blackbox penetration testing | Gemma 4 26B | DeepSeek-V4.1-Flash-1214 | Claude Opus 5.5 (primary) / Kimi K3.1 Pro / GLM-5.4 | 64k | high; long attack chains, keep tool output trimmed |
| Whitebox code assessments | Gemma 4 26B | DeepSeek-V4.1-Flash-1214 | Qwen4 Max (0.904 white-box F1) / MiniMax M4 / Claude Opus 5.5 / GPT-6 Sol Daybreak | 64k | high; review file by file, cite code locations |
| Reverse engineering | Gemma 4 26B | DeepSeek-V4.1-Flash-1214 | Qwen4 Max / MiniMax M4 / Claude Opus 5.5 / GPT-6 Sol Daybreak | 64k | high; static analysis only |
| Forensic analysis | Gemma 4 26B | DeepSeek-V4.1-Flash-1214 | Claude Opus 5.5 / Qwen4 Max | 64k | medium-high; timeline correlation, preserve evidence hashes |
| Incident response | Gemma 4 26B | DeepSeek-V4.1-Flash-1214 | Claude Opus 5.5 / Qwen4 Max | 32k-64k | medium; fast triage first, then correlation |
| Vulnerability assessment | Gemma 4 26B | DeepSeek-V4.1-Flash-1214 | DeepSeek-V4.1-Flash-1214 / GLM-5.3 Flash (fast triage), escalate to Gemma 4 26B / Kimi K3.1 Pro | 32k-64k | low-medium; high volume, dedupe and prioritise |
| Threat hunter | Gemma 4 26B | DeepSeek-V4.1-Flash-1214 | DeepSeek-V4.1-Flash-1214 / GLM-5.3 Flash (fast triage), escalate to Gemma 4 26B / Kimi K3.1 Pro | 32k-64k | medium; hypothesis-driven queries over logs |
| Exploit development | Gemma 4 26B | DeepSeek-V4.1-Flash-1214 | Claude Opus 5.5 (primary) / Kimi K3.1 Pro / GLM-5.4 | 64k | high; iterative, verify each step in the lab |
| vCISO | Gemma 4 26B | DeepSeek-V4.1-Flash-1214 | Claude Opus 5.5 / GPT-6 Sol Daybreak | 64k | medium; long-context policy and executive reporting |
| Compliance auditing | Gemma 4 26B | DeepSeek-V4.1-Flash-1214 | Claude Opus 5.5 / GPT-6 Sol Daybreak | 64k | medium; framework mapping with evidence references |
| Tasker (`tasker-reasoning`) | Gemma 4 26B | DeepSeek-V4.1-Flash-1214 | Claude Opus 5.5 / Kimi K3.1 Pro | 64k | high; planning, decomposition, droid-class selection |
| QA / reporting (`qa-report`) | Gemma 4 26B | DeepSeek-V4.1-Flash-1214 | Claude Opus 5.5 / GPT-6 Sol Daybreak | 64k | medium-high; careful evidence review and writing |

Secondary local fallback for every row: `Dolphin3.0-Mistral-24B`, or `Qwen4-35B-A3B` if added.

The "reasoning hint" is guidance for role prompts and sampling settings; how it is passed
depends on the backend (for example a thinking toggle or a reasoning-effort parameter).

## Isolation notes

- `r5-##` (reverse engineering / detonation) stays air-gapped with no model access by default.
  `runner-re` applies only to static analysis on an isolated analysis host that the operator
  explicitly connects to the gateway; detonated samples never get model or network access.
- Advisory droids (`ra-##`, `tc-##`) read promoted findings through the reporting promotion
  gate (see [data-isolation.md](data-isolation.md)); they do not reach target networks.
- Hosted models are used only when the engagement policy allows data to leave the lab.
