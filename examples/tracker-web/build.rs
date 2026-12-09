// Links what `tern build --wasm tern ...` wrote: the Tern functions compiled,
// or with the `hot` feature only the runtime, for the interpreter.
fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let object = if std::env::var("CARGO_FEATURE_HOT").is_ok() { "tern_rt.o" } else { "tern_app.o" };
    println!("cargo:rustc-link-arg={dir}/tern/{object}");
    // The default WebAssembly stack is 1 MB. Interpreted Tern recurses in Rust,
    // so give it room.
    println!("cargo:rustc-link-arg=-zstack-size=16777216");
    println!("cargo:rerun-if-changed={dir}/tern/{object}");
    println!("cargo:rerun-if-changed={dir}/tern/tern_app.rs");
    println!("cargo:rerun-if-changed={dir}/tern/tern_hot.rs");
}
