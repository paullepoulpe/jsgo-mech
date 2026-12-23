//! TypedScope and TypedVar. All variables of all scopes are in one table, by scope and name.
use super::*;
use crate::node::{NOWHERE, flag};
use crate::token::Token;

/// 0 is Java's null.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Scope(pub u32);

impl Scope {
    pub const NULL: Scope = Scope(0);
    pub fn is_null(self) -> bool {
        self.0 == 0
    }
}

#[derive(Clone, Copy)]
pub(super) struct ScopeRec {
    pub root: Node,
    /// Of a scope with template types: the scope below it, for which it answers.
    pub parent: Scope,
    first: u32,
    last: u32,
    /// The template types that createScopeWithTemplates adds, without `START` bits.
    pub templates: Option<List>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Declared,
    /// `this`, `arguments` and `super`: they are not among the variables of the scope.
    Implicit,
    Gone,
}

/// TypedVar. 0 is Java's null.
#[derive(Clone, Copy)]
pub struct Var {
    pub name: Str,
    pub node: Node,
    pub ty: Type,
    pub scope: Scope,
    pub inferred: bool,
    /// Assigned in another function than the one that declares it.
    pub escaped: bool,
    pub assigned_once: bool,
    state: State,
    next: u32,
}

#[derive(Default)]
pub(super) struct Scopes {
    recs: Vec<ScopeRec>,
    vars: Vec<Var>,
    by_name: HashTable<u32>,
    /// Names that a scope will declare, by the root of the scope (TypedScope.reservedNames).
    reserved: rustc_hash::FxHashSet<(u32, u32)>,
    /// A bit for each name that some scope has a variable of.
    known: Vec<u64>,
}

impl Scopes {
    fn is_known(&self, name: Str) -> bool {
        self.known.get(name.0 as usize / 64).is_some_and(|w| w >> (name.0 % 64) & 1 != 0)
    }
    fn add_known(&mut self, name: Str) {
        let i = name.0 as usize / 64;
        if self.known.len() <= i {
            self.known.resize(i + 1, 0);
        }
        self.known[i] |= 1 << (name.0 % 64);
    }
}

impl Types {
    pub(super) fn scope_rec(&self, s: Scope) -> &ScopeRec {
        &self.scopes.recs[s.0 as usize - 1]
    }
    pub fn new_scope(&mut self, root: Node, parent: Scope) -> Scope {
        self.scopes.recs.push(ScopeRec { root, parent, first: 0, last: 0, templates: None });
        Scope(self.scopes.recs.len() as u32)
    }
    pub fn set_scope_root(&mut self, s: Scope, root: Node) {
        self.scopes.recs[s.0 as usize - 1].root = root;
    }
    /// All variables without a type get this one.
    pub fn set_missing_types(&mut self, ty: Type) {
        for v in &mut self.scopes.vars {
            if v.ty.is_null() && v.state == State::Declared {
                v.ty = ty;
            }
        }
    }
    /// createScopeWithTemplates.
    pub fn with_templates(&mut self, s: Scope, templates: &[Type]) -> Scope {
        let l = self.list_of(templates);
        let t = self.new_scope(self.scope_root(s), s);
        self.scopes.recs[t.0 as usize - 1].templates = Some(l);
        t
    }
    /// The scope of the program below scopes with template types.
    pub(super) fn real_scope(&self, mut s: Scope) -> Scope {
        while !s.is_null() && self.scope_rec(s).templates.is_some() {
            s = self.scope_rec(s).parent;
        }
        s
    }
    pub(super) fn template_in_scope(&self, mut s: Scope, name: Str) -> Type {
        while !s.is_null() {
            let r = self.scope_rec(s);
            let Some(l) = r.templates else { break };
            // The last of two with the same name.
            for i in (0..l.len()).rev() {
                let t = self.at(l, i);
                if self.named[self.rec(t).data as usize].reference == name {
                    return t;
                }
            }
            s = r.parent;
        }
        Type::NULL
    }
    pub fn scope_root(&self, s: Scope) -> Node {
        self.scope_rec(s).root
    }
    /// getParentScope: that of the scope of the program.
    pub fn scope_parent(&self, s: Scope) -> Scope {
        self.scope_rec(self.real_scope(s)).parent
    }
    pub fn global_scope(&self, mut s: Scope) -> Scope {
        s = self.real_scope(s);
        while !self.scope_rec(s).parent.is_null() {
            s = self.scope_rec(s).parent;
        }
        s
    }
    pub fn reserve(&mut self, root: Node, name: Str) {
        self.scopes.reserved.insert((root.0, name.0));
    }
    pub fn unreserve(&mut self, root: Node, name: Str) {
        self.scopes.reserved.remove(&(root.0, name.0));
    }

