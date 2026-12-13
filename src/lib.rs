//! Caudle: a definition database with an interpreter and a compiler.
//!
//! The command-line tool is `main.rs`. This library exists so that the parts
//! a browser needs (parser, checker, interpreter) can be compiled to
//! WebAssembly and embedded in a page; see `embed`.

pub mod check;
pub mod interp;
pub mod print;
pub mod syntax;

#[cfg(target_arch = "wasm32")]
pub mod embed;

#[cfg(not(target_arch = "wasm32"))]
pub mod cgen;
#[cfg(not(target_arch = "wasm32"))]
pub mod db;
pub mod derive;
#[cfg(not(target_arch = "wasm32"))]
pub mod features;
#[cfg(not(target_arch = "wasm32"))]
pub mod native;
#[cfg(not(target_arch = "wasm32"))]
pub mod refactor;
#[cfg(not(target_arch = "wasm32"))]
pub mod rust;
#[cfg(not(target_arch = "wasm32"))]
pub mod stdlib;
#[cfg(not(target_arch = "wasm32"))]
pub mod tests;
#[cfg(not(target_arch = "wasm32"))]
pub mod watch;
#[cfg(not(target_arch = "wasm32"))]
pub mod wasm;
