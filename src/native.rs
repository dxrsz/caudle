//! Calling the C compiler and loading what it produces.

use crate::syntax::R;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

pub const RUNTIME: &str = include_str!("rt.c");

#[cfg(target_os = "macos")]
const RTLD_GLOBAL: c_int = 0x8;
#[cfg(not(target_os = "macos"))]
const RTLD_GLOBAL: c_int = 0x100;
const RTLD_NOW: c_int = 0x2;

extern "C" {
    fn dlopen(path: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
    fn fflush(file: *mut c_void) -> c_int;
}

pub fn flush_c_stdout() {
    unsafe { fflush(std::ptr::null_mut()) };
}

fn dl_err(what: &str) -> String {
    let e = unsafe { dlerror() };
    let msg = if e.is_null() { "unknown error".into() } else { unsafe { CStr::from_ptr(e) }.to_string_lossy().into_owned() };
    format!("{what}: {msg}")
}

pub fn open(path: &Path, global: bool) -> R<*mut c_void> {
    let c = CString::new(path.to_string_lossy().as_bytes()).unwrap();
    let h = unsafe { dlopen(c.as_ptr(), RTLD_NOW | if global { RTLD_GLOBAL } else { 0 }) };
    if h.is_null() {
        return Err(dl_err(&format!("cannot load {}", path.display())));
    }
    Ok(h)
}

pub fn sym(handle: *mut c_void, name: &str) -> R<*mut c_void> {
    let c = CString::new(name).unwrap();
    let p = unsafe { dlsym(handle, c.as_ptr()) };
    if p.is_null() {
        return Err(dl_err(&format!("missing symbol {name}")));
    }
    Ok(p)
}

fn cc() -> String {
    std::env::var("CC").unwrap_or_else(|_| "cc".into())
}

/// Which definition the C compiler's first error is in: the generated file
/// names each above its code.
fn culprit(said: &str) -> String {
    let find = || -> Option<String> {
        let at = said.find(".c:")?;
        let path = &said[said[..at].rfind('\n').map_or(0, |i| i + 1)..at + 2];
        let line: usize = said[at + 3..].split(':').next()?.parse().ok()?;
        let text = std::fs::read_to_string(path).ok()?;
        let name = text.lines().take(line).filter(|l| l.starts_with("// ")).last()?;
        Some(format!(" in the code generated for `{}` (a fault in caudle, not in the program; `caudle run --interp` still runs it)", name[3..].trim()))
    };
    find().unwrap_or_default()
}

fn run(cmd: &mut Command) -> R<()> {
    let out = cmd.output().map_err(|e| format!("cannot run the C compiler: {e}"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr).to_string();
        return Err(format!("C compiler failed{}:\n{said}", culprit(&said)));
    }
    Ok(())
}

/// Compiles a C file to a shared library, appearing atomically at `out`.
pub fn shared(src: &Path, out: &Path) -> R<()> {
    let tmp = out.with_extension(format!("tmp{}", std::process::id()));
    let mut cmd = Command::new(cc());
    cmd.args(["-O2", "-w", "-fPIC"]);
    if cfg!(target_os = "macos") {
        cmd.args(["-dynamiclib", "-undefined", "dynamic_lookup"]);
    } else {
        cmd.arg("-shared");
    }
    cmd.arg("-o").arg(&tmp).arg(src);
    run(&mut cmd)?;
    std::fs::rename(&tmp, out).map_err(|e| format!("{}: {e}", out.display()))
}

pub fn executable(src: &Path, out: &Path, extra: &[String]) -> R<()> {
    let mut cmd = Command::new(cc());
    // `pow(x, 0.5)` must be the same `pow` the interpreter calls, not a
    // square root the compiler prefers; and generated code nests deeply.
    cmd.args(["-O2", "-w", "-fno-builtin-pow"]).args(deep()).arg("-o").arg(out).arg(src).args(extra).arg("-lm");
    // The same stack `caudle run` has, so a program that runs there does not
    // overflow once built. (The most arm64 macOS allows.)
    if cfg!(target_os = "macos") {
        cmd.arg("-Wl,-stack_size,0x20000000");
    } else {
        // (Worker threads for `par_map`.)
        cmd.arg("-pthread");
    }
    run(&mut cmd)
}

/// The runtime as a shared library, built once per runtime version.
pub fn ensure_runtime(cache: &Path) -> R<PathBuf> {
    let h = crate::db::hash(RUNTIME);
    let lib = cache.join(format!("rt-{}.lib", &h[..16]));
    if !lib.exists() {
        let src = cache.join(format!("rt-{}.c", &h[..16]));
        std::fs::write(&src, RUNTIME).map_err(|e| format!("{}: {e}", src.display()))?;
        shared(&src, &lib)?;
    }
    Ok(lib)
}

/// Compiles `<key>.c` to `<key>.o` in `dir` for every key, several files
/// per compiler process and several processes at once.
/// Clang stops at 256 nested brackets unless told otherwise.
fn deep() -> &'static [&'static str] {
    if cfg!(target_os = "macos") {
        &["-fbracket-depth=100000"]
    } else {
        &[]
    }
}

pub fn objects(dir: &Path, keys: &[String]) -> R<()> {
    if keys.is_empty() {
        return Ok(());
    }
    let tmp = dir.join(format!("tmp{}", std::process::id()));
    std::fs::create_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let per = (keys.len() / workers + 1).min(16);
    let queue = Mutex::new(keys.chunks(per).collect::<Vec<_>>());
    let errors = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let Some(chunk) = queue.lock().unwrap().pop() else { break };
                let mut cmd = Command::new(cc());
                cmd.current_dir(&tmp).args(["-O2", "-w", "-fPIC", "-fno-builtin-pow", "-c"]).args(deep());
                cmd.args(chunk.iter().map(|k| format!("../{k}.c")));
                let done = run(&mut cmd).and_then(|()| {
                    for k in chunk {
                        std::fs::rename(tmp.join(format!("{k}.o")), dir.join(format!("{k}.o"))).map_err(|e| e.to_string())?;
                    }
                    Ok(())
                });
                if let Err(e) = done {
                    errors.lock().unwrap().push(e);
                }
            });
        }
    });
    let _ = std::fs::remove_dir_all(&tmp);
    let errors = errors.into_inner().unwrap();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// Links `<key>.o` for every key into one shared library and loads it once.
/// The operating system checks new code the first time it is loaded (about
/// 75 ms per library on macOS, whatever its size), so that is paid here.
pub fn link(dir: &Path, keys: &[String], out: &Path) -> R<()> {
    let rsp = dir.join(format!("link{}.rsp", std::process::id()));
    let list: String = keys.iter().map(|k| format!("{k}.o\n")).collect();
    std::fs::write(&rsp, list).map_err(|e| format!("{}: {e}", rsp.display()))?;
    let tmp = out.with_extension(format!("tmp{}", std::process::id()));
    let mut cmd = Command::new(cc());
    cmd.current_dir(dir);
    if cfg!(target_os = "macos") {
        cmd.args(["-dynamiclib", "-undefined", "dynamic_lookup"]);
    } else {
        cmd.arg("-shared");
    }
    cmd.arg("-o").arg(&tmp).arg(format!("@{}", rsp.file_name().unwrap().to_string_lossy()));
    let r = run(&mut cmd);
    let _ = std::fs::remove_file(&rsp);
    r?;
    std::fs::rename(&tmp, out).map_err(|e| format!("{}: {e}", out.display()))?;
    open(out, false).map(|_| ())
}
