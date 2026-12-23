//! What the program needs of the runtime libraries: InjectTranspilationRuntimeLibraries and
//! RewritePolyfills with PolyfillUsageFinder and GuardedCallback. The output is always ES5, which has
//! none of the features and none of the polyfills in the table.
use crate::colors::{Color, standard};
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::program::Program;
use crate::token::Token::*;
use crate::walk::{Found, Visitor, Walk};
use rustc_hash::{FxHashMap, FxHashSet};

/// Each line: the name, since when it exists, the language of the polyfill and its library.
static TABLE: &str = include_str!("../data/polyfills.txt");

/// The features of the language that need something of a library.
mod uses {
    pub const TEMPLATE: u32 = 1;
    pub const LOOP_OF: u32 = 2;
    pub const ARRAYS: u32 = 4;
    pub const REST_OBJECT: u32 = 8;
    pub const ARRAY_REST: u32 = 16;
    pub const SPREAD: u32 = 32;
    pub const SPREAD_OBJECT: u32 = 64;
    pub const CLASS_ACCESSOR: u32 = 128;
    pub const GENERATOR: u32 = 256;
    pub const ASYNC: u32 = 512;
    pub const ASYNC_GENERATOR: u32 = 1024;
    pub const FOR_AWAIT: u32 = 2048;
    pub const REST_PARAMETER: u32 = 4096;
    pub const PRIVATE: u32 = 8192;
    pub const SUBCLASS: u32 = 16384;
}

fn uses_of(a: &Ast, n: Node) -> u32 {
    use uses::*;
    let private = if a.has(n, flag::PRIVATE_IDENTIFIER) { PRIVATE } else { 0 };
    match a.token(n) {
        FUNCTION => {
            let (generator, asynchronous) = (a.has(n, flag::GENERATOR_FN), a.has(n, flag::ASYNC_FN));
            (if generator { GENERATOR } else { 0 })
                | (if asynchronous { ASYNC } else { 0 })
                | (if generator && asynchronous { ASYNC_GENERATOR } else { 0 })
        }
        TEMPLATELIT | TAGGED_TEMPLATELIT => TEMPLATE,
        FOR_OF => LOOP_OF,
        FOR_AWAIT_OF => FOR_AWAIT,
        ARRAY_PATTERN => ARRAYS,
        OBJECT_REST => REST_OBJECT,
        ITER_REST if a.token(a.parent(n)) == PARAM_LIST => REST_PARAMETER,
        ITER_REST => ARRAY_REST,
        ITER_SPREAD => SPREAD,
        OBJECT_SPREAD => SPREAD_OBJECT,
        AWAIT => ASYNC,
        GETTER_DEF | SETTER_DEF if a.token(a.parent(n)) == CLASS_MEMBERS => CLASS_ACCESSOR | private,
        GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF | MEMBER_FIELD_DEF | NAME => private,
        COMPUTED_PROP
            if a.token(a.parent(n)) == CLASS_MEMBERS
                && (a.has(n, flag::COMPUTED_PROP_GETTER) || a.has(n, flag::COMPUTED_PROP_SETTER)) =>
        {
            CLASS_ACCESSOR
        }
        CLASS if a.token(a.second(n)) != EMPTY => SUBCLASS,
        _ => 0,
    }
}

/// InjectTranspilationRuntimeLibraries.
pub fn inject_for_transpilation(p: &mut Program) {
    use uses::*;
    let a = &p.ast;
    let mut u = 0;
    for n in (1..a.len() as u32).map(Node) {
        if uses_of(a, n) & !u != 0 && p.is_in_js(n) {
            u |= uses_of(a, n);
        }
    }
    for (when, fields) in [
        (SUBCLASS, &["construct", "inherits", "arrayFromIterable"][..]),
        (TEMPLATE, &["createTemplateTagFirstArg", "createTemplateTagFirstArgWithRaw"]),
        (LOOP_OF | ARRAYS | REST_OBJECT, &["makeIterator"]),
        (LOOP_OF, &["iteratorClose"]),
        (ARRAY_REST, &["arrayFromIterator"]),
        (SPREAD, &["arrayFromIterable"]),
        (SPREAD_OBJECT | REST_OBJECT, &["assign"]),
        (CLASS_ACCESSOR, &["global"]),
        (GENERATOR, &["generator"]),
        (ASYNC, &["asyncExecutePromiseGeneratorFunction", "asyncExecutePromiseGeneratorProgram", "generator"]),
        (
            ASYNC_GENERATOR,
            &["asyncExecutePromiseGeneratorFunction", "AsyncGeneratorWrapper", "AsyncGeneratorWrapper$ActionRecord"],
        ),
        (ASYNC_GENERATOR, &["AsyncGeneratorWrapper$ActionEnum", "asyncExecutePromiseGeneratorProgram", "generator"]),
        (FOR_AWAIT, &["makeAsyncIterator"]),
        (REST_PARAMETER, &["getRestArguments"]),
        (PRIVATE, &["PrivateMap"]),
    ] {
        if u & when != 0 {
            fields.iter().for_each(|f| p.inject_field(f));
        }
    }
}

