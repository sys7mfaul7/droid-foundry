# Local QEMU/KVM workflow

`athena` is a portable copy of the prototype multi-VM launcher. It uses `$HOME` and
environment overrides only; no host-specific paths are baked in.

## Prerequisites

- `qemu-system-x86_64`, `qemu-img`, OVMF/UEFI firmware, access to `/dev/kvm`
- `remote-viewer` (virt-viewer) for the SPICE console, unless `ATHENA_HEADLESS=1`
- Athena OS installer ISO for fresh builds (`athenaos-live-x86_64.iso` in the image directory)

## Image directory

By default the launcher looks for disks next to itself. Point it at a separate image
directory (kept out of git) with `ATHENA_DIR`:

```sh
export ATHENA_DIR=$HOME/foundry-images
mkdir -p "$ATHENA_DIR/engagements" && chmod 700 "$ATHENA_DIR/engagements"
```

Expected files in the image directory: `<vm>.qcow2` and `<vm>.OVMF_VARS.fd` per VM.

## Commands

```sh
deploy/qemu/athena list
deploy/qemu/athena --vm ct-00-golden status
deploy/qemu/athena --vm ig-11 run
deploy/qemu/athena --vm ig-11 stop
```

| Variable | Purpose |
|----------|---------|
| `ATHENA_DIR` | Image directory |
| `ATHENA_VM` | VM name (alternative to `--vm`) |
| `ATHENA_RAM`, `ATHENA_CPUS`, `ATHENA_DISK_SIZE` | Sizing (defaults 8G / 4 / 64G) |
| `ATHENA_SSH_PORT`, `ATHENA_SPICE_PORT` | Host forwards (defaults per VM name) |
| `ATHENA_MAC` | Override NIC MAC (ig-11 defaults to its fixed MAC) |
| `ATHENA_DATA_DISK` | Extra disk attached as `/dev/vdb` (engagement disk) |
| `ATHENA_HEADLESS` | `1` = do not open remote-viewer |
| `ATHENA_ALLOW_GOLDEN` | `1` = allow booting `ct-00-golden` directly |

Default ports: `ct-00-golden` 2229/5939, `hk-00-template` 2223/5931,
`ig-00-template` 2224/5932, `ig-11` 2225/5933 (SSH/SPICE). SSH and SPICE bind to 127.0.0.1.

## Cloning

```sh
cd "$ATHENA_DIR"
qemu-img convert -O qcow2 ct-00-golden.qcow2 hk-00-template.qcow2   # standalone full clone
cp ct-00-golden.OVMF_VARS.fd hk-00-template.OVMF_VARS.fd
qemu-img check hk-00-template.qcow2
```

Copy the role files into the guest and apply:

```sh
scp -P 2223 -r nix opr@127.0.0.1:/tmp/
ssh -p 2223 opr@127.0.0.1 'sudo bash /tmp/nix/roles/apply-role.sh hk-00'
```

## LUKS engagement disks

One encrypted disk per engagement (per project). Create a blank thin image on the host:

```sh
qemu-img create -f qcow2 "$ATHENA_DIR/engagements/eng-e001-ig-11.qcow2" 50G
chmod 600 "$ATHENA_DIR/engagements/eng-e001-ig-11.qcow2"
qemu-img check "$ATHENA_DIR/engagements/eng-e001-ig-11.qcow2"
```

Attach it when starting the VM:

```sh
ATHENA_DATA_DISK=$HOME/foundry-images/engagements/eng-e001-ig-11.qcow2 \
  deploy/qemu/athena --vm ig-11 run
```

First use inside the guest (role `ig-11` provides `cryptsetup`, `engagement-mount`,
`engagement-umount`):

```sh
lsblk                                   # confirm /dev/vdb is the new 50G disk
sudo cryptsetup luksFormat /dev/vdb
sudo cryptsetup open /dev/vdb engagement
sudo mkfs.ext4 /dev/mapper/engagement
sudo cryptsetup close engagement
engagement-mount                        # opens and mounts at /mnt/engagement
engagement-umount                       # unmounts and closes
```

To switch engagements: `engagement-umount`, stop the VM, start it with the other
`ATHENA_DATA_DISK`, then `engagement-mount`. Shut the VM down before swapping disks.
Keep LUKS passphrases in your password manager, never in this repo.
