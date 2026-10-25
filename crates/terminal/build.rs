fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=icon/subline-terminal.ico");
        embed_resource::compile("icon/subline-terminal.rc", embed_resource::NONE).manifest_optional().unwrap();
    }
}
