// Calls Caudle functions in WebAssembly and leaves what happened in memory as
// text for the test (run.mjs) to read. Built two ways: with the functions
// compiled in, or (feature `hot`) interpreted from definitions loaded at run
// time.
#[cfg(not(feature = "hot"))]
mod caudle_app {
    include!(concat!(env!("CAUDLE_APP_DIR"), "/caudle_app.rs"));
}
#[cfg(feature = "hot")]
mod caudle_app {
    include!(concat!(env!("CAUDLE_APP_DIR"), "/caudle_hot.rs"));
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
    match caudle_app::load(text) {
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
    HOOK.call_once(|| caudle_app::caudle_host::set_fault(note));
    caudle_app::caudle_host::set_print(note);
    caudle_app::caudle_host::set_scrub(true);
    note(&format!("{:?}", caudle_app::shout(vec!["pear", "apple", "pear", "fig"])));
    note(&format!("{:?}", caudle_app::checked_ratio(7, 2)));
    note(&format!("{:?}", caudle_app::checked_ratio(7, 0)));
    note(&caudle_app::factorial_text(30));
    note(&format!("{:?}", caudle_app::describe(6.25, true)));
    note(&format!("{:?}", caudle_app::pairs(3)));
    note(&format!("{:?}", caudle_app::pairs(4)));
    // A struct held between calls, with other calls (each of which empties
    // its memory) in between; an older one stays as it was.
    let mut tally = caudle_app::tally_new();
    let empty = caudle_app::tally_new();
    for (i, word) in ["pear", "fig", "pear", "plum", "pear", "fig"].iter().enumerate() {
        tally = caudle_app::tally_add(&tally, *word);
        if i == 2 {
            note(&format!("{:?}", caudle_app::tally_show(&tally)));
        }
        let _ = caudle_app::shout(vec!["between", "calls"]);
    }
    note(&format!("{:?} {:?}", caudle_app::tally_show(&tally), caudle_app::tally_show(&empty)));
    // Held values that are let go are freed: many of them must not grow memory.
    for i in 0..if caudle_app::HOT { 3000 } else { 30000 } {
        let mut t = caudle_app::tally_new();
        for w in ["a", "b", "c", "a"] {
            t = caudle_app::tally_add(&t, w);
        }
        if i == 2999 {
            note(&format!("{:?}", caudle_app::tally_show(&t)));
        }
    }
    caudle_app::say("hi");
    // Deep recursion must work in a page too (interpreted, up to 700 calls).
    note(&format!("{}", caudle_app::depth(600)));
    // Memory is handed back after every call: many calls must not grow it.
    let mut total = 0;
    for i in 0..if caudle_app::HOT { 20000 } else { 200000 } {
        total += caudle_app::shout(vec!["a", "bb", "ccc"]).1 + i % 2;
    }
    note(&format!("{}", total / if caudle_app::HOT { 1 } else { 10 }));
}

/// A Caudle fault becomes a Rust panic, which stops the WebAssembly call.
#[no_mangle]
pub extern "C" fn run_fault() -> i64 {
    caudle_app::boom(vec![1, 2])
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
    caudle_app::depth(n)
}

/// Recursion past what the interpreter allows in a page: a fault that says so.
#[no_mangle]
pub extern "C" fn run_too_deep() -> i64 {
    if caudle_app::HOT { caudle_app::depth(5000) } else { caudle_app::boom(Vec::<i64>::new()) }
}
