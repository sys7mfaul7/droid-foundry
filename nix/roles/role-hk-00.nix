# Athena OS role module for hk-00-template (Pentest & Red Team)
# Install to /etc/nixos/role.nix and import from /etc/nixos/ct-local.nix
# apply-role.sh also installs runner-llm.nix next to it in /etc/nixos/.
{ lib, ... }:
{
  imports = [ ./runner-llm.nix ];

  networking.hostName = lib.mkForce "hk-00-template";
  nixpkgs.config.allowUnfree = lib.mkDefault true;

  cyber = {
    enable = lib.mkForce true;
    role = lib.mkForce "red";
  };

  athenaRunner = {
    enable = true;
    role = "red";
  };
}
