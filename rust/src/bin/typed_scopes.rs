//! typed_scopes FLAGFILE OUT EXTERNS [infer|check|rewrite]: what TypedScopeCreator makes of the --js files and the
//! built-in externs, as check/DumpTypedScopes.java writes it. With a number for OUT: only the
//! time, so often. With "infer": after TypeInference; with "check": after TypeCheck too;
//! with "rewrite": the trees after ClosureRewriteModule and the warnings of the checks after it.
use jsgo_rs::consts::infer_consts;
use jsgo_rs::convert::convert;
use jsgo_rs::globals::Globals;
use jsgo_rs::node::{Ast, File, NOWHERE, Node, flag};
use jsgo_rs::token::Token::*;
use jsgo_rs::typed::after::PASSES;
use jsgo_rs::typed::{Typed, create};
use jsgo_rs::types::{Type, Types};
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::time::Instant;

fn text(out: &mut String, s: &[u8]) {
    for c in String::from_utf8_lossy(s).encode_utf16() {
        if (0x20..0x7F).contains(&c) && c != b'\\' as u16 {
            out.push(c as u8 as char);
        } else {
            write!(out, "\\{c:04x}").unwrap();
        }
    }
}

fn position(out: &mut String, a: &Ast, at: u32) {
    let i = a.files.partition_point(|f| f.base <= at) - 1;
    let (line, column) = a.files[i].line_column(at - a.files[i].base);
    write!(out, " {i}:{line}:{column}").unwrap();
}

fn place(out: &mut String, a: &Ast, n: Node) {
    let at = if n.is_null() { NOWHERE } else { a.place(n)[0] };
    if at == NOWHERE { out.push_str(" -") } else { position(out, a, at) }
}

thread_local! {
    static SHOWN: RefCell<HashMap<Type, String>> = RefCell::default();
}

fn ty(out: &mut String, t: &mut Types, x: Type) {
    out.push(' ');
    if x.is_null() {
        return out.push('-');
    }
    SHOWN.with_borrow_mut(|all| {
        out.push_str(all.entry(x).or_insert_with(|| {
            let units: Vec<u16> = String::from_utf8_lossy(&t.text_bytes(x)).encode_utf16().collect();
            let mut s = String::new();
            if units.len() <= 300 {
                text(&mut s, String::from_utf16_lossy(&units).as_bytes());
            } else {
                // The rest of a long one as a number.
                text(&mut s, String::from_utf16_lossy(&units[..200]).as_bytes());
                let hash = units.iter().fold(0i32, |h, &c| h.wrapping_mul(31).wrapping_add(c as i32));
                write!(s, " #{hash}").unwrap();
            }
            s
        }));
    });
}

fn properties(out: &mut String, t: &mut Types, what: &str, x: Type) {
    write!(out, "  {what}").unwrap();
    let p = t.implicit_prototype(x);
    ty(out, t, p);
    out.push_str(if t.doc(x).is_some() { " doc\n" } else { "\n" });
    let mut keys: Vec<_> = t.own_keys(x).into_iter().filter(|k| k.as_str().is_some()).collect();
    keys.sort_by(|a, b| {
        let s = |k: &jsgo_rs::types::Key| t.ast.names.get(k.as_str().unwrap());
        jsgo_rs::types::compare_strings(s(a), s(b))
    });
    for k in keys {
        out.push_str("    ");
        text(out, t.ast.names.get(k.as_str().unwrap()));
        out.push_str(if t.is_property_inferred(x, k) { " ~" } else { " =" });
        let of = t.property_type(x, k);
        ty(out, t, of);
        let n = t.property_node(x, k);
        place(out, &t.ast, n);
        let p = t.own_slot(x, k);
        out.push_str(if p != 0 && t.prop_doc(p).is_some() { " doc\n" } else { "\n" });
    }
}

fn nodes(out: &mut String, t: &mut Types, n: Node) {
    let (x, d) = (t.node_type(n), t.typedef_of(n));
    let is_const = t.ast.has(n, flag::INFERRED_CONST);
    if !x.is_null() || !d.is_null() || is_const {
        out.push_str(t.ast.token(n).name());
        place(out, &t.ast, n);
        ty(out, t, x);
        if !d.is_null() {
            out.push_str(" typedef");
            ty(out, t, d);
        }
        out.push_str(if is_const { " const\n" } else { "\n" });
    }
    let mut c = t.ast.first(n);
    while !c.is_null() {
        nodes(out, t, c);
        c = t.ast.next(c);
    }
}

