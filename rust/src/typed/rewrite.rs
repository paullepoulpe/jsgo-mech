//! ClosureRewriteModule: files with goog.module become scripts whose names are global.
//!
//! Java goes through every script four times. Here one look at the calls and at the type names in
//! comments finds what there is to do in scripts that are no modules, and only the modules are
//! walked through, twice: `Recorder` finds what they import and export, `Updater` renames. The
//! types of new nodes are filled in at the end.
//! Not in it: goog.requireDynamic, weak files, the original names of renamed nodes.
use super::Typed;
use crate::checks::Warning;
use crate::jsdoc::{Doc, prop};
use crate::names::{Names, Str};
use crate::node::{Ast, NOWHERE, Node, flag};
use crate::token::Token::*;
use crate::types::{Native, Type};
use crate::walk::{Found, VarKind, Visitor, Walk};
use rustc_hash::{FxHashMap, FxHashSet};

macro_rules! words {
    ($($n:ident $s:literal)*) => {
        #[derive(Clone, Copy)]
        struct Words { $($n: Str),* }
        impl Words {
            fn new(names: &mut Names) -> Words { Words { $($n: names.add($s.as_bytes())),* } }
        }
    };
}
words! {
    goog "goog" module "module" get "get" legacy "declareLegacyNamespace" sealing "preventModuleExportSealing"
    provide "provide" require "require" require_type "requireType" forward "forwardDeclare" load "loadModule"
    get_msg "getMsg" exports "exports"
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Call {
    Module,
    Legacy,
    Sealing,
    Get,
    Provide,
    Require,
    RequireType,
    Forward,
    Load,
}

fn call_of(a: &Ast, k: &Words, n: Node) -> Option<Call> {
    let f = a.first(n);
    if a.token(f) != GETPROP {
        return None;
    }
    let (s, of) = (a.string(f), a.first(f));
    if a.token(of) == NAME {
        if a.string(of) != k.goog {
            return None;
        }
        return [
            (k.module, Call::Module),
            (k.provide, Call::Provide),
            (k.require, Call::Require),
            (k.require_type, Call::RequireType),
            (k.forward, Call::Forward),
            (k.load, Call::Load),
        ]
        .iter()
        .find_map(|x| (x.0 == s).then_some(x.1));
    }
    if !a.is_qualified_as(of, &[k.module, k.goog]) {
        return None;
    }
    [(k.legacy, Call::Legacy), (k.sealing, Call::Sealing), (k.get, Call::Get)]
        .iter()
        .find_map(|x| (x.0 == s).then_some(x.1))
}

/// A name at the top of a module.
#[derive(Clone, Copy, Default)]
struct Top {
    declared: bool,
    /// What takes its place, and the module if it is the one itself.
    inline: Option<(Str, Option<Str>)>,
}

/// ScriptDescription of a module.
struct Module {
    id: Str,
    /// module$contents$a$b_
    prefix: Str,
    /// module$exports$a$b
    binary: Str,
    legacy: bool,
    will_create: bool,
    has_created: bool,
    default: Option<Node>,
    default_is_inlined: bool,
    /// The names that get their place in the exports, with their own name and the one there.
    inlined: Vec<(Node, Str, Option<Str>)>,
}

impl Module {
    fn exported(&self) -> Str {
        if self.legacy { self.id } else { self.binary }
    }
}

/// Where the type of a new node comes from.
#[derive(Clone, Copy)]
enum TypeFrom {
    Node(Node),
    Native(Native),
    /// `{}`.
    Object,
    /// a.b.c in the global scope; the node itself has the type of another one.
    Name(Option<Node>),
}

#[derive(Default)]
struct State {
    modules: Vec<Module>,
    /// The module with this body.
    by_root: FxHashMap<Node, u32>,
    by_id: FxHashMap<Str, u32>,
    names: FxHashMap<(u32, Str), Top>,
    exported: FxHashSet<(u32, Str)>,
    provided: FxHashSet<Str>,
    legacy: FxHashSet<Str>,
    unknown: Vec<(Node, Str)>,
    gets: Vec<Node>,
    synthetic: Vec<(Str, Node)>,
    /// What a type name in a comment outside of modules becomes.
    renamed: FxHashMap<Str, Option<Str>>,
    types: Vec<(Node, TypeFrom)>,
    globals: Vec<(Str, Node)>,
    out: Vec<Warning>,
}

impl State {
    fn warn(&mut self, code: &'static str, node: Node, text: impl Into<String>) {
        self.out.push(Warning { pass: 0, code, node, text: text.into() });
    }
    fn is_plain_module(&self, id: Str) -> bool {
        self.by_id.get(&id).is_some_and(|&m| !self.modules[m as usize].legacy)
    }
    /// getExportedNamespaceOrScript.
    fn namespace(&self, id: Str) -> Option<Str> {
        if self.provided.contains(&id) {
            return Some(id);
        }
        self.by_id.get(&id).map(|&m| self.modules[m as usize].exported())
    }
    fn add_legacy(&mut self, a: &mut Ast, mut s: Str) {
        self.legacy.insert(s);
        while let Some(p) = a.names.parts(s) {
            s = p.owner;
            self.legacy.insert(s);
        }
    }
    /// rewriteIfClosureNamespaceRef: what the name of a type becomes, if it changes.
    fn rename_type(&mut self, a: &mut Ast, name: Str) -> Option<Str> {
        if let Some(&r) = self.renamed.get(&name) {
            return r;
        }
        let mut s = name;
        let r = loop {
            if let Some(&m) = self.by_id.get(&s)
                && !self.modules[m as usize].legacy
            {
                let rest = a.names.get(name)[a.names.get(s).len()..].to_vec();
                let new = [a.names.get(self.modules[m as usize].binary), &rest].concat();
                break Some(a.names.add(&new));
            }
            if self.legacy.contains(&s) {
                break None;
            }
            match a.names.parts(s) {
                Some(p) => s = p.owner,
                None => break None,
            }
        };
        self.renamed.insert(name, r);
        r
    }

    /// recordGoogRequire without what is the same for all.
    fn required(&mut self, id: Str, call: Node) {
        if !self.by_id.contains_key(&id) && !self.provided.contains(&id) {
            self.unknown.push((call, id));
        }
    }
    /// A new qualified name with the types of the global scope.
    fn name(&mut self, a: &mut Ast, name: Str, at: Node, ty: Option<Node>) -> Node {
        let n = a.make_qualified_name(name);
        a.set_place_of_tree(n, a.place(at));
        self.types.push((n, TypeFrom::Name(ty)));
        n
    }
}

/// The type names in a comment.
fn each_type_name(a: &mut Ast, d: Doc, mut f: impl FnMut(&mut Ast, Node)) {
    fn below(a: &mut Ast, n: Node, f: &mut impl FnMut(&mut Ast, Node)) {
        if a.token(n) == STRINGLIT {
            f(a, n);
        }
        let mut c = a.first(n);
        while !c.is_null() {
            below(a, c, f);
            c = a.next(c);
        }
    }
    let roots: Vec<Node> = a.docs.type_roots(d).collect();
    for r in roots {
        below(a, r, &mut f);
    }
}

fn missing_places(a: &mut Ast, n: Node, place: [u32; 2]) {
    if a.place(n)[0] == NOWHERE {
        a.set_place(n, place);
    }
    let mut c = a.first(n);
    while !c.is_null() {
        missing_places(a, c, place);
        c = a.next(c);
    }
}

fn mark_const(a: &mut Ast, from: Node, to: Node) {
    let d = a.docs.with_const(a.doc(from));
    a.set_doc(to, d);
}

/// isGoogModuleExportsRef.
fn is_exports(w: &Walk, k: &Words, n: Node) -> bool {
    w.ast.is_name_of(n, k.exports)
        && matches!(w.var(k.exports), Found::Var(v) if w.vars[v as usize].kind == VarKind::Exports)
}
fn is_target(a: &Ast, n: Node) -> bool {
    let p = a.parent(n);
    a.token(p) == ASSIGN && a.first(p) == n
}
fn is_export_property(w: &Walk, k: &Words, n: Node) -> bool {
    let p = w.ast.parent(n);
    matches!(w.ast.token(p), ASSIGN | EXPR_RESULT) && w.ast.first(p) == n && is_exports(w, k, w.ast.first(n))
}
/// Whether the current scope is in no function of the module (isTopLevel with EXEC_CONTEXT).
fn is_top(w: &Walk, module: Node) -> bool {
    let mut s = w.scope;
    loop {
        let r = w.scopes[s as usize].root;
        if s == 0 || r == module {
            return true;
        }
        if !w.ast.creates_block_scope(r) || w.ast.is_function_block(r) || w.ast.is_static_block(r) {
            return false;
        }
        s = w.scopes[s as usize].parent;
    }
}

/// `exports = {a, b}` becomes `exports.a = a; exports.b = b;`.
fn split_exports(a: &mut Ast, s: &mut State, statement: Node) {
    let assign = a.first(statement);
    let (exports, value) = (a.first(assign), a.last(assign));
    let mut after = statement;
    let mut key = a.first(value);
    while !key.is_null() {
        let (next, place) = (a.next(key), a.place(key));
        let rhs = a.first(key);
        a.detach(rhs);
        let of = a.make_string(NAME, a.string(exports));
        let lhs = a.make_string(GETPROP, a.string(key));
        let (set, new) = (a.make(ASSIGN), a.make(EXPR_RESULT));
        a.add_back(lhs, of);
        for (n, from) in [(of, exports), (lhs, rhs), (set, rhs)] {
            s.types.push((n, TypeFrom::Node(from)));
        }
        for n in [of, lhs, set, new] {
            a.set_place(n, place);
        }
        a.add_back(set, lhs);
        a.add_back(set, rhs);
        if let Some(d) = a.doc(key) {
            a.set_doc(set, d);
        }
        a.add_back(new, set);
        a.insert_after(new, after);
        after = new;
        key = next;
    }
    a.detach(statement);
}

fn is_named_exports(a: &Ast, n: Node) -> bool {
    a.token(n) == OBJECTLIT
        && !a.first(n).is_null()
        && a.children(n).all(|k| {
            a.token(k) == STRING_KEY && !a.has(k, flag::QUOTED) && a.token(a.first(k)) == NAME
        })
}

struct Recorder<'a> {
    s: &'a mut State,
    k: Words,
    module: u32,
    root: Node,
}

