// On macOS a window can only be created on the process's first thread, so
// `caudle run` has to run the program there, and that thread's stack size is
// fixed when the executable is linked. Interpreted and compiled frames share
// it, so ask for 512 MB, the most arm64 allows (reserved, not committed).
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-stack_size,0x20000000");
    }
}
