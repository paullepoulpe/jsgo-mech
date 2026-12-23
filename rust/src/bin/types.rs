//! types FLAGFILE OUT MOST PAIRS: what the type system says of the type expressions in the JSDoc
//! of the --js files, as check/DumpTypes.java writes it for Closure's. With a number for OUT: only
//! the time of questions to pairs, so often.
use jsgo_rs::convert::convert;
use jsgo_rs::jsdoc::prop;
use jsgo_rs::node::{Ast, File, Node};
use jsgo_rs::token::Token;
use jsgo_rs::types::{Context, FunctionBuilder, Key, Kind, Native, Scope, Type, Types};
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write as _;

const PROPERTIES: [&str; 12] =
    ["a", "b", "c", "d", "e", "length", "toString", "then", "call", "bind", "apply", "prototype"];

/// The text in ASCII, other UTF-16 units as numbers.
fn escape(out: &mut String, b: &[u8]) {
    out.push_str(" '");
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
        if (0x20..0x7F).contains(&v) && v != b'\\' as u32 {
            out.push(v as u8 as char);
        } else if v < 0x10000 {
            write!(out, "\\{v:04x}").unwrap();
        } else {
            let v = v - 0x10000;
            write!(out, "\\{:04x}\\{:04x}", 0xD800 + (v >> 10), 0xDC00 + (v & 0x3FF)).unwrap();
        }
    }
    out.push('\'');
}

fn write(out: &mut String, a: &Ast, n: Node, names: &mut BTreeSet<String>) {
    let t = a.token(n);
    out.push_str(t.name());
    if matches!(t, Token::STRINGLIT | Token::STRING_KEY | Token::NAME) {
        let s = a.names.get(a.string(n));
        escape(out, s);
        let plain = |c: &u8| c.is_ascii_alphanumeric() || b"_$.".contains(c);
        if t == Token::STRINGLIT && !s.is_empty() && s.iter().all(plain) {
            names.insert(String::from_utf8(s.to_vec()).unwrap());
        }
    }
    out.push('(');
    let mut c = a.first(n);
    while !c.is_null() {
        write(out, a, c, names);
        c = a.next(c);
    }
    out.push(')');
}

fn collect(a: &Ast, mut n: Node, all: &mut BTreeMap<String, Node>, names: &mut BTreeSet<String>) {
    use prop::*;
    while !n.is_null() {
        if let Some(d) = a.doc(n) {
            let mut roots = Vec::new();
            for key in [TYPE, RETURN_TYPE, ENUM_PARAMETER_TYPE, TYPEDEF_TYPE, THIS_TYPE, BASE_TYPE, LENDS_NAME] {
                roots.extend(a.docs.get(d, key));
            }
            for key in [EXTENDED_INTERFACES, IMPLEMENTED_INTERFACES] {
                roots.extend(a.docs.list(d, key));
            }
            for key in [PARAMETERS, TEMPLATE_TYPE_NAMES] {
                roots.extend(a.docs.list(d, key).chunks_exact(2).map(|e| e[1]));
            }
            for r in roots.into_iter().filter(|&r| r != 0) {
                let mut s = String::new();
                write(&mut s, a, Node(r), names);
                all.entry(s).or_insert(Node(r));
            }
        }
        collect(a, a.first(n), all, names);
        n = a.next(n);
    }
}

fn hash(s: &str) -> usize {
    let h = s.bytes().fold(7i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32));
    ((h ^ ((h as u32) >> 15) as i32) & 0x7fff_ffff) as usize
}

struct Dump {
    t: Types,
    scope: Scope,
    b: String,
    warned: usize,
}

