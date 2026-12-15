{
  description = "subline-terminal: a terminal whose sessions outlive its windows";

  # rust-version 1.98 and edition 2024: the rustc of the nixpkgs flake.lock pins has to be at
  # least that (it is 1.98).
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  # Linux only: on macOS the app is built and signed on each Mac by tools/install.sh, so the
  # privacy permissions macOS ties to the signature last across builds.
  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAll (pkgs: rec {
        subline-terminal = pkgs.callPackage ./nix/package.nix { };
        default = subline-terminal;
      });

      overlays.default = final: _: { subline-terminal = final.callPackage ./nix/package.nix { }; };

      checks = forAll (pkgs: { subline-terminal = self.packages.${pkgs.stdenv.hostPlatform.system}.subline-terminal; });

      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          inputsFrom = [ self.packages.${pkgs.stdenv.hostPlatform.system}.subline-terminal ];
          # cargo test's sessions run the first bash on PATH: stdenv's has no readline, so the
          # prompt's \[ \] come out as they are and the shell integration never sees a prompt.
          packages = [
            pkgs.bashInteractive
            pkgs.cargo-nextest
          ];
          # The window opens EGL at run time.
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [ pkgs.libGL ];
        };
      });
    };
}
