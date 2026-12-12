// Runs a random program's `main` as a page would call it, and leaves what
// it printed and how it ended in memory for run.mjs to read.
#[allow(dead_code)]
mod caudle_app {
    include!(concat!(env!("CAUDLE_APP_DIR"), "/caudle_app.rs"));
}

static mut SAID: String = String::new();

fn said(line: &str) {
    unsafe {
        (&mut *(&raw mut SAID)).push_str(line);
        (&mut *(&raw mut SAID)).push('\n');
    }
}

fn faulted(message: &str) {
    unsafe { (&mut *(&raw mut SAID)).push_str(&format!("\u{1}{message}\n")) }
}

#[no_mangle]
pub extern "C" fn run() {
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| caudle_app::caudle_host::set_fault(faulted));
    caudle_app::caudle_host::set_print(said);
    caudle_app::caudle_host::set_scrub(true);
    caudle_app::main();
}

#[no_mangle]
pub extern "C" fn said_ptr() -> *const u8 {
    unsafe { (&*(&raw const SAID)).as_ptr() }
}

#[no_mangle]
pub extern "C" fn said_len() -> usize {
    unsafe { (&*(&raw const SAID)).len() }
}

#[no_mangle]
pub extern "C" fn said_clear() {
    unsafe { (&mut *(&raw mut SAID)).clear() }
}
