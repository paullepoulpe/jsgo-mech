//! checks FLAGFILE OUT EXTERNS: the warnings of the checks before the types, and what they leave
//! for the passes after them, as check/DumpChecks.java writes it. With a number for OUT: only the
//! time, so often.
use jsgo_rs::checks::{Options, PASSES, check_jsdoc, check_names, check_references, declare_on_window, metadata, protect};
use jsgo_rs::convert::convert;
use jsgo_rs::dump::write_tree;
use jsgo_rs::node::{Ast, File, Node};
use jsgo_rs::token::Token::*;
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::collections::BTreeSet;
use std::fmt::Write;
use std::time::Instant;

fn place(a: &Ast, n: Node) -> String {
    let at = a.place(n)[0];
    let i = a.files.partition_point(|f| f.base <= at) - 1;
    let (line, column) = a.files[i].line_column(at - a.files[i].base);
    format!("{i}:{line}:{column}")
}

fn crc32(b: &[u8]) -> u32 {
    let table: [u32; 256] =
        std::array::from_fn(|i| (0..8).fold(i as u32, |c, _| if c & 1 != 0 { c >> 1 ^ 0xEDB88320 } else { c >> 1 }));
    !b.iter().fold(!0, |c, &x| table[(c as u8 ^ x) as usize] ^ c >> 8)
}

fn preserved(a: &Ast, n: Node, out: &mut String) {
    let f = a.first(n);
    if a.token(n) == CALL && a.token(f) == NAME && a.names.get(a.string(f)) == b"JSCOMPILER_PRESERVE" {
        writeln!(out, "preserved {}", place(a, n)).unwrap();
    }
    a.children(n).for_each(|c| preserved(a, c, out));
}

fn parse(names: &[String], externs: usize) -> (Ast, Node, u32) {
    let mut arena = Allocator::default();
    let mut ast = Ast::new();
    let root = ast.make(ROOT);
    let roots = [ast.make(ROOT), ast.make(ROOT)];
    ast.add_back(root, roots[0]);
    ast.add_back(root, roots[1]);
    let (mut base, mut end) = (0, 0);
    for (i, path) in names.iter().enumerate() {
        let text = std::fs::read_to_string(path).expect(path);
        let mut p = Parser::new(&arena, &text, SourceType::script()).parse();
        if !p.diagnostics.is_empty() {
            p = Parser::new(&arena, &text, SourceType::mjs()).parse();
            assert!(p.diagnostics.is_empty(), "{path}: {:?}", p.diagnostics);
        }
        let script = convert(&mut ast, File::new(path.to_string(), text.clone(), base), &p.program);
        ast.add_back(roots[(i >= externs) as usize], script);
        base += text.len() as u32 + 1;
        if i < externs {
            end = base;
        }
        drop(p);
        arena.reset();
    }
    (ast, root, end)
}

