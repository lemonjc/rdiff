fn main() {
    println!("cargo:rerun-if-changed=assets/rdiff.rc");
    println!("cargo:rerun-if-changed=assets/rdiff.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let _ = embed_resource::compile("assets/rdiff.rc", embed_resource::NONE);
    }
}
