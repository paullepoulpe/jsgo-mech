//! NodeTraversal, SyntacticScopeCreator, Scope and Var: a walk through the tree that knows the
//! variable of every name. Java has a map for each scope and asks one scope after the other. Here
//! a name has the variable it means at the moment (`visible`), and a variable the one it hides, so
//! a look-up is two reads. Scopes and variables are made in the order of the walk and stay, so
//! their numbers can be used as indices after it.
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::token::Token::{self, *};

/// What a pass does on the walk (NodeTraversal.ScopedCallback).
pub trait Visitor {
    fn enter_scope(&mut self, _: &mut Walk) {}
    fn exit_scope(&mut self, _: &mut Walk) {}
    fn should_traverse(&mut self, _: &mut Walk, _: Node) -> bool {
        true
    }
    fn visit(&mut self, w: &mut Walk, n: Node);
    /// The scope has the name already, or it can not have it. The node is the second one.
    fn redeclared(&mut self, _: &mut Walk, _scope: u32, _node: Node) {}
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VarKind {
    Declared,
    /// The root of a namespace of goog.provide; its node is the first string with one.
    GoogNamespace,
    /// `exports` of a goog.module; its node is the module.
    Exports,
    /// Not one any more: a declaration came after the goog.provide.
    Gone,
}

#[derive(Clone, Copy, Debug)]
pub struct Var {
    pub name: Str,
    pub node: Node,
    pub scope: u32,
    hidden: u32,
    pub kind: VarKind,
}

#[derive(Clone, Copy, Debug)]
pub struct Scope {
    pub root: Node,
    pub parent: u32,
    first: u32,
    end: u32,
}

/// What `Walk::var` says for a name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Found {
    Var(u32),
    /// `arguments` of the function that is the root of this scope.
    Arguments(u32),
    Nothing,
}

const NONE: u32 = u32::MAX;

struct Known {
    goog: Str,
    provide: Str,
    module: Str,
    legacy: Str,
    load_module: Str,
    exports: Str,
    arguments: Str,
}

pub struct Walk<'a> {
    pub ast: &'a mut Ast,
    pub scopes: Vec<Scope>,
    pub vars: Vec<Var>,
    pub scope: u32,
    visible: Vec<u32>, // by name
    redeclared: Vec<(u32, Node)>,
    known: Known,
    /// Goes to a value before the pattern or the name that gets it.
    pub execution_order: bool,
}

pub fn is_declaration_parent(t: Token) -> bool {
    matches!(
        t,
        SCRIPT | MODULE_BODY | BLOCK | LABEL | NAMESPACE_ELEMENTS | INTERFACE_MEMBERS | DECLARE | EXPORT
    )
}