impl Recorder<'_> {
    fn m(&mut self) -> &mut Module {
        &mut self.s.modules[self.module as usize]
    }

    /// hasInlinableName of an export with this value: the declaration of the name.
    fn inlinable(&mut self, w: &Walk, value: Node) -> Option<Node> {
        let a = &*w.ast;
        if value.is_null() || !matches!(a.token(value), NAME | STRING_KEY) {
            return None;
        }
        let Found::Var(v) = w.var(a.string(value)) else { return None };
        let x = w.vars[v as usize];
        let p = a.parent(x.node);
        if x.kind != VarKind::Declared
            || self.m().inlined.iter().any(|i| i.0 == x.node)
            || !matches!(a.token(p), VAR | CONST | LET | FUNCTION | CLASS)
            || (a.token(p) == FUNCTION && a.is_declaration(p))
        {
            return None;
        }
        let first = if a.is_name_declaration(p) { a.first(p) } else { Node::NULL };
        let value = if first.is_null() { first } else { a.first(x.node) };
        if a.token(value) == CALL {
            let f = a.first(value);
            if a.token(f) == GETPROP
                && a.is_name_of(a.first(f), self.k.goog)
                && [self.k.require, self.k.forward, self.k.get_msg].contains(&a.string(f))
            {
                return None;
            }
        }
        Some(x.node)
    }
    fn inline(&mut self, a: &mut Ast, name: Node, property: Option<Str>) {
        let binary = if self.m().legacy { a.names.add(b"null") } else { self.m().binary };
        let new = property.map_or(binary, |p| a.names.join(binary, p));
        let local = a.string(name);
        self.m().inlined.push((name, local, property));
        self.s.names.entry((self.module, local)).or_default().inline = Some((new, None));
    }

    fn call(&mut self, w: &mut Walk, n: Node, call: Call) {
        let a = &mut *w.ast;
        let id = a.last(n);
        let is_string = a.token(id) == STRINGLIT;
        match call {
            // Those before the walk.
            Call::Module | Call::Load | Call::Sealing | Call::Legacy => {}
            Call::Provide => {
                if is_string {
                    self.s.warn("JSC_GOOG_MODULE_INVALID_PROVIDE_CALL", id, "goog.provide can not be called in goog.module.");
                }
            }
            Call::Require | Call::RequireType | Call::Forward => {
                if call == Call::Forward && a.token(a.parent(n)) == EXPR_RESULT || !is_string {
                    return;
                }
                // maybeSplitMultiVar.
                let name = a.parent(n);
                let statement = a.parent(name);
                if a.token(statement) == VAR && !a.has_one_child(statement) {
                    a.detach(name);
                    let new = a.make(VAR);
                    a.add_back(new, name);
                    a.insert_before(new, statement);
                }
                self.s.required(a.string(id), n);
            }
            Call::Get => {
                if !is_string || a.child_count(n) != 2 {
                    return;
                }
                let ns = a.string(id);
                if !self.s.by_id.contains_key(&ns) {
                    self.s.unknown.push((n, ns));
                }
                let assign = a.parent(n);
                let name = a.first(assign);
                let fills = a.token(assign) == ASSIGN
                    && a.token(name) == NAME
                    && a.token(a.parent(assign)) == EXPR_RESULT;
                // The alias of a goog.forwardDeclare gets its value.
                if fills && let Found::Var(v) = w.var(w.ast.string(name)) {
                    let a = &mut *w.ast;
                    let x = w.vars[v as usize].node;
                    let value = if a.is_name_declaration(a.parent(x)) { a.last(x) } else { Node::NULL };
                    if a.token(value) == CALL
                        && call_of(a, &self.k, value) == Some(Call::Forward)
                        && a.string(a.last(value)) == ns
                    {
                        a.detach(a.parent(assign));
                        return;
                    }
                }
                self.s.gets.push(n);
            }
        }
    }
}

