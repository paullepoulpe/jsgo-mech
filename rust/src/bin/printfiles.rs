//! printfiles FLAGFILE OUT LINE_LENGTH LINE_BREAK SINGLE_QUOTES TRUSTED: the source the printer makes
//! of the tree of each --js file, as check/PrintFiles.java writes Closure's.
use jsgo_rs::convert::convert;
use jsgo_rs::node::{Ast, File};
use jsgo_rs::print::{Options, print};
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::io::Write;

fn run() {
    let args: Vec<String> = std::env::args().collect();
    let flags = std::fs::read_to_string(&args[1]).expect("flag file");
    let mut file = std::io::BufWriter::new(std::fs::File::create(&args[2]).expect("out"));
    let options = Options {
        line_length: args[3].parse().expect("line length"),
        line_break: args[4] == "true",
        prefer_single_quotes: args[5] == "true",
        trusted_strings: args[6] == "true",
        ..Options::default()
    };
    for path in flags.lines().filter_map(|l| l.strip_prefix("--js=")) {
        let source = std::fs::read_to_string(path).expect(path);
        let arena = Allocator::default();
        let mut p = Parser::new(&arena, &source, SourceType::script()).parse();
        if !p.diagnostics.is_empty() {
            p = Parser::new(&arena, &source, SourceType::mjs()).parse();
        }
        assert!(p.diagnostics.is_empty(), "{path}");
        let mut a = Ast::new();
        let root = convert(&mut a, File::new(path.into(), source.clone(), 0), &p.program);
        write!(file, "== {path}\n").unwrap();
        file.write_all(&print(&a, root, &options)).unwrap();
        file.write_all(b"\n").unwrap();
    }
}

fn main() {
    // The printer recurses as deep as the tree is.
    std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap().join().unwrap();
}