    pub fn var(&self, v: u32) -> &Var {
        &self.scopes.vars[v as usize - 1]
    }
    pub fn var_mut(&mut self, v: u32) -> &mut Var {
        &mut self.scopes.vars[v as usize - 1]
    }
    fn find_var(&self, s: Scope, name: Str) -> u32 {
        let same = |&v: &u32| {
            let v = self.var(v);
            v.scope == s && v.name == name
        };
        self.scopes.by_name.find(spread(s.0, name.0), same).copied().unwrap_or(0)
    }
    /// TypedScope.declare. A name that is there already gets a new variable in its place.
    pub fn declare(&mut self, s: Scope, name: Str, node: Node, ty: Type, inferred: bool) -> u32 {
        let root = self.scope_root(s);
        self.scopes.reserved.remove(&(root.0, name.0));
        let v = Var { name, node, ty, scope: s, inferred, escaped: false, assigned_once: false, state: State::Declared, next: 0 };
        let old = self.find_var(s, name);
        if old != 0 && self.var(old).state != State::Implicit {
            let next = self.var(old).next;
            *self.var_mut(old) = Var { next, ..v };
            return old;
        }
        let i = self.add_var(v);
        let r = &mut self.scopes.recs[s.0 as usize - 1];
        let last = std::mem::replace(&mut r.last, i);
        if last == 0 {
            r.first = i;
        } else {
            self.var_mut(last).next = i;
        }
        i
    }
    fn add_var(&mut self, v: Var) -> u32 {
        let (scope, name) = (v.scope, v.name);
        self.scopes.vars.push(v);
        self.scopes.add_known(name);
        let i = self.scopes.vars.len() as u32;
        let Scopes { by_name, vars, .. } = &mut self.scopes;
        by_name.insert_unique(spread(scope.0, name.0), i, |&i| {
            let v = &vars[i as usize - 1];
            spread(v.scope.0, v.name.0)
        });
        i
    }
    pub fn undeclare(&mut self, v: u32) {
        let (s, name) = (self.var(v).scope, self.var(v).name);
        if let Ok(e) = self.scopes.by_name.find_entry(spread(s.0, name.0), |&i| i == v) {
            e.remove();
        }
        self.var_mut(v).state = State::Gone;
    }
    /// The variables of a scope in the order they were declared.
    pub fn vars_of(&self, s: Scope) -> impl Iterator<Item = u32> {
        let mut v = self.scope_rec(s).first;
        std::iter::from_fn(move || {
            while v != 0 && self.var(v).state == State::Gone {
                v = self.var(v).next;
            }
            let r = v;
            v = if r == 0 { 0 } else { self.var(r).next };
            (r != 0).then_some(r)
        })
    }

    fn is_implicit(&self, name: Str) -> bool {
        let k = &self.reg.known;
        name == k.arguments || name == k.this || name == k.super_
    }
    fn has_implicit(&self, s: Scope, name: Str) -> bool {
        if !self.is_implicit(name) {
            return false;
        }
        let arguments = name == self.reg.known.arguments;
        let root = self.scope_rec(s).root;
        let t = self.ast.token(root);
        (t == Token::FUNCTION && !self.ast.has(root, flag::ARROW_FN))
            || (!arguments
                && (self.ast.is_static_block(root)
                    || matches!(t, Token::MEMBER_FIELD_DEF | Token::COMPUTED_FIELD_DEF)))
    }
    /// getOwnSlot.
    pub fn own_var(&mut self, s: Scope, name: Str) -> u32 {
        let s = self.real_scope(s);
        let v = self.find_var(s, name);
        if v != 0 || !self.has_implicit(s, name) || self.scope_rec(s).parent.is_null() {
            return v;
        }
        let k = &self.reg.known;
        let (arguments, this) = (name == k.arguments, name == k.this);
        let ty = if arguments {
            let v = self.own_var(self.global_scope(s), name);
            if v != 0 && self.is_extern(self.var(v).node) { self.var(v).ty } else { Type::NULL }
        } else {
            let t = self.scope_this(s);
            if this || t.is_null() || !self.is_object_class(t) {
                if this { t } else { Type::NULL }
            } else if self.is_instance(t) {
                let c = self.superclass_constructor(t);
                if c.is_null() { c } else { self.instance_type(c) }
            } else {
                self.implicit_prototype(t)
            }
        };
        self.add_var(Var {
            name,
            node: Node::NULL,
            ty,
            scope: s,
            inferred: false,
            escaped: false,
            assigned_once: false,
            state: State::Implicit,
            next: 0,
        })
    }
    /// A name that a pass added to the externs.
    #[cold]
    fn is_synthetic_extern(&self, mut n: Node) -> bool {
        if self.ast.place(n)[0] != NOWHERE {
            return false;
        }
        while !self.ast.parent(n).is_null() && self.ast.token(n) != Token::ROOT {
            n = self.ast.parent(n);
        }
        !self.ast.next(n).is_null()
    }
    pub fn is_extern(&self, n: Node) -> bool {
        !n.is_null() && (self.ast.place(n)[0] < self.externs_end || self.is_synthetic_extern(n))
    }
    /// ObjectType.getSuperClassConstructor.
    pub fn superclass_constructor(&mut self, t: Type) -> Type {
        let p = self.implicit_prototype(t);
        let p = if p.is_null() { p } else { self.implicit_prototype(p) };
        if p.is_null() { p } else { self.constructor(p) }
    }
    /// getVar, getSlot.
    pub fn find(&mut self, s: Scope, name: Str) -> u32 {
        if !self.scopes.is_known(name) && !self.is_implicit(name) {
            return 0; // most names with dots
        }
        let mut s = self.real_scope(s);
        let own = self.own_var(s, name);
        if own != 0 {
            return own;
        }
        let Some(p) = self.ast.names.parts(name) else {
            while !s.is_null() {
                let v = self.own_var(s, name);
                if v != 0 {
                    return v;
                }
                s = self.scope_rec(s).parent;
            }
            return 0;
        };
        let v = self.find(s, p.root);
        let of = if v == 0 { self.global_scope(s) } else { self.var(v).scope };
        self.own_var(of, name)
    }
    /// getTopmostScopeOfEventualDeclaration.
    pub(super) fn scope_that_declares(&mut self, s: Scope, name: Str) -> Scope {
        let mut s = s;
        while !s.is_null() && self.scope_rec(s).templates.is_some() {
            if !self.template_in_scope(s, name).is_null() {
                return s;
            }
            s = self.real_scope(s);
        }
        while !s.is_null() {
            if self.own_var(s, name) != 0 || self.scopes.reserved.contains(&(self.scope_root(s).0, name.0)) {
                return s;
            }
            s = self.scope_rec(s).parent;
        }
        s
    }
    /// getTypeOfThis.
    pub fn scope_this(&mut self, s: Scope) -> Type {
        let s = self.real_scope(s);
        let ScopeRec { root, parent, .. } = *self.scope_rec(s);
        let ty = self.node_type(root);
        if parent.is_null() {
            return if ty.is_null() { ty } else { self.to_object(ty) };
        }
        let above = self.scope_rec(parent).root;
        match self.ast.token(root) {
            Token::FUNCTION if !self.ast.has(root, flag::ARROW_FN) => {
                let f = if ty.is_null() { ty } else { self.function(ty) };
                if f.is_null() { f } else { self.type_of_this(f) }
            }
            Token::MEMBER_FIELD_DEF | Token::COMPUTED_FIELD_DEF => {
                let class = self.node_type(above);
                if self.ast.has(root, flag::STATIC_MEMBER) {
                    return class;
                }
                self.instance_type(self.function(class))
            }
            _ if self.ast.is_static_block(root) => self.node_type(above),
            _ => self.scope_this(parent),
        }
    }

