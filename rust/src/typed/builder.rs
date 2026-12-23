//! The scope builders of TypedScopeCreator: what the nodes of one scope declare.
use super::{Typed, WeakImport};
use crate::jsdoc::{Doc, bit, prop};
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::token::Token::*;
use crate::types::function_type::{Builder as FunctionTypeBuilder, Start, declares_function};
use crate::types::{Key, List, Native, Scope, Type};
use crate::util::{Target, Value};

macro_rules! names {
    ($($field:ident $text:literal)*) => {
        pub(super) struct Names { $($field: Str,)* pub(super) suppress: [Str; 3] }
        impl Names {
            pub fn new(a: &mut Ast) -> Names {
                Names {
                    $($field: a.names.add($text.as_bytes()),)*
                    // The groups that have JSC_DUP_VAR_DECLARATION.
                    suppress: ["duplicate", "checkTypes", "missingSourcesWarnings"]
                        .map(|s| a.names.add(s.as_bytes())),
                }
            }
        }
    };
}
names! {
    prototype "prototype" constructor "constructor" symbol "Symbol" window "Window"
    inherits "inherits" jscomp "$jscomp" jscomp_inherits "$jscomp$inherits"
    add_singleton_getter "addSingletonGetter" goog_add_singleton_getter "goog$addSingletonGetter"
    get_instance "getInstance" instance "instance_" super_class "superClass_"
    reflect "reflect" object "object" reflect_object "reflectObject"
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Normal,
    Function,
    Class,
}

/// AbstractScopeBuilder's fields.
struct Build {
    root: Node,
    scope: Scope,
    hoist: Scope,
    kind: Kind,
    /// The namespace, if this is the scope of a goog.module.
    module: Option<Str>,
    /// Object literals with @lends, and the statement after which they get their type.
    lends: Vec<(Node, Node)>,
    /// Declarations without a type, for the end.
    stubs: Vec<Node>,
}

/// RValueInfo.
#[derive(Clone, Copy)]
struct Source {
    ty: Type,
    name: Str,
}

const NOTHING: Source = Source { ty: Type::NULL, name: Str(0) };

/// What a pattern takes apart: the value of a declaration, or a target of an outer pattern.
enum Pattern<'a> {
    Value(Node),
    Part(&'a Pattern<'a>, Target),
}

impl Typed {
    /// The builder's build().
    pub(super) fn build(&mut self, root: Node, scope: Scope) {
        let kind = match self.t.ast.token(root) {
            FUNCTION => Kind::Function,
            CLASS | MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF => Kind::Class,
            _ => Kind::Normal,
        };
        let module = self.words.module_of(&self.t.ast, root);
        let hoist = self.t.hoist_scope(scope);
        let mut b = Build { root, scope, hoist, kind, module, lends: vec![], stubs: vec![] };
        if module.is_some() {
            self.start_module(&b);
        }
        self.walk_root(&mut b);
        for (n, _) in std::mem::take(&mut b.lends) {
            self.object_literal(&b, n);
        }
        for n in std::mem::take(&mut b.stubs) {
            self.stub(&b, n);
        }
        if let Some(name) = module {
            self.finish_module(&b, name);
        }
    }

    // --- the walk: NodeTraversal.traverseAtScope

    fn walk_root(&mut self, b: &mut Build) {
        let n = b.root;
        let t = self.t.ast.token(n);
        if t == FUNCTION {
            self.function_inputs(b);
        }
        let mut c = self.t.ast.first(n);
        let mut most = usize::MAX;
        match t {
            // The name of a declaration is outside, as is what a class extends.
            FUNCTION if self.t.ast.is_declaration(n) => c = self.t.ast.next(c),
            CLASS => {
                if !self.t.ast.is_declaration(n) {
                    self.walk(b, c);
                }
                c = self.t.ast.last(n);
            }
            COMPUTED_FIELD_DEF => c = self.t.ast.last(n),
            // As in Java, not the body of a loop with three clauses.
            FOR => most = 3,
            _ => {}
        }
        while !c.is_null() && most > 0 {
            self.walk(b, c);
            c = self.t.ast.next(c);
            most -= 1;
        }
        // For a class there is nothing left to do.
        if t != CLASS {
            self.after(b, n);
        }
    }

    /// n and what is in it, without the inside of other scopes.
    fn walk(&mut self, b: &mut Build, n: Node) {
        let t = self.t.ast.token(n);
        match t {
            FUNCTION => {
                self.define_function(b, n);
                if self.t.ast.is_declaration(n) {
                    self.walk(b, self.t.ast.first(n));
                }
                let body = self.t.ast.last(n);
                if self.words.is_bundle_body(&self.t.ast, body) {
                    let f = self.scope(n, b.scope);
                    self.scope(body, f);
                }
            }
            MODULE_BODY => {
                self.scope(n, b.scope);
                return;
            }
            CLASS => {
                let name = self.t.ast.first(n);
                self.walk(b, self.t.ast.next(name));
                if self.t.ast.is_declaration(n) {
                    self.walk(b, name);
                }
            }
            CLASS_MEMBERS => {
                let keys = |a: &Ast, m| matches!(a.token(m), COMPUTED_PROP | COMPUTED_FIELD_DEF);
                let mut m = self.t.ast.first(n);
                while !m.is_null() {
                    if keys(&self.t.ast, m) {
                        self.walk(b, self.t.ast.first(m));
                    }
                    m = self.t.ast.next(m);
                }
                let mut m = self.t.ast.first(n);
                while !m.is_null() {
                    match self.t.ast.token(m) {
                        COMPUTED_PROP => {
                            self.walk(b, self.t.ast.last(m));
                            self.visit(b, m);
                        }
                        COMPUTED_FIELD_DEF | MEMBER_FIELD_DEF => {}
                        _ => self.walk(b, m),
                    }
                    m = self.t.ast.next(m);
                }
            }
            _ if self.t.ast.creates_block_scope(n) => {
                if b.kind == Kind::Normal {
                    self.scope(n, b.scope);
                }
            }
            _ => {
                let mut c = self.t.ast.first(n);
                while !c.is_null() {
                    self.walk(b, c);
                    c = self.t.ast.next(c);
                }
            }
        }
        self.visit(b, n);
    }

    fn visit(&mut self, b: &mut Build, n: Node) {
        self.after(b, n);
        if b.lends.iter().any(|x| x.1 == n) {
            for (l, at) in std::mem::take(&mut b.lends) {
                if at == n {
                    self.object_literal(b, l);
                } else {
                    b.lends.push((l, at));
                }
            }
        }
    }

    /// attachLiteralTypes and visitPostorder.
    fn after(&mut self, b: &mut Build, n: Node) {
        let t = self.t.ast.token(n);
        let native = match t {
            NULL => Native::Null,
            VOID => Native::Void,
            STRINGLIT | TEMPLATELIT_STRING => Native::String,
            NUMBER => Native::Number,
            BIGINT => Native::BigInt,
            TRUE | FALSE => Native::Boolean,
            REGEXP => Native::RegExp,
            ARRAYLIT => Native::Array,
            OBJECTLIT => {
                let d = self.t.ast.doc(n);
                if d.is_some_and(|d| self.t.ast.docs.get(d, prop::LENDS_NAME).is_some()) {
                    b.lends.push((n, self.t.ast.enclosing_statement(n)));
                } else {
                    self.object_literal(b, n);
                }
                return;
            }
            CLASS => {
                self.class_literal(b, n);
                if b.kind == Kind::Normal {
                    self.scope(n, b.scope);
                }
                return;
            }
            _ => {
                match b.kind {
                    Kind::Normal => self.after_normal(b, n),
                    Kind::Function => {}
                    Kind::Class => self.after_member(b, n),
                }
                return;
            }
        };
        self.t.set_node_type(n, self.t.native(native));
    }

    fn after_normal(&mut self, b: &mut Build, n: Node) {
        let a = &self.t.ast;
        let first = a.first(n);
        let in_statement = |a: &Ast| a.token(a.parent(n)) == EXPR_RESULT;
        match a.token(n) {
            CALL => self.class_defining_call(b, n),
            ASSIGN => {
                let (d, value) = (a.doc(n), a.next(first));
                if a.token(first) == GETPROP && a.is_qualified_name(first) {
                    self.qualified_name(b, d, first, value);
                } else if a.token(first) == GETELEM && a.is_qualified_name(a.first(first)) {
                    self.element(b, d, first, value);
                } else if a.token(first) == NAME && self.undeclared.contains(&first) {
                    self.define_name(b, first, value, b.hoist, d);
                }
            }
            CATCH => {
                let mut names = vec![];
                a.lhs_names(n, &mut names);
                for n in names {
                    let ty = self.declared_type(b, self.t.ast.doc(n), n, Node::NULL, None);
                    self.define(b, n, self.t.ast.string(n), b.scope, ty, ty.is_null());
                }
            }
            VAR | LET | CONST => self.vars(b, n),
            GETPROP if in_statement(a) && a.is_qualified_name(n) => {
                self.qualified_name(b, a.doc(n), n, Node::NULL);
            }
            GETELEM if in_statement(a) && a.is_qualified_name(first) => {
                self.element(b, a.doc(n), n, Node::NULL);
            }
            EXPR_RESULT if !self.provided.is_empty() => {
                for name in self.provided.get(&n).cloned().unwrap_or_default() {
                    self.provided_namespace(b, n, name);
                }
            }
            _ => {}
        }
    }

