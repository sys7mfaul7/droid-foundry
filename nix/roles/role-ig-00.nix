# Athena OS role module for ig-00-template (Exploitation & Web Apps)
# Install to /etc/nixos/role.nix and import from /etc/nixos/ct-local.nix
# apply-role.sh also installs runner-llm.nix next to it in /etc/nixos/.
{ lib, ... }:
{
  imports = [ ./runner-llm.nix ];

  networking.hostName = lib.mkForce "ig-00-template";
  nixpkgs.config.allowUnfree = lib.mkDefault true;

  cyber = {
    enable = lib.mkForce true;
    role = lib.mkForce "web";
  };

  athenaRunner = {
    enable = true;
    role = "web";
  };
}
