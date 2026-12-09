// Calls each Tern function compiled for the browser and leaves the results in
// memory as text for the test to read.
mod tern_app {
    include!(concat!(env!("TERN_APP_DIR"), "/tern_app.rs"));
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

#[no_mangle]
pub extern "C" fn run() -> *const u8 {
    tern_app::tern_host::set_print(note);
    note(&format!("{:?}", tern_app::shout(vec!["pear", "apple", "pear", "fig"])));
    note(&format!("{:?}", tern_app::checked_ratio(7, 2)));
    note(&format!("{:?}", tern_app::checked_ratio(7, 0)));
    note(&tern_app::factorial_text(30));
    note(&format!("{:?}", tern_app::describe(6.25, true)));
    note(&format!("{:?}", tern_app::pairs(3)));
    tern_app::say("hi");
    // Memory is handed back after every call: a million calls must not grow it.
    let mut total = 0;
    for i in 0..200000 {
        total += tern_app::shout(vec!["a", "bb", "ccc"]).1 + i % 2;
    }
    note(&format!("{total}"));
    LOG.with(|l| l.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn run_len() -> usize {
    LOG.with(|l| l.borrow().len())
}

/// A Tern fault becomes a Rust panic, which stops the WebAssembly call.
#[no_mangle]
pub extern "C" fn run_fault() -> i64 {
    tern_app::boom(vec![1, 2])
}