const FINDER_WORDS: [&str; 5] = ["String", "Boolean", "goog", "isArrayLike", "isObject"];

struct Polyfill {
    library: &'static str,
    /// A method of the iterators.
    of_iterator: bool,
}

struct Polyfills {
    all: Vec<Polyfill>,
    /// By the last word of the name.
    methods: FxHashMap<Str, Vec<u32>>,
    /// By the words of the name, the last one first.
    statics: FxHashMap<Vec<Str>, u32>,
    suffixes: FxHashSet<Str>,
    /// goog.global, window, goog$global and globalThis.
    globals: [Vec<Str>; 4],
}

impl Polyfills {
    fn new(a: &mut Ast) -> Polyfills {
        let mut words = |s: &str| s.rsplit('.').map(|w| a.names.add(w.as_bytes())).collect::<Vec<_>>();
        let mut x = Polyfills {
            all: vec![],
            methods: FxHashMap::default(),
            statics: FxHashMap::default(),
            suffixes: FxHashSet::default(),
            globals: ["goog.global", "window", "goog$global", "globalThis"].map(&mut words),
        };
        for line in TABLE.lines() {
            let mut row = line.split(' ').filter(|s| !s.is_empty());
            let Some(name) = row.next() else { continue };
            let i = x.all.len() as u32;
            x.all.push(Polyfill {
                library: row.nth(2).unwrap_or(""),
                of_iterator: name.starts_with("Iterator.prototype."),
            });
            let w = words(name);
            if name.contains(".prototype.") {
                x.methods.entry(w[0]).or_default().push(i);
            } else {
                x.suffixes.insert(w[0]);
                x.statics.insert(w, i);
            }
        }
        x
    }

    /// The static polyfill a name or an access is, and whether through the global object.
    fn find_static(&self, a: &Ast, mut n: Node) -> Option<(u32, bool)> {
        if !self.suffixes.contains(&a.string(n)) {
            return None;
        }
        let mut words = vec![];
        while matches!(a.token(n), GETPROP | OPTCHAIN_GETPROP) {
            words.push(a.string(n));
            n = a.first(n);
        }
        if a.token(n) != NAME {
            return None;
        }
        words.push(a.string(n));
        for g in &self.globals {
            if words.len() > g.len() && words.ends_with(g) {
                return self.statics.get(&words[..words.len() - g.len()]).map(|&i| (i, true));
            }
        }
        self.statics.get(&words).map(|&i| (i, false))
    }
}

/// A test whether something exists, on the way to a node.
#[derive(Clone, Copy)]
struct Context {
    conditional: Node,
    safe: bool,
    /// The context outside, or none.
    outer: u32,
}
const NONE: u32 = u32::MAX;
const OUTSIDE: Context = Context { conditional: Node::NULL, safe: false, outer: NONE };

/// The polyfills used in one script without a test whether they exist.
struct Finder<'a> {
    p: &'a Program,
    known: &'a Polyfills,
    /// Names that a declaration hides, at these nodes.
    hidden: &'a FxHashSet<Node>,
    contexts: Vec<Context>,
    /// Guards that hold as soon as the walk enters the next child of the node.
    registered: Vec<(Node, u32)>,
    installed: Vec<(Node, u32)>,
    guarded: FxHashMap<u32, u32>,
    words: [Str; 5],
    /// Whether to find the uses with a test, and not those without.
    with_test: bool,
    found: Vec<(Node, u32)>,
    disjoint: &'a mut FxHashMap<Color, bool>,
}

