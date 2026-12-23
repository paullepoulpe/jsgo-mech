//! What goog.provide and goog.module say: GatherModuleMetadata, and collectProvidedNames of
//! ProcessClosureProvidesAndRequires. ES modules are not in it.
use crate::jsdoc::{bit, prop};
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::token::Token::*;
use crate::types::Warning;
use rustc_hash::FxHashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Provide,
    Module,
    Legacy,
}

/// ModuleMetadata of a namespace.
#[derive(Clone, Copy, Debug)]
pub struct Module {
    pub kind: Kind,
    /// The SCRIPT, or the CALL of goog.loadModule.
    pub root: Node,
}

/// The strings that have a meaning here.
#[derive(Clone, Copy)]
pub struct Words {
    pub goog: Str,
    pub provide: Str,
    pub module: Str,
    pub legacy: Str,
    pub load_module: Str,
    pub get: Str,
    pub exports: Str,
    require: [Str; 4],
}

impl Words {
    pub fn new(a: &mut Ast) -> Words {
        let mut s = |s: &str| a.names.add(s.as_bytes());
        Words {
            goog: s("goog"),
            provide: s("provide"),
            module: s("module"),
            legacy: s("declareLegacyNamespace"),
            load_module: s("loadModule"),
            get: s("get"),
            exports: s("exports"),
            require: [s("require"), s("requireType"), s("forwardDeclare"), s("requireDynamic")],
        }
    }
    /// Whether the statement n calls the function, given as [c, b, a] for a.b.c.
    fn calls(&self, a: &Ast, n: Node, backwards: &[Str]) -> bool {
        a.is_expr_call(n) && a.is_qualified_as(a.first(a.first(n)), backwards)
    }
    /// isBundledGoogModuleCall: goog.loadModule(function(exports) {…}) as a statement of a file.
    pub fn is_bundle(&self, a: &Ast, call: Node) -> bool {
        a.token(call) == CALL
            && a.child_count(call) == 2
            && a.is_qualified_as(a.first(call), &[self.load_module, self.goog])
            && a.token(a.parent(call)) == EXPR_RESULT
            && a.token(a.grandparent(call)) == SCRIPT
    }
    /// isBundledGoogModuleScopeRoot.
    pub fn is_bundle_body(&self, a: &Ast, n: Node) -> bool {
        if !a.is_function_block(n) || !self.calls(a, a.first(n), &[self.module, self.goog]) {
            return false;
        }
        let f = a.parent(n);
        let params = a.second(f);
        a.has_one_child(params)
            && a.is_name_of(a.first(params), self.exports)
            && self.is_bundle(a, a.parent(f))
    }
    /// The namespace of the goog.module whose scope has this root.
    pub fn module_of(&self, a: &Ast, n: Node) -> Option<Str> {
        let is = match a.token(n) {
            MODULE_BODY => a.has(a.parent(n), flag::GOOG_MODULE),
            BLOCK => self.is_bundle_body(a, n),
            _ => false,
        };
        is.then(|| a.string(a.second(a.first(a.first(n)))))
    }
    /// isGoogModuleDependencyCall. n can be null.
    pub fn is_import(&self, a: &Ast, n: Node) -> bool {
        if n.is_null() || a.token(n) != CALL || a.child_count(n) != 2 || a.token(a.second(n)) != STRINGLIT {
            return false;
        }
        let f = a.first(n);
        a.token(f) == GETPROP
            && ((self.require.contains(&a.string(f)) && a.is_name_of(a.first(f), self.goog))
                || a.is_qualified_as(f, &[self.get, self.module, self.goog]))
    }
}