impl Visitor for Recorder<'_> {
    fn should_traverse(&mut self, w: &mut Walk, n: Node) -> bool {
        let t = w.ast.token(n);
        if t == MODULE_BODY {
            (self.module, self.root) = (self.s.by_root.get(&n).copied().unwrap_or(u32::MAX), n);
            return self.module != u32::MAX;
        }
        if self.module == u32::MAX || w.scope == 0 {
            return true;
        }
        match t {
            CALL => {
                if let Some(c) = call_of(w.ast, &self.k, n) {
                    self.call(w, n, c);
                }
            }
            CLASS | FUNCTION if w.ast.parent(n) == self.root => {
                let name = w.ast.first(n);
                if w.ast.token(name) == NAME && w.ast.string(name) != Names::EMPTY {
                    self.s.names.entry((self.module, w.ast.string(name))).or_default().declared = true;
                }
            }
            CONST | LET | VAR => {
                let is_top = if t == VAR { is_top(w, self.root) } else { w.ast.parent(n) == self.root };
                if is_top {
                    let mut names = vec![];
                    w.ast.lhs_names(n, &mut names);
                    for x in names {
                        self.s.names.entry((self.module, w.ast.string(x))).or_default().declared = true;
                    }
                }
            }
            GETPROP if is_export_property(w, &self.k, n) && w.root() == self.root => {
                let property = w.ast.string(n);
                self.s.exported.insert((self.module, property));
                let m = self.m();
                if !m.legacy
                    && m.default.is_none()
                    && let Some(name) = self.inlinable(w, w.ast.next(n))
                {
                    self.inline(w.ast, name, Some(property));
                    w.ast.detach(w.ast.parent(w.ast.parent(n)));
                }
            }
            NAME if is_target(w.ast, n) && is_exports(w, &self.k, n) => {
                let value = w.ast.next(n);
                if let Some(old) = self.m().default {
                    // Only the last one counts.
                    if matches!(w.ast.token(old), NAME | STRING_KEY)
                        && let Some(t) = self.s.names.get_mut(&(self.module, w.ast.string(old)))
                    {
                        t.inline = None;
                    }
                    self.m().default_is_inlined = false;
                }
                self.m().will_create = true;
                self.m().default = Some(value);
                if !self.m().legacy
                    && let Some(name) = self.inlinable(w, value)
                {
                    self.m().default_is_inlined = true;
                    self.inline(w.ast, name, None);
                }
            }
            _ => {}
        }
        true
    }
    fn visit(&mut self, _: &mut Walk, n: Node) {
        if n == self.root {
            self.module = u32::MAX;
        }
    }
}

struct Updater<'a> {
    s: &'a mut State,
    k: Words,
    module: u32,
    root: Node,
}

