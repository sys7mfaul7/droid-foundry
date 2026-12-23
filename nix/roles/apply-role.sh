#!/usr/bin/env bash
# Run inside an Athena Nix guest as root (sudo bash apply-role.sh <hk-00|ig-00|ig-11>)
# Installs role-<name>.nix as /etc/nixos/role.nix plus the shared runner-llm.nix
# (runner bot / local LLM module imported by each role file).
set -euo pipefail

ROLE="${1:-}"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
TS="$(date -u +%Y%m%dT%H%M%SZ)"

case "$ROLE" in
  hk-00|ig-00|ig-11)
    SRC="$SCRIPT_DIR/role-${ROLE}.nix"
    ;;
  *)
    echo "Usage: sudo bash $0 <hk-00|ig-00|ig-11>" >&2
    exit 1
    ;;
esac

[ -f "$SRC" ] || { echo "Missing role file: $SRC" >&2; exit 1; }
[ "$(id -u)" -eq 0 ] || { echo "Run with sudo." >&2; exit 1; }

RUNNER_SRC="$SCRIPT_DIR/runner-llm.nix"
# Repo layout keeps the shared module in nix/ (one level up); guest copies keep it beside the roles.
if [ ! -f "$RUNNER_SRC" ] && [ -f "$SCRIPT_DIR/../runner-llm.nix" ]; then
  RUNNER_SRC="$SCRIPT_DIR/../runner-llm.nix"
fi
NEEDS_RUNNER=0
if grep -q '\./runner-llm\.nix' "$SRC"; then
  NEEDS_RUNNER=1
  [ -f "$RUNNER_SRC" ] || { echo "Missing runner module: $RUNNER_SRC (copy the whole roles/ directory)" >&2; exit 1; }
fi

if [ -f /etc/nixos/role.nix ]; then
  cp -a /etc/nixos/role.nix "/etc/nixos/role.nix.bak-${TS}"
fi
install -m 0644 "$SRC" /etc/nixos/role.nix
echo "Installed /etc/nixos/role.nix from $SRC"

if [ "$NEEDS_RUNNER" = "1" ]; then
  if [ -f /etc/nixos/runner-llm.nix ]; then
    cp -a /etc/nixos/runner-llm.nix "/etc/nixos/runner-llm.nix.bak-${TS}"
  fi
  install -m 0644 "$RUNNER_SRC" /etc/nixos/runner-llm.nix
  echo "Installed /etc/nixos/runner-llm.nix from $RUNNER_SRC"
fi

# Wire ./role.nix into /etc/nixos/ct-local.nix (or /etc/nixos/configuration.nix)
TARGET="/etc/nixos/ct-local.nix"
[ -f "$TARGET" ] || TARGET="/etc/nixos/configuration.nix"

if ! grep -q './role.nix' "$TARGET" && ! grep -q './role.nix' /etc/nixos/configuration.nix; then
  cp -a "$TARGET" "${TARGET}.bak-role-${TS}"
  if grep -q 'imports[[:space:]]*=[[:space:]]*\[' "$TARGET"; then
    sed -i '0,/imports[[:space:]]*=[[:space:]]*\[/s//imports = [ .\/role.nix /' "$TARGET"
  else
    awk '
      !done && /^[[:space:]]*\{[[:space:]]*$/ {
        print
        print "  imports = [ ./role.nix ];"
        done=1
        next
      }
      { print }
    ' "$TARGET" > "${TARGET}.tmp" && mv "${TARGET}.tmp" "$TARGET"
  fi
  echo "Wired ./role.nix into $TARGET (backup: ${TARGET}.bak-role-${TS})"
else
  echo "./role.nix already imported"
fi

# Parse-check the installed Nix files before rebuilding
if command -v nix-instantiate >/dev/null 2>&1; then
  nix-instantiate --parse /etc/nixos/role.nix >/dev/null
  if [ "$NEEDS_RUNNER" = "1" ]; then
    nix-instantiate --parse /etc/nixos/runner-llm.nix >/dev/null
  fi
  echo "Nix parse check OK"
fi

# Generate a fresh fixed /etc/machine-id once for ig-11
if [ "$ROLE" = "ig-11" ] && [ "${KEEP_MACHINE_ID:-0}" != "1" ]; then
  if [ -f /etc/machine-id ]; then
    cp -a /etc/machine-id "/etc/machine-id.bak-${TS}"
  fi
  rm -f /etc/machine-id
  systemd-machine-id-setup
  echo "Generated fresh fixed /etc/machine-id for ig-11: $(cat /etc/machine-id)"
fi

echo "Running nixos-rebuild switch ..."
nixos-rebuild switch

if [ "$ROLE" = "ig-11" ]; then
  echo "Verifying Burp Suite Pro binary:"
  which burpsuite
  ls -la "$(which burpsuite)"
fi

if [ "$NEEDS_RUNNER" = "1" ]; then
  echo "Runner tooling installed. As opr: runner-llm-test ; runner-mode [human|assist|bot]"
  echo "Optional newer OpenCode into /opt/runner: runner-bootstrap"
fi

echo "Done applying role $ROLE. Hostname is now: $(hostname)"