impl Ast {
    pub fn second(&self, n: Node) -> Node {
        self.next(self.first(n))
    }
    fn is_named(&self, n: Node) -> bool {
        let name = self.first(n);
        self.token(name) == NAME && self.string(name) != crate::names::Names::EMPTY
    }
    /// NodeUtil.isFunctionDeclaration or isClassDeclaration.
    pub fn is_declaration(&self, n: Node) -> bool {
        is_declaration_parent(self.token(self.parent(n))) && self.is_named(n)
    }
    pub fn is_function_block(&self, n: Node) -> bool {
        self.token(n) == BLOCK && self.token(self.parent(n)) == FUNCTION
    }
    pub fn is_static_block(&self, n: Node) -> bool {
        self.token(n) == BLOCK && self.token(self.parent(n)) == CLASS_MEMBERS
    }
    pub fn is_ordinary_function(&self, n: Node) -> bool {
        self.token(n) == FUNCTION && !self.has(n, flag::ARROW_FN)
    }
    pub fn creates_scope(&self, n: Node) -> bool {
        self.creates_block_scope(n)
            || matches!(self.token(n), FUNCTION | MODULE_BODY | MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF)
            || self.token(n) == ROOT && self.parent(n).is_null()
    }
    pub fn creates_block_scope(&self, n: Node) -> bool {
        match self.token(n) {
            BLOCK => {
                let parent = self.parent(n);
                let synthetic =
                    matches!(self.token(parent), BLOCK | SCRIPT) && self.has(n, flag::SYNTHETIC);
                !parent.is_null() && !synthetic && !matches!(self.token(parent), CASE | DEFAULT_CASE | CATCH)
            }
            FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | SWITCH_BODY | CLASS => true,
            _ => false,
        }
    }
    /// isShallowStatementTree.
    pub fn has_statements(&self, n: Node) -> bool {
        matches!(
            self.token(n),
            ROOT | SCRIPT | BLOCK | MODULE_BODY | SWITCH_BODY | FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF
                | DO | WHILE | WITH | IF | LABEL | TRY | CATCH | SWITCH | CASE | DEFAULT_CASE
        )
    }
    /// Whether n is a.b.c, given as [c, b, a].
    fn is_qualified(&self, mut n: Node, backwards: &[Str]) -> bool {
        let (root, rest) = backwards.split_last().expect("a name");
        for &s in rest {
            if self.token(n) != GETPROP || self.string(n) != s {
                return false;
            }
            n = self.first(n);
        }
        self.token(n) == NAME && self.string(n) == *root
    }
    fn is_call_of(&self, statement: Node, backwards: &[Str]) -> bool {
        let call = self.first(statement);
        self.token(statement) == EXPR_RESULT
            && self.token(call) == CALL
            && self.is_qualified(self.first(call), backwards)
    }
}

impl<'a> Walk<'a> {
    pub fn new(ast: &'a mut Ast) -> Self {
        let names = &mut ast.names;
        let known = Known {
            goog: names.add(b"goog"),
            provide: names.add(b"provide"),
            module: names.add(b"module"),
            legacy: names.add(b"declareLegacyNamespace"),
            load_module: names.add(b"loadModule"),
            exports: names.add(b"exports"),
            arguments: names.add(b"arguments"),
        };
        let visible = vec![NONE; ast.names.len()];
        Walk { ast, scopes: vec![], vars: vec![], scope: NONE, visible, redeclared: vec![], known, execution_order: false }
    }

    /// Goes through the whole program, whose root has no parent, or through one script. The global
    /// scope then has only the names of that script.
    pub fn run(&mut self, root: Node, v: &mut impl Visitor) {
        self.scopes.clear();
        self.vars.clear();
        self.push(root, v);
        self.branch(root, v);
        self.pop(v);
    }

    /// Only fills the global scope.
    pub fn global_scope(&mut self, root: Node, v: &mut impl Visitor) {
        self.scopes.clear();
        self.vars.clear();
        self.push(root, v);
        self.pop(v);
    }

    // --- questions about the current scope

    /// Scope.getVar.
    pub fn var(&self, name: Str) -> Found {
        let v = self.visible.get(name.0 as usize).copied().unwrap_or(NONE);
        if name == self.known.arguments {
            return self.arguments(v);
        }
        if v == NONE { Found::Nothing } else { Found::Var(v) }
    }
    #[cold]
    fn arguments(&self, v: u32) -> Found {
        let declared = if v == NONE { NONE } else { self.vars[v as usize].scope };
        let mut s = self.scope;
        while s != NONE && s != declared {
            if self.ast.is_ordinary_function(self.scopes[s as usize].root) {
                return Found::Arguments(s);
            }
            s = self.scopes[s as usize].parent;
        }
        if s == NONE { Found::Nothing } else { Found::Var(v) }
    }

    pub fn is_global(&self) -> bool {
        self.scope == 0
    }
    pub fn root(&self) -> Node {
        self.scopes[self.scope as usize].root
    }
    /// The variables a scope has of its own, in the order of the declarations.
    pub fn vars_of(&self, scope: u32) -> impl Iterator<Item = &Var> {
        let s = self.scopes[scope as usize];
        self.vars[s.first as usize..s.end as usize].iter().filter(|v| v.kind != VarKind::Gone)
    }

    /// The variables of the global scope are the ones before this number.
    pub fn vars_of_global(&self) -> u32 {
        self.scopes[0].end
    }