impl Dump {
    fn warnings(&mut self) {
        for w in &self.t.warnings[self.warned..] {
            self.b.push('!');
            escape(&mut self.b, w.text.as_bytes());
            self.b.push('\n');
        }
        self.warned = self.t.warnings.len();
    }
    fn evaluate(&mut self, all: &BTreeMap<String, Node>, step: usize, from: usize, types: &mut Vec<Type>) {
        for (i, &n) in all.values().enumerate() {
            if i % step == from {
                types.push(self.t.from_doc(n, self.scope));
                self.warnings();
            }
        }
    }
    fn name(&mut self, s: &str) -> jsgo_rs::names::Str {
        self.t.ast.names.add(s.as_bytes())
    }
    fn declare(&mut self, names: &BTreeSet<String>, types: &mut Vec<Type>) {
        let (mut classes, mut interfaces) = (Vec::new(), Vec::new());
        let mut pool = types[..90].to_vec();
        let step = (types.len() / 200).max(1);
        pool.extend(types[90..].iter().step_by(step));
        for (number, name) in names.iter().enumerate() {
            let h = hash(name);
            let id = self.name(name);
            if number > 3000 || !self.t.type_by_name(Scope::NULL, id).is_null() {
                continue;
            }
            let kind = h % 9;
            if kind == 8 {
                continue;
            }
            if kind == 7 {
                let e = if h / 9 % 8 == 0 { h / 72 % pool.len() } else if h / 72 % 2 == 0 { 46 } else { 64 };
                let e = self.t.make_enum(Some(id), pool[e]);
                let element = self.t.elements_type(e);
                for x in ["A", "B"] {
                    let x = self.name(x);
                    self.t.define_declared(e, x.into(), element, Node::NULL);
                }
                self.t.declare_type(Scope::NULL, id, element);
                types.push(e);
                continue;
            }
            let count = [2, 1, 0, 0][h / 9 % 4];
            let mut keys = Vec::new();
            for x in ["T", "U"].iter().take(count) {
                let x = self.name(x);
                keys.push(self.t.new_template(x, Type::NULL, Node::NULL));
            }
            let mut b = FunctionBuilder::new(&self.t);
            b.name = Some(id);
            b.kind = if kind < 5 { Kind::Constructor } else { Kind::Interface };
            if kind < 5 {
                b.params = Some(self.t.required_params(&[pool[h / 36 % pool.len()]]));
            }
            let l = self.t.list_of(&keys);
            b.templates(&mut self.t, l);
            let c = b.build(&mut self.t);
            let instance = self.t.instance_type(c);
            if kind == 6 {
                self.t.set_structural(c, true);
            }
            if kind < 5 && !classes.is_empty() && h / 5 % 3 != 0 {
                let base = self.base(&classes, h / 7, &keys, &pool);
                self.t.set_prototype_based_on(c, base, Node::NULL);
                self.t.merge_supertype_templates(instance, base);
            }
            if !interfaces.is_empty() && h / 11 % 2 == 0 {
                let mut l = vec![self.base(&interfaces, h / 13, &keys, &pool)];
                if h / 17 % 3 == 0 {
                    l.push(self.base(&interfaces, h / 19, &keys, &pool));
                }
                let l = self.t.list_of(&l);
                if kind < 5 { self.t.set_implemented(c, l) } else { self.t.set_extended(c, l) }
            }
            if h / 23 % 5 == 0 {
                self.t.set_struct(c);
            }
            for i in 0..h / 29 % 5 {
                let ty = match keys.last() {
                    Some(&k) if i == 0 => k,
                    _ => pool[(h / 31 + i * 37) % pool.len()],
                };
                let on = if i % 3 == 2 { instance } else { self.t.prototype(c) };
                let p = self.name(PROPERTIES[i]);
                if h / 41 % 2 == 0 {
                    self.t.define_declared(on, p.into(), ty, Node::NULL);
                } else {
                    self.t.define_inferred(on, p, ty, Node::NULL);
                }
            }
            self.t.declare_type(Scope::NULL, id, instance);
            if kind < 5 { &mut classes } else { &mut interfaces }.push(c);
            types.extend([c, instance]);
            pool.push(instance);
        }
    }
    fn base(&mut self, of: &[Type], h: usize, keys: &[Type], pool: &[Type]) -> Type {
        let t = self.t.instance_type(of[h % of.len()]);
        let count = self.t.template_param_count(t);
        if count == 0 || h / 3 % 4 == 0 {
            return t;
        }
        let args: Vec<Type> = (0..count)
            .map(|i| keys.get(i).copied().unwrap_or(pool[(h / 5 + i) % pool.len()]))
            .collect();
        let args = self.t.list_of(&args);
        self.t.templatize(t, args)
    }

    fn flag(&mut self, f: bool) {
        self.b.push(if f { '1' } else { '0' });
    }
    fn ty(&mut self, t: Type) {
        if t.is_null() {
            self.b.push_str(" -");
        } else {
            let s = self.t.text_bytes(t);
            escape(&mut self.b, &s);
        }
    }
    fn one(&mut self, i: usize, t: Type) {
        write!(self.b, "{i} ").unwrap();
        self.ty(t);
        let s = self.t.annotation(t, true);
        escape(&mut self.b, &s);
        self.b.push(' ');
        let x = &mut self.t;
        let flags = [
            x.is_unknown(t),
            x.is_nullable(t),
            x.is_voidable(t),
            x.is_explicitly_voidable(t),
            x.is_object(t),
            x.is_struct(t),
            x.is_dict(t),
            x.is_empty_type(t),
            x.has_templates(t),
            x.can_be_called(t),
            x.is_nominal(t),
            x.is_union(t),
            x.matches(t, Context::Number),
            x.matches(t, Context::String),
            x.matches(t, Context::Symbol),
            x.matches(t, Context::Object),
            x.is_loose(t),
        ];
        flags.into_iter().for_each(|f| self.flag(f));
        let (o, n) = (self.t.to_boolean(t), self.t.template_param_count(t));
        write!(self.b, " {o} {n}").unwrap();
        for f in [
            Types::restrict_not_null_or_undefined,
            Types::restrict_not_undefined,
            Types::restrict_not_null,
            Types::autobox,
            |x: &mut Types, t| x.given_outcome(t, true),
            |x: &mut Types, t| x.given_outcome(t, false),
            Types::collapse_union,
        ] {
            let r = f(&mut self.t, t);
            self.ty(r);
        }
        for p in PROPERTIES {
            let p = self.name(p);
            let k = Key::from(p);
            let (h, d) = (self.t.property_kind(t, k, true), self.t.can_property_be_defined(t, p));
            write!(self.b, " {}{}", h as u8, d as u8).unwrap();
            let ty = self.t.find_property_type(t, k);
            self.ty(ty);
        }
        self.b.push('\n');
        self.warnings();
    }
    fn two(&mut self, x: usize, y: usize, s: Type, t: Type) {
        write!(self.b, "{x} {y} ").unwrap();
        let a = &mut self.t;
        let flags = [
            a.equal(s, t),
            !a.similar(s, t),
            a.is_subtype(s, t),
            a.is_subtype(t, s),
            a.is_nominal_subtype(s, t),
            a.is_subtype_ignoring_null(s, t),
            a.can_cast(s, t),
            a.can_test_shallow_equality(s, t),
        ];
        flags.into_iter().for_each(|f| self.flag(f));
        let e = self.t.test_equality(s, t);
        write!(self.b, " {}", format!("{e:?}").to_lowercase()).unwrap();
        let r = self.t.join(s, t);
        self.ty(r);
        let r = self.t.meet(s, t);
        self.ty(r);
        for f in [Types::under_equality, Types::under_inequality, Types::under_shallow_inequality] {
            let (p, q) = f(&mut self.t, s, t);
            self.ty(p);
            self.ty(q);
        }
        self.b.push('\n');
    }
}

