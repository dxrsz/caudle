fn main() {
    let dir = std::env::var("TERN_APP_DIR").expect("TERN_APP_DIR");
    let object = if std::env::var("CARGO_FEATURE_HOT").is_ok() { "tern_rt.o" } else { "tern_app.o" };
    println!("cargo:rustc-link-arg={dir}/{object}");
    // The default WebAssembly stack is 1 MB. Interpreted Tern recurses in Rust,
    // so give it room.
    println!("cargo:rustc-link-arg=-zstack-size=16777216");
    println!("cargo:rerun-if-changed={dir}/{object}");
    println!("cargo:rerun-if-env-changed=TERN_APP_DIR");
}