/// The names of the global scope with all uses, and what the optimizations may do with them.
fn globals(out: &mut String, g: &mut Globals, a: &mut Ast) {
    for n in 1..g.names.len() as u32 {
        let x = *g.name(n);
        out.push_str("name ");
        let name = g.full_name(&mut a.names, n);
        text(out, a.names.get(name));
        let doc = g.doc(n).map_or("-".into(), |d| format!("{:x}", a.docs.bits(d)));
        write!(
            out,
            " {:x} {} {} {} {} {} {} {} {doc} {:?} {} {} {} {} {} {}",
            x.kind,
            x.global_sets,
            x.local_sets,
            x.total_gets,
            x.aliasing_gets,
            x.call_gets,
            x.subclassing_gets,
            x.deletes,
            g.inlinability(a, n),
            g.can_collapse(a, n) as u8,
            g.can_collapse_properties(a, n) as u8,
            g.can_eliminate(a, n) as u8,
            g.needs_stub(a, n) as u8,
            g.should_keep_keys(a, n) as u8,
            g.is_simple_stub(a, n) as u8,
        )
        .unwrap();
        for r in [x.declaration, x.initialization] {
            place(out, a, g.at(r).node);
        }
        for r in g.refs_of(n) {
            let r = g.at(r);
            write!(out, ", {:?} {}", r.what, a.token(r.node).name()).unwrap();
            place(out, a, r.node);
        }
        out.push('\n');
    }
}

/// The trees after ClosureRewriteModule and what follows it, with the types of all nodes.
fn rewritten(x: &mut Typed, root: Node, local: bool, inherits: bool) -> String {
    let mut out = String::new();
    let mut found = x.rewrite_modules();
    let mut checks = String::new();
    after(x, &mut checks);
    found.extend(x.rewrite_caller_locations());
    let mut names = Globals::new(&mut x.t.ast, root, inherits);
    let mut lines = String::new();
    globals(&mut lines, &mut names, &mut x.t.ast);
    found.extend(x.check_defines(&mut names));
    found.extend(x.generate_exports(local));
    x.gather_extern_types();
    let a = &x.t.ast;
    found.sort_by_key(|w| a.place(w.node)[0]);
    for w in &found {
        write!(out, "! {}", w.code).unwrap();
        place(&mut out, a, w.node);
        out.push(' ');
        text(&mut out, w.text.as_bytes());
        out.push('\n');
    }
    for s in a.children(root).flat_map(|r| a.children(r)) {
        jsgo_rs::dump::write_tree(&mut out, a, s);
    }
    nodes(&mut out, &mut x.t, root);
    for (what, all) in [("define", &x.define_names), ("exported", &x.exported), ("extern", &x.extern_properties)] {
        let names = &x.t.ast.names;
        let mut all: Vec<_> = all.iter().map(|&s| names.get(s)).collect();
        all.sort_by(|a, b| jsgo_rs::types::compare_strings(a, b));
        for s in all {
            write!(out, "{what} ").unwrap();
            text(&mut out, s);
            out.push('\n');
        }
    }
    out + &lines + &checks
}

/// The warnings of the checks after the types, in the order of the program.
fn after(x: &mut Typed, out: &mut String) {
    let mut lines: Vec<_> = x
        .check_after()
        .into_iter()
        .map(|w| {
            let mut s = format!("{} {}", PASSES[w.pass as usize], w.code);
            place(&mut s, &x.t.ast, w.node);
            s.push(' ');
            text(&mut s, w.text.as_bytes());
            s.push('\n');
            (x.t.ast.place(w.node)[0], s)
        })
        .collect();
    lines.sort_unstable();
    lines.iter().for_each(|(_, l)| out.push_str(l));
}