fn run() {
    let args: Vec<String> = std::env::args().collect();
    let flags = std::fs::read_to_string(&args[1]).expect("flag file");
    let list = std::fs::read_to_string(format!("{}/list", args[3])).expect("list of externs");
    let files = |s: &str| flags.lines().filter_map(|l| l.strip_prefix(s)).map(String::from).collect::<Vec<_>>();
    let mut names: Vec<String> = list.lines().map(String::from).collect();
    names.extend(files("--externs="));
    let externs = names.len();
    names.extend(files("--js="));
    let rounds = args[2].parse::<usize>().ok();
    for _ in 0..rounds.unwrap_or(1) {
        let (mut ast, root, end) = parse(&names, externs);
        let mut warnings = vec![];
        let t = Instant::now();
        let externs_root = ast.first(root);
        declare_on_window(&mut ast, externs_root);
        let window = t.elapsed().as_secs_f64() * 1e3;
        check_references(&mut ast, root, end, true, &mut warnings);
        let references = t.elapsed().as_secs_f64() * 1e3;
        let meta = metadata::gather(&mut ast, root, &mut warnings);
        let gathered = t.elapsed().as_secs_f64() * 1e3;
        check_jsdoc(&mut ast, end, &mut warnings);
        let comments = t.elapsed().as_secs_f64() * 1e3;
        let x = check_names(&mut ast, root, end, &meta, Options { suspicious: true }, &mut warnings);
        let sum = t.elapsed().as_secs_f64() * 1e3;
        if rounds.is_some() {
            println!(
                "{window:.1} ms declaredGlobalExternsOnWindow, {:.1} ms checkVariableReferences, {:.1} ms gatherModuleMetadata, {:.1} ms CheckJSDoc, \
                 {:.1} ms the others, {sum:.1} ms together",
                references - window,
                gathered - references,
                comments - gathered,
                sum - comments
            );
            continue;
        }
        let mut b = String::from("gather\ndeclaredGlobalExternsOnWindow\n");
        for (i, pass) in PASSES.iter().enumerate() {
            writeln!(b, "{pass}").unwrap();
            let lines: BTreeSet<String> = warnings
                .iter()
                .filter(|w| w.pass as usize == i)
                .map(|w| format!("! {} {} {}", w.code, place(&ast, w.node), w.text))
                .collect();
            lines.iter().for_each(|l| writeln!(b, "{l}").unwrap());
        }
        let text = |s| ast.names.text(s);
        let sorted: BTreeSet<String> = x
            .synthesized
            .iter()
            .map(|&(s, used)| format!("synthesized {}{}", text(s), if used { " used" } else { "" }))
            .collect();
        sorted.iter().for_each(|l| writeln!(b, "{l}").unwrap());
        let kind = |m: u32| {
            use metadata::Kind::*;
            let m = &meta.modules[m as usize];
            let kind = match m.kind {
                Script => "SCRIPT",
                Provide => "GOOG_PROVIDE",
                Module => "GOOG_MODULE",
                Legacy => "LEGACY_GOOG_MODULE",
                Es6 => "ES6_MODULE",
            };
            format!("{kind} {}", place(&ast, m.root))
        };
        for (_, &m) in &meta.by_script {
            writeln!(b, "file {}", kind(m)).unwrap();
        }
        for (&s, &m) in &meta.by_name {
            writeln!(b, "namespace {} {}", text(s), kind(m)).unwrap();
        }
        let accessors: BTreeSet<String> = x
            .accessors
            .iter()
            .map(|(&s, &k)| {
                format!("accessor {} {}", text(s), ["GETTER_ONLY", "SETTER_ONLY", "GETTER_AND_SETTER"][k as usize - 1])
            })
            .collect();
        for &n in &x.duplicates {
            if !ast.parent(n).is_null() {
                ast.detach(n);
            }
        }
        for s in ast.children(ast.first(root)) {
            for v in ast.children(s).filter(|&v| ast.token(v) == VAR) {
                writeln!(b, "extern {}", place(&ast, v)).unwrap();
            }
        }
        protect(&mut ast, &x.useless);
        preserved(&ast, ast.last(root), &mut b);
        accessors.iter().for_each(|l| writeln!(b, "{l}").unwrap());
        writeln!(b, "regexp {}", x.regexp_globals).unwrap();
        let forward: BTreeSet<String> = x.forward_declared.iter().map(|&s| ast.names.text(s)).collect();
        forward.iter().for_each(|s| writeln!(b, "forward {s}").unwrap());
        let mut i = 0;
        for r in ast.children(root) {
            for s in ast.children(r) {
                let mut tree = String::new();
                write_tree(&mut tree, &ast, s);
                writeln!(b, "tree {i} {:x}", crc32(tree.as_bytes())).unwrap();
                if std::env::var("TREE").is_ok_and(|t| t == i.to_string()) {
                    std::fs::write(format!("{}.tree", args[2]), &tree).unwrap();
                }
                i += 1;
            }
        }
        std::fs::write(&args[2], b).unwrap();
    }
}

fn main() {
    std::thread::Builder::new().stack_size(1 << 30).spawn(run).unwrap().join().unwrap();
}
