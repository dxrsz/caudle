fn main() {
    let dir = std::env::var("TERN_APP_DIR").expect("TERN_APP_DIR");
    println!("cargo:rustc-link-arg={dir}/tern_app.o");
    println!("cargo:rerun-if-changed={dir}/tern_app.o");
    println!("cargo:rerun-if-env-changed=TERN_APP_DIR");
}
