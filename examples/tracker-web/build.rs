// Links the Tern functions that `tern build --wasm tern ...` compiled.
fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg={dir}/tern/tern_app.o");
    println!("cargo:rerun-if-changed={dir}/tern/tern_app.o");
    println!("cargo:rerun-if-changed={dir}/tern/tern_app.rs");
}
