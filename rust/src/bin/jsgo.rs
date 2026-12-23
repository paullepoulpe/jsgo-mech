//! The compiler: jsgo --builtin_externs=DIR FLAGS. With --dump=OUT it writes the tree and the colors
//! as check/DumpAfter.java does.
use jsgo_rs::colors::Color;
use jsgo_rs::compiler::{Flags, compile};
use jsgo_rs::dump::{text, write_tree_with};
use jsgo_rs::program::Program;
use std::fmt::Write;

fn dump(p: &Program) -> String {
    let (mut out, a, colors) = (String::new(), &p.ast, &p.colors);
    let mut seen = vec![false; colors.len() + 1];
    let mut order = vec![];
    for script in a.children(p.root).flat_map(|r| a.children(r)) {
        write_tree_with(&mut out, a, script, &mut |out, n| {
            let c = p.color(n);
            if c != Color::NULL {
                write!(out, " {:x}", colors.id(c)).unwrap();
                if !std::mem::replace(&mut seen[c.0 as usize], true) {
                    order.push(c);
                }
            }
        });
    }
    let mut i = 0;
    while i < order.len() {
        let c = order[i];
        i += 1;
        write!(out, "color {:x} {:x}", colors.id(c), colors.flags(c)).unwrap();
        for (name, list) in [
            ("instances", colors.instances(c).collect::<Vec<_>>()),
            ("prototypes", colors.prototypes(c).collect()),
            ("members", {
                let mut all: Vec<_> = colors.members(c).collect();
                all.sort_by_cached_key(|&c| format!("{:x}", colors.id(c)));
                all
            }),
            ("supertypes", colors.supertypes(c).collect()),
        ] {
            if colors.is_union(c) && name != "members" {
                continue;
            }
            write!(out, " {name}").unwrap();
            for x in list {
                write!(out, " {:x}", colors.id(x)).unwrap();
                if !std::mem::replace(&mut seen[x.0 as usize], true) {
                    order.push(x);
                }
            }
        }
        colors.properties(c).for_each(|s| text(&mut out, a.names.get(s)));
        out.push('\n');
    }
    let mut set = |what: &str, all: &rustc_hash::FxHashSet<jsgo_rs::names::Str>| {
        let mut all: Vec<_> = all.iter().map(|&s| a.names.get(s)).collect();
        all.sort_by(|a, b| jsgo_rs::types::compare_strings(a, b));
        for s in all {
            out.push_str(what);
            text(&mut out, s);
            out.push('\n');
        }
    };
    set("define", &p.define_names);
    set("exported", &p.exported);
    set("extern", &p.extern_properties);
    out
}

fn run() {
    let (mut dir, mut out, mut rest) = (None, None, vec![]);
    for a in std::env::args().skip(1) {
        if let Some(d) = a.strip_prefix("--builtin_externs=") {
            dir = Some(d.to_string());
        } else if let Some(f) = a.strip_prefix("--dump=") {
            out = Some(f.to_string());
        } else {
            rest.push(a);
        }
    }
    let flags = Flags::parse(rest).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2)
    });
    let list = std::fs::read_to_string(format!("{}/list", dir.expect("--builtin_externs"))).expect("list of externs");
    let builtin: Vec<String> = list.lines().map(String::from).collect();
    let r = compile(&flags, &builtin);
    if let Some(f) = out {
        std::fs::write(f, dump(&r.program)).expect("the dump");
    }
}

fn main() {
    std::thread::Builder::new().stack_size(1 << 30).spawn(run).unwrap().join().unwrap();
}