fn can_have_guards(t: crate::token::Token) -> bool {
    matches!(t, AND | OR | COALESCE | HOOK | IF | BLOCK | SCRIPT | OPTCHAIN_CALL | OPTCHAIN_GETELEM | OPTCHAIN_GETPROP)
}

impl Finder<'_> {
    fn link(&mut self, outer: u32, conditional: Node, safe: bool) -> u32 {
        let has_outer = outer != NONE && !self.contexts[outer as usize].conditional.is_null();
        self.push(Context { conditional, safe, outer: if has_outer { outer } else { NONE } })
    }
    fn push(&mut self, c: Context) -> u32 {
        self.contexts.push(c);
        self.contexts.len() as u32 - 1
    }
    fn propagate(&mut self, c: u32, safe: bool) -> u32 {
        let old = self.contexts[c as usize];
        if old.safe == safe { c } else { self.push(Context { safe, ..old }) }
    }

    fn descend(&mut self, c: u32, parent: Node, child: Node) -> u32 {
        let a = &self.p.ast;
        let first = a.first(parent) == child;
        match a.token(parent) {
            CAST => c,
            COMMA if a.next(child).is_null() => c,
            COMMA => self.propagate(c, true),
            AND | HOOK if first => self.link(c, parent, true),
            OR | COALESCE if first => self.link(c, parent, false),
            AND | HOOK | OR | COALESCE => c,
            IF if first => self.link(c, parent, true),
            IF | ROOT => 0,
            INSTANCEOF | ASSIGN => self.propagate(c, first),
            TYPEOF | NOT | EQ | NE | SHEQ | SHNE => self.propagate(c, true),
            CALL => {
                let safe = !first && self.is_test(parent);
                self.propagate(c, safe)
            }
            OPTCHAIN_CALL | OPTCHAIN_GETELEM | OPTCHAIN_GETPROP if first => {
                let starts = a.has(parent, flag::START_OF_OPT_CHAIN);
                self.link(c, parent, starts)
            }
            _ if a.is_statement(parent) => 0,
            _ => self.propagate(c, false),
        }
    }

    /// String(x), Boolean(x), goog.isArrayLike(x) and goog.isObject(x).
    fn is_test(&self, call: Node) -> bool {
        let a = &self.p.ast;
        let [string, boolean, goog, is_array_like, is_object] = self.words;
        let f = a.first(call);
        match a.token(f) {
            NAME => [string, boolean].contains(&a.string(f)),
            GETPROP => a.is_name_of(a.first(f), goog) && [is_array_like, is_object].contains(&a.string(f)),
            _ => false,
        }
    }

    fn walk(&mut self, n: Node, context: u32) {
        let mut c = self.p.ast.first(n);
        while !c.is_null() {
            let of = self.descend(context, n, c);
            if can_have_guards(self.p.ast.token(n)) {
                let mut i = 0;
                while i < self.registered.len() {
                    if self.registered[i].0 == n {
                        let r = self.registered.remove(i);
                        *self.guarded.entry(r.1).or_default() += 1;
                        self.installed.push(r);
                    } else {
                        i += 1;
                    }
                }
            }
            self.walk(c, of);
            c = self.p.ast.next(c);
        }
        let a = &self.p.ast;
        if can_have_guards(a.token(n)) && !self.installed.is_empty() {
            let guarded = &mut self.guarded;
            // All guards of the thing end here, like in Java.
            self.installed.retain(|x| {
                if x.0 == n {
                    guarded.remove(&x.1);
                }
                x.0 != n
            });
        }
        if matches!(a.token(n), RETURN | THROW) && !self.installed.is_empty() {
            self.promote(a.parent(n));
        }
        self.visit(n, context);
    }

    /// if (!Map) return; guards the rest of the block.
    fn promote(&mut self, mut parent: Node) {
        let a = &self.p.ast;
        if a.token(parent) == BLOCK {
            parent = a.parent(parent);
        }
        let outer = a.parent(parent);
        if a.token(parent) == IF && matches!(a.token(outer), BLOCK | SCRIPT) {
            for i in 0..self.installed.len() {
                if self.installed[i].0 == parent {
                    self.register(outer, self.installed[i].1);
                }
            }
        }
    }
    fn register(&mut self, n: Node, resource: u32) {
        if !self.registered.contains(&(n, resource)) {
            self.registered.push((n, resource));
        }
    }

    /// `resource`: a static polyfill, or all methods of a name.
    fn is_guarded(&mut self, resource: u32, context: u32) -> bool {
        if self.guarded.contains_key(&resource) {
            return true;
        }
        if !self.contexts[context as usize].safe {
            return false;
        }
        let mut c = context;
        while c != NONE && !self.contexts[c as usize].conditional.is_null() {
            self.register(self.contexts[c as usize].conditional, resource);
            c = self.contexts[c as usize].outer;
        }
        true
    }

    fn visit(&mut self, n: Node, context: u32) {
        let a = &self.p.ast;
        let is_name = a.token(n) == NAME;
        if !is_name && !matches!(a.token(n), GETPROP | OPTCHAIN_GETPROP) {
            return;
        }
        if let Some((i, through_global)) = self.known.find_static(a, n)
            && (through_global || !self.hidden.contains(&n))
        {
            if self.is_guarded(i, context) == self.with_test {
                self.found.push((n, i));
            }
        } else if !is_name && let Some(methods) = self.known.methods.get(&a.string(n)) {
            // The words come after the polyfills.
            if self.is_guarded(self.known.all.len() as u32 + a.string(n).0, context) == self.with_test {
                for &i in methods {
                    let x = &self.known.all[i as usize];
                    if !x.of_iterator || !self.is_no_iterator(self.p.color(a.first(n))) {
                        self.found.push((n, i));
                    }
                }
            }
        }
    }

    fn is_no_iterator(&mut self, c: Color) -> bool {
        if c == Color::NULL {
            return false;
        }
        if let Some(&known) = self.disjoint.get(&c) {
            return known;
        }
        let r = is_disjoint_from_iterator(self.p, c);
        self.disjoint.insert(c, r);
        r
    }
}