    // --- modules

    /// initializeModuleScope.
    fn start_module(&mut self, b: &Build) {
        let exports = self.words.exports;
        let a = &self.t.ast;
        let mut direct = false;
        let mut found = vec![];
        for s in a.children(b.root).filter(|&s| a.is_expr_assign(s)) {
            let lhs = a.first(a.first(s));
            if a.is_name_of(lhs, exports) {
                direct = true;
                found.push(lhs);
                let value = a.next(lhs);
                let named = |k: Node| {
                    a.token(k) == STRING_KEY && !a.has(k, flag::QUOTED) && a.token(a.first(k)) == NAME
                };
                if a.token(value) == OBJECTLIT && a.children(value).all(named) {
                    found.extend(a.children(value));
                }
            } else if a.token(lhs) == GETPROP && a.is_name_of(a.first(lhs), exports) {
                found.push(lhs);
            }
        }
        if !direct {
            let p = a.parent(b.root);
            // For a bundled module: the function that is called.
            let at = if a.token(p) == SCRIPT { b.root } else { a.first(a.parent(p)) };
            let ty = self.t.make_anonymous(None);
            self.define(b, at, exports, b.scope, ty, false);
        }
        self.undeclared.extend(found);
    }
    /// finishDeclaringGoogModule.
    fn finish_module(&mut self, b: &Build, name: Str) {
        let exports = self.words.exports;
        let v = self.t.find(b.scope, exports);
        let v = *self.t.var(v);
        if self.modules[&name].kind == super::Kind::Legacy {
            self.t.set_namespace(name, None);
            self.define_as(b, v.node, name, self.global, v.ty, v.inferred, true);
            if let Some(p) = self.t.ast.names.parts(name).filter(|_| !v.inferred) {
                let of = self.t.look_up(self.global, p.owner);
                let of = if of.is_null() { of } else { self.t.to_object(of) };
                if !of.is_null() {
                    let d = self.t.ast.best_doc(v.node);
                    self.declare_property(of, v.node, p.last.into(), v.ty, v.node, d);
                }
            }
            let source = Source { ty: v.ty, name: exports };
            self.alias(name, v.node, source, b.scope, self.global);
        } else {
            self.t.set_namespace(name, Some((v.node, v.ty)));
        }
        let of = if self.t.ast.token(b.root) == MODULE_BODY {
            b.root
        } else {
            self.t.ast.first(self.t.ast.second(self.t.ast.parent(b.root)))
        };
        self.t.set_node_type(of, v.ty);
    }
    fn is_module_export(&self, b: &Build, n: Node) -> bool {
        if b.module.is_none() || n.is_null() {
            return false;
        }
        if self.undeclared.contains(&n) {
            return true;
        }
        let a = &self.t.ast;
        let p = a.parent(n);
        let assign = a.parent(p);
        a.token(n) == STRING_KEY
            && a.token(p) == OBJECTLIT
            && a.token(assign) == ASSIGN
            && a.is_name_of(a.first(assign), self.words.exports)
            && self.undeclared.contains(&a.first(assign))
    }
    /// defineModuleImport. `property` is Str(0) for the whole module.
    fn define_import(&mut self, b: &Build, n: Node, from: Option<(Str, Node)>, property: Str, to: Scope) {
        let local = self.t.ast.string(n);
        let Some((mut name, root)) = from else {
            return self.define(b, n, local, to, self.t.native(Native::Unknown), true);
        };
        if property != Str(0) {
            name = self.t.ast.names.join(name, property);
        }
        if let Some(&s) = self.scopes.get(&root) {
            let ty = self.t.look_up(s, name);
            if !ty.is_null() {
                self.alias(local, n, Source { ty, name }, s, b.scope);
                return self.define(b, n, local, to, ty, false);
            }
        }
        self.imports.push(WeakImport { node: n, name, of: root, scope: to });
    }
    /// declareProvidedNs.
    fn provided_namespace(&mut self, b: &Build, call: Node, name: Str) {
        let ty = self.t.make_anonymous(None);
        self.define_as(b, call, name, self.global, ty, false, true);
        if let Some(p) = self.t.ast.names.parts(name) {
            let of = self.t.look_up(b.scope, p.owner);
            if !of.is_null() && self.t.is_object(of) {
                let of = self.t.to_object(of);
                if !of.is_null() {
                    self.t.define_declared(of, p.last.into(), ty, call);
                }
            }
        }
    }

    // --- declarations

    fn define(&mut self, b: &Build, n: Node, name: Str, scope: Scope, ty: Type, inferred: bool) {
        self.define_as(b, n, name, scope, ty, inferred, false);
    }
    /// SlotDefiner.defineSlot. `provided`: forGoogProvidedName.
    #[allow(clippy::too_many_arguments)]
    fn define_as(&mut self, b: &Build, n: Node, name: Str, mut s: Scope, ty: Type, inferred: bool, provided: bool) {
        debug_assert!(inferred || !ty.is_null());
        let p = self.t.ast.parent(n);
        let is_global = self.t.ast.token(n) == NAME && s == self.global;
        let of_window = (is_global && matches!(self.t.ast.token(p), VAR | FUNCTION))
            || (provided && !self.t.ast.names.get(name).contains(&b'.'));
        if s != b.hoist && s == self.global && !provided && self.t.own_var(s, name) != 0 {
            s = b.hoist;
        }
        if !self.t.can_declare(s, name) {
            let old = self.t.find(s, name);
            self.redeclared(n, p, old, name, ty);
        } else {
            if !ty.is_null() {
                self.set_type(n, ty);
            }
            self.declare(s, name, n, ty, inferred);
        }
        let f = if ty.is_null() { ty } else { self.t.function(ty) };
        let is_class = !f.is_null() && !self.t.is_empty_type(ty) && self.t.has_instance_type(f);
        if is_class {
            self.declare_prototype(s, name, n, f);
        }
        if of_window {
            let this = self.t.native(Native::GlobalThis);
            if inferred {
                let ty = if ty.is_null() { self.t.native(Native::No) } else { ty };
                self.t.define_inferred(this, name, ty, n);
            } else {
                self.t.define_declared(this, name.into(), ty, n);
            }
        }
        if is_global && name == self.names.window && !f.is_null() && self.t.is_constructor(ty) {
            let this = self.t.constructor(self.t.native(Native::GlobalThis));
            self.t.clear_cached(self.t.instance_type(this));
            let proto = self.t.prototype(this);
            self.t.reset_implicit_prototype(proto, self.t.instance_type(f));
        }
    }
    fn declare(&mut self, s: Scope, name: Str, n: Node, ty: Type, inferred: bool) {
        let v = self.t.declare(s, name, n, ty, inferred);
        if s == self.global {
            return; // what a function does to a global variable is not in the sets
        }
        let k = (self.t.scope_root(s), name);
        let escaped = self.escaped.contains(&k);
        let mut once = false;
        if let Some(c) = self.assigned.get_mut(&k) {
            once = *c == 1;
            *c = c.saturating_sub(1);
        }
        let v = self.t.var_mut(v);
        (v.escaped, v.assigned_once) = (escaped, once);
    }
    /// finishConstructorDefinition.
    fn declare_prototype(&mut self, s: Scope, name: Str, n: Node, f: Type) {
        let above = self.t.super_constructor(f);
        let ty = self.t.prototype(f);
        let name = self.t.ast.names.join(name, self.names.prototype);
        let old = self.t.find(s, name);
        if old != 0 && self.t.var(old).scope == s {
            self.t.undeclare(old);
        }
        let inferred = above.is_null() || {
            let object = self.t.native(Native::Object);
            self.t.equal(self.t.instance_type(above), object)
        };
        self.t.declare(s, name, n, ty, inferred);
    }
    /// TypeValidator.expectUndeclaredVariable.
    fn redeclared(&mut self, n: Node, p: Node, old: u32, name: Str, ty: Type) {
        let v = *self.t.var(old);
        let unknown = self.t.native(Native::Unknown);
        if v.ty.is_null() || v.ty == unknown || ty.is_null() || ty == unknown {
            return;
        }
        if v.node.is_null() {
            // A built-in one: the program declares it.
            self.t.undeclare(old);
            self.t.declare(v.scope, name, n, v.ty, false);
            self.t.set_node_type(n, v.ty);
            match self.t.ast.token(p) {
                VAR => {
                    let value = self.t.ast.first(n);
                    if !value.is_null() {
                        self.t.set_node_type(value, v.ty);
                    }
                }
                EXPR_RESULT => {}
                _ => self.t.set_node_type(p, v.ty),
            }
            return;
        }
        if self.t.ast.is_suppressed(v.node, &self.names.suppress) {
            return;
        }
        let [at, _] = self.t.ast.place(v.node);
        let shown = self.t.ast.names.text(name);
        let f = self.t.ast.file_of(at);
        let line = f.line_column(at - f.base).0;
        let place = format!("{}:{line}", f.name);
        if !self.t.equal(ty, v.ty) {
            let (new, old) = (self.t.text(ty), self.t.text(v.ty));
            let text =
                format!("variable {shown} redefined with type {new}, original definition at {place} with type {old}");
            self.t.warn("JSC_DUP_VAR_DECLARATION_TYPE_MISMATCH", n, text);
        } else if self.t.ast.token(self.t.ast.parent(v.node)) != EXPR_RESULT {
            let text = format!("variable {shown} redefined, original definition at {place}");
            self.t.warn("JSC_DUP_VAR_DECLARATION", n, text);
        }
    }
    /// setDeferredType.
    fn set_type(&mut self, n: Node, ty: Type) {
        self.t.set_node_type(n, ty);
        if !self.t.is_resolved(ty) {
            self.unresolved.push(n);
        }
    }