/// The module or the provides of each namespace. A call in a function that has its own `goog`
/// counts, unlike in Java.
pub fn gather(a: &Ast, w: &Words) -> FxHashMap<Str, Module> {
    let mut all: FxHashMap<Str, Module> = FxHashMap::default();
    let mut legacy = vec![];
    for n in (1..a.len() as u32).map(Node) {
        if a.token(n) != CALL {
            continue;
        }
        let f = a.first(n);
        if a.token(f) != GETPROP {
            continue;
        }
        let name = a.string(f);
        let of_goog = a.is_name_of(a.first(f), w.goog);
        let kind = if of_goog && name == w.provide {
            Kind::Provide
        } else if of_goog && name == w.module {
            Kind::Module
        } else if name == w.legacy && a.is_qualified_as(f, &[w.legacy, w.module, w.goog]) {
            Kind::Legacy
        } else {
            continue;
        };
        let mut root = n;
        while !root.is_null() && a.token(root) != SCRIPT && !w.is_bundle(a, root) {
            root = a.parent(root);
        }
        if root.is_null() {
            continue; // not in the program any more
        }
        let arg = a.second(n);
        if kind == Kind::Legacy {
            legacy.push(root);
        } else if !arg.is_null() && a.token(arg) == STRINGLIT && a.next(arg).is_null() {
            all.insert(a.string(arg), Module { kind, root });
        }
    }
    if !legacy.is_empty() {
        for m in all.values_mut() {
            if m.kind == Kind::Module && legacy.contains(&m.root) {
                m.kind = Kind::Legacy;
            }
        }
    }
    all
}

/// ProvidedName.
#[derive(Clone, Copy)]
pub struct Provided {
    pub name: Str,
    /// The statement of the first goog.provide with the name or a longer one; null for `goog`.
    pub first: Node,
    pub explicit: bool,
    pub legacy: bool,
    /// @provideAlreadyProvided.
    pub initialized: bool,
    /// getCandidateDefinition.
    pub definition: Node,
}

struct Collector<'a> {
    a: &'a mut Ast,
    w: &'a Words,
    all: Vec<Provided>,
    by_name: FxHashMap<Str, u32>,
    warnings: &'a mut Vec<Warning>,
}

pub fn provided_names(a: &mut Ast, w: &Words, roots: [Node; 2], warnings: &mut Vec<Warning>) -> Vec<Provided> {
    let mut c = Collector { a, w, all: vec![], by_name: FxHashMap::default(), warnings };
    c.put(w.goog, Node::NULL, false);
    for r in roots {
        c.visit(r, true);
    }
    c.all
}