impl Updater<'_> {
    fn m(&mut self) -> &mut Module {
        &mut self.s.modules[self.module as usize]
    }

    /// exportTheEmptyBinaryNamespaceAt.
    fn create_exports(&mut self, a: &mut Ast, at: Node, after: bool) {
        if self.m().legacy {
            return;
        }
        self.m().has_created = true;
        let binary = self.m().binary;
        let (var, name, value) = (a.make(VAR), a.make_string(NAME, binary), a.make(OBJECTLIT));
        a.add_back(name, value);
        a.add_back(var, name);
        a.set(var, flag::IS_NAMESPACE, true);
        a.set_place_of_tree(var, a.place(at));
        mark_const(a, var, var);
        self.s.types.push((name, TypeFrom::Node(self.root)));
        self.s.types.push((value, TypeFrom::Object));
        self.s.globals.push((binary, name));
        if after {
            a.insert_after(var, at);
        } else {
            a.insert_before(var, at);
        }
    }

    fn require(&mut self, w: &mut Walk, n: Node) {
        let top = is_top(w, self.root);
        let a = &mut *w.ast;
        let id = a.last(n);
        if a.token(id) != STRINGLIT || a.parent(n).is_null() {
            return;
        }
        let id = a.string(id);
        let statement = a.enclosing_statement(n);
        let is_plain = self.s.is_plain_module(id);
        let destructures = a.token(a.first(statement)) == DESTRUCTURING_LHS;
        let lhs = a.parent(n);
        if a.is_name_declaration(a.parent(lhs))
            && top
            && let Some(namespace) = self.s.namespace(id)
        {
            if a.token(lhs) == NAME {
                let alias = a.string(a.first(statement));
                self.s.names.entry((self.module, alias)).or_default().inline = Some((namespace, Some(id)));
            } else {
                self.check_destructuring(a, a.parent(lhs), a.first(lhs), id);
                let mut spec = a.first(a.first(lhs));
                while !spec.is_null() {
                    let alias = a.first(spec);
                    let new = a.names.join(namespace, a.string(spec));
                    let name = a.string(alias);
                    self.s.names.entry((self.module, name)).or_default().inline = Some((new, None));
                    let own = self.contents(a, name);
                    a.set_string(alias, own);
                    spec = a.next(spec);
                }
            }
        }
        if destructures || is_plain {
            a.detach(statement);
        } else {
            a.detach(n);
            let new = a.make(EXPR_RESULT);
            a.set_place(new, a.place(statement));
            a.add_back(new, n);
            a.replace(statement, new);
        }
    }
    fn check_destructuring(&mut self, a: &Ast, at: Node, pattern: Node, id: Str) {
        let Some(&m) = self.s.by_id.get(&id) else { return };
        if self.s.modules[m as usize].default.is_some() {
            let text = "Destructuring import only allowed for importing module with named exports.\n\
                        See https://github.com/google/closure-compiler/wiki/goog.module-style";
            return self.s.warn("JSC_ILLEGAL_DESTRUCTURING_DEFAULT_EXPORT", at, text);
        }
        for key in a.children(pattern) {
            if !self.s.exported.contains(&(m, a.string(key))) {
                let (name, of) = (a.names.text(a.string(key)), a.names.text(id));
                let text = format!("Destructuring import reference to name \"{name}\" was not exported in module {of}");
                self.s.warn("JSC_ILLEGAL_DESTRUCTURING_NOT_EXPORTED", at, text);
            }
        }
    }
    fn contents(&mut self, a: &mut Ast, name: Str) -> Str {
        let s = [a.names.get(self.m().prefix), a.names.get(name)].concat();
        a.names.add(&s)
    }

    /// updateExportsPropertyAssignment.
    fn export_property(&mut self, a: &mut Ast, n: Node) {
        let p = a.parent(n);
        let exports = a.first(n);
        let namespace = self.m().exported();
        if a.names.parts(namespace).is_none() {
            a.set_string(exports, namespace);
        } else {
            let new = self.s.name(a, namespace, exports, Some(exports));
            a.replace(exports, new);
        }
        let documented = if a.token(p) == ASSIGN { p } else { n };
        mark_const(a, documented, documented);
        if !self.m().has_created {
            self.create_exports(a, a.enclosing_statement(p), false);
        }
    }

    /// maybeUpdateTopLevelName.
    fn top_name(&mut self, w: &mut Walk, n: Node) {
        let name = w.ast.string(n);
        let Some(&top) = self.s.names.get(&(self.module, name)) else { return };
        let Found::Var(v) = w.var(name) else { return };
        let v = w.vars[v as usize];
        if !top.declared || w.scopes[v.scope as usize].root != self.root {
            return;
        }
        let a = &mut *w.ast;
        if v.node == n && a.token(a.parent(n)) == STRING_KEY && a.token(a.grandparent(n)) == OBJECT_PATTERN {
            let value = a.last(a.parent(a.grandparent(n)));
            if a.token(value) == CALL
                && matches!(call_of(a, &self.k, value), Some(Call::Require | Call::RequireType))
            {
                return;
            }
        }
        let Some((new, module)) = top.inline.filter(|_| v.node != n) else {
            let new = self.contents(a, name);
            return a.set_string(n, new);
        };
        if new == self.m().binary && !self.m().legacy {
            self.m().has_created = true;
        }
        let Some(parts) = a.names.parts(new) else {
            a.set_string(n, new);
            let is_empty = module
                .and_then(|id| self.s.by_id.get(&id))
                .is_some_and(|&m| !self.s.modules[m as usize].will_create);
            let (p, up) = (a.parent(n), a.grandparent(n));
            if is_empty && a.token(p) == GETPROP && a.token(up) == CALL && a.first(up) == p {
                a.set(up, flag::FREE_CALL, true);
            }
            return;
        };
        self.s.replace_name(a, n, new, name);
        if let Found::Var(v) = w.var(parts.root) {
            let v = w.vars[v as usize];
            let root = w.scopes[v.scope as usize].root;
            if v.scope != 0 && w.ast.token(root) != MODULE_BODY {
                let text = format!(
                    "Inlining of reference to import \"{}\" shadows var \"{}\".",
                    w.ast.names.text(new),
                    w.ast.names.text(v.name)
                );
                self.s.warn("JSC_IMPORT_INLINING_SHADOWS_VAR", v.node, text);
            }
        }
    }

    /// maybeUpdateExportDeclaration and maybeUpdateExportNameRef.
    fn exports(&mut self, w: &mut Walk, n: Node) {
        if is_target(w.ast, n) {
            self.export_declaration(w, n);
        }
        let a = &mut *w.ast;
        let p = a.parent(n);
        if p.is_null() || a.token(p) == PARAM_LIST {
            return;
        }
        if self.m().legacy {
            let id = self.m().id;
            let new = self.s.name(a, id, n, Some(n));
            a.replace(n, new);
        } else {
            let binary = self.m().binary;
            a.set_string(n, binary);
        }
    }
    fn export_declaration(&mut self, w: &mut Walk, n: Node) {
        let a = &mut *w.ast;
        let assign = a.parent(n);
        let value = a.last(assign);
        if self.m().default != Some(value) {
            a.detach(value);
            return a.replace(assign, value);
        }
        let (legacy, binary) = (self.m().legacy, self.m().binary);
        if self.m().default_is_inlined {
            a.detach(a.parent(assign));
            let name = a.make_string(NAME, binary);
            self.s.types.push((name, TypeFrom::Node(n)));
            return self.s.globals.push((binary, name));
        }
        let documented = if legacy {
            let id = self.m().id;
            let new = self.s.name(a, id, n, Some(n));
            a.replace(n, new);
            assign
        } else {
            a.detach(value);
            let statement = a.parent(assign);
            let (var, name) = (a.make(VAR), a.make_string(NAME, binary));
            self.s.types.push((name, TypeFrom::Node(n)));
            self.s.globals.push((binary, name));
            a.add_back(name, value);
            a.add_back(var, name);
            missing_places(a, var, a.place(statement));
            a.set(var, flag::IS_NAMESPACE, true);
            a.replace(statement, var);
            self.m().has_created = true;
            var
        };
        mark_const(a, assign, documented);
        if a.token(value) != OBJECTLIT {
            return;
        }
        let mut key = a.first(value);
        while !key.is_null() {
            match w.ast.token(key) {
                COMPUTED_PROP => {
                    let text = "Computed properties are not yet supported in goog.module exports.";
                    self.s.warn("JSC_GOOG_MODULE_INVALID_EXPORT_COMPUTED_PROPERTY", key, text);
                }
                STRING_KEY => self.export_key(w, key),
                _ => {}
            }
            key = w.ast.next(key);
        }
    }
    /// maybeUpdateExportDeclToNode.
    fn export_key(&mut self, w: &mut Walk, key: Node) {
        let value = w.ast.first(key);
        if w.ast.token(value) == NAME
            && let Found::Var(v) = w.var(w.ast.string(value))
            && w.vars[v as usize].scope == w.scope
            && let Some(d) = w.ast.best_doc(w.vars[v as usize].node)
            && w.ast.docs.get(d, prop::TYPEDEF_TYPE).is_some()
        {
            return w.ast.set_doc(key, d);
        }
        mark_const(w.ast, key, key);
    }

    /// ReplaceJsDocRefs.
    fn rename_types(&mut self, w: &mut Walk, d: Doc) {
        let mut names = vec![];
        each_type_name(w.ast, d, |_, n| names.push(n));
        for n in names {
            let name = w.ast.string(n);
            let root = w.ast.names.parts(name).map_or(name, |p| p.root);
            if let Found::Var(v) = w.var(root) {
                let scope = w.vars[v as usize].scope;
                let r = w.scopes[scope as usize].root;
                if scope != 0 && w.ast.token(r) != MODULE_BODY && !is_top_at(w, scope) {
                    continue;
                }
            }
            let a = &mut *w.ast;
            let rest = a.names.get(name)[a.names.get(root).len()..].to_vec();
            let top = self.s.names.get(&(self.module, root)).copied().unwrap_or_default();
            let new = if let Some((new, _)) = top.inline {
                [a.names.get(new), &rest].concat()
            } else if top.declared {
                [a.names.get(self.m().prefix), a.names.get(name)].concat()
            } else if root == self.k.exports {
                let binary = self.m().binary;
                [if self.m().legacy { b"null" } else { a.names.get(binary) }, &rest].concat()
            } else {
                if let Some(new) = self.s.rename_type(a, name) {
                    a.set_string(n, new);
                }
                continue;
            };
            let new = a.names.add(&new);
            a.set_string(n, new);
        }
    }

    /// updateModuleBody.
    fn finish(&mut self, a: &mut Ast, body: Node) {
        a.set_token(body, BLOCK);
        let mut after = body;
        while !a.first(body).is_null() {
            let c = a.first(body);
            a.detach(c);
            a.insert_after(c, after);
            after = c;
        }
        a.detach(body);
        for (name, local, property) in std::mem::take(&mut self.m().inlined) {
            let binary = self.m().binary;
            match property {
                None => a.set_string(name, binary),
                Some(p) => {
                    let new = a.names.join(binary, p);
                    self.s.replace_name(a, name, new, local);
                }
            }
        }
    }
}