    /// defineVars.
    fn vars(&mut self, b: &Build, n: Node) {
        let a = &self.t.ast;
        let d = a.doc(n);
        let first = a.first(n);
        let one = a.next(first).is_null();
        let s = if a.token(n) == VAR { b.hoist } else { b.scope };
        if !one && d.is_some() {
            let text = "declaration of multiple variables with shared type information";
            self.t.warn("JSC_MULTIPLE_VAR_DEF", n, text.into());
        }
        let mut c = first;
        while !c.is_null() {
            let a = &self.t.ast;
            if a.token(c) == NAME {
                self.define_name(b, c, a.first(c), s, d.or_else(|| a.doc(c)));
            } else {
                let pattern = a.first(c);
                let value = a.next(pattern);
                if self.words.is_import(a, value) {
                    let from = self.import(value);
                    for k in a.children(pattern).collect::<Vec<_>>() {
                        let (n, name) = (self.t.ast.first(k), self.t.ast.string(k));
                        self.define_import(b, n, from, name, s);
                    }
                } else {
                    self.define_pattern(b, pattern, s, &Pattern::Value(value));
                }
            }
            c = self.t.ast.next(c);
        }
        if one && self.is_typedef(first, d) {
            self.declare_typedef(b, first, d.expect("it has the typedef"));
        }
    }
    fn define_name(&mut self, b: &Build, n: Node, value: Node, s: Scope, d: Option<Doc>) {
        if self.words.is_import(&self.t.ast, value) {
            let from = self.import(value);
            return self.define_import(b, n, from, Str(0), s);
        }
        let mut ty = self.declared_type(b, d, n, value, None);
        if ty.is_null() && self.t.is_extern(n) {
            ty = self.t.native(Native::Unknown);
        }
        self.define(b, n, self.t.ast.string(n), s, ty, ty.is_null());
    }
    /// defineDestructuringPatternInVarDeclaration.
    fn define_pattern(&mut self, b: &Build, pattern: Node, s: Scope, from: &Pattern) {
        let mut c = self.t.ast.first(pattern);
        while !c.is_null() {
            if self.t.ast.token(c) != EMPTY {
                let target = self.t.ast.target(c);
                let n = target.node;
                let part = Pattern::Part(from, target);
                if self.t.ast.is_destructuring(n) {
                    self.define_pattern(b, n, s, &part);
                } else {
                    let mut ty = self.declared_type(b, self.t.ast.doc(n), n, Node::NULL, Some(&part));
                    if ty.is_null() && self.t.is_extern(n) {
                        ty = self.t.native(Native::Unknown);
                    }
                    self.define(b, n, self.t.ast.string(n), s, ty, ty.is_null());
                }
            }
            c = self.t.ast.next(c);
        }
    }
    /// What the suppliers of RValueInfo do.
    fn source_of(&mut self, b: &Build, p: &Pattern) -> Source {
        match *p {
            Pattern::Value(n) if n.is_null() => Source { ty: self.t.native(Native::Unknown), name: Str(0) },
            Pattern::Value(n) => {
                Source { ty: self.value_type(b, Node::NULL, n), name: self.t.ast.qualified_name(n) }
            }
            Pattern::Part(of, t) => {
                if t.key.is_null() || self.t.ast.token(t.key) != STRING_KEY || !t.default.is_null() {
                    return NOTHING;
                }
                let of = self.source_of(b, of);
                let key = self.t.ast.string(t.key);
                let name = if of.name == Str(0) { of.name } else { self.t.ast.names.join(of.name, key) };
                let ty = if of.ty.is_null() || self.t.is_unknown(of.ty) || !self.t.has_property(of.ty, key.into()) {
                    Type::NULL
                } else {
                    self.t.find_property_type(of.ty, key.into())
                };
                Source { ty, name }
            }
        }
    }

    // --- types of declarations

    /// JSTypeExpression.evaluate in the current scope, for the property p of the comment.
    fn doc_type(&mut self, b: &Build, d: Doc, p: usize) -> Type {
        self.t.evaluate(self.t.ast.docs.ty(d, p), b.scope)
    }
    fn has(&self, d: Option<Doc>, p: usize) -> bool {
        d.is_some_and(|d| self.t.ast.docs.get(d, p).is_some())
    }
    /// getDeclaredTypeInAnnotation.
    fn annotated_type(&mut self, b: &Build, n: Node, d: Doc) -> Type {
        let keys = self.owner_keys(b, n);
        let s = if keys.is_empty() { b.scope } else { self.t.with_templates(b.scope, &keys) };
        self.t.evaluate(self.t.ast.docs.ty(d, prop::TYPE), s)
    }
    /// findOwnerTypeKeys.
    fn owner_keys(&mut self, b: &Build, n: Node) -> Vec<Type> {
        let mut keys = vec![];
        if n.is_null() {
            return keys;
        }
        let a = &self.t.ast;
        let p = a.parent(n);
        if !a.has(n, flag::STATIC_MEMBER) && a.token(p) == CLASS_MEMBERS {
            let class = self.t.node_type(a.parent(p));
            if !class.is_null() {
                self.t.template_keys(self.t.function(class), &mut keys);
            }
            return keys;
        }
        let owner = a.best_lvalue_owner(n);
        let name = self.t.ast.best_lvalue_name(owner);
        if name != Str(0) {
            let v = self.t.find(b.scope, name);
            let ty = if v == 0 { Type::NULL } else { self.t.var(v).ty };
            let f = self.prototype_owner(ty);
            if !f.is_null() {
                self.t.template_keys(f, &mut keys);
            }
        }
        keys
    }
    /// getPrototypeOwnerType of ObjectType.cast(t).
    fn prototype_owner(&self, t: Type) -> Type {
        let t = if t.is_null() { t } else { self.t.to_object(t) };
        if !t.is_null() && self.t.is_function_prototype(t) { self.t.owner_function(t) } else { Type::NULL }
    }

