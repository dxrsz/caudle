fn main() {
    let dir = std::env::var("CAUDLE_APP_DIR").expect("CAUDLE_APP_DIR");
    let object = if std::env::var("CARGO_FEATURE_HOT").is_ok() { "caudle_rt.o" } else { "caudle_app.o" };
    println!("cargo:rustc-link-arg={dir}/{object}");
    // The default WebAssembly stack is 1 MB. Interpreted Caudle recurses in Rust,
    // so give it room.
    println!("cargo:rustc-link-arg=-zstack-size=16777216");
    println!("cargo:rerun-if-changed={dir}/{object}");
    println!("cargo:rerun-if-env-changed=CAUDLE_APP_DIR");
}