fn is_disjoint_from_iterator(p: &Program, c: Color) -> bool {
    use standard::*;
    let colors = &p.colors;
    let iterator = colors.native(ITERATOR);
    if c == iterator || colors.id(c) == GENERATOR {
        return false;
    }
    if colors.is_union(c) {
        return colors.members(c).all(|m| is_disjoint_from_iterator(p, m));
    }
    if c.is_primitive() {
        return true;
    }
    let is_collection = [
        ARRAY,
        ARRAY_PROTOTYPE,
        READONLY_ARRAY,
        READONLY_ARRAY_PROTOTYPE,
        I_TEMPLATE_ARRAY,
        I_TEMPLATE_ARRAY_PROTOTYPE,
        MAP,
        MAP_PROTOTYPE,
        READONLY_MAP,
        READONLY_MAP_PROTOTYPE,
        SET,
        SET_PROTOTYPE,
        READONLY_SET,
        READONLY_SET_PROTOTYPE,
    ]
    .contains(&colors.id(c));
    if colors.is_invalidating(c) && !is_collection {
        return false;
    }
    !is_below(p, c, iterator) && !is_below(p, iterator, c)
}

/// Whether `to` is one of the supertypes of `from`, or `from` itself.
fn is_below(p: &Program, from: Color, to: Color) -> bool {
    let mut seen = FxHashSet::default();
    let mut stack = vec![from];
    while let Some(c) = stack.pop() {
        if c == to {
            return true;
        }
        if seen.insert(c) {
            for s in p.colors.supertypes(c) {
                if p.colors.is_union(s) { stack.extend(p.colors.members(s)) } else { stack.push(s) }
            }
        }
    }
    false
}