    /// getDeclaredType: the type the program gives to n, or null.
    fn declared_type(&mut self, b: &Build, d: Option<Doc>, n: Node, value: Node, from: Option<&Pattern>) -> Type {
        let has_value = !value.is_null();
        let value_token = self.t.ast.token(value);
        if let Some(d) = d
            && self.has(Some(d), prop::TYPE)
        {
            let ty = self.annotated_type(b, n, d);
            let a = &self.t.ast;
            if b.scope == self.global
                && a.token(n) == GETPROP
                && a.is_name_of(a.first(n), self.names.symbol)
                && self.t.is_extern(n)
                && self.t.is_symbol(ty)
            {
                let name = self.t.ast.qualified_name(n);
                return self.t.make_known_symbol(name);
            }
            return ty;
        }
        if has_value && value_token == FUNCTION && self.use_function_type(b, value, d, n) {
            return self.t.node_type(value);
        }
        if has_value && value_token == CLASS {
            return self.t.node_type(value);
        }
        if let Some(doc) = d {
            if self.has(d, prop::ENUM_PARAMETER_TYPE) {
                if has_value && value_token == OBJECTLIT {
                    return self.t.node_type(value);
                }
                let name = self.t.ast.qualified_name(n);
                return self.enum_type(b, value, name, n, doc);
            }
            if self.t.ast.docs.has(doc, bit::CONSTRUCTOR | bit::INTERFACE | bit::RECORD) {
                let name = self.t.ast.qualified_name(n);
                let f = self.function_type(b, value, name, d, n);
                if !has_value && !self.t.is_extern(n) {
                    let name = self.t.ast.names.text(name);
                    if self.t.is_constructor(f) {
                        let text = format!("Constructor {name} must be initialized at declaration");
                        self.t.warn("JSC_CTOR_INITIALIZER_NOT_CTOR", n, text);
                    } else {
                        let text = format!("Interface {name} must be initialized at declaration");
                        self.t.warn("JSC_IFACE_INITIALIZER_NOT_IFACE", n, text);
                    }
                }
                return f;
            }
        }
        if (has_value || from.is_some())
            && (self.t.ast.is_constant_declaration(d, n) || self.is_module_export(b, n))
        {
            let source = if has_value {
                let ty = self.value_type(b, n, value);
                Source { ty, name: self.t.ast.qualified_name(value) }
            } else {
                self.source_of(b, from.expect("one of the two"))
            };
            if source.name != Str(0) {
                let name = self.t.ast.qualified_name(n);
                self.alias(name, n, source, b.scope, b.scope);
            }
            if !source.ty.is_null() {
                return source.ty;
            }
        }
        if has_value && value_token == ASSIGN {
            return self.declared_type(b, d, n, self.t.ast.second(value), None);
        }
        if d.is_some_and(|d| declares_function(&self.t.ast, d)) {
            let name = self.t.ast.qualified_name(n);
            return self.function_type(b, Node::NULL, name, d, n);
        }
        if self.is_typedef(n, d) { self.t.native(Native::No) } else { Type::NULL }
    }
    /// shouldUseFunctionLiteralType.
    fn use_function_type(&mut self, b: &Build, f: Node, d: Option<Doc>, n: Node) -> bool {
        d.is_some()
            || (!(!n.is_null() && self.t.ast.may_be_object_key(n))
                && (self.lvalue_scope(b, n) == self.global || {
                    let f = self.t.function(self.t.node_type(f));
                    !self.t.is_return_inferred(f)
                }))
    }
    /// getDeclaredRValueType: the type that a value surely has, or null.
    fn value_type(&mut self, b: &Build, n: Node, value: Node) -> Type {
        let t = self.t.ast.token(value);
        if t == CAST
            && let Some(d) = self.t.ast.doc(value)
            && self.has(Some(d), prop::TYPE)
        {
            return self.doc_type(b, d, prop::TYPE);
        }
        let ty = self.t.node_type(value);
        if !ty.is_null() && !self.t.is_unknown(ty) {
            return ty;
        }
        if self.t.ast.is_qualified_name(value) {
            let name = self.t.ast.qualified_name(value);
            return self.t.look_up(b.scope, name);
        }
        match self.t.ast.known_value(value) {
            Value::Boolean => return self.t.native(Native::Boolean),
            Value::Number => return self.t.native(Native::Number),
            Value::BigInt => return self.t.native(Native::BigInt),
            Value::String => return self.t.native(Native::String),
            _ => {}
        }
        let first = self.t.ast.first(value);
        if t == NEW && self.t.ast.is_qualified_name(first) {
            let name = self.t.ast.qualified_name(first);
            let ty = self.t.look_up(b.scope, name);
            if !ty.is_null() {
                let ty = self.t.restrict_not_null_or_undefined(ty);
                let f = self.t.function(ty);
                if !f.is_null() && self.t.has_instance_type(f) {
                    return self.t.instance_type(f);
                }
            }
        } else if t == CALL && self.t.ast.is_name_of(first, self.names.symbol) {
            let v = self.t.find(b.scope, self.names.symbol);
            if v != 0 && self.t.var(v).scope == self.global {
                return self.t.native(Native::Symbol);
            }
        } else if t == OR
            && !n.is_null()
            && self.t.ast.token(n) == NAME
            && self.t.ast.is_name_of(first, self.t.ast.string(n))
        {
            let ty = self.t.node_type(self.t.ast.next(first));
            if !ty.is_null() && !self.t.is_unknown(ty) {
                return ty;
            }
        }
        Type::NULL
    }

    /// declareAliasTypeIfRvalueIsAliasable: n, which has this name in the scope `to`, is another
    /// name of `source`, which is looked up in `from`.
    fn alias(&mut self, name: Str, n: Node, source: Source, from: Scope, to: Scope) {
        if source.name == Str(0) {
            return;
        }
        let at = if let Some(p) = self.t.ast.names.parts(source.name) {
            let of = self.t.look_up(from, p.owner);
            let of = if of.is_null() { of } else { self.t.to_object(of) };
            if of.is_null() { Node::NULL } else { self.t.property_node(of, p.last.into()) }
        } else {
            let v = self.t.find(from, source.name);
            if v == 0 { Node::NULL } else { self.t.var(v).node }
        };
        let typedef = self.t.typedef_of(at);
        if !typedef.is_null() {
            self.t.set_typedef(n, typedef);
            if name != Str(0) {
                self.t.set_non_nullable(to, name);
                self.t.declare_type(to, name, typedef);
            }
            return;
        }
        if name == Str(0) || source.ty.is_null() {
            return;
        }
        let f = self.t.function(source.ty);
        if !f.is_null() && self.t.has_instance_type(f) {
            self.t.declare_type(to, name, self.t.instance_type(f));
            return;
        }
        let e = self.t.enum_type(source.ty);
        if !e.is_null() {
            self.t.declare_type(to, name, self.t.elements_type(e));
            self.t.set_non_nullable(to, name);
        }
    }

    /// isValidTypedefDeclaration.
    fn is_typedef(&self, n: Node, d: Option<Doc>) -> bool {
        let a = &self.t.ast;
        self.has(d, prop::TYPEDEF_TYPE)
            && a.is_unscoped_name(n)
            && !(a.token(n) == GETPROP
                && a.token(a.first(n)) == GETPROP
                && a.string(a.first(n)) == self.names.prototype)
    }
    fn declare_typedef(&mut self, b: &Build, n: Node, d: Doc) {
        let name = self.t.ast.qualified_name(n);
        self.t.declare_type(b.scope, name, self.t.native(Native::Unknown));
        let ty = self.doc_type(b, d, prop::TYPEDEF_TYPE);
        self.t.set_typedef(n, ty);
        self.t.overwrite_type(b.scope, name, ty);
    }

    // --- where a name belongs

    /// getLValueRootScope.
    fn lvalue_scope(&mut self, b: &Build, n: Node) -> Scope {
        let a = &self.t.ast;
        let root = if n.is_null() { n } else { a.best_lvalue_root(n) };
        if root.is_null() {
            return self.global;
        }
        if a.token(root) != NAME {
            return self.t.scope_of_this(b.hoist);
        }
        match a.token(a.parent(root)) {
            VAR => b.hoist,
            LET | CONST | CLASS | FUNCTION | PARAM_LIST | CATCH | ITER_REST | OBJECT_REST => b.scope,
            _ => {
                if self.is_module_export(b, root) {
                    return b.scope;
                }
                let v = self.t.find(b.scope, self.t.ast.string(root));
                if v == 0 { self.global } else { self.t.var(v).scope }
            }
        }
    }
    /// getBestTypeName.
    fn type_name(&mut self, b: &Build, n: Node, name: Str) -> Str {
        if name == Str(0) || !self.is_module_export(b, n) {
            return name;
        }
        let a = &mut self.t.ast;
        let text = a.names.text(name).replace("exports", &a.names.text(b.module.expect("it is in one")));
        a.names.add(text.as_bytes())
    }
    /// getObjectSlot.
    fn object_named(&mut self, b: &Build, name: Str) -> Type {
        let v = self.t.find(b.scope, name);
        let ty = if v == 0 { Type::NULL } else { self.t.var(v).ty };
        if ty.is_null() {
            return ty;
        }
        let ty = self.t.restrict_not_null_or_undefined(ty);
        self.t.to_object(ty)
    }
    /// extractKnownSymbolKey, or null.
    fn symbol_key(&mut self, b: &Build, n: Node) -> Type {
        if !self.t.ast.is_qualified_name(n) {
            return Type::NULL;
        }
        let name = self.t.ast.qualified_name(n);
        let ty = self.t.look_up(b.scope, name);
        self.t.known_symbol(ty)
    }

    // --- object literals and enums