fn dump(x: &mut Typed, root: Node, checks: bool) -> String {
    let mut out = String::new();
    let t = &mut x.t;
    for w in &t.warnings {
        write!(out, "! {}", w.code).unwrap();
        position(&mut out, &t.ast, w.at);
        out.push(' ');
        text(&mut out, w.text.as_bytes());
        out.push('\n');
    }
    for &s in x.order.iter().rev() {
        let r = t.scope_root(s);
        out.push_str("scope ");
        out.push_str(t.ast.token(r).name());
        place(&mut out, &t.ast, r);
        out.push('\n');
        for v in t.vars_of(s).collect::<Vec<_>>() {
            let v = *t.var(v);
            text(&mut out, t.ast.names.get(v.name));
            place(&mut out, &t.ast, v.node);
            out.push_str(if v.inferred { " ~" } else { " =" });
            out.push_str(if v.escaped { "e" } else { "" });
            out.push_str(if v.assigned_once { "1" } else { "" });
            ty(&mut out, t, v.ty);
            out.push('\n');
            let o = if v.ty.is_null() { v.ty } else { t.to_object(v.ty) };
            if o.is_null() {
                continue;
            }
            let f = t.function(o);
            if !f.is_null() && t.has_instance_type(f) {
                properties(&mut out, t, "constructor", f);
                let p = t.prototype(f);
                properties(&mut out, t, "prototype", p);
                properties(&mut out, t, "instance", t.instance_type(f));
                for (what, l) in [("implements", t.implemented_interfaces(f)), ("extends", t.extended_interfaces(f))] {
                    for i in 0..l.len() {
                        write!(out, "  {what}").unwrap();
                        ty(&mut out, t, t.at(l, i));
                        out.push('\n');
                    }
                }
            } else if f.is_null() && !t.is_instance(o) {
                properties(&mut out, t, "object", o);
            }
        }
    }
    nodes(&mut out, t, root);
    if checks {
        let c = &x.checked;
        for &(n, found, required) in &c.mismatches {
            out.push_str("mismatch");
            place(&mut out, &t.ast, n);
            ty(&mut out, t, found);
            ty(&mut out, t, required);
            out.push('\n');
        }
        writeln!(out, "{}\n{}\n{}", c.typed, c.untyped, c.unknown).unwrap();
        after(x, &mut out);
    }
    out
}

fn parse(names: &[&str], externs: usize) -> (Ast, Node, u32) {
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
            assert!(p.diagnostics.is_empty(), "{path}");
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
    let mut names: Vec<&str> = list.lines().collect();
    let externs = names.len();
    names.extend(flags.lines().filter_map(|l| l.strip_prefix("--js=")));
    let local = flags.lines().any(|l| l == "--export_local_property_definitions");
    let inherits = flags.lines().any(|l| l == "--assume_static_inheritance_is_not_used=false");
    let rounds = args[2].parse::<usize>().ok();
    for _ in 0..rounds.unwrap_or(1) {
        let (mut ast, root, end) = parse(&names, externs);
        let t = Instant::now();
        let js = ast.last(root);
        infer_consts(&mut ast, js);
        let consts = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let mut x = create(ast, root, end, &[]);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        if args.len() > 4 {
            x.infer();
        }
        let infer = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let checks = args.get(4).is_some_and(|a| a == "check" || a == "rewrite");
        let rewrites = args.get(4).is_some_and(|a| a == "rewrite");
        if checks {
            x.checked.all_warnings = true;
            x.check();
        }
        let check = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        if rewrites && rounds.is_some() {
            x.rewrite_modules();
        }
        let rewrite = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let found = if checks && rounds.is_some() { x.check_after().len() } else { 0 };
        let last = t.elapsed().as_secs_f64() * 1e3;
        if rewrites && rounds.is_some() {
            let t = Instant::now();
            x.rewrite_caller_locations();
            let callers = t.elapsed().as_secs_f64() * 1e3;
            print!("{callers:.1} ms caller locations, ");
            let t1 = Instant::now();
            let mut names = Globals::new(&mut x.t.ast, root, inherits);
            let global = t1.elapsed().as_secs_f64() * 1e3;
            let bytes = names.names.len() * 64 + names.refs.len() * 16;
            x.check_defines(&mut names);
            let defines = t1.elapsed().as_secs_f64() * 1e3 - global;
            print!("{global:.1} ms {} global names, {} uses, {} kB, {defines:.1} ms defines, ", names.names.len(), names.refs.len(), bytes >> 10);
            let callers = callers + global + defines;
            x.generate_exports(local);
            let exports = t.elapsed().as_secs_f64() * 1e3 - callers;
            x.gather_extern_types();
            let names = t.elapsed().as_secs_f64() * 1e3 - callers - exports;
            print!("{exports:.1} ms exports, {names:.1} ms extern names, ");
        }
        if rounds.is_none() {
            let out = if rewrites { rewritten(&mut x, root, local, inherits) } else { dump(&mut x, root, checks) };
            std::fs::write(&args[2], out).unwrap();
        } else {
            let (n, m) = (x.t.len(), x.t.memory() >> 20);
            println!("{consts:.1} ms InferConsts, {ms:.1} ms typed scopes, {infer:.1} ms inference, {check:.1} ms check, {rewrite:.1} ms goog.module, {last:.1} ms after it ({found} warnings): {} scopes, {n} types, {m} MB", x.order.len());
        }
    }
}

fn main() {
    std::thread::Builder::new().stack_size(1 << 30).spawn(run).unwrap().join().unwrap();
}
