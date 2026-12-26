# Orchestrator (CLI-first control plane)

The control plane is **CLI-first** and has **no chat-platform dependency**. Operators (and
later a tasker bot) drive runners over SSH. Anything reused from earlier personal tooling is
copied or rebuilt here and lives only in this repository.

## Components

| Component | Where it runs | Responsibility |
|-----------|---------------|----------------|
| `foundry-ctl` | control host / operator workstation | status, dispatch tasks, collect artifacts |
| `foundry-cp` | control host, never inside a runner | v1 HTTP/SSE daemon, Web Portal and TUI (`control-plane/`) |
| tasker | control host, never inside a runner | turns objectives into scoped tasks, picks the droid class, dispatches (`tasker-reasoning`) |
| QA / reporting | control host | checks evidence and report quality, merges role outputs into deliverables (`qa-report`) |
| `runner-exec` | inside each runner | runs a headless OpenCode task, writes structured artifacts |

## Task flow

1. Operator (or tasker) writes a scoped task: objective, in-scope targets, constraints.
2. `foundry-ctl dispatch <runner> "<task>"` runs `runner-exec -` on the runner over SSH.
   The runner must be in `bot` mode (`runner-mode bot`), otherwise `runner-exec` refuses.
3. `runner-exec` writes a run directory:
   - `task.md` - the task as dispatched
   - `events.jsonl` - raw OpenCode event stream
   - `report.md` - runner's markdown report
   - `stderr.log` - runner errors
   - `result.json` - run id, host, role, mode, model endpoint, start/end, exit code, artifact paths
   - `opencode.json` - runtime model config used

   Location: `/mnt/engagement/runs/<run-id>/` when the engagement disk is mounted, otherwise
   `/var/lib/athena-runner/runs/<run-id>/`. `runner-exec` prints the run directory.
4. `foundry-ctl collect <runner> [run-id|all]` copies run directories into
   `./engagements/<engagement>/<runner>/` on the control host (set `FOUNDRY_ENGAGEMENT`).
5. QA reviews collected artifacts. Only reviewed findings are promoted into deliverables
   (reporting promotion gate, see `holocron/data-isolation.md`).

## Usage

```sh
cp orchestrator/runners.example.conf orchestrator/runners.conf   # edit for your deployment
orchestrator/foundry-ctl status
orchestrator/foundry-ctl dispatch ig-11 "Map the in-scope web app and list endpoints" 
echo "Review collected scanner output and summarize" | orchestrator/foundry-ctl dispatch hk-99-test -
FOUNDRY_ENGAGEMENT=e001 orchestrator/foundry-ctl collect ig-11 all
```

Runners can also be addressed directly: `foundry-ctl dispatch opr@<host>:<port> "<task>"`.

## v1 portal and TUI

The Rust control plane in [`control-plane/`](../control-plane/README.md) wraps the same
inventory, SSH conventions and artifact layout:

```sh
cd control-plane && cargo test && cargo build --release
./target/release/foundry-cp serve
./target/release/foundry-cp tui --api http://127.0.0.1:8787
```

`foundry-cp serve` binds `127.0.0.1:8787` by default, reads `FOUNDRY_INVENTORY` /
`FOUNDRY_SSH_KEY` / `FOUNDRY_SSH_OPTS` / `FOUNDRY_ENGAGEMENT` / `FOUNDRY_COLLECT_DIR` /
`ATHENA_DIR`, parses OpenCode `events.jsonl` into structured SSE events, and exposes
Tasker (`/api/tasker/*`) and QA (`/api/qa/*`) loops against the LLM gateway.

## Security notes

- SSH uses key authentication (`BatchMode=yes`); no passwords are stored.
- Task text is sent on stdin, so it is not interpolated into the remote shell command.
- Run ids and runner names are validated before being used in remote paths.
- The control plane holds orchestration credentials; runners never hold credentials for other
  engagements or roles.