    /// defineObjectLiteral.
    fn object_literal(&mut self, b: &Build, n: Node) {
        let mut ty = Type::NULL;
        let lends = self.t.ast.doc(n).map_or(Node::NULL, |d| self.t.ast.docs.ty(d, prop::LENDS_NAME));
        if !lends.is_null() {
            let name = self.t.ast.string(lends);
            let v = self.t.find(b.scope, name);
            let shown = self.t.ast.names.text(name);
            if v == 0 {
                let text = format!("Variable {shown} not declared before @lends annotation.");
                self.t.warn("JSC_UNKNOWN_LENDS", n, text);
            } else {
                ty = self.t.var(v).ty;
                if ty.is_null() {
                    ty = self.t.native(Native::Unknown);
                }
                let object = self.t.native(Native::Object);
                if self.t.is_subtype(ty, object) {
                    self.t.set_node_type(n, ty);
                } else {
                    let of = self.t.text(ty);
                    let text = format!("May only lend properties to object types. {shown} has type {of}.");
                    self.t.warn("JSC_LENDS_ON_NON_OBJECT", n, text);
                    ty = Type::NULL;
                }
            }
        }
        let d = self.t.ast.best_doc(n);
        let is_enum = self.has(d, prop::ENUM_PARAMETER_TYPE);
        if is_enum {
            let to = self.t.ast.best_lvalue(n);
            let name = self.t.ast.best_lvalue_name(to);
            ty = self.enum_type(b, n, name, to, d.expect("it has the enum"));
        }
        if ty.is_null() {
            ty = self.t.make_anonymous(d);
        }
        self.set_type(n, ty);
        self.object_properties(b, n, self.t.to_object(ty), !is_enum);
    }
    /// processObjectLitProperties.
    fn object_properties(&mut self, b: &Build, n: Node, of: Type, declare: bool) {
        let mut k = self.t.ast.first(n);
        while !k.is_null() {
            let next = self.t.ast.next(k);
            self.object_property(b, k, of, declare);
            k = next;
        }
    }
    fn object_property(&mut self, b: &Build, k: Node, of: Type, declare: bool) {
        let a = &self.t.ast;
        let (key, value, name) = match a.token(k) {
            OBJECT_SPREAD | ITER_SPREAD => return,
            COMPUTED_PROP => {
                let value = a.second(k);
                let symbol = self.symbol_key(b, a.first(k));
                if symbol.is_null() {
                    return;
                }
                (Key::symbol(symbol), value, Str(0))
            }
            _ => (Key::from(a.string(k)), a.first(k), self.t.ast.best_lvalue_name(k)),
        };
        let ty = self.declared_type(b, self.t.ast.doc(k), k, value, None);
        let e = if of.is_null() { of } else { self.t.enum_type(of) };
        let ty = if e.is_null() { self.key_type(k, ty) } else { self.t.elements_type(e) };
        if name != Str(0) {
            let s = self.lvalue_scope(b, k);
            self.define(b, k, name, s, ty, ty.is_null());
        } else if !ty.is_null() {
            self.set_type(k, ty);
        }
        if declare && !ty.is_null() && !of.is_null() {
            self.t.define_declared(of, key, ty, k);
        }
    }
    /// TypeCheck.getObjectLitKeyTypeFromValueType.
    pub(super) fn key_type(&self, k: Node, ty: Type) -> Type {
        let token = self.t.ast.token(k);
        if ty.is_null() || !matches!(token, GETTER_DEF | SETTER_DEF) {
            return ty;
        }
        let f = self.t.function(ty);
        if f.is_null() {
            f
        } else if token == GETTER_DEF {
            self.t.return_type(f)
        } else {
            self.t.param(self.t.params(f), 0).ty
        }
    }
    /// createEnumTypeFromNodes.
    fn enum_type(&mut self, b: &Build, value: Node, name: Str, n: Node, d: Doc) -> Type {
        let token = self.t.ast.token(value);
        let is_name = !value.is_null() && self.t.ast.is_qualified_name(value);
        let mut e = Type::NULL;
        if is_name {
            let of = self.t.ast.qualified_name(value);
            let v = self.t.find(b.scope, of);
            if v != 0 && !self.t.var(v).ty.is_null() {
                e = self.t.enum_type(self.t.var(v).ty);
            }
        }
        if e.is_null() {
            let shown = self.type_name(b, n, name);
            let element = self.doc_type(b, d, prop::ENUM_PARAMETER_TYPE);
            e = self.t.make_enum((shown != Str(0)).then_some(shown), element);
            self.t.set_enum_source(e, value);
            let module = self.module_of[b.scope.0 as usize];
            if module != Str(0) {
                self.t.set_enum_module(e, module);
            }
            if token == OBJECTLIT {
                let mut k = self.t.ast.first(value);
                while !k.is_null() {
                    if self.t.ast.token(k) == COMPUTED_PROP {
                        let text = "enum key must be a string or numeric literal";
                        self.t.warn("JSC_INVALID_ENUM_KEY", k, text.into());
                    } else {
                        let ty = self.t.elements_type(e);
                        self.t.define_declared(e, self.t.ast.string(k).into(), ty, k);
                    }
                    k = self.t.ast.next(k);
                }
            }
        }
        if name != Str(0) {
            self.t.declare_type(b.scope, name, self.t.elements_type(e));
        }
        if !(token == OBJECTLIT || is_name) {
            let at = if n.is_null() { value } else { n };
            let text = "enum initializer must be an object literal or an enum";
            self.t.warn("JSC_ENUM_INITIALIZER_NOT_ENUM", at, text.into());
        }
        e
    }

    // --- classes

    /// defineClassLiteral.
    fn class_literal(&mut self, b: &Build, n: Node) {
        let to = self.t.ast.best_lvalue(n);
        let d = self.t.ast.best_doc(n);
        let name = self.t.ast.best_lvalue_name(to);
        let class = self.class_type(b, n, name, d, to);
        self.set_type(n, class);
        if self.t.ast.is_declaration(n) {
            self.define(b, self.t.ast.first(n), name, b.scope, class, false);
        }
    }
    /// createClassTypeFromNodes.
    fn class_type(&mut self, b: &Build, n: Node, syntactic: Str, d: Option<Doc>, to: Node) -> Type {
        let name = self.type_name(b, to, syntactic);
        let mut f = self.start(b, name, syntactic, n, n, to);
        f.is_class = true;
        f.kind(&mut self.t, d);
        f.template_names(&mut self.t, d, Type::NULL);
        let extends = self.t.ast.second(n);
        let base = self.super_class(b, extends, d);
        f.inheritance(&mut self.t, d, base);
        let a = &self.t.ast;
        let ctor = a.children(a.last(n)).find(|&m| a.is_constructor_member(m, self.names.constructor));
        let ctor = ctor.map_or(Node::NULL, |m| a.first(m));
        if !ctor.is_null() {
            let (list, d) = (a.second(ctor), a.best_doc(ctor));
            f.constructor_parameters(&mut self.t, list, d);
        } else if a.token(extends) == EMPTY {
            f.implicit_parameters(&self.t, List::default());
        } else {
            let of = if base.is_null() { base } else { self.t.constructor(base) };
            let l = if of.is_null() {
                self.t.varargs(self.t.native(Native::Unknown))
            } else {
                self.t.params(of)
            };
            f.implicit_parameters(&self.t, l);
        }
        let class = f.build(&mut self.t);
        if self.t.is_constructor(class) {
            let any = self.t.forget_params(class);
            let p = self.t.prototype(class);
            self.t.define_declared(p, self.names.constructor.into(), any, ctor);
        }
        if self.t.has_instance_type(class) && !to.is_null() {
            self.t.set_prototype_node(class, to);
        }
        class
    }
    fn start(&mut self, b: &Build, name: Str, syntactic: Str, at: Node, source: Node, to: Node) -> FunctionTypeBuilder {
        let declared_in = if to.is_null() { b.scope } else { self.lvalue_scope(b, to) };
        let module = self.module_of[declared_in.0 as usize];
        FunctionTypeBuilder::new(Start { name, syntactic, at, source, scope: b.scope, declared_in, module })
    }
    /// findSuperClassFromNodes.
    fn super_class(&mut self, b: &Build, n: Node, d: Option<Doc>) -> Type {
        if self.t.ast.token(n) == EMPTY {
            return Type::NULL;
        }
        let mut ty = self.t.node_type(n);
        if ty.is_null() {
            if self.t.ast.is_qualified_name(n) {
                let name = self.t.ast.qualified_name(n);
                ty = self.t.look_up(b.scope, name);
                if ty.is_null() {
                    let v = self.t.find(b.scope, name);
                    ty = if v == 0 { ty } else { self.t.var(v).ty };
                }
                if ty.is_null() {
                    let ty = self.t.type_or_name(b.scope, name, self.t.ast.place(n)[0]);
                    return self.t.to_object(ty);
                }
            } else if let Some((name, s)) = self.module_get(n) {
                if let Some(s) = s {
                    ty = self.t.look_up(s, name);
                }
            } else if !self.has(d, prop::BASE_TYPE) {
                let text = "The right-hand side of an extends clause must be a qualified name, or else @extends must be specified in JSDoc";
                self.t.warn("JSC_DYNAMIC_EXTENDS_WITHOUT_JSDOC", n, text.into());
            }
        }
        if ty.is_null() {
            return ty;
        }
        if self.t.is_constructor(ty) || self.t.is_interface(ty) {
            return self.t.instance_type(self.t.function(ty));
        }
        if self.t.is_unknown(ty) || self.t.is_no_resolved(ty) { self.t.to_object(ty) } else { Type::NULL }
    }
    /// getCtorForGoogModuleGet: for goog.module.get('x').A.B the name in the scope of the module.
    /// None if n is not such a thing.
    fn module_get(&mut self, n: Node) -> Option<(Str, Option<Scope>)> {
        let mut call = n;
        let mut parts = vec![];
        while self.t.ast.token(call) == GETPROP {
            parts.push(self.t.ast.string(call));
            call = self.t.ast.first(call);
        }
        if !self.words.is_import(&self.t.ast, call) {
            return None;
        }
        let Some((mut name, root)) = self.import(call) else { return Some((Str(0), None)) };
        for p in parts.into_iter().rev() {
            name = self.t.ast.names.join(name, p);
        }
        Some((name, self.scopes.get(&root).copied()))
    }

