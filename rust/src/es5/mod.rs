//! From newer JavaScript to ES5 (TranspilationPasses). Few files of a program need any of it:
//! which ones is a scan of the nodes, and only those get walked.
mod blocks;
mod classes;
mod functions;
mod generators;
mod late;
mod operators;
mod parameters;
mod spread;
use crate::colors::Color;
use crate::names::Str;
use crate::node::{Ast, NOWHERE, Node, flag};
use crate::program::Program;
use crate::token::Token::*;
use rustc_hash::FxHashMap;

/// FeatureSet, as far as a pass asks for it.
pub mod feature {
    pub const CLASSES: u32 = 1;
    pub const SUPERS: u32 = 1 << 1;
    pub const ARROW: u32 = 1 << 2;
    pub const ASYNC: u32 = 1 << 3;
    pub const GENERATOR: u32 = 1 << 4;
    /// Patterns and default values.
    pub const PATTERN: u32 = 1 << 5;
    pub const REST: u32 = 1 << 6;
    pub const SPREAD: u32 = 1 << 7;
    /// Computed properties, methods of object literals, templates.
    pub const LATE: u32 = 1 << 8;
    pub const LOOP_OF: u32 = 1 << 9;
    pub const CHAIN: u32 = 1 << 10;
    pub const COALESCE: u32 = 1 << 11;
    pub const OBJECT_SPREAD: u32 = 1 << 12;
    pub const EXPONENT: u32 = 1 << 13;
}
use feature::{
    ARROW, ASYNC, CHAIN, CLASSES, GENERATOR, LATE, LOOP_OF, PATTERN, REST, SPREAD, SUPERS,
};

/// The files with newer syntax, in the order of the program, and what they have.
pub struct Files {
    of: FxHashMap<Node, u32>,
    order: Vec<Node>,
}

impl Files {
    pub fn with(&self, features: u32) -> Vec<Node> {
        self.order.iter().copied().filter(|s| self.of[s] & features != 0).collect()
    }
    /// The same without the externs.
    pub fn js(&self, p: &Program, features: u32) -> Vec<Node> {
        self.with(features).into_iter().filter(|&s| p.ast.parent(s) == p.js).collect()
    }
    pub fn add(&mut self, script: Node, features: u32) {
        *self.of.get_mut(&script).expect("a file with newer syntax") |= features;
    }
}

fn feature_of(p: &Program, n: Node) -> u32 {
    let a = &p.ast;
    match a.token(n) {
        FUNCTION => [(flag::ARROW_FN, ARROW), (flag::ASYNC_FN, ASYNC), (flag::GENERATOR_FN, GENERATOR)]
            .iter()
            .filter(|f| a.has(n, f.0))
            .fold(0, |all, f| all | f.1),
        CLASS => CLASSES,
        SUPER => SUPERS,
        DEFAULT_VALUE | ARRAY_PATTERN | OBJECT_PATTERN => PATTERN,
        ITER_REST => REST,
        ITER_SPREAD => SPREAD,
        TEMPLATELIT | TAGGED_TEMPLATELIT | COMPUTED_PROP | MEMBER_FUNCTION_DEF => LATE,
        FOR_OF => LOOP_OF,
        OPTCHAIN_CALL | OPTCHAIN_GETPROP | OPTCHAIN_GETELEM => CHAIN,
        COALESCE => feature::COALESCE,
        OBJECT_SPREAD => feature::OBJECT_SPREAD,
        EXPONENT | ASSIGN_EXPONENT => feature::EXPONENT,
        _ => 0,
    }
}

impl Ast {
    pub fn script_of(&self, mut n: Node) -> Node {
        while !n.is_null() && self.token(n) != SCRIPT {
            n = self.parent(n);
        }
        n
    }
}