/// getClosestHoistScope().isGlobal().
fn is_top_at(w: &Walk, mut s: u32) -> bool {
    while s != 0 {
        let r = w.scopes[s as usize].root;
        if !w.ast.creates_block_scope(r) || w.ast.is_function_block(r) || w.ast.is_static_block(r) {
            return false;
        }
        s = w.scopes[s as usize].parent;
    }
    true
}

impl State {
    /// safeSetMaybeQualifiedString with a dot in the name: a declaration becomes an assignment.
    fn replace_name(&mut self, a: &mut Ast, n: Node, name: Str, local: Str) {
        let p = a.parent(n);
        let new = self.name(a, name, n, Some(n));
        let place = a.place(n);
        let own = [place[0], if place[0] == NOWHERE { place[1] } else { a.names.get(local).len() as u32 }];
        let assign = |s: &mut State, a: &mut Ast, value: Node, d: Option<Doc>| {
            let (statement, set) = (a.make(EXPR_RESULT), a.make(ASSIGN));
            a.set_place_of_tree(new, own);
            a.add_back(set, new);
            a.add_back(set, value);
            a.add_back(statement, set);
            if let Some(d) = d {
                a.set_doc(set, d);
            }
            s.types.push((set, TypeFrom::Node(n)));
            statement
        };
        match a.token(p) {
            FUNCTION | CLASS if a.is_statement(p) && a.first(p) == n => {
                let hole = a.make(EMPTY);
                a.replace(p, hole);
                let d = a.doc(p);
                let statement = assign(self, a, p, d);
                a.clear_doc(p);
                missing_places(a, statement, a.place(p));
                a.replace(hole, statement);
                let empty = if a.token(p) == FUNCTION { a.make_string(NAME, Names::EMPTY) } else { a.make(EMPTY) };
                a.set_place(empty, a.place(n));
                a.replace(n, empty);
            }
            VAR | LET | CONST => {
                let value = a.last(n);
                let d = a.doc(p).or(a.doc(n));
                let statement = if value.is_null() {
                    let statement = a.make(EXPR_RESULT);
                    if let Some(d) = d {
                        a.set_doc(new, d);
                    }
                    a.add_back(statement, new);
                    statement
                } else {
                    a.detach(value);
                    let d = if a.token(p) == CONST { Some(a.docs.with_const(d)) } else { d };
                    assign(self, a, value, d)
                };
                missing_places(a, statement, a.place(p));
                // replaceDeclarationChild.
                if a.has_one_child(p) {
                    return a.replace(p, statement);
                }
                let (is_first, mut next) = (a.first(p) == n, a.next(n));
                a.detach(n);
                if next.is_null() {
                    a.insert_after(statement, p);
                } else if is_first {
                    a.insert_before(statement, p);
                } else {
                    let rest = a.make(a.token(p));
                    a.set_place(rest, a.place(p));
                    while !next.is_null() {
                        let c = next;
                        next = a.next(c);
                        a.detach(c);
                        a.add_back(rest, c);
                    }
                    a.insert_after(statement, p);
                    a.insert_after(rest, statement);
                }
            }
            _ => a.replace(n, new),
        }
    }
}