    // --- scopes

    fn push(&mut self, root: Node, v: &mut impl Visitor) {
        let first = self.vars.len() as u32;
        self.scopes.push(Scope { root, parent: self.scope, first, end: first });
        self.scope = self.scopes.len() as u32 - 1;
        self.populate(root);
        self.scopes[self.scope as usize].end = self.vars.len() as u32;
        if !self.redeclared.is_empty() {
            for (scope, node) in std::mem::take(&mut self.redeclared) {
                v.redeclared(self, scope, node);
            }
        }
        v.enter_scope(self);
    }

    fn pop(&mut self, v: &mut impl Visitor) {
        v.exit_scope(self);
        let s = self.scopes[self.scope as usize];
        for x in &self.vars[s.first as usize..s.end as usize] {
            if x.kind != VarKind::Gone {
                self.visible[x.name.0 as usize] = x.hidden;
            }
        }
        self.scope = s.parent;
    }

    fn populate(&mut self, n: Node) {
        match self.ast.token(n) {
            FUNCTION => {
                let name = self.ast.first(n);
                self.declare_lhs(self.ast.next(name));
                if self.ast.string(name).0 != 0 && !self.ast.is_declaration(n) {
                    self.declare(name);
                }
            }
            CLASS => {
                let name = self.ast.first(n);
                if self.ast.token(name) == NAME && !self.ast.is_declaration(n) {
                    self.declare(name);
                }
            }
            MODULE_BODY => {
                if self.ast.has(self.ast.parent(n), flag::GOOG_MODULE) {
                    self.add(self.known.exports, n, VarKind::Exports);
                }
                self.children(n, true, true);
            }
            ROOT | SCRIPT => self.children(n, true, true),
            FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | SWITCH_BODY => self.children(n, false, true),
            BLOCK => {
                let hoist = self.ast.is_function_block(n) || self.ast.is_static_block(n);
                self.children(n, hoist, true);
            }
            COMPUTED_FIELD_DEF | MEMBER_FIELD_DEF => {}
            t => panic!("not the root of a scope: {}", t.name()),
        }
    }

    fn children(&mut self, n: Node, hoist: bool, block: bool) {
        let mut c = self.ast.first(n);
        while !c.is_null() {
            self.scan(c, hoist, block);
            c = self.ast.next(c);
        }
    }

    /// ScopeScanner.scanVars. hoist: var declarations are for this scope; block: the others are.
    fn scan(&mut self, n: Node, hoist: bool, block: bool) {
        match self.ast.token(n) {
            VAR => {
                if hoist {
                    self.declare_lhs(n);
                }
                return;
            }
            LET | CONST => {
                if block {
                    self.declare_lhs(n);
                }
                return;
            }
            IMPORT => return self.declare_lhs(n),
            EXPORT => return self.scan(self.ast.first(n), hoist, block),
            FUNCTION | CLASS => {
                if block && self.ast.is_declaration(n) {
                    self.declare(self.ast.first(n));
                }
                return;
            }
            CATCH => {
                if block {
                    self.declare_lhs(n);
                }
                return self.scan(self.ast.second(n), hoist, block);
            }
            MODULE_BODY => {
                let first = self.ast.first(n);
                if !first.is_null() {
                    self.legacy_module(first);
                }
                return;
            }
            EXPR_RESULT => {
                if self.scope == 0 && self.ast.token(self.ast.parent(n)) == SCRIPT {
                    self.top_statement(n);
                }
                return;
            }
            _ => {}
        }
        if !self.ast.has_statements(n) {
            return;
        }
        let enters = self.ast.creates_block_scope(n);
        if !enters || hoist {
            self.children(n, hoist, block && !enters);
        }
    }

    fn top_statement(&mut self, n: Node) {
        let a = &*self.ast;
        let k = &self.known;
        if a.is_call_of(n, &[k.provide, k.goog]) {
            return self.namespace(n);
        }
        let call = a.first(n);
        if a.is_call_of(n, &[k.load_module, k.goog]) {
            let f = a.second(call);
            if !f.is_null() && a.next(f).is_null() && a.token(f) == FUNCTION {
                let first = a.first(a.last(f));
                if !first.is_null() {
                    self.legacy_module(first);
                }
            }
        }
    }

