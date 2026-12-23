//! dump FLAGFILE OUT: the tree of each --js file, one node a line, as check/DumpNodes.java
//! writes Closure's.
use jsgo_rs::convert::convert;
use jsgo_rs::node::{Ast, File, NOWHERE, Node};
use jsgo_rs::token::Token;
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::fmt::Write as _;
use std::io::Write as _;

/// The UTF-16 units of WTF-8.
fn units(b: &[u8], mut f: impl FnMut(u16)) {
    let mut i = 0;
    while i < b.len() {
        let c = b[i] as u32;
        let at = |k: usize| b[i + k] as u32 & 0x3F;
        let (v, n) = match c {
            0..0x80 => (c, 1),
            0xC0..0xE0 => ((c & 0x1F) << 6 | at(1), 2),
            0xE0..0xF0 => ((c & 0x0F) << 12 | at(1) << 6 | at(2), 3),
            _ => ((c & 0x07) << 18 | at(1) << 12 | at(2) << 6 | at(3), 4),
        };
        i += n;
        if v < 0x10000 {
            f(v as u16);
        } else {
            f((0xD800 + ((v - 0x10000) >> 10)) as u16);
            f((0xDC00 + ((v - 0x10000) & 0x3FF)) as u16);
        }
    }
}

fn text(out: &mut String, b: &[u8]) {
    out.push_str(" '");
    units(b, |u| match u {
        0x20..0x7F if u != b'\\' as u16 => out.push(u as u8 as char),
        _ => write!(out, "\\{u:04x}").unwrap(),
    });
    out.push('\'');
}

fn write_node(out: &mut String, a: &Ast, n: Node, depth: usize) {
    let [p, len] = a.place(n);
    write!(out, "{depth} {} ", a.token(n).name()).unwrap();
    if p == NOWHERE {
        out.push_str("-1:-1 0");
    } else {
        let f = a.files.last().unwrap();
        let (line, column) = f.line_column(p - f.base);
        write!(out, "{line}:{column} {}", f.units(p - f.base, p - f.base + len)).unwrap();
    }
    write!(out, " {:x}", a.flags(n)).unwrap();
    match a.token(n) {
        Token::NUMBER => write!(out, " {:x}", a.number(n).to_bits()).unwrap(),
        Token::BIGINT => write!(out, " {}", str::from_utf8(a.names.get(a.string(n))).unwrap()).unwrap(),
        Token::TEMPLATELIT_STRING => {
            let (raw, cooked) = a.template(n);
            text(out, a.names.get(raw));
            text(out, cooked.map_or(b"<invalid>", |c| a.names.get(c)));
        }
        _ if a.has_string(n) => text(out, a.names.get(a.string(n))),
        _ => {}
    }
    out.push('\n');
}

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
            let (mut n, mut depth) = (root, 0);
            'walk: loop {
                write_node(&mut out, &a, n, depth);
                if !a.first(n).is_null() {
                    n = a.first(n);
                    depth += 1;
                    continue;
                }
                while n == root || a.next(n).is_null() {
                    if n == root {
                        break 'walk;
                    }
                    n = a.parent(n);
                    depth -= 1;
                }
                n = a.next(n);
            }
        }
        file.write_all(out.as_bytes()).expect("write");
    }
}

fn main() {
    // The parser and the conversion recurse as deep as the source nests.
    std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap().join().unwrap();
}