    /// ClassScopeBuilder.visitPostorder.
    fn after_member(&mut self, b: &Build, n: Node) {
        let a = &self.t.ast;
        let p = a.parent(n);
        let in_class = a.token(p) == CLASS_MEMBERS;
        match a.token(n) {
            NAME if p == b.root && a.token(p) == CLASS && a.is_class_expression(p) => {
                self.define(b, n, a.string(n), b.scope, self.t.node_type(p), false);
            }
            MEMBER_FUNCTION_DEF if in_class && !a.is_constructor_member(n, self.names.constructor) => {
                let ty = self.t.node_type(a.last(n));
                let of = self.member_owner(n);
                self.t.define_declared(of, self.t.ast.string(n).into(), ty, n);
            }
            MEMBER_FIELD_DEF => self.field(b, n, self.t.ast.string(n).into()),
            GETTER_DEF | SETTER_DEF if in_class => {
                let f = self.t.function(self.t.node_type(a.last(n)));
                let l = self.t.params(f);
                let unknown = self.t.native(Native::Unknown);
                let ty = if a.token(n) == GETTER_DEF {
                    if self.t.is_return_inferred(f) { unknown } else { self.t.return_type(f) }
                } else if l.is_empty() {
                    unknown
                } else {
                    self.t.param(l, 0).ty
                };
                let of = self.member_owner(n);
                self.t.define_declared(of, self.t.ast.string(n).into(), ty, n);
            }
            COMPUTED_FIELD_DEF => self.computed_member(b, n),
            COMPUTED_PROP if in_class && a.has(n, flag::COMPUTED_PROP_METHOD) => self.computed_member(b, n),
            _ => {}
        }
    }
    fn computed_member(&mut self, b: &Build, n: Node) {
        let symbol = self.symbol_key(b, self.t.ast.first(n));
        if !symbol.is_null() {
            self.field(b, n, Key::symbol(symbol));
        }
    }
    /// defineMemberField.
    fn field(&mut self, b: &Build, n: Node, k: Key) {
        let value = self.t.ast.last(n);
        let mut ty = self.declared_type(b, self.t.ast.doc(n), n, value, None);
        if ty.is_null() {
            if !value.is_null() {
                ty = self.value_type(b, Node::NULL, value);
            }
            if ty.is_null() || self.t.is_unknown(ty) {
                ty = self.t.native(Native::All);
            }
        }
        let of = self.member_owner(n);
        self.t.define_declared(of, k, ty, n);
        self.t.set_node_type(n, ty);
    }
    /// determineOwnerTypeForClassMember.
    fn member_owner(&mut self, n: Node) -> Type {
        let a = &self.t.ast;
        let f = self.t.function(self.t.node_type(a.grandparent(n)));
        if a.has(n, flag::STATIC_MEMBER) {
            f
        } else if a.token(n) == MEMBER_FIELD_DEF {
            self.t.instance_type(f)
        } else {
            self.t.prototype(f)
        }
    }

    // --- functions

    /// defineFunctionLiteral.
    fn define_function(&mut self, b: &Build, n: Node) {
        if b.kind == Kind::Class && self.t.ast.is_constructor_member(self.t.ast.parent(n), self.names.constructor) {
            // The constructor has the type of its class.
            let class = self.t.ast.parent(self.t.ast.grandparent(n));
            return self.set_type(n, self.t.node_type(class));
        }
        let to = self.t.ast.best_lvalue(n);
        let d = self.t.ast.best_doc(n);
        let name = self.t.ast.best_lvalue_name(to);
        let f = self.function_type(b, n, name, d, to);
        self.set_type(n, f);
        if self.t.ast.is_declaration(n) {
            self.define(b, self.t.ast.first(n), name, b.scope, f, false);
        }
    }
    /// createFunctionTypeFromNodes: the type of `value`, or if it is null, of what the JSDoc says.
    fn function_type(&mut self, b: &Build, value: Node, name: Str, d: Option<Doc>, to: Node) -> Type {
        let has_value = !value.is_null();
        if has_value && !to.is_null() && self.t.ast.is_qualified_name(value) {
            let of = self.t.ast.qualified_name(value);
            let v = self.t.find(b.scope, of);
            let ty = if v == 0 { Type::NULL } else { self.t.var(v).ty };
            let f = if ty.is_null() { ty } else { self.t.function(ty) };
            if !f.is_null() && self.t.has_instance_type(f) {
                if name != Str(0) {
                    self.t.declare_type(b.scope, name, self.t.instance_type(f));
                }
                self.check_alias(to, f, d);
                return f;
            }
        }
        if let Some(doc) = d
            && self.has(d, prop::TYPE)
        {
            let ty = self.doc_type(b, doc, prop::TYPE);
            let ty = self.t.restrict_not_null_or_undefined(ty);
            let f = self.t.function(ty);
            if !f.is_null() {
                self.t.set_doc(f, d);
                return f;
            }
        }
        let is_literal = has_value && self.t.ast.token(value) == FUNCTION;
        let source = if is_literal { value } else { Node::NULL };
        let params = if is_literal { self.t.ast.second(value) } else { Node::NULL };
        let owner_node = if to.is_null() { to } else { self.t.ast.best_lvalue_owner(to) };
        let mut owner = Type::NULL;
        let mut key = None;
        let a = &self.t.ast;
        let is_static = !to.is_null() && a.has(to, flag::STATIC_MEMBER);
        if !to.is_null() && a.token(a.parent(to)) == CLASS_MEMBERS {
            let class = self.t.node_type(a.grandparent(to));
            owner = if class.is_null() { class } else { self.t.function(class) };
            key = (a.token(to) != COMPUTED_PROP).then(|| a.string(to));
            if !is_static && !owner.is_null() {
                owner = self.t.prototype(owner);
            }
        } else if !owner_node.is_null() {
            let of = self.t.ast.best_lvalue_name(owner_node);
            if of != Str(0) {
                let ty = self.t.look_up(b.scope, of);
                owner = if ty.is_null() { ty } else { self.t.to_object(ty) };
                if name != Str(0) {
                    let from = self.t.ast.names.get(of).len() + 1;
                    let rest = self.t.ast.names.get(name)[from..].to_vec();
                    key = Some(self.t.ast.names.add(&rest));
                }
            }
        }
        let of_prototype = self.prototype_owner(owner);
        let mut before = Type::NULL;
        if !owner.is_null()
            && let Some(k) = key
        {
            let of = if of_prototype.is_null() { of_prototype } else { self.t.type_of_this(of_prototype) };
            let ty = self.overridden(owner, k, of);
            if !ty.is_null() {
                let none = List::default();
                before = match self.t.ast.token(to) {
                    GETTER_DEF => self.t.make_function(none, ty),
                    SETTER_DEF => {
                        let l = self.t.required_params(&[ty]);
                        self.t.make_function(l, self.t.native(Native::Void))
                    }
                    _ => self.t.function(ty),
                };
            }
        }
        let at = if has_value { value } else { to };
        let shown = self.type_name(b, to, name);
        let mut f = self.start(b, shown, name, at, source, to);
        f.overrides(&mut self.t, before, params);
        f.kind(&mut self.t, d);
        f.primitive(&self.t, d);
        f.template_names(&mut self.t, d, of_prototype);
        f.inheritance(&mut self.t, d, Type::NULL);
        if self.has(d, prop::RETURN_TYPE) {
            f.returns(&mut self.t, d, false);
        } else if is_literal {
            let d = self.t.ast.doc(self.t.ast.first(value));
            f.returns(&mut self.t, d, true);
        }
        let mut this = Type::NULL;
        if !owner.is_null() && self.t.is_function_prototype(owner) && {
            let f = self.t.owner_function(owner);
            self.t.has_instance_type(f)
        } {
            this = self.t.instance_type(self.t.owner_function(owner));
        } else if !owner.is_null() && is_static && {
            let f = self.t.function(owner);
            !f.is_null() && self.t.has_instance_type(f)
        } {
            this = owner;
        } else if !owner_node.is_null() && self.t.ast.token(owner_node) == THIS {
            this = self.t.scope_this(b.scope);
        }
        f.this(&mut self.t, d, this);
        f.parameters(&mut self.t, params, d);
        let f = f.build(&mut self.t);
        if !to.is_null() && self.t.has_instance_type(f) {
            self.t.set_prototype_node(f, to);
        }
        f
    }
    /// checkFunctionAliasAnnotations.
    fn check_alias(&mut self, n: Node, f: Type, d: Option<Doc>) {
        let Some(d) = d else { return };
        let has = |b| self.t.ast.docs.has(d, b);
        let tag = if has(bit::RECORD) {
            (!self.t.is_structural_interface(f)).then_some("@record")
        } else if has(bit::INTERFACE) {
            (!self.t.is_interface(f)).then_some("@interface")
        } else {
            (has(bit::CONSTRUCTOR) && !self.t.is_constructor(f)).then_some("@constructor")
        };
        if let Some(tag) = tag.filter(|&t| t == "@record" || !self.t.is_extern(n)) {
            let name = self.t.ast.qualified_name(n);
            let text = format!("Annotation {tag} on {} incompatible with aliased type.", self.t.ast.names.text(name));
            self.t.warn("JSC_INCOMPATIBLE_ALIAS_ANNOTATION", n, text);
        }
    }
    /// findOverriddenProperty. `this`: whose template types are put in, or null.
    fn overridden(&mut self, owner: Type, name: Str, this: Type) -> Type {
        let known = |x: &mut Typed, of: Type| {
            let ty = x.t.property_type(of, name.into());
            if ty.is_null() || x.t.is_unknown(ty) { Type::NULL } else { ty }
        };
        let mut ty = known(self, owner);
        if ty.is_null() {
            let l = self.t.ctor_implemented_interfaces(owner);
            for i in 0..l.len() {
                ty = known(self, self.t.at(l, i));
                if !ty.is_null() {
                    break;
                }
            }
        }
        if ty.is_null() || this.is_null() { ty } else { self.t.replace_with_map_of(this, ty) }
    }

