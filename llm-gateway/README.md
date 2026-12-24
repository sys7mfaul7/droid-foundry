# LLM gateway (modular model tier)

The foundry has its **own** OpenAI-compatible LLM gateway. It is separate from any
personal or companion-bot model routing that may exist on the same hardware, so:

- lab traffic, prompts and engagement data never pass through personal bot routers,
- the lab can be redeployed to another hypervisor or cloud without carrying personal services,
- per-role API keys, rate limits and request logs belong to the lab only,
- models can be swapped per capability without rebuilding images.

## Capability aliases

| Alias | Used by | Typical backend |
|-------|---------|-----------------|
| `runner-fast` | role runner bots (OpenCode in `assist` / `bot` mode) | local llama.cpp or vLLM, tool-calling model |
| `tasker-reasoning` | tasker (planning, task decomposition, dispatch) | larger reasoning model |
| `qa-report` | QA / reporting stage | model tuned for careful review and writing |

Clients request an alias; the gateway maps it to a backend. See `gateway.example.yaml`.

### Per-role aliases

Each Athena OS built-in role has its own alias, so its model can be tuned without affecting
other roles. Custom roles added through the future admin control plane / portal get
`runner-<custom id>` aliases the same way. A role alias that a deployment does not define
falls back to `runner-fast`.

| Alias | Athena OS role | Droid class | Display name |
|-------|----------------|-------------|--------------|
| `runner-red` | `red` | `hk-##` | Red Teamer |
| `runner-web` | `web` | `ig-##`, `ig-11` | Web Pentester |
| `runner-bugbounty` | `bugbounty` | `ig-##` | Bug Bounty Hunter |
| `runner-network` | `network` | `hk-##` (alt. `id`) | Network Analyst |
| `runner-osint` | `osint` | `id-##` | OSINT Specialist |
| `runner-blue` | `blue` | `kx-##` | Blue Teamer |
| `runner-forensic` | `forensic` | `fx-##` | Forensic Analyst |
| `runner-malware` | `malware` | `r5-##` | Malware Analyst (air-gapped by default) |
| `runner-mobile` | `mobile` | `ig-##` (alt. `r5`) | Mobile Analyst |
| `runner-cracker` | `cracker` | `tk-###` (alt. `hk`) | Cracker Specialist |
| `runner-dos` | `dos` | `tk-###` | DoS Tester |
| `runner-student` | `student` | `tk-###` | Enthusiast Student |

### Model tiers

| Tier | Model |
|------|-------|
| Everyday local | `gemma-4-26B-A4B-it-uncensored-heretic` (Gemma 4 26B), while the model host also runs other services |
| Dedicated local | unset for now: 300 GB 2-bit models need more than 128 GiB unified RAM or multi-GPU hosts |
| Secondary local fallback | `Dolphin3.0-Mistral-24B`, or `Qwen4-35B-A3B` if added |
| Optional hosted / future GPU tier | per role, including `DeepSeek-V4.1-Flash-1214` on larger multi-GPU / high-RAM hosts; hosted models only when engagement policy allows data to leave the lab |

Per-role model recommendations, context windows (32k-64k) and reasoning effort are in
`../config/roles.example.yaml` and [../holocron/role-models.md](../holocron/role-models.md).

## Backends

The gateway config is the only place that knows where models live:

- **local llama.cpp** (`llama-server`, OpenAI-compatible `/v1`)
- **vLLM** (GPU hosts)
- **remote / cloud** OpenAI-compatible endpoints, only when engagement policy allows data to leave the lab

For testing, an existing model server can be pointed at temporarily; it is still reached
through the gateway URL so runners never learn backend addresses.

## Pointing VMs at the gateway

Each runner image defaults to `http://10.0.2.2:8080/v1`, the QEMU user-network alias for
the hypervisor host. That works for local QEMU/KVM VMs with `-netdev user`.

Bridged VMs (Proxmox, cloud) cannot use `10.0.2.2`. Create `/etc/athena-runner/llm.env`
inside the guest (root-owned; never overwritten by rebuilds):

```sh
ATHENA_LLM_BASE_URL=http://<gateway-host>:<gateway-port>/v1
ATHENA_LLM_MODEL=runner-fast
ATHENA_LLM_API_KEY=<per-role gateway key>
```

Then check with `runner-llm-test`. Note: the current runner module reads the base URL and
model from `llm.env`; per-role gateway keys are a planned addition (the OpenCode provider
currently sends a fixed placeholder key, which suits keyless local servers).

## Network placement

Put the gateway on the lab management network (or a WireGuard interface), reachable from
runner VMs but not from engagement target networks. Detonation VMs (`r5-##`) have no
model access by default.
