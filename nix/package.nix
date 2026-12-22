{
  lib,
  rustPlatform,
  pkg-config,
  libGL,
  libxkbcommon,
  wayland,
}:

let
  # Only what the build reads: a change to the docs does not rebuild.
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../crates
      ../skills
      ../tools/io.github.joonhoekim.SublineTerminal.desktop
      ../tools/io.github.joonhoekim.SublineTerminal.svg
    ];
  };
in
rustPlatform.buildRustPackage {
  pname = "subline-terminal";
  version = (lib.importTOML ../Cargo.toml).workspace.package.version;
  inherit src;

  cargoLock.lockFile = ../Cargo.lock;

  cargoBuildFlags = [ "-p" "subline-terminal" "-p" "subline-terminald" "-p" "subline-terminal-gateway" ];
  # The daemon's tests start shells and the window's need subline and fonts: cargo test in the
  # repository runs them.
  doCheck = false;

  nativeBuildInputs = [ pkg-config ];
  buildInputs = [
    libxkbcommon
    wayland
  ];

  # subline-terminalw is the Start menu's on Windows: elsewhere it only says so. slt is the
  # command's short name.
  postInstall = ''
    rm $out/bin/subline-terminalw
    ln -s subline-terminal $out/bin/slt
    install -Dm644 tools/io.github.joonhoekim.SublineTerminal.desktop -t $out/share/applications
    install -Dm644 tools/io.github.joonhoekim.SublineTerminal.svg -t $out/share/icons/hicolor/scalable/apps
  '';

  # EGL is opened at run time.
  postFixup = ''
    patchelf --add-rpath ${lib.makeLibraryPath [ libGL ]} $out/bin/subline-terminal
  '';

  meta = {
    description = "A terminal whose sessions outlive its windows";
    homepage = "https://github.com/joonhoekim/subline-terminal";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.linux;
    mainProgram = "subline-terminal";
  };
}
