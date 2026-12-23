//! parsebench FLAGFILE ROUNDS: parses every --js file of a flag file on one thread and makes the
//! compiler's nodes of all of them, as one program, and prints each. The files are read before the clock starts.
use jsgo_rs::convert::convert;
use jsgo_rs::node::{Ast, File};
use jsgo_rs::print::{Options, print_to};
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::time::Instant;

fn run() {
    let args: Vec<String> = std::env::args().collect();
    let flags = std::fs::read_to_string(&args[1]).expect("flag file");
    let rounds: usize = args[2].parse().expect("rounds");
    let files: Vec<(&str, String)> = flags
        .lines()
        .filter_map(|l| l.strip_prefix("--js="))
        .map(|p| (p, std::fs::read_to_string(p).expect(p)))
        .collect();
    let bytes: usize = files.iter().map(|f| f.1.len()).sum();
    println!("{} files, {:.1} MB", files.len(), bytes as f64 / 1e6);
    for round in 0..rounds {
        let mut arena = Allocator::default();
        let mut ast = Ast::new();
        let (mut parse, mut nodes, mut base) = (0.0, 0.0, 0);
        let mut roots = Vec::new();
        for (path, text) in &files {
            let t = Instant::now();
            let mut p = Parser::new(&arena, text, SourceType::script()).parse();
            if !p.diagnostics.is_empty() {
                p = Parser::new(&arena, text, SourceType::mjs()).parse();
                assert!(p.diagnostics.is_empty(), "{path}");
            }
            parse += t.elapsed().as_secs_f64();
            let t = Instant::now();
            roots.push(convert(&mut ast, File::new(path.to_string(), text.clone(), base), &p.program));
            base += text.len() as u32 + 1;
            nodes += t.elapsed().as_secs_f64();
            drop(p);
            arena.reset();
        }
        let t = Instant::now();
        let (mut out, mut printed) = (Vec::new(), 0);
        let options = Options::default();
        for &r in &roots {
            out.clear();
            print_to(&ast, r, &options, &mut out);
            printed += out.len();
        }
        let print = t.elapsed().as_secs_f64();
        let (columns, side) = ast.memory();
        println!(
            "round {round}: parse {parse:.3} s, nodes {nodes:.3} s, print {print:.3} s ({printed} bytes); {} nodes, columns {} MB, names, numbers and JSDoc {} MB, {} names, {} JSDoc",
            ast.len(), columns >> 20, side >> 20, ast.names.len(), ast.docs.len()
        );
    }
}

fn main() {
    std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap().join().unwrap();
}