impl Visitor for Updater<'_> {
    fn should_traverse(&mut self, w: &mut Walk, n: Node) -> bool {
        let t = w.ast.token(n);
        if t == MODULE_BODY {
            (self.module, self.root) = (self.s.by_root.get(&n).copied().unwrap_or(u32::MAX), n);
            return self.module != u32::MAX;
        }
        if self.module == u32::MAX || w.scope == 0 {
            return t == SCRIPT;
        }
        if t == CALL {
            match call_of(w.ast, &self.k, n) {
                Some(Call::Module) => {
                    let statement = w.ast.enclosing_statement(n);
                    if self.m().legacy {
                        let f = w.ast.first(n);
                        w.ast.set_string(f, self.k.provide);
                    }
                    if !self.m().will_create {
                        self.create_exports(w.ast, statement, true);
                    }
                    if !self.m().legacy {
                        w.ast.detach(statement);
                    }
                }
                Some(Call::Legacy | Call::Sealing) => {
                    let statement = w.ast.enclosing_statement(n);
                    w.ast.detach(statement);
                }
                Some(Call::Require | Call::RequireType) => self.require(w, n),
                Some(Call::Forward) if w.ast.token(w.ast.parent(n)) != EXPR_RESULT => self.require(w, n),
                _ => {}
            }
        } else if t == GETPROP && is_export_property(w, &self.k, n) {
            self.export_property(w.ast, n);
        }
        if let Some(d) = w.ast.doc(n) {
            self.rename_types(w, d);
        }
        true
    }
    fn visit(&mut self, w: &mut Walk, n: Node) {
        if self.module == u32::MAX {
            return;
        }
        if n == self.root {
            self.finish(w.ast, n);
            self.module = u32::MAX;
        } else if w.ast.token(n) == NAME {
            let is = is_exports(w, &self.k, n);
            self.top_name(w, n);
            if is && w.ast.string(n) == self.k.exports {
                self.exports(w, n);
            }
        }
    }
}

/// Asks the walk for the scope of names in comments.
struct Probe {
    docs: FxHashMap<Node, Doc>,
    hidden: FxHashSet<Node>,
}
impl Visitor for Probe {
    fn should_traverse(&mut self, w: &mut Walk, n: Node) -> bool {
        if let Some(&d) = self.docs.get(&n) {
            let mut names = vec![];
            each_type_name(w.ast, d, |_, n| names.push(n));
            for n in names {
                let name = w.ast.string(n);
                let root = w.ast.names.parts(name).map_or(name, |p| p.root);
                if let Found::Var(v) = w.var(root)
                    && !is_top_at(w, w.vars[v as usize].scope)
                {
                    self.hidden.insert(n);
                }
            }
        }
        true
    }
    fn visit(&mut self, _: &mut Walk, _: Node) {}
}