    fn legacy_module(&mut self, first: Node) {
        let (a, k) = (&*self.ast, &self.known);
        let next = a.next(first);
        if a.is_call_of(first, &[k.module, k.goog])
            && !next.is_null()
            && a.is_call_of(next, &[k.legacy, k.module, k.goog])
        {
            self.namespace(first);
        }
    }

    /// declareImplicitGoogNamespaceFromCall.
    fn namespace(&mut self, call: Node) {
        let name = self.ast.second(self.ast.first(call));
        if name.is_null() || self.ast.token(name) != STRINGLIT {
            return;
        }
        let s = self.ast.names.get(self.ast.string(name));
        let root = s[..s.iter().position(|&b| b == b'.').unwrap_or(s.len())].to_vec();
        if root.is_empty() {
            return;
        }
        let root = self.ast.names.add(&root);
        if self.own(root) == NONE {
            self.add(root, name, VarKind::GoogNamespace);
        }
    }

    /// getLhsNodesHelper: declares every name in a pattern, a list or a declaration.
    fn declare_lhs(&mut self, n: Node) {
        match self.ast.token(n) {
            NAME | IMPORT_STAR => self.declare(n),
            IMPORT => {
                self.declare_lhs(self.ast.first(n));
                self.declare_lhs(self.ast.second(n));
            }
            VAR | CONST | LET | OBJECT_PATTERN | ARRAY_PATTERN | PARAM_LIST | IMPORT_SPECS => {
                let mut c = self.ast.first(n);
                while !c.is_null() {
                    self.declare_lhs(c);
                    c = self.ast.next(c);
                }
            }
            DESTRUCTURING_LHS | DEFAULT_VALUE | CATCH | ITER_REST | OBJECT_REST | CAST => {
                self.declare_lhs(self.ast.first(n))
            }
            IMPORT_SPEC | COMPUTED_PROP | STRING_KEY => self.declare_lhs(self.ast.last(n)),
            EMPTY => {}
            t => panic!("no declaration: {}", t.name()),
        }
    }

    fn visible(&self, name: Str) -> u32 {
        self.visible.get(name.0 as usize).copied().unwrap_or(NONE)
    }
    fn own(&self, name: Str) -> u32 {
        let v = self.visible(name);
        if v != NONE && self.vars[v as usize].scope == self.scope { v } else { NONE }
    }

    fn declare(&mut self, n: Node) {
        let name = self.ast.string(n);
        let v = self.visible(name);
        if v != NONE {
            let old = self.vars[v as usize];
            let root = self.root();
            if old.scope == self.scope {
                if old.kind == VarKind::GoogNamespace {
                    self.vars[v as usize].kind = VarKind::Gone;
                    self.visible[name.0 as usize] = old.hidden;
                } else {
                    if old.node != n {
                        self.redeclared.push((self.scope, n));
                    }
                    return;
                }
            } else if self.ast.is_function_block(root)
                && old.scope == self.scopes[self.scope as usize].parent
                && self.ast.token(self.ast.parent(old.node)) != FUNCTION
            {
                // A parameter.
                self.redeclared.push((self.scope, n));
                return;
            }
        }
        if name == self.known.arguments {
            let root = self.root();
            if self.ast.token(root) == FUNCTION || self.ast.is_function_block(root) {
                self.redeclared.push((self.scope, n));
                return;
            }
        }
        self.add(name, n, VarKind::Declared);
    }

    fn add(&mut self, name: Str, node: Node, kind: VarKind) {
        let i = name.0 as usize;
        if i >= self.visible.len() {
            self.visible.resize(self.ast.names.len(), NONE);
        }
        let hidden = std::mem::replace(&mut self.visible[i], self.vars.len() as u32);
        self.vars.push(Var { name, node, scope: self.scope, hidden, kind });
    }

    // --- the walk

