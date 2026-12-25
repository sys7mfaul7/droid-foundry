# Data isolation

Engagement data is isolated per engagement and per security role through three layers.

## Layer 1 - Per-engagement LUKS disks

- One encrypted disk image per engagement (e.g. `engagements/eng-e001-ig-11.qcow2`).
- Attached only to the droids assigned to that engagement (`/dev/vdb` under QEMU, `scsi1` under Proxmox).
- Formatted LUKS + ext4 inside the guest and mounted at `/mnt/engagement`
  (`engagement-mount` / `engagement-umount`, role `ig-11`).
- Holds project files (e.g. Burp projects), raw tool output, notes and `runs/` artifacts.
- Switching engagements means unmounting, shutting down, and attaching the other disk.
- The OS disk stays clean and can be reset without losing engagement data.

## Layer 2 - Role-isolated artifact store

- Central store per engagement (e.g. ZFS dataset exposed through object storage or a per-engagement
  git repository), separate from the runner disks.
- Each droid can write only to its own prefix, `eng-<id>/<role>/`, using a scoped credential.
- A droid cannot read another engagement's data or overwrite another role's artifacts.
- `foundry-ctl collect` pulls runner artifacts into a local engagement folder on the control host;
  uploading to the store is a planned step.

## Layer 3 - Reporting promotion gate

- Only the operator or the QA/reporting stage reads across role prefixes within one engagement.
- Findings are reviewed for evidence and quality before being promoted into deliverables.
- After delivery, the engagement dataset is locked and archived; runner instances are destroyed
  and engagement disks are retained encrypted or archived per policy.

## Rules

- Never copy one engagement's data onto another engagement's disk.
- Never commit engagement data, disk images, keys or environment files (see `.gitignore`).
- Keep passphrases and credentials in a password manager, not in the repository.

## Isolation flow

```mermaid
flowchart LR
  subgraph RUN["Role runners"]
    RN["Networked role runners<br/>hk, ig, ig-11, id, fx, kx, tk"]
    R5["r5-## malware runner<br/>air-gapped boundary<br/>no network, no model access"]
  end
  subgraph L1["L1: per-engagement LUKS disks"]
    D1["Engagement disk<br/>/mnt/engagement"]
    D5["r5 analysis disk<br/>stays inside the air gap"]
  end
  subgraph L2["L2: role-isolated artifact store"]
    P1["eng-id / role prefix<br/>scoped write credential"]
  end
  GATE{"Promotion gate<br/>operator or QA / reporting"}
  L3["L3: deliverables"]
  RN -->|"writes engagement data"| D1
  R5 -->|"writes only locally"| D5
  D1 -->|"foundry-ctl collect"| P1
  D5 -.->|"operator exports reviewed analysis only"| P1
  P1 --> GATE
  GATE -->|"approved"| L3
  GATE -->|"rejected or rework"| P1
```

The air-gapped `r5-##` boundary has no path to the gateway or the artifact store. Only
analysis the operator has reviewed leaves it, and detonated samples never do.
