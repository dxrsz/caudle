fn main() {
    let dir = std::env::var("CAUDLE_APP_DIR").expect("CAUDLE_APP_DIR");
    println!("cargo:rustc-link-arg={dir}/caudle_app.o");
    println!("cargo:rustc-link-arg=-zstack-size=16777216");
    println!("cargo:rerun-if-changed={dir}/caudle_app.o");
    println!("cargo:rerun-if-changed={dir}/caudle_app.rs");
    println!("cargo:rerun-if-env-changed=CAUDLE_APP_DIR");
}
