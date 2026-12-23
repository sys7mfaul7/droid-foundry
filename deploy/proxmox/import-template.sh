#!/usr/bin/env bash
# Import a droid-foundry disk image into Proxmox as an immutable VM template.
# Dry-run by default: prints the commands. Pass --apply to execute (run on the Proxmox node).
set -euo pipefail

usage() {
  cat >&2 <<'EOF'
usage: import-template.sh --vmid ID --name NAME --disk IMAGE.qcow2 --storage STORAGE
                          [--bridge BRIDGE] [--vlan TAG] [--memory MB] [--cores N]
                          [--net-none] [--apply]

  --vmid ID        Proxmox VMID for the template (required)
  --name NAME      template name, e.g. hk-00-template (required)
  --disk IMAGE     qcow2 or raw disk image to import (required)
  --storage NAME   Proxmox storage for VM disks, e.g. local-lvm (required)
  --bridge BRIDGE  network bridge (default: vmbr0)
  --vlan TAG       optional VLAN tag for the NIC
  --memory MB      memory in MiB (default: 8192)
  --cores N        CPU cores (default: 4)
  --net-none       create the VM without a NIC (air-gapped detonation images)
  --apply          actually run the commands (default is dry-run)
EOF
  exit 1
}

VMID=""; NAME=""; DISK=""; STORAGE=""; BRIDGE="vmbr0"; VLAN=""; MEMORY=8192; CORES=4
NET_NONE=0; APPLY=0

while [ $# -gt 0 ]; do
  case "$1" in
    --vmid) VMID="${2:-}"; shift 2 ;;
    --name) NAME="${2:-}"; shift 2 ;;
    --disk) DISK="${2:-}"; shift 2 ;;
    --storage) STORAGE="${2:-}"; shift 2 ;;
    --bridge) BRIDGE="${2:-}"; shift 2 ;;
    --vlan) VLAN="${2:-}"; shift 2 ;;
    --memory) MEMORY="${2:-}"; shift 2 ;;
    --cores) CORES="${2:-}"; shift 2 ;;
    --net-none) NET_NONE=1; shift ;;
    --apply) APPLY=1; shift ;;
    -h|--help) usage ;;
    *) echo "unknown argument: $1" >&2; usage ;;
  esac
done

if [ -z "$VMID" ] || [ -z "$NAME" ] || [ -z "$DISK" ] || [ -z "$STORAGE" ]; then
  usage
fi
case "$VMID" in *[!0-9]*) echo "--vmid must be numeric" >&2; exit 1 ;; esac
case "$NAME" in *[!a-zA-Z0-9._-]*) echo "--name may only contain letters, digits, . _ -" >&2; exit 1 ;; esac

run() {
  if [ "$APPLY" = 1 ]; then
    printf '+ '; printf '%q ' "$@"; printf '\n'
    "$@"
  else
    printf '[dry-run] '; printf '%q ' "$@"; printf '\n'
  fi
}

if [ "$APPLY" = 1 ]; then
  command -v qm >/dev/null 2>&1 || { echo "qm not found; run on a Proxmox node" >&2; exit 1; }
  [ -f "$DISK" ] || { echo "disk image not found: $DISK" >&2; exit 1; }
  if qm status "$VMID" >/dev/null 2>&1; then echo "VMID $VMID already exists" >&2; exit 1; fi
else
  echo "Dry-run: no changes will be made. Re-run with --apply on the Proxmox node."
fi

NET="virtio,bridge=$BRIDGE"
[ -n "$VLAN" ] && NET="$NET,tag=$VLAN"

if [ "$NET_NONE" = 1 ]; then
  run qm create "$VMID" --name "$NAME" --memory "$MEMORY" --cores "$CORES" --cpu host --ostype l26
else
  run qm create "$VMID" --name "$NAME" --memory "$MEMORY" --cores "$CORES" --cpu host --net0 "$NET" --ostype l26
fi
run qm importdisk "$VMID" "$DISK" "$STORAGE"
run qm set "$VMID" --scsihw virtio-scsi-pci --scsi0 "$STORAGE:vm-$VMID-disk-0" --boot order=scsi0 --bios ovmf
run qm set "$VMID" --efidisk0 "$STORAGE:1,format=raw,efitype=4m,pre-enrolled-keys=0"
run qm set "$VMID" --agent enabled=1
run qm template "$VMID"

echo "Template $NAME (VMID $VMID) ready. Clone with: qm clone $VMID <newid> --name <instance> --full"
