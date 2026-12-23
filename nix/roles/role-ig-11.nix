# Athena OS role module for ig-11 (Persistent Burp Suite Pro Web-Exploitation VM)
# Fixed fingerprint: hostname ig-11, MAC 52:54:00:11:11:11, dedicated /etc/machine-id
# Install to /etc/nixos/role.nix and import from /etc/nixos/ct-local.nix
# apply-role.sh also installs runner-llm.nix next to it in /etc/nixos/.
{ lib, pkgs, ... }:
let
  engagementMount = pkgs.writeShellScriptBin "engagement-mount" ''
    set -euo pipefail
    DEV="''${1:-/dev/vdb}"
    MAPPER="engagement"
    MNT="/mnt/engagement"
    if [ ! -b "$DEV" ]; then
      echo "Block device not found: $DEV" >&2
      exit 1
    fi
    if [ ! -e "/dev/mapper/$MAPPER" ]; then
      sudo cryptsetup open "$DEV" "$MAPPER"
    fi
    sudo mkdir -p "$MNT"
    if ! mountpoint -q "$MNT"; then
      sudo mount "/dev/mapper/$MAPPER" "$MNT"
    fi
    echo "Mounted $DEV -> /dev/mapper/$MAPPER -> $MNT"
  '';
  engagementUmount = pkgs.writeShellScriptBin "engagement-umount" ''
    set -euo pipefail
    MAPPER="engagement"
    MNT="/mnt/engagement"
    if mountpoint -q "$MNT"; then
      sudo umount "$MNT"
    fi
    if [ -e "/dev/mapper/$MAPPER" ]; then
      sudo cryptsetup close "$MAPPER"
    fi
    echo "Unmounted $MNT and closed /dev/mapper/$MAPPER"
  '';
in
{
  imports = [ ./runner-llm.nix ];

  networking.hostName = lib.mkForce "ig-11";
  nixpkgs.config.allowUnfree = lib.mkForce true;

  # Override pkgs.burpsuite globally so cyber.role = "web" installs Burp Suite Pro
  # cleanly without colliding with Community Edition.
  nixpkgs.overlays = [
    (final: prev: {
      burpsuite = prev.burpsuite.override { proEdition = true; };
    })
  ];

  cyber = {
    enable = lib.mkForce true;
    role = lib.mkForce "web";
  };

  environment.systemPackages = with pkgs; [
    cryptsetup
    engagementMount
    engagementUmount
  ];

  systemd.tmpfiles.rules = [
    "d /mnt/engagement 0750 opr users -"
  ];

  athenaRunner = {
    enable = true;
    role = "web-pro";
  };
}
