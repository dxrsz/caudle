// Calls Tern functions in WebAssembly and leaves what happened in memory as
// text for the test (run.mjs) to read. Built two ways: with the functions
// compiled in, or (feature `hot`) interpreted from definitions loaded at run
// time.
#[cfg(not(feature = "hot"))]
mod tern_app {
    include!(concat!(env!("TERN_APP_DIR"), "/tern_app.rs"));
}
#[cfg(feature = "hot")]
mod tern_app {
    include!(concat!(env!("TERN_APP_DIR"), "/tern_hot.rs"));
}
use std::cell::RefCell;

thread_local! {
    static LOG: RefCell<String> = const { RefCell::new(String::new()) };
}

fn note(line: &str) {
    LOG.with(|l| {
        l.borrow_mut().push_str(line);
        l.borrow_mut().push('\n');
    });
}

/// Memory for the test to write a bundle into.
#[no_mangle]
pub extern "C" fn buffer(n: usize) -> *mut u8 {
    Box::leak(vec![0u8; n].into_boxed_slice()).as_mut_ptr()
}

/// Loads definitions. Returns 1 if they were accepted.
#[no_mangle]
pub unsafe extern "C" fn load_bundle(p: *const u8, n: usize) -> i32 {
    let text = std::str::from_utf8(std::slice::from_raw_parts(p, n)).unwrap();
    match tern_app::load(text) {
        Ok(_) => 1,
        Err(why) => {
            note(&format!("refused: {why}"));
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn run() {
    // Record what a fault says. Set once: after a fault Rust still believes it
    // is panicking, and the hook cannot be changed then.
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| tern_app::tern_host::set_fault(note));
    tern_app::tern_host::set_print(note);
    note(&format!("{:?}", tern_app::shout(vec!["pear", "apple", "pear", "fig"])));
    note(&format!("{:?}", tern_app::checked_ratio(7, 2)));
    note(&format!("{:?}", tern_app::checked_ratio(7, 0)));
    note(&tern_app::factorial_text(30));
    note(&format!("{:?}", tern_app::describe(6.25, true)));
    note(&format!("{:?}", tern_app::pairs(3)));
    tern_app::say("hi");
    // Recursion thousands deep must work in a page too.
    note(&format!("{}", tern_app::depth(900)));
    // Memory is handed back after every call: many calls must not grow it.
    let mut total = 0;
    for i in 0..if tern_app::HOT { 20000 } else { 200000 } {
        total += tern_app::shout(vec!["a", "bb", "ccc"]).1 + i % 2;
    }
    note(&format!("{}", total / if tern_app::HOT { 1 } else { 10 }));
}

/// A Tern fault becomes a Rust panic, which stops the WebAssembly call.
#[no_mangle]
pub extern "C" fn run_fault() -> i64 {
    tern_app::boom(vec![1, 2])
}

#[no_mangle]
pub extern "C" fn log_ptr() -> *const u8 {
    LOG.with(|l| l.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn log_len() -> usize {
    LOG.with(|l| l.borrow().len())
}

#[no_mangle]
pub extern "C" fn log_clear() {
    LOG.with(|l| l.borrow_mut().clear());
}

/// How deep recursion can go: for finding the limit.
#[no_mangle]
pub extern "C" fn probe_depth(n: i64) -> i64 {
    tern_app::depth(n)
}

/// Recursion past what the interpreter allows in a page: a fault that says so.
#[no_mangle]
pub extern "C" fn run_too_deep() -> i64 {
    if tern_app::HOT { tern_app::depth(5000) } else { tern_app::boom(Vec::<i64>::new()) }
}