impl Collector<'_> {
    fn put(&mut self, name: Str, first: Node, explicit: bool) -> &mut Provided {
        let p = Provided { name, first, explicit, legacy: false, initialized: false, definition: Node::NULL };
        let next = self.all.len() as u32;
        let i = *self.by_name.entry(name).or_insert(next) as usize;
        if i == self.all.len() {
            self.all.push(p);
        } else {
            self.all[i] = p;
        }
        &mut self.all[i]
    }
    fn find(&mut self, name: Str) -> Option<&mut Provided> {
        self.by_name.get(&name).map(|&i| &mut self.all[i as usize])
    }
    /// registerAnyProvidedPrefixes.
    fn put_prefixes(&mut self, name: Str, node: Node) {
        let text = self.a.names.get(name).to_vec();
        for i in (0..text.len()).filter(|&i| text[i] == b'.') {
            let prefix = self.a.names.add(&text[..i]);
            if !self.by_name.contains_key(&prefix) {
                self.put(prefix, node, false);
            }
        }
    }
    /// Functions and the inside of modules have no definitions. `top`: in no block.
    fn visit(&mut self, n: Node, top: bool) {
        let t = self.a.token(n);
        if t == FUNCTION {
            let call = self.a.parent(n);
            let body = self.a.last(n);
            if self.a.token(call) == CALL && self.w.is_bundle_body(self.a, body) {
                self.module(body);
            }
            return;
        }
        if t == MODULE_BODY {
            if self.a.has(self.a.parent(n), flag::GOOG_MODULE) {
                self.module(n);
            }
            return;
        }
        if matches!(t, MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF) || self.a.is_static_block(n) {
            return;
        }
        let inner = top && !self.a.creates_block_scope(n);
        let mut c = self.a.first(n);
        while !c.is_null() {
            self.visit(c, inner);
            c = self.a.next(c);
        }
        match t {
            CALL => self.call(n),
            ASSIGN | NAME => self.definition(n, top),
            EXPR_RESULT => self.stub(n),
            _ => {}
        }
    }
    /// processLegacyModuleCall.
    fn module(&mut self, body: Node) {
        let a = &self.a;
        let statement = a.first(body);
        let next = a.next(statement);
        if next.is_null() || !self.w.calls(a, next, &[self.w.legacy, self.w.module, self.w.goog]) {
            return;
        }
        let name = a.string(a.second(a.first(statement)));
        self.put_prefixes(name, statement);
        self.put(name, statement, true).legacy = true;
    }
    /// processProvideCall.
    fn call(&mut self, n: Node) {
        let a = &self.a;
        let (f, arg, p) = (a.first(n), a.second(n), a.parent(n));
        if a.token(f) != GETPROP
            || a.string(f) != self.w.provide
            || !a.is_name_of(a.first(f), self.w.goog)
            || a.token(p) != EXPR_RESULT
            || arg.is_null()
            || a.token(arg) != STRINGLIT
            || !a.next(arg).is_null()
        {
            return;
        }
        let name = a.string(arg);
        let already = a.best_doc(n).is_some_and(|d| a.docs.has(d, bit::PROVIDE_ALREADY_PROVIDED));
        if let Some(x) = self.find(name) {
            x.explicit = true;
            return;
        }
        self.put_prefixes(name, p);
        self.put(name, p, true).initialized = already;
    }
    fn is_typedef(&self, statement: Node) -> bool {
        let a = &self.a;
        a.token(statement) == EXPR_RESULT
            && a.best_doc(statement).is_some_and(|d| a.docs.get(d, prop::TYPEDEF_TYPE).is_some())
    }
    /// handleStubDefinition.
    fn stub(&mut self, n: Node) {
        let e = self.a.first(n);
        if !self.a.is_qualified_name(e) {
            return;
        }
        let typedef = self.is_typedef(n);
        let mut p = n;
        while !matches!(self.a.token(p), SCRIPT | ROOT) {
            p = self.a.parent(p);
        }
        // The externs are the first of the two roots.
        let is_extern = !self.a.next(self.a.parent(p)).is_null();
        if !typedef && !is_extern {
            return;
        }
        let name = self.a.qualified_name(e);
        if let Some(x) = self.find(name) {
            if x.definition.is_null() {
                x.definition = n;
            }
        } else {
            return;
        }
        let Some(parts) = self.a.names.parts(name).filter(|_| typedef) else { return };
        let of = self.find(parts.owner).map_or(Node::NULL, |x| x.definition);
        if of.is_null() || self.is_typedef(of) {
            return;
        }
        let at = [self.a.place(of)[0], self.a.place(n)[0]];
        if self.a.file_of(at[0]).base == self.a.file_of(at[1]).base {
            let text = format!(
                "invalid @typedef goog.provide {}\nParent namespace {} is goog.provided and initialized in the same file",
                self.a.names.text(name),
                self.a.names.text(parts.owner)
            );
            self.warnings.push(Warning { at: at[1], code: "JSC_TYPEDEF_CHILD_OF_PROVIDE", text });
        }
    }
    /// handleCandidateProvideDefinition.
    fn definition(&mut self, n: Node, top: bool) {
        let p = self.a.parent(n);
        let name = match self.a.token(p) {
            LET | CONST if top => self.a.string(n),
            VAR => self.a.string(n),
            EXPR_RESULT if self.a.token(n) == ASSIGN => {
                let lhs = self.a.first(n);
                self.a.qualified_name(lhs)
            }
            _ => return,
        };
        let is_statement = self.a.token(p) == EXPR_RESULT;
        if name != Str(0)
            && let Some(x) = self.find(name)
            && (x.definition.is_null() || !is_statement)
        {
            x.definition = p;
        }
    }
}