impl Typed {
    /// ClosureRewriteModule, after the types.
    pub fn rewrite_modules(&mut self) -> Vec<Warning> {
        let root = self.t.scope_root(self.global);
        let js = self.t.ast.last(root);
        let k = Words::new(&mut self.t.ast.names);
        let mut s = State::default();

        // The calls of the whole program, in the order of the program.
        let a = &mut self.t.ast;
        let mut calls: Vec<(u32, Node, Call)> = vec![];
        for n in (1..a.len() as u32).map(Node) {
            if a.token(n) == CALL
                && let Some(c) = call_of(a, &k, n)
                && a.is_in_program(n)
            {
                calls.push((a.place(n)[0], n, c));
            }
        }
        calls.sort_by_key(|c| c.0);
        let mut scripts: Vec<Node> = vec![];
        self.find_modules(&mut s, &k, js, &calls, &mut scripts);
        let a = &mut self.t.ast;
        if s.modules.is_empty() && s.gets.is_empty() && s.unknown.is_empty() {
            return s.out;
        }

        {
            let mut w = Walk::new(a);
            for &x in &scripts {
                w.run(x, &mut Recorder { s: &mut s, k, module: u32::MAX, root: Node::NULL });
            }
        }
        s.unknown.sort_by_key(|u| a.place(u.0)[0]);
        for (call, id) in std::mem::take(&mut s.unknown) {
            if s.by_id.contains_key(&id) || s.provided.contains(&id) || !a.is_in_program(call) {
                continue;
            }
            let statement = a.enclosing_statement(call);
            if a.is_name_declaration(statement) {
                a.detach(statement);
                let mut names = vec![];
                a.lhs_names(statement, &mut names);
                for n in names {
                    let name = a.string(n);
                    if !s.synthetic.iter().any(|x| x.0 == name) {
                        s.synthetic.push((name, n));
                    }
                }
            } else {
                let null = a.make(NULL);
                a.set_place(null, a.place(call));
                s.types.push((null, TypeFrom::Native(Native::Null)));
                a.replace(call, null);
            }
        }
        {
            let mut w = Walk::new(a);
            for &x in &scripts {
                w.run(x, &mut Updater { s: &mut s, k, module: u32::MAX, root: Node::NULL });
            }
        }
        // Outside of modules only a goog.require of a module and its name in a comment matter.
        for &(_, n, c) in &calls {
            let a = &mut self.t.ast;
            if matches!(c, Call::Require | Call::RequireType | Call::Forward)
                && a.token(a.last(n)) == STRINGLIT
                && s.is_plain_module(a.string(a.last(n)))
                && !(c == Call::Forward && a.token(a.parent(n)) == EXPR_RESULT)
                && a.is_in_program(n)
            {
                a.detach(a.enclosing_statement(n));
            }
        }
        if s.modules.iter().any(|m| !m.legacy) {
            self.rename_types_in_scripts(&mut s, &scripts);
        }
        self.finish_rewrite(s, js)
    }

    /// The modules with their names, and what other scripts provide.
    fn find_modules(&mut self, s: &mut State, k: &Words, js: Node, calls: &[(u32, Node, Call)], scripts: &mut Vec<Node>) {
        for &(_, n, c) in calls {
            let a = &mut self.t.ast;
            let statement = a.parent(n);
            let script = a.parent(statement);
            if c == Call::Load && a.token(statement) == EXPR_RESULT && a.token(script) == SCRIPT {
                // UnwrapGoogLoadModule.
                let f = a.last(n);
                if a.token(f) != FUNCTION {
                    continue;
                }
                a.set(script, flag::GOOG_MODULE, true);
                let body = a.last(f);
                let exports = a.first(a.second(f));
                a.detach(body);
                a.set_token(body, MODULE_BODY);
                let ty = self.t.node_type(exports);
                self.t.set_node_type(body, ty);
                let a = &mut self.t.ast;
                a.replace(statement, body);
                let end = a.last(body);
                if a.token(end) == RETURN {
                    a.detach(end);
                } else {
                    let text = "goog.loadModule function should end with 'return exports;'";
                    s.warn("JSC_LOAD_MODULE_FN_MISSING_RETURN", body, text.replace('\'', ""));
                }
            }
        }
        for &(_, n, c) in calls {
            let a = &mut self.t.ast;
            let id = a.last(n);
            let is_string = a.token(id) == STRINGLIT;
            let id = if is_string { a.string(id) } else { Str(0) };
            let mut body = n;
            while !body.is_null() && a.token(body) != MODULE_BODY {
                body = a.parent(body);
            }
            let script = a.parent(body);
            let in_module = !body.is_null() && a.has(script, flag::GOOG_MODULE) && a.parent(script) == js;
            match c {
                Call::Module if in_module && is_string => {
                    let flat: Vec<u8> = a.names.get(id).iter().map(|&b| if b == b'.' { b'$' } else { b }).collect();
                    let prefix = a.names.add(&[b"module$contents$", &flat[..], b"_"].concat());
                    let binary = a.names.add(&[b"module$exports$", &flat[..]].concat());
                    let i = s.modules.len() as u32;
                    s.modules.push(Module {
                        id,
                        prefix,
                        binary,
                        legacy: false,
                        will_create: false,
                        has_created: false,
                        default: None,
                        default_is_inlined: false,
                        inlined: vec![],
                    });
                    s.by_root.insert(body, i);
                    s.by_id.insert(id, i);
                    if scripts.last() != Some(&script) {
                        scripts.push(script);
                    }
                    // ScriptPreprocessor.
                    a.set(script, flag::USE_STRICT, true);
                    let mut c = a.first(body);
                    while !c.is_null() {
                        let next = a.next(c);
                        let e = a.first(c);
                        if a.token(c) == EXPR_RESULT
                            && a.token(e) == ASSIGN
                            && a.is_name_of(a.first(e), k.exports)
                            && is_named_exports(a, a.last(e))
                        {
                            split_exports(a, s, c);
                        }
                        c = next;
                    }
                }
                Call::Module if !in_module => {
                    let (void, zero) = (a.make(VOID), a.make_number(0.0));
                    a.add_back(void, zero);
                    a.set_place_of_tree(void, a.place(n));
                    a.replace(n, void);
                    s.types.push((void, TypeFrom::Native(Native::Void)));
                    s.types.push((zero, TypeFrom::Native(Native::Number)));
                }
                Call::Legacy if in_module => {
                    if let Some(&m) = s.by_root.get(&body) {
                        let id = s.modules[m as usize].id;
                        s.modules[m as usize].legacy = true;
                        s.add_legacy(a, id);
                    }
                }
                Call::Provide if is_string => {
                    s.provided.insert(id);
                    s.add_legacy(a, id);
                }
                Call::Get if !in_module && is_string && a.child_count(n) == 2 => {
                    s.required(id, n);
                    s.gets.push(n);
                }
                _ => {}
            }
        }
    }