    /// handleFunctionInputs.
    fn function_inputs(&mut self, b: &Build) {
        let f = b.root;
        let a = &self.t.ast;
        let name = a.first(f);
        if a.string(name) != Str(0) && a.is_function_expression(f) {
            self.define(b, name, a.string(name), b.scope, self.t.node_type(f), false);
        }
        // declareParameters
        let a = &self.t.ast;
        if self.words.is_bundle(a, a.parent(f)) {
            return;
        }
        let mut arg = if a.is_invocation_target(f) { a.next(f) } else { Node::NULL };
        let ty = self.t.node_type(f);
        let ty = if ty.is_null() { ty } else { self.t.function(ty) };
        if ty.is_null() {
            return;
        }
        let l = self.t.params(ty);
        let mut p = self.t.ast.first(self.t.ast.second(f));
        let mut i = 0;
        while !p.is_null() {
            if !arg.is_null() && self.t.ast.token(arg) == ITER_SPREAD {
                arg = Node::NULL;
            }
            let ty = if i < l.len() { self.t.param(l, i).ty } else { self.t.native(Native::Unknown) };
            self.parameter(b, p, ty, arg);
            i += 1;
            if !arg.is_null() {
                arg = self.t.ast.next(arg);
            }
            p = self.t.ast.next(p);
        }
        self.function_templates(b, ty);
    }
    /// declareTemplatesInFunctionBody.
    fn function_templates(&mut self, b: &Build, f: Type) {
        let n = b.root;
        let d = self.t.ast.best_doc(n);
        let mut names: Vec<Str> = vec![];
        if !self.t.has_instance_type(f) && !self.has(d, prop::THIS_TYPE) {
            let to = self.t.ast.best_lvalue(n);
            for k in self.owner_keys(b, to) {
                names.extend(self.t.reference_name(k));
            }
        }
        if let Some(d) = d {
            for p in [prop::TEMPLATE_TYPE_NAMES, prop::TYPE_TRANSFORMATIONS] {
                names.extend(self.t.ast.docs.list(d, p).chunks_exact(2).map(|e| Str(e[0])));
            }
        }
        let void = self.t.native(Native::Void);
        for i in 0..names.len() {
            let name = names[i];
            if names[..i].contains(&name) {
                continue;
            }
            if !self.t.can_declare(b.scope, name) {
                let old = self.t.find(b.scope, name);
                self.redeclared(n, self.t.ast.parent(n), old, name, void);
            }
            self.t.declare(b.scope, name, n, void, false);
        }
    }
    /// declareNamesInPositionalParameter.
    fn parameter(&mut self, b: &Build, p: Node, mut ty: Type, arg: Node) {
        let unknown = self.t.native(Native::Unknown);
        let inferred = ty == unknown || self.t.equal(ty, unknown);
        if inferred && !arg.is_null() {
            let name = self.t.ast.qualified_name(arg);
            let above = self.t.scope_parent(b.scope);
            if name != Str(0) && !above.is_null() {
                let v = self.t.find(above, name);
                if v != 0 && !self.t.var(v).inferred {
                    ty = self.t.var(v).ty;
                }
            }
        }
        if ty.is_null() {
            ty = unknown;
        }
        let mut n = p;
        match self.t.ast.token(p) {
            ITER_REST => {
                n = self.t.ast.first(p);
                ty = self.t.templatized_with(self.t.native(Native::Array), &[ty]);
            }
            DEFAULT_VALUE => n = self.t.ast.first(p),
            _ => {}
        }
        if self.t.ast.token(n) == NAME {
            self.define(b, n, self.t.ast.string(n), b.scope, ty, inferred);
        } else {
            self.parameter_pattern(b, n, ty, inferred);
        }
    }
    /// declareDestructuringParameter.
    fn parameter_pattern(&mut self, b: &Build, pattern: Node, of: Type, mut inferred: bool) {
        let mut c = self.t.ast.first(pattern);
        while !c.is_null() {
            if self.t.ast.token(c) != EMPTY {
                let target = self.t.ast.target(c);
                let n = target.node;
                let mut ty = self.target_type(&target, of);
                if self.t.ast.is_destructuring(n) {
                    self.parameter_pattern(b, n, ty, inferred);
                } else {
                    if self.t.is_unknown(ty) {
                        let d = self.t.ast.doc(n).filter(|&d| self.has(Some(d), prop::TYPE));
                        inferred = d.is_none();
                        if let Some(d) = d {
                            ty = self.doc_type(b, d, prop::TYPE);
                        }
                    }
                    self.define(b, n, self.t.ast.string(n), b.scope, ty, inferred);
                }
            }
            c = self.t.ast.next(c);
        }
    }
    /// inferTypeWithoutUsingDefaultValue.
    pub(super) fn target_type(&mut self, target: &Target, of: Type) -> Type {
        if self.t.ast.token(target.pattern) == ARRAY_PATTERN {
            let key = self.t.keys().iterable[0];
            let ty = self.t.resolved_template(of, key);
            return if target.rest { self.t.templatized_with(self.t.native(Native::Array), &[ty]) } else { ty };
        }
        if target.rest {
            return self.t.native(Native::Object);
        }
        let unknown = self.t.native(Native::Unknown);
        if of.is_null() || self.t.is_unknown(of) {
            return unknown;
        }
        if self.t.ast.token(target.key) == STRING_KEY {
            let ty = self.t.find_property_type(of, self.t.ast.string(target.key).into());
            return if ty.is_null() { unknown } else { ty };
        }
        let key = self.t.keys().object_element;
        self.t.resolved_template(of, key)
    }

    // --- assignments and calls

