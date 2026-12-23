//! scopes FLAGFILE OUT: the variable of every name of the program, in the order of the walk, as
//! check/DumpScopes.java writes it for Closure. With a number for OUT: only the time, so often.
use jsgo_rs::convert::convert;
use jsgo_rs::node::{Ast, File, NOWHERE, Node};
use jsgo_rs::token::Token::*;
use jsgo_rs::walk::{Found, VarKind, Visitor, Walk};
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::fmt::Write;
use std::time::Instant;

fn place(out: &mut String, a: &Ast, n: Node) {
    let [at, _] = a.place(n);
    if at == NOWHERE {
        return out.push('-');
    }
    let i = a.files.partition_point(|f| f.base <= at) - 1;
    let (line, column) = a.files[i].line_column(at - a.files[i].base);
    write!(out, "{i}:{line}:{column}").unwrap();
}

struct Dump(String);

impl Visitor for Dump {
    fn enter_scope(&mut self, w: &mut Walk) {
        let out = &mut self.0;
        write!(out, "scope {} ", w.ast.token(w.root()).name()).unwrap();
        place(out, w.ast, w.root());
        for v in w.vars_of(w.scope).filter(|v| v.kind != VarKind::Exports) {
            write!(out, " {} ", String::from_utf8_lossy(w.ast.names.get(v.name))).unwrap();
            if v.kind == VarKind::Declared {
                place(out, w.ast, v.node);
            }
        }
        out.push('\n');
    }
    fn exit_scope(&mut self, _: &mut Walk) {
        self.0.push_str("end\n");
    }
    fn visit(&mut self, w: &mut Walk, n: Node) {
        if w.ast.token(n) != NAME || w.ast.string(n).0 == 0 {
            return;
        }
        let out = &mut self.0;
        out.push_str(&String::from_utf8_lossy(w.ast.names.get(w.ast.string(n))));
        out.push(' ');
        place(out, w.ast, n);
        match w.var(w.ast.string(n)) {
            Found::Nothing => out.push_str(" none"),
            Found::Arguments(s) => {
                out.push_str(" implicit ");
                place(out, w.ast, w.scopes[s as usize].root);
            }
            Found::Var(v) => {
                let v = w.vars[v as usize];
                if v.kind == VarKind::GoogNamespace {
                    out.push_str(" goog");
                } else {
                    out.push_str(if v.kind == VarKind::Declared { " " } else { " implicit " });
                    place(out, w.ast, v.node);
                }
            }
        }
        out.push('\n');
    }
    fn redeclared(&mut self, w: &mut Walk, _: u32, n: Node) {
        self.0.push_str("again ");
        place(&mut self.0, w.ast, n);
        self.0.push('\n');
    }
}

/// Only looks every name up.
struct Count(usize, usize);

impl Visitor for Count {
    fn visit(&mut self, w: &mut Walk, n: Node) {
        if w.ast.token(n) == NAME && w.ast.string(n).0 != 0 {
            self.0 += 1;
            self.1 += (w.var(w.ast.string(n)) != Found::Nothing) as usize;
        }
    }
}

fn run() {
    let args: Vec<String> = std::env::args().collect();
    let flags = std::fs::read_to_string(&args[1]).expect("flag file");
    let mut arena = Allocator::default();
    let mut ast = Ast::new();
    let root = ast.make(ROOT);
    let (externs, js) = (ast.make(ROOT), ast.make(ROOT));
    ast.add_back(root, externs);
    ast.add_back(root, js);
    let mut base = 0;
    for path in flags.lines().filter_map(|l| l.strip_prefix("--js=")) {
        let text = std::fs::read_to_string(path).expect(path);
        let mut p = Parser::new(&arena, &text, SourceType::script()).parse();
        if !p.diagnostics.is_empty() {
            p = Parser::new(&arena, &text, SourceType::mjs()).parse();
            assert!(p.diagnostics.is_empty(), "{path}");
        }
        let script = convert(&mut ast, File::new(path.to_string(), text.clone(), base), &p.program);
        ast.add_back(js, script);
        base += text.len() as u32 + 1;
        drop(p);
        arena.reset();
    }
    let Ok(rounds) = args[2].parse::<usize>() else {
        let mut d = Dump(String::new());
        Walk::new(&mut ast).run(root, &mut d);
        std::fs::write(&args[2], d.0).unwrap();
        return;
    };
    for _ in 0..rounds {
        let t = Instant::now();
        let mut c = Count(0, 0);
        let mut w = Walk::new(&mut ast);
        w.run(root, &mut c);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        println!("{ms:.1} ms: {} names, {} found, {} scopes, {} variables", c.0, c.1, w.scopes.len(), w.vars.len());
    }
}

fn main() {
    std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap().join().unwrap();
}