    fn rename_types_in_scripts(&mut self, s: &mut State, modules: &[Node]) {
        let a = &mut self.t.ast;
        let mut found: Vec<(Node, Doc)> = vec![];
        for n in (1..a.len() as u32).map(Node) {
            let Some(d) = a.doc(n) else { continue };
            let mut hit = false;
            each_type_name(a, d, |a, x| hit |= s.rename_type(a, a.string(x)).is_some());
            if hit && a.is_in_program(n) {
                found.push((n, d));
            }
        }
        let mut by_script: FxHashMap<Node, FxHashMap<Node, Doc>> = FxHashMap::default();
        for (n, d) in found {
            let mut script = n;
            while a.token(script) != SCRIPT {
                script = a.parent(script);
            }
            if !modules.contains(&script) {
                by_script.entry(script).or_default().insert(n, d);
            }
        }
        let mut w = Walk::new(a);
        for (script, docs) in by_script {
            let mut p = Probe { docs, hidden: FxHashSet::default() };
            w.run(script, &mut p);
            for &d in p.docs.values() {
                each_type_name(w.ast, d, |a, x| {
                    if !p.hidden.contains(&x)
                        && let Some(new) = s.rename_type(a, a.string(x))
                    {
                        a.set_string(x, new);
                    }
                });
            }
        }
    }

    fn finish_rewrite(&mut self, mut s: State, js: Node) -> Vec<Warning> {
        // The types of what the scripts declare in the global scope come before their uses.
        let mut globals = std::mem::take(&mut s.globals).into_iter().peekable();
        let types = std::mem::take(&mut s.types);
        for &(n, from) in types.iter().filter(|t| !matches!(t.1, TypeFrom::Name(_))) {
            let ty = match from {
                TypeFrom::Node(x) => self.t.node_type(x),
                TypeFrom::Native(x) => self.t.native(x),
                TypeFrom::Object => self.t.make_anonymous(None),
                TypeFrom::Name(_) => unreachable!(),
            };
            self.t.set_node_type(n, ty);
        }
        while let Some((name, n)) = globals.next() {
            if self.t.own_var(self.global, name) != 0 {
                let text = format!("Internal compiler error: rewritten module global name {} is already in use.", self.t.ast.names.text(name));
                s.warn("JSC_ILLEGAL_MODULE_RENAMING_CONFLICT", self.t.ast.first(js), text);
                continue;
            }
            let ty = self.t.node_type(n);
            self.t.declare(self.global, name, n, ty, false);
        }
        for &(n, from) in &types {
            if let TypeFrom::Name(of) = from {
                self.type_global_name(n);
                if let Some(of) = of {
                    let ty = self.t.node_type(of);
                    self.t.set_node_type(n, ty);
                }
            }
        }
        for n in std::mem::take(&mut s.gets) {
            let a = &mut self.t.ast;
            let id = a.string(a.second(n));
            let Some(name) = s.namespace(id) else { continue };
            if a.parent(n).is_null() {
                continue;
            }
            let new = a.make_qualified_name(name);
            a.set_place_of_tree(new, a.place(n));
            a.replace(n, new);
            self.type_global_name(new);
            let body = s.by_id.get(&id).and_then(|m| s.by_root.iter().find(|r| r.1 == m)).map(|r| *r.0);
            let ty = body.map_or(Type::NULL, |b| self.t.node_type(b));
            self.t.set_node_type(new, ty);
        }
        // declareSyntheticExterns.
        let missing: Vec<_> = s
            .synthetic
            .iter()
            .filter(|x| !s.legacy.contains(&x.0) && self.t.own_var(self.global, x.0) == 0)
            .collect();
        if !missing.is_empty() {
            let externs = self.t.ast.first(self.t.scope_root(self.global));
            let script = self.t.ast.make(SCRIPT);
            self.t.ast.set_place(script, [NOWHERE, 0]);
            self.t.ast.insert_before(script, self.t.ast.first(externs));
            for &&(name, at) in &missing {
                let a = &mut self.t.ast;
                let (var, node) = (a.make(VAR), a.make_string(NAME, name));
                a.add_back(var, node);
                a.set_place_of_tree(var, a.place(at));
                a.add_back(script, var);
                let unknown = self.t.native(Native::Unknown);
                self.t.set_node_type(node, unknown);
            }
        }
        s.out
    }

    /// createQNameUsingJSTypeInfo for nodes that are there already.
    pub(super) fn type_global_name(&mut self, n: Node) {
        if self.t.ast.token(n) != GETPROP {
            let v = self.t.find(self.global, self.t.ast.string(n));
            let ty = if v == 0 { Type::NULL } else { self.t.var(v).ty };
            return self.t.set_node_type(n, ty);
        }
        let of = self.t.ast.first(n);
        self.type_global_name(of);
        let ty = self.property_of(of, self.t.ast.string(n));
        self.t.set_node_type(n, ty);
    }
    /// getJsTypeForProperty.
    pub(super) fn property_of(&mut self, of: Node, name: Str) -> Type {
        let unknown = self.t.native(Native::Unknown);
        let x = self.t.node_type(of);
        if x.is_null() {
            return unknown;
        }
        let mut ty = self.t.find_property_type(x, name.into());
        if ty.is_null() {
            let o = self.t.autobox(x);
            let o = self.t.to_object(o);
            ty = if o.is_null() { unknown } else { self.t.property_type(o, name.into()) };
        }
        if ty.is_null() { unknown } else { ty }
    }
}