    /// checkForClassDefiningCalls, with ClosureCodingConvention's answers.
    fn class_defining_call(&mut self, b: &Build, n: Node) {
        let k = &self.names;
        let a = &self.t.ast;
        let f = a.first(n);
        let last = match a.token(f) {
            GETPROP | NAME => a.string(f),
            _ => return,
        };
        let count = a.child_count(n);
        let (first, second) = (a.next(f), if count > 2 { a.next(a.next(f)) } else { Node::NULL });
        let is_name = a.token(f) == NAME;
        let ends = |s: Str, end: &[u8]| {
            let s = a.names.get(s);
            s.len() > end.len() && s.ends_with(end) && s[s.len() - end.len() - 1] == b'$'
        };
        let inherits = if is_name { ends(last, b"inherits") } else { last == k.inherits };
        if inherits && count >= 3 {
            let by_jscomp = count == 3 && (last == k.jscomp_inherits || a.is_qualified_as(f, &[k.inherits, k.jscomp]));
            let fits = |n| if by_jscomp { a.is_qualified_name(n) } else { a.is_unscoped_name(n) };
            // goog.mixin has a relationship too, but nothing comes of it here.
            if fits(first) && fits(second) {
                self.inherits(b, first, second);
            }
        }
        let k = &self.names;
        let a = &self.t.ast;
        let goog = self.words.goog;
        if count == 2
            && (last == k.goog_add_singleton_getter && is_name
                || a.is_qualified_as(f, &[k.add_singleton_getter, goog]))
            && a.is_qualified_name(first)
        {
            let name = self.t.ast.qualified_name(first);
            let ty = self.t.type_by_name(b.scope, name);
            let of = if ty.is_null() { ty } else { self.t.to_object(ty) };
            let f = if of.is_null() { of } else { self.t.constructor(of) };
            if !f.is_null() {
                let getter = self.t.make_function(List::default(), of);
                let at = self.t.source(f);
                self.t.define_declared(f, self.names.get_instance.into(), getter, at);
                self.t.define_declared(f, self.names.instance.into(), of, at);
            }
        } else if count == 3
            && (a.is_qualified_as(f, &[k.object, k.reflect, goog]) || a.is_qualified_as(f, &[k.reflect_object, k.jscomp]))
            && a.is_qualified_name(first)
        {
            if a.token(second) != OBJECTLIT {
                let text = "Object literal expected as second argument";
                return self.t.warn("JSC_REFLECT_OBJECTLIT_EXPECTED", n, text.into());
            }
            let name = self.t.ast.qualified_name(first);
            let ty = self.t.type_by_name(b.scope, name);
            let of = if ty.is_null() { ty } else { self.t.to_object(ty) };
            if of.is_null() || self.t.constructor(of).is_null() {
                let text = "Constructor expected as first argument";
                return self.t.warn("JSC_REFLECT_CONSTRUCTOR_EXPECTED", n, text.into());
            }
            self.set_type(second, of);
            self.t.ast.set(second, flag::REFLECTED, true);
        }
    }
    /// applySubclassRelationship for goog.inherits.
    fn inherits(&mut self, b: &Build, sub: Node, sup: Node) {
        let class = |x: &mut Typed, n: Node| {
            let name = x.t.ast.qualified_name(n);
            let ty = x.t.look_up(b.scope, name);
            let ty = if ty.is_null() { ty } else { x.t.dereference(ty) };
            let f = if ty.is_null() { ty } else { x.t.function(ty) };
            if f.is_null() || !x.t.is_constructor(f) { Type::NULL } else { x.t.constructor(x.t.instance_type(f)) }
        };
        let (sup, sub) = (class(self, sup), class(self, sub));
        if sup.is_null() || sub.is_null() {
            return;
        }
        let at = self.t.source(sub);
        let p = self.t.prototype(sup);
        self.t.define_declared(sub, self.names.super_class.into(), p, at);
        let any = self.t.forget_params(sub);
        let p = self.t.prototype(sub);
        self.t.define_declared(p, self.names.constructor.into(), any, at);
    }

    /// maybeDeclareGetElem.
    fn element(&mut self, b: &Build, d: Option<Doc>, n: Node, value: Node) {
        let owner = self.t.ast.first(n);
        let symbol = self.symbol_key(b, self.t.ast.next(owner));
        if symbol.is_null() {
            return;
        }
        let ty = self.declared_type(b, d, n, value, None);
        if ty.is_null() {
            return;
        }
        let name = self.t.ast.qualified_name(owner);
        let of = self.object_named(b, name);
        if !of.is_null() {
            self.declare_property(of, owner, Key::symbol(symbol), ty, n, None);
        }
    }
    /// maybeDeclareQualifiedName.
    fn qualified_name(&mut self, b: &mut Build, d: Option<Doc>, n: Node, value: Node) {
        if self.is_typedef(n, d) {
            self.declare_typedef(b, n, d.expect("it has the typedef"));
        }
        let key = self.t.ast.string(n);
        let owner = self.t.ast.first(n);
        let mut ty = self.declared_type(b, d, n, value, None);
        if ty.is_null() && !value.is_null() {
            ty = self.t.node_type(value);
        }
        let is_literal = !value.is_null() && self.t.ast.token(value) == OBJECTLIT;
        let mut name = Str(0);
        if key == self.names.prototype {
            name = self.t.ast.qualified_name(n);
            let v = self.t.find(b.scope, name);
            if v != 0 {
                let var = *self.t.var(v);
                let of = if var.ty.is_null() { var.ty } else { self.t.to_object(var.ty) };
                if is_literal && !of.is_null() {
                    let p = self.t.implicit_prototype(of);
                    self.t.reset_implicit_prototype(self.t.node_type(value), p);
                } else if !var.inferred {
                    return;
                }
                self.t.undeclare(v);
            }
        }
        if ty.is_null() {
            if self.t.ast.token(self.t.ast.parent(n)) == EXPR_RESULT {
                b.stubs.push(n);
            }
            return;
        }
        if name == Str(0) {
            name = self.t.ast.qualified_name(n);
        }
        if self.is_inferred(b, name, n, d, value) {
            return;
        }
        let owner_name = self.t.ast.qualified_name(owner);
        let of = self.object_named(b, owner_name);
        if !of.is_null() {
            self.declare_property(of, owner, key.into(), ty, n, None);
        }
        if of.is_null() || !self.t.is_function_prototype(of) {
            let s = self.lvalue_scope(b, n);
            self.define(b, n, name, s, ty, false);
        }
    }
    /// isQualifiedNameInferred, for a declaration that has a type.
    fn is_inferred(&mut self, b: &Build, name: Str, n: Node, d: Option<Doc>, mut value: Node) -> bool {
        if self.t.ast.string(n) == self.names.prototype {
            let of = self.t.ast.names.parts(name).expect("it has a dot").owner;
            let v = self.t.find(b.scope, of);
            let ty = if v == 0 { Type::NULL } else { self.t.var(v).ty };
            if !ty.is_null() && (self.t.is_constructor(ty) || self.t.is_interface(ty)) {
                return false;
            }
        }
        let a = &self.t.ast;
        while !value.is_null() && a.token(value) == ASSIGN {
            value = a.second(value);
        }
        let is_function = !value.is_null() && a.token(value) == FUNCTION;
        let says = d.is_some_and(|x| {
            self.has(d, prop::TYPE)
                || self.has(d, prop::ENUM_PARAMETER_TYPE)
                || self.is_typedef(n, d)
                || declares_function(a, x)
                || is_function
        });
        if says || a.is_constant_declaration(d, n) || self.is_module_export(b, n) {
            return false;
        }
        if !(is_function || (!value.is_null() && a.token(value) == CLASS)) || !a.is_unscoped_name(n) {
            return true;
        }
        let s = self.lvalue_scope(b, n);
        if self.t.own_var(s, name) != 0 {
            return true;
        }
        // hasControlStructureAncestor
        let a = &self.t.ast;
        let mut p = a.parent(n);
        while !matches!(a.token(p), SCRIPT | FUNCTION) {
            if a.is_control_structure(p) {
                return true;
            }
            p = a.parent(p);
        }
        self.escaped.contains(&(self.t.scope_root(s), name))
    }
    /// resolveStubDeclaration.
    fn stub(&mut self, b: &Build, n: Node) {
        let name = self.t.ast.qualified_name(n);
        if self.t.own_var(b.scope, name) != 0 {
            return;
        }
        let key = self.t.ast.string(n);
        let owner = self.t.ast.qualified_name(self.t.ast.first(n));
        let of = self.object_named(b, owner);
        let of_prototype = !of.is_null() && self.t.is_function_prototype(of);
        let mut ty = Type::NULL;
        if of_prototype {
            // getInheritedInterfacePropertyType
            let l = self.t.implemented_interfaces(self.t.owner_function(of));
            for i in 0..l.len() {
                let i = self.t.at(l, i);
                if self.t.has_property(i, key.into()) {
                    ty = self.t.property_type(i, key.into());
                    break;
                }
            }
        }
        if ty.is_null() {
            ty = self.t.native(Native::Unknown);
        }
        let s = self.lvalue_scope(b, n);
        self.define(b, n, name, s, ty, true);
        if !of.is_null() && (of_prototype || self.t.is_extern(n)) {
            self.t.define_inferred(of, key, ty, n);
        } else {
            self.t.register_property(key, if of.is_null() { ty } else { of });
        }
    }
    /// declarePropertyIfNamespaceType.
    fn declare_property(&mut self, of: Type, owner: Node, k: Key, ty: Type, n: Node, d: Option<Doc>) {
        if self.t.has_own_property(of, k) && !self.t.is_property_inferred(of, k) {
            return;
        }
        let from_extern = self.t.is_extern(n) && !self.t.is_native_object(of);
        if from_extern || !self.t.is_instance(of) || self.t.ast.token(owner) == THIS {
            self.t.define_declared(of, k, ty, n);
            if let Some(d) = d {
                self.t.set_property_doc(of, k, d);
            }
        }
    }
}
