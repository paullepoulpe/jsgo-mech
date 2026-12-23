//! Closure Compiler in Rust: the parser is oxc's, the rest is a port of the Java classes.
pub mod cfg;
pub mod checks;
pub mod consts;
pub mod convert;
pub mod dump;
pub mod effects;
pub mod globals;
pub mod jsdoc;
pub mod names;
pub mod node;
pub mod print;
pub mod token;
pub mod typed;
pub mod types;
pub mod util;
pub mod value;
pub mod walk;
