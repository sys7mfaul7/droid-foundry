# Proxmox deployment

Proxmox is one deployment target; the same images also run under plain QEMU/KVM or any
cloud that accepts qcow2/raw imports. Nothing here depends on a specific node name.

## Import templates

```sh
# dry-run (default): shows the qm commands
deploy/proxmox/import-template.sh --vmid 9000 --name ct-00-golden --disk ct-00-golden.qcow2 --storage local-lvm

# on the Proxmox node, after copying the image over
deploy/proxmox/import-template.sh --vmid 9001 --name hk-00-template --disk hk-00-template.qcow2 \
  --storage local-lvm --bridge vmbr1 --vlan 110 --apply
```

The helper creates the VM with UEFI (OVMF + EFI vars disk), imports the disk, attaches it as
`scsi0`, and converts the VM to a template.

## Immutable templates and cloning

- Keep `ct-00-golden` and each role template (`hk-00-template`, `ig-00-template`, ...) as
  Proxmox templates. Do not boot templates for work.
- Stamp out per-engagement instances with full clones:
  `qm clone 9001 1101 --name hk-01 --full`
- Inject per-instance bootstrap (cloud-init or a small config disk): LLM gateway settings for
  `/etc/athena-runner/llm.env`, engagement VLAN tag, per-role gateway key.
- Attach the engagement's LUKS disk as a second disk (`scsi1`, seen as `/dev/sdb` or `/dev/vdb`).
- Destroy instances at teardown; only the encrypted engagement disk is retained or archived.

## Network isolation

- One VLAN (or VXLAN/SDN zone) per engagement for runner VMs, separate from the lab management
  network that carries SSH dispatch and LLM gateway traffic.
- Runners reach the LLM gateway on the management network only.
- Engagement target networks are reachable only from the runners assigned to that engagement.
- Firewall rules deny runner-to-runner traffic across engagements.

## Persistent ig-11

`ig-11` is not cloned per engagement. It keeps a fixed hostname, MAC and machine-id so its
Burp Suite Pro activation stays valid.

1. After activation, take a snapshot, e.g. `qm snapshot <vmid> clean-activated`.
2. Between engagements: `engagement-umount` in the guest, detach the engagement disk,
   `qm rollback <vmid> clean-activated`, attach the next engagement disk.
3. Never roll back or recreate anything in a way that changes the hostname, MAC or machine-id.

## Air-gapped detonation (r5-##)

- Import with `--net-none`, or attach the NIC to an isolated sinkhole network with no route out.
- Base the VM on a ZFS-backed disk and snapshot the clean state; roll back after each sample.
- Transfer samples through a read-only drop disk, not a shared folder with write access.
- No LLM gateway access and no engagement management network by default.
