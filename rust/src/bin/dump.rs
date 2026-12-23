//! dump FLAGFILE OUT: the tree of each --js file, one node a line, as check/DumpNodes.java
//! writes Closure's: also its JSDoc, and the warnings about that.
use jsgo_rs::convert::convert;
use jsgo_rs::dump::{text, write_tree};
use jsgo_rs::node::{Ast, File};
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::fmt::Write as _;
use std::io::Write as _;

fn run() {
    let args: Vec<String> = std::env::args().collect();
    let flags = std::fs::read_to_string(&args[1]).expect("flag file");
    let mut file = std::io::BufWriter::new(std::fs::File::create(&args[2]).expect("out"));
    for path in flags.lines().filter_map(|l| l.strip_prefix("--js=")) {
        let source = std::fs::read_to_string(path).expect(path);
        let mut out = format!("== {path}\n");
        let allocator = Allocator::default();
        let mut p = Parser::new(&allocator, &source, SourceType::script()).parse();
        if !p.diagnostics.is_empty() {
            p = Parser::new(&allocator, &source, SourceType::mjs()).parse();
        }
        if !p.diagnostics.is_empty() {
            out.push_str("error\n");
            for d in p.diagnostics.iter() {
                eprintln!("{path}: {d} {:?}", d.labels);
            }
        } else {
            let mut a = Ast::new();
            let root = convert(&mut a, File::new(path.into(), source.clone(), 0), &p.program);
            write_tree(&mut out, &a, root);
            for p in &a.docs.problems {
                let (line, column) = a.files[0].line_column(p.at);
                write!(out, "! {line}:{column}").unwrap();
                text(&mut out, p.text(&a.names).as_bytes());
                out.push('\n');
            }
        }
        file.write_all(out.as_bytes()).expect("write");
    }
}

fn main() {
    // The parser and the conversion recurse as deep as the source nests.
    std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap().join().unwrap();
}
