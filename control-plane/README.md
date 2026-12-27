# droid-foundry control plane (v1)

Rust workspace that builds a single `foundry-cp` binary:

- `foundry-cp serve` — Axum HTTP/SSE daemon bound to `127.0.0.1:8787` by default, with the Web Portal embedded
- `foundry-cp tui` — Ratatui operator console that talks to the local API

No Node/npm runtime is required to run the binary.

## Build

```sh
cd control-plane
cargo test
cargo build --release
```

The release binary is `control-plane/target/release/foundry-cp`.

## Run

From the repository root:

```sh
cp orchestrator/runners.example.conf orchestrator/runners.conf   # edit for the deployment
./control-plane/target/release/foundry-cp serve
# open http://127.0.0.1:8787
./control-plane/target/release/foundry-cp tui --api http://127.0.0.1:8787
```

The portal **HELP** button (or `?`) opens a workflow guide and page-level help. In the TUI, `?` opens the same operator help. Both interfaces use a black high-contrast palette so inactive panes stay readable.

If the TUI header reports a runners/roles load error, the daemon could not read inventory or config. Start `foundry-cp serve` from the repository root or set `FOUNDRY_ROOT`. Engagement stays `default` unless `FOUNDRY_ENGAGEMENT` is set.

## Environment

| Variable | Purpose |
|----------|---------|
| `FOUNDRY_INVENTORY` | Runner inventory (default `orchestrator/runners.conf`, else `runners.example.conf`) |
| `FOUNDRY_SSH_KEY` | Optional SSH identity file |
| `FOUNDRY_SSH_OPTS` | Extra SSH options (validated, no shell metacharacters) |
| `FOUNDRY_ENGAGEMENT` | Default engagement id |
| `FOUNDRY_COLLECT_DIR` | L2 collection root (default `./engagements`) |
| `FOUNDRY_REMOTE_RUNS` | Override remote runs directory |
| `ATHENA_DIR` | Local QEMU image directory for `deploy/qemu/athena` |
| `FOUNDRY_ATHENA_LAUNCHER` | Override path to `deploy/qemu/athena` |
| `FOUNDRY_LLM_BASE_URL` | OpenAI-compatible gateway (default `http://127.0.0.1:8080/v1`) |
| `FOUNDRY_LLM_API_KEY` | Optional gateway API key |
| `FOUNDRY_BIND` | Listen address (default `127.0.0.1:8787`) |
| `FOUNDRY_ROOT` | Repository root if the process is not started from the tree. The binary also walks up from its own path when the working directory is not the repo. |
| `FOUNDRY_NAMING` | Naming config (default `config/naming.yaml`, else `config/naming.example.yaml`) |

Tasker uses alias `tasker-reasoning` (fallback `local`). QA / reporting uses `qa-report` (fallback `local`).
L3 promotion writes `engagements/<engagement>/deliverables/report.md` and `qa-review.json` only after a QA `approved` verdict and explicit operator confirmation.
