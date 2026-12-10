// Links what `caudle build --wasm caudle ...` wrote: the Caudle functions compiled,
// or with the `hot` feature only the runtime, for the interpreter.
fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let object = if std::env::var("CARGO_FEATURE_HOT").is_ok() { "caudle_rt.o" } else { "caudle_app.o" };
    println!("cargo:rustc-link-arg={dir}/caudle/{object}");
    // The default WebAssembly stack is 1 MB. Interpreted Caudle recurses in Rust,
    // so give it room.
    println!("cargo:rustc-link-arg=-zstack-size=16777216");
    println!("cargo:rerun-if-changed={dir}/caudle/{object}");
    println!("cargo:rerun-if-changed={dir}/caudle/caudle_app.rs");
    println!("cargo:rerun-if-changed={dir}/caudle/caudle_hot.rs");
}