pub fn convert(p: &mut Program) {
    let mut files = Files { of: FxHashMap::default(), order: vec![] };
    // What is not in the program any more counts for its file too: Java looked at the source.
    let scripts: Vec<Node> = [p.externs, p.js].into_iter().flat_map(|r| p.ast.children(r)).collect();
    let by_file: FxHashMap<u32, Node> =
        scripts.iter().map(|&s| (p.ast.file_of(p.ast.place(s)[0]).base, s)).collect();
    for n in (1..p.ast.len() as u32).map(Node) {
        let a = &p.ast;
        match a.token(n) {
            CATCH if a.token(a.first(n)) == EMPTY && !a.script_of(n).is_null() => {
                let name = format!("$jscomp$unused$catch${}", p.unique_id(n));
                let name = p.new_name(&name, Color::UNKNOWN);
                p.ast.replace(p.ast.first(n), name);
            }
            NEW_TARGET if !a.script_of(n).is_null() => new_target(p, n),
            STRING_KEY => p.ast.set(n, flag::IS_SHORTHAND_PROPERTY, false),
            FOR_AWAIT_OF | OBJECT_REST if !a.script_of(n).is_null() => {
                p.unsupported(n, "a conversion to ES5")
            }
            _ => {}
        }
        let f = feature_of(p, n);
        if f != 0 {
            let mut s = p.ast.script_of(n);
            if s.is_null() && p.ast.place(n)[0] != NOWHERE {
                s = by_file.get(&p.ast.file_of(p.ast.place(n)[0]).base).copied().unwrap_or_default();
            }
            if !s.is_null() {
                *files.of.entry(s).or_default() |= f;
            }
        }
    }
    files.order = scripts.into_iter().filter(|s| files.of.contains_key(s)).collect();
    classes::normalize(p, &mut files);
    operators::convert_chains(p, &files);
    operators::convert_coalesce(p, &files);
    operators::convert_object_spread(p, &files);
    for s in files.js(p, ASYNC) {
        functions::convert_async(p, &mut files, s);
    }
    operators::convert_exponent(p, &files);
    classes::convert_super(p, &mut files);
    parameters::convert_patterns(p, &mut files);
    for s in files.js(p, ARROW) {
        functions::convert_arrows(p, s);
    }
    classes::convert(p, &files);
    parameters::convert_rest(p, &files);
    spread::convert_spread(p, &files);
    for s in files.js(p, LATE) {
        late::convert(p, s);
    }
    spread::convert_for_of(p, &files);
    blocks::convert_functions(p);
    blocks::convert_declarations(p);
    generators::convert(p, &files);
}

/// RewriteNewDotTarget: only in constructors of classes.
fn new_target(p: &mut Program, n: Node) {
    let mut f = p.ast.parent(n);
    while !f.is_null() && (p.ast.token(f) != FUNCTION || p.ast.has(f, flag::ARROW_FN)) {
        f = p.ast.parent(f);
    }
    if f.is_null() || !classes::is_constructor(p, p.ast.parent(f)) {
        p.unsupported(n, "new.target");
    }
    let class = p.ast.grandparent(p.ast.parent(f));
    let c = p.instance_color(p.color(class));
    let this = p.colored(THIS, c, &[]);
    let new = p.get(this, "constructor", p.color(n));
    p.at_tree(new, n);
    p.ast.replace(n, new);
}

/// Replaces an expression by `f` of it.
fn wrap(p: &mut Program, n: Node, f: impl FnOnce(&mut Program, Node) -> Node) -> Node {
    let hole = p.ast.make(EMPTY);
    p.ast.replace(n, hole);
    let new = f(p, n);
    p.ast.replace(hole, new);
    new
}

/// GatherGetterAndSetterProperties: the names of the properties that have a getter somewhere.
fn getters(p: &Program) -> rustc_hash::FxHashSet<Str> {
    let a = &p.ast;
    let mut found = rustc_hash::FxHashSet::default();
    let mut descriptor = |name: Node, d: Node| {
        let is_get = |c| matches!(a.token(c), STRING_KEY | MEMBER_FUNCTION_DEF) && a.names.get(a.string(c)) == b"get";
        if a.token(d) == OBJECTLIT && a.children(d).any(is_get) {
            found.insert(a.string(name));
        }
    };
    let mut names = vec![];
    for n in (1..a.len() as u32).map(Node) {
        match a.token(n) {
            GETTER_DEF => names.push(n),
            CALL if a.is_normal_get(a.first(n)) && a.token(a.first(n)) == GETPROP => {
                let method = a.names.get(a.string(a.first(n)));
                let arguments: Vec<_> = a.children(n).skip(1).collect();
                match (method, &arguments[..]) {
                    (b"defineProperty", [_, name, d]) if a.token(*name) == STRINGLIT => descriptor(*name, *d),
                    (b"defineProperties" | b"create", [_, all]) if a.token(*all) == OBJECTLIT => {
                        for k in a.children(*all).filter(|&k| a.token(k) == STRING_KEY) {
                            descriptor(k, a.first(k));
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    found.extend(names.into_iter().map(|n| a.string(n)));
    found
}