    fn all(&mut self, n: Node, v: &mut impl Visitor) {
        let mut c = self.ast.first(n);
        while !c.is_null() {
            // c can be replaced, and then its next is not the one after it.
            let next = self.ast.next(c);
            self.branch(c, v);
            c = next;
        }
    }

    fn branch(&mut self, n: Node, v: &mut impl Visitor) {
        if !v.should_traverse(self, n) {
            return;
        }
        match self.ast.token(n) {
            FUNCTION => self.function(n, v),
            CLASS => self.class(n, v),
            CLASS_MEMBERS => self.members(n, v),
            MODULE_BODY | MEMBER_FIELD_DEF => unreachable!("in a scope of its own"),
            _ if self.ast.creates_block_scope(n) => {
                self.push(n, v);
                self.all(n, v);
                self.pop(v);
            }
            SCRIPT => {
                let mut c = self.ast.first(n);
                while !c.is_null() {
                    let next = self.ast.next(c);
                    if self.ast.token(c) == MODULE_BODY {
                        self.module(c, v);
                    } else {
                        self.branch(c, v);
                    }
                    c = next;
                }
            }
            DEFAULT_VALUE | DESTRUCTURING_LHS if self.execution_order => {
                let first = self.ast.first(n);
                let second = self.ast.next(first);
                if !second.is_null() {
                    self.branch(second, v);
                }
                self.branch(first, v);
            }
            _ => self.all(n, v),
        }
        v.visit(self, n);
    }

    fn module(&mut self, n: Node, v: &mut impl Visitor) {
        self.push(n, v);
        if v.should_traverse(self, n) {
            self.all(n, v);
            v.visit(self, n);
        }
        self.pop(v);
    }

    fn function(&mut self, n: Node, v: &mut impl Visitor) {
        let name = self.ast.first(n);
        let declaration = self.ast.is_declaration(n);
        if declaration {
            self.branch(name, v);
        }
        self.push(n, v);
        // The name of a function expression is only known inside.
        if !declaration {
            self.branch(name, v);
        }
        let params = self.ast.second(n);
        let body = self.ast.next(params);
        self.branch(params, v);
        self.branch(body, v);
        self.pop(v);
    }

    fn class(&mut self, n: Node, v: &mut impl Visitor) {
        let name = self.ast.first(n);
        let extends = self.ast.next(name);
        let members = self.ast.next(extends);
        let declaration = self.ast.is_declaration(n);
        self.branch(extends, v);
        if declaration {
            self.branch(name, v);
        }
        self.push(n, v);
        if !declaration {
            self.branch(name, v);
        }
        self.branch(members, v);
        self.pop(v);
    }

    /// The computed names first: they are evaluated when the class is made.
    fn members(&mut self, n: Node, v: &mut impl Visitor) {
        let mut c = self.ast.first(n);
        while !c.is_null() {
            let next = self.ast.next(c);
            if matches!(self.ast.token(c), COMPUTED_PROP | COMPUTED_FIELD_DEF) {
                self.branch(self.ast.first(c), v);
            }
            c = next;
        }
        let mut c = self.ast.first(n);
        while !c.is_null() {
            let next = self.ast.next(c);
            match self.ast.token(c) {
                COMPUTED_PROP => {
                    if v.should_traverse(self, c) {
                        self.branch(self.ast.last(c), v);
                        v.visit(self, c);
                    }
                }
                COMPUTED_FIELD_DEF => {
                    self.push(c, v);
                    if v.should_traverse(self, c) {
                        if self.ast.first(c) != self.ast.last(c) {
                            self.branch(self.ast.last(c), v);
                        }
                        v.visit(self, c);
                    }
                    self.pop(v);
                }
                MEMBER_FIELD_DEF => {
                    self.push(c, v);
                    if v.should_traverse(self, c) {
                        self.all(c, v);
                        v.visit(self, c);
                    }
                    self.pop(v);
                }
                _ => self.branch(c, v),
            }
            c = next;
        }
    }
}

const _: () = assert!(size_of::<Var>() == 20 && size_of::<Scope>() == 16);