    /// Node.getJSType.
    pub fn node_type(&self, n: Node) -> Type {
        self.node_types.get(n.0 as usize).copied().unwrap_or(Type::NULL)
    }
    pub fn set_node_type(&mut self, n: Node, t: Type) {
        if self.node_types.len() <= n.0 as usize {
            self.node_types.resize(self.ast.len().max(n.0 as usize + 1), Type::NULL);
        }
        self.node_types[n.0 as usize] = t;
    }

    /// StaticTypedScope.lookupQualifiedString.
    pub fn look_up(&mut self, s: Scope, name: Str) -> Type {
        let v = self.find(s, name);
        if v != 0 && !self.var(v).inferred {
            return self.var(v).ty;
        }
        let Some(p) = self.ast.names.parts(name) else { return Type::NULL };
        let t = self.look_up(s, p.owner);
        if t.is_null() || self.is_unknown(t) {
            return Type::NULL;
        }
        self.find_property_type(t, p.last.into())
    }

    /// getScopeOfThis.
    pub fn scope_of_this(&self, s: Scope) -> Scope {
        let mut s = self.container_scope(s);
        while !self.scope_parent(s).is_null() && !self.ast.is_ordinary_function(self.scope_root(s)) {
            s = self.container_scope(self.scope_parent(s));
        }
        s
    }
    /// getClosestHoistScope.
    pub fn hoist_scope(&self, mut s: Scope) -> Scope {
        loop {
            let ScopeRec { root, parent, .. } = *self.scope_rec(s);
            let a = &self.ast;
            let hoists = parent.is_null()
                || matches!(a.token(root), Token::FUNCTION | Token::MODULE_BODY)
                || a.is_function_block(root)
                || a.is_static_block(root);
            if hoists {
                return s;
            }
            s = parent;
        }
    }
    /// getClosestContainerScope.
    pub fn container_scope(&self, s: Scope) -> Scope {
        let s = self.hoist_scope(s);
        if self.ast.is_function_block(self.scope_root(s)) { self.scope_parent(s) } else { s }
    }
    pub fn can_declare(&mut self, s: Scope, name: Str) -> bool {
        if self.own_var(s, name) != 0 {
            return false;
        }
        if !self.ast.is_function_block(self.scope_root(s)) || self.own_var(self.scope_parent(s), name) == 0 {
            return true;
        }
        // The name of a function expression can be declared again.
        let v = self.find(s, name);
        let n = if v == 0 { Node::NULL } else { self.var(v).node };
        !n.is_null() && self.ast.token(self.ast.parent(n)) == Token::FUNCTION
    }
}