/// RewritePolyfills: the libraries with the polyfills that the program uses.
pub fn inject_polyfills(p: &mut Program) {
    let known = Polyfills::new(&mut p.ast);
    let words = FINDER_WORDS.map(|s| p.ast.names.add(s.as_bytes()));

    // The scripts that have one of the names at all, and names a declaration could hide.
    let a = &p.ast;
    let mut is_word = vec![0u8; a.names.len()];
    known.methods.keys().for_each(|s| is_word[s.0 as usize] |= 1);
    known.suffixes.iter().for_each(|s| is_word[s.0 as usize] |= 3);
    let mut scripts = FxHashSet::default();
    let mut statics = FxHashSet::default();
    let mut roots = FxHashSet::default();
    for n in (1..a.len() as u32).map(Node) {
        let is_name = match a.token(n) {
            NAME => true,
            GETPROP | OPTCHAIN_GETPROP => false,
            _ => continue,
        };
        let w = is_word[a.string(n).0 as usize];
        if w == 0 || is_name && w & 2 == 0 || !p.is_in_js(n) {
            continue;
        }
        let found = known.find_static(a, n);
        if is_name && found.is_none() || !is_name && found.is_none() && w & 1 == 0 {
            continue;
        }
        let mut s = n;
        while a.token(s) != SCRIPT {
            s = a.parent(s);
        }
        scripts.insert(s);
        if let Some((_, false)) = found {
            let mut root = n;
            while a.token(root) != NAME {
                root = a.first(root);
            }
            statics.insert(n);
            roots.insert(a.string(root));
        }
    }
    let is_declared = (1..a.len() as u32).map(Node).any(|n| {
        a.token(n) == NAME && roots.contains(&a.string(n)) && {
            let t = a.token(a.parent(n));
            (a.is_lhs_by_destructuring(n) || matches!(t, VAR | LET | CONST | FUNCTION | CLASS | PARAM_LIST | CATCH))
                && p.is_in_js(n)
        }
    });
    let mut hidden = Hidden { statics, found: FxHashSet::default() };
    if is_declared || p.ast.children(p.js).any(|s| p.ast.token(p.ast.first(s)) == MODULE_BODY) {
        Walk::new(&mut p.ast).run(p.js, &mut hidden);
    }

    let scripts: Vec<Node> = p.ast.children(p.js).filter(|s| scripts.contains(s)).collect();
    for (_, i) in find(p, &known, &hidden.found, words, &scripts, false) {
        let l = known.all[i as usize].library;
        if !l.is_empty() {
            p.inject(l);
        }
    }
}

fn find(
    p: &Program,
    known: &Polyfills,
    hidden: &FxHashSet<Node>,
    words: [Str; 5],
    scripts: &[Node],
    with_test: bool,
) -> Vec<(Node, u32)> {
    let mut disjoint = FxHashMap::default();
    let mut f = Finder {
        p,
        known,
        hidden,
        contexts: vec![],
        registered: vec![],
        installed: vec![],
        guarded: FxHashMap::default(),
        words,
        with_test,
        found: vec![],
        disjoint: &mut disjoint,
    };
    for &s in scripts {
        f.contexts = vec![OUTSIDE];
        f.registered.clear();
        f.installed.clear();
        f.guarded.clear();
        f.walk(s, 0);
    }
    f.found
}

/// The uses of polyfills with one of the names, the last word of each, that come after a test
/// whether the thing exists.
pub fn guarded_uses(p: &mut Program, names: &FxHashSet<Str>) -> FxHashSet<Node> {
    if names.is_empty() {
        return FxHashSet::default();
    }
    let mut known = Polyfills::new(&mut p.ast);
    known.methods.retain(|s, _| names.contains(s));
    known.suffixes.retain(|s| names.contains(s));
    let words = FINDER_WORDS.map(|s| p.ast.names.add(s.as_bytes()));
    let a = &p.ast;
    let mut last = Node::NULL;
    let mut scripts = vec![];
    let mut is_one = vec![false; a.names.len()];
    names.iter().for_each(|s| is_one[s.0 as usize] = true);
    for n in (1..a.len() as u32).map(Node) {
        if matches!(a.token(n), NAME | GETPROP) && is_one[a.string(n).0 as usize] && p.is_in_js(n) {
            let mut s = n;
            while a.token(s) != SCRIPT {
                s = a.parent(s);
            }
            if s != last {
                scripts.push(s);
                last = s;
            }
        }
    }
    scripts.sort_unstable_by_key(|s| s.0);
    scripts.dedup();
    find(p, &known, &FxHashSet::default(), words, &scripts, true).into_iter().map(|x| x.0).collect()
}

impl Program {
    pub fn is_no_iterator(&self, c: Color) -> bool {
        c != Color::NULL && is_disjoint_from_iterator(self, c)
    }
}

/// The names of polyfills where the program has something else of the name.
struct Hidden {
    statics: FxHashSet<Node>,
    found: FxHashSet<Node>,
}
impl Visitor for Hidden {
    fn visit(&mut self, w: &mut Walk, n: Node) {
        if matches!(w.ast.token(n), NAME | GETPROP | OPTCHAIN_GETPROP) && self.statics.contains(&n) {
            let mut root = n;
            while w.ast.token(root) != NAME {
                root = w.ast.first(root);
            }
            if !matches!(w.var(w.ast.string(root)), Found::Nothing) {
                self.found.insert(n);
            }
        }
    }
}