fn time(t: &mut Types, types: &[Type], pairs: usize) {
    let start = std::time::Instant::now();
    let mut random = 1u64;
    let mut next = || {
        random = random.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        types[(random >> 33) as usize % types.len()]
    };
    let mut yes = 0;
    for _ in 0..pairs {
        let (a, b) = (next(), next());
        yes += t.equal(a, b) as usize + t.is_subtype(a, b) as usize + t.is_subtype(b, a) as usize;
        yes += t.can_cast(a, b) as usize;
        for r in [t.join(a, b), t.meet(a, b)] {
            yes += t.is_unknown(r) as usize;
        }
    }
    let ms = start.elapsed().as_secs_f64() * 1e3;
    println!("{ms:.1} ms: {yes}, {} types, {} MB", t.len(), t.memory() >> 20);
}

fn run() {
    let args: Vec<String> = std::env::args().collect();
    let flags = std::fs::read_to_string(&args[1]).expect("flag file");
    let (mut all, mut names) = (BTreeMap::new(), BTreeSet::new());
    let mut arena = Allocator::default();
    let mut ast = Ast::new();
    let mut base = 0;
    for path in flags.lines().filter_map(|l| l.strip_prefix("--js=")) {
        let source = std::fs::read_to_string(path).expect(path);
        arena.reset();
        let mut p = Parser::new(&arena, &source, SourceType::script()).parse();
        if !p.diagnostics.is_empty() {
            p = Parser::new(&arena, &source, SourceType::mjs()).parse();
        }
        if p.diagnostics.is_empty() {
            let file = File::new(path.into(), source.clone(), base);
            base += source.len() as u32 + 1;
            let root = convert(&mut ast, file, &p.program);
            collect(&ast, root, &mut all, &mut names);
        }
    }
    let root = ast.make(Token::ROOT);
    let mut t = Types::new(ast);
    let scope = t.new_scope(root, Scope::NULL);
    let mut d = Dump { t, scope, b: String::new(), warned: 0 };
    let step = (all.len() / args[3].parse::<usize>().unwrap()).max(1);
    let mut types: Vec<Type> = Native::all().map(|n| d.t.native(n)).collect();
    writeln!(d.b, "{} expressions, {} names", all.len(), names.len()).unwrap();
    d.t.open();
    d.evaluate(&all, step * 2, 0, &mut types);
    d.declare(&names, &mut types);
    d.t.close();
    d.warnings();
    d.evaluate(&all, step * 2, step, &mut types);
    if let Ok(rounds) = args[2].parse::<usize>() {
        for _ in 0..rounds {
            time(&mut d.t, &types, args[4].parse().unwrap());
        }
        return;
    }
    let mut file = std::io::BufWriter::new(std::fs::File::create(&args[2]).expect("out"));
    for i in 0..types.len() {
        d.one(i, types[i]);
        file.write_all(d.b.as_bytes()).unwrap();
        d.b.clear();
    }
    let mut random = 1u64;
    let mut next = || {
        random = random.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (random >> 33) as usize % types.len()
    };
    for _ in 0..args[4].parse::<usize>().unwrap() {
        let (x, y) = (next(), next());
        d.two(x, y, types[x], types[y]);
        d.warnings();
        file.write_all(d.b.as_bytes()).unwrap();
        d.b.clear();
    }
}

fn main() {
    // The types nest, and the questions to them recurse.
    std::thread::Builder::new().stack_size(1 << 30).spawn(run).unwrap().join().unwrap();
}
