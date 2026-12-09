//! Gives the program the day its version was released, and on Windows its icon.

use std::{env, fs, path::Path};

fn main() {
    let manifest = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../Cargo.toml");
    println!("cargo:rerun-if-changed={}", manifest.display());
    let date = release_date(&fs::read_to_string(&manifest).unwrap()).unwrap_or_default();
    println!("cargo:rustc-env=SUBLINE_TERMINAL_RELEASE_DATE={date}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=icon/subline-terminal.ico");
        embed_resource::compile("icon/subline-terminal.rc", embed_resource::NONE).manifest_optional().unwrap();
    }
}

/// The `date` of `[workspace.metadata.release]` in the workspace's manifest: the day of a
/// release. It is in the repository, and not the time of the build, so that the same source
/// builds the same program.
fn release_date(manifest: &str) -> Option<String> {
    let section = manifest.lines().skip_while(|l| l.trim() != "[workspace.metadata.release]").skip(1);
    let date = section.take_while(|l| !l.starts_with('[')).find_map(|l| l.strip_prefix("date"))?;
    Some(date.trim_start().strip_prefix('=')?.trim().trim_matches('"').to_owned())
}
