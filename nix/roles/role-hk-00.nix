# Athena OS role module for hk-00-template (Pentest & Red Team)
# Install to /etc/nixos/role.nix and import from /etc/nixos/ct-local.nix
# apply-role.sh also installs runner-llm.nix next to it in /etc/nixos/.
{ lib, ... }:
{
  imports = [ ./runner-llm.nix ];

  networking.hostName = lib.mkForce "hk-00-template";
  nixpkgs.config.allowUnfree = lib.mkDefault true;

  # Relax certipy-ad runtime dep pins for nixos-25.11 (requests 2.33.1, beautifulsoup4 4.14.3)
  nixpkgs.overlays = [
    (final: prev: {
      pythonPackagesExtensions = prev.pythonPackagesExtensions ++ [
        (pyFinal: pyPrev: {
          certipy-ad = pyPrev.certipy-ad.overridePythonAttrs (old: {
            pythonRelaxDeps = (old.pythonRelaxDeps or [ ]) ++ [
              "requests"
              "beautifulsoup4"
            ];
          });
        })
      ];
    })
  ];

  cyber = {
    enable = lib.mkForce true;
    role = lib.mkForce "red";
  };

  athenaRunner = {
    enable = true;
    role = "red";
  };
}
