//! TypedScopeCreator: the scopes of the program with the declared types of their variables.
//!
//! Java makes a map from the root of a scope to its variables, sets of (name, root) and closures
//! for what has to wait. Here the variables of all scopes are in the table of `Types`, a flag at a
//! function says that it returns a value, and what waits is a list of nodes.
//! Not in it: ES modules.
pub mod after;
mod builder;
mod calls;
pub mod check;
pub mod defines;
pub use defines::KNOWN as KNOWN_DEFINES;
pub mod export;
mod flow;
mod infer;
pub mod modules;
mod reverse;
pub mod rewrite;
mod validate;

use crate::jsdoc::{bit, prop};
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::token::Token::*;
use crate::types::{Native, Scope, Type, Types};
use crate::walk::{Found, Visitor, Walk};
use modules::{Kind, Module, Words};
use rustc_hash::{FxHashMap, FxHashSet};

/// A name that a module imports from a scope that was not there yet.
struct WeakImport {
    node: Node,
    name: Str,
    /// The root of the scope that has the name.
    of: Node,
    scope: Scope,
}

pub struct Typed {
    pub t: Types,
    /// All scopes by their root.
    pub scopes: FxHashMap<Node, Scope>,
    /// In the order they were completed, the global one first.
    pub order: Vec<Scope>,
    global: Scope,
    modules: FxHashMap<Str, Module>,
    words: Words,
    names: builder::Names,
    /// containingGoogModuleIdOf, by scope.
    module_of: Vec<Str>,
    /// Names by the root of their scope: assigned in another function.
    escaped: FxHashSet<(Node, Str)>,
    /// How often a variable is assigned, less one for each time it was declared.
    assigned: FxHashMap<(Node, Str), u32>,
    /// undeclaredNamesForClosure: assignments that declare a provided name or an export.
    undeclared: FxHashSet<Node>,
    /// By the statement with goog.provide: the namespaces that it makes.
    provided: FxHashMap<Node, Vec<Str>>,
    imports: Vec<WeakImport>,
    unresolved: Vec<Node>,
    /// The names of all @define.
    pub define_names: FxHashSet<Str>,
    /// The values that CLOSURE_DEFINES gives.
    pub closure_defines: FxHashMap<Str, Node>,
    /// The roots of the names with an @export: they keep their names.
    pub exported: FxHashSet<Str>,
    /// Properties that the types of the externs name: they keep their names.
    pub extern_properties: FxHashSet<Str>,

    // For the inference.
    /// Functions, static blocks and the program, in the order the walk comes to them.
    to_infer: Vec<Scope>,
    infer_names: infer::InferNames,
    pub flows: flow::Flows,
    refined: reverse::Refined,
    run: infer::Run,
    /// unconditionalScope of the optional chains around.
    chains: Vec<flow::Flow>,
    unbound: Vec<u32>,
    /// The qualified name of a GETPROP and one, 0: not looked up yet.
    qualified: Vec<u32>,
    object_or_null: Type,
    array_of_unknown: Type,

    // For the check.
    check_names: check::CheckNames,
    pub checked: check::Checked,
}

/// FirstOrderFunctionAnalyzer and IdentifyEnumsAndTypedefsAsNonNullable, in one walk.
struct Before {
    reserved: Vec<(Node, Str)>,
    escaped: FxHashSet<(Node, Str)>,
    assigned: FxHashMap<(Node, Str), u32>,
    /// By the root of the scope, 0 for the global one.
    non_nullable: FxHashSet<(u32, Str)>,
}

/// getClosestContainerScope.
fn container(w: &Walk, mut s: u32) -> u32 {
    loop {
        let x = w.scopes[s as usize];
        let is = s == 0
            || matches!(w.ast.token(x.root), FUNCTION | MODULE_BODY)
            || w.ast.is_static_block(x.root);
        if is {
            return s;
        }
        s = x.parent;
    }
}

impl Before {
    fn table(w: &mut Walk, name: Str) -> u32 {
        let root = w.ast.names.parts(name).map_or(name, |p| p.root);
        match w.var(root) {
            Found::Var(v) if w.vars[v as usize].scope != 0 => {
                w.scopes[w.vars[v as usize].scope as usize].root.0
            }
            Found::Arguments(s) => w.scopes[s as usize].root.0,
            _ => 0,
        }
    }
    /// identifyEnumOrTypedefDeclaration.
    fn enum_or_typedef(&mut self, w: &mut Walk, n: Node, value: Node, d: Option<crate::jsdoc::Doc>) {
        let says = d.is_some_and(|d| w.ast.docs.keys(d) & (1 << prop::ENUM_PARAMETER_TYPE | 1 << prop::TYPEDEF_TYPE) != 0);
        if !says {
            if value.is_null() || self.non_nullable.is_empty() || !w.ast.is_qualified_name(value) {
                return;
            }
            let v = w.ast.qualified_name(value);
            if !self.non_nullable.contains(&(Before::table(w, v), v)) {
                return;
            }
        }
        if !w.ast.is_qualified_name(n) || (!says && !w.ast.is_constant_declaration(d, n)) {
            return;
        }
        let name = w.ast.qualified_name(n);
        self.non_nullable.insert((Before::table(w, name), name));
    }
}

impl Visitor for Before {
    fn enter_scope(&mut self, w: &mut Walk) {
        if !w.is_global() {
            let root = w.root();
            self.reserved.extend(w.vars_of(w.scope).map(|v| (root, v.name)));
        }
    }
    fn visit(&mut self, w: &mut Walk, n: Node) {
        let t = w.ast.token(n);
        match t {
            VAR | LET | CONST => {
                let mut c = w.ast.first(n);
                while !c.is_null() {
                    if w.ast.token(c) == NAME {
                        let d = w.ast.best_doc(c);
                        self.enum_or_typedef(w, c, w.ast.first(c), d);
                    }
                    c = w.ast.next(c);
                }
            }
            EXPR_RESULT => {
                let e = w.ast.first(n);
                if w.ast.token(e) == ASSIGN {
                    self.enum_or_typedef(w, w.ast.first(e), w.ast.second(e), w.ast.doc(e));
                } else if w.ast.token(e) == GETPROP {
                    self.enum_or_typedef(w, e, Node::NULL, w.ast.doc(e));
                }
            }
            _ => {}
        }
        if w.is_global() {
            return;
        }
        let p = w.ast.parent(n);
        let arrow_result = t != BLOCK && w.ast.token(p) == FUNCTION && w.ast.last(p) == n;
        if arrow_result || (t == RETURN && !w.ast.first(n).is_null()) {
            let f = w.scopes[container(w, w.scope) as usize].root;
            w.ast.set(f, flag::RETURNS_VALUE, true);
        }
        let is_name = t == NAME;
        if !(is_name || t == GETPROP) || !w.ast.is_lvalue(n) {
            return;
        }
        let root = if is_name {
            if w.ast.string(n).0 == 0 || (w.ast.token(p) == FUNCTION && w.ast.is_function_expression(p)) {
                return;
            }
            n
        } else {
            if !w.ast.is_unscoped_name(n) {
                return;
            }
            let mut r = n;
            while w.ast.token(r) == GETPROP {
                r = w.ast.first(r);
            }
            r
        };
        let Found::Var(v) = w.var(w.ast.string(root)) else { return };
        let owner = w.vars[v as usize].scope;
        if owner == 0 {
            return;
        }
        let of = w.scopes[owner as usize].root;
        let name = w.ast.qualified_name(n);
        if is_name {
            *self.assigned.entry((of, name)).or_insert(0) += 1;
        }
        // The traversal's own getClosestContainerScope passes by static blocks.
        let mut from = w.scope;
        while from != 0 && w.ast.creates_block_scope(w.scopes[from as usize].root) {
            from = w.scopes[from as usize].parent;
        }
        if container(w, from) != container(w, owner) {
            self.escaped.insert((of, name));
        }
    }
}

impl Ast {
    /// NodeUtil.isConstantDeclaration.
    pub fn is_constant_declaration(&self, d: Option<crate::jsdoc::Doc>, n: Node) -> bool {
        let says = d.is_some_and(|d| {
            self.docs.is_constant(d)
        });
        let p = self.parent(n);
        let of_object = self.is_object_key(n)
            || (self.token(p) == ASSIGN && self.first(p) == n)
            || (self.token(p) == EXPR_RESULT && self.is_normal_get(n))
            || matches!(self.token(n), MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF | COMPUTED_PROP);
        says || (!of_object
            && (self.token(self.declaring_parent(n)) == CONST || self.has(n, flag::INFERRED_CONST)))
    }
}

/// The scopes of the program under `root`, whose children are the roots of the externs and of the
/// program. `infer_consts` ran before. `forward` are the types of goog.forwardDeclare.
pub fn create(ast: Ast, root: Node, externs_end: u32, forward: &[Str]) -> Typed {
    let mut t = Types::new(ast);
    forward.iter().for_each(|&s| t.declare_forward(s));
    t.externs_end = externs_end;
    let words = Words::new(&mut t.ast);
    let names = builder::Names::new(&mut t.ast);
    let infer_names = infer::InferNames::new(&mut t.ast);
    let check_names = check::CheckNames::new(&mut t.ast);
    let modules = modules::gather(&t.ast, &words);
    t.open();
    let mut x = Typed {
        t,
        scopes: FxHashMap::default(),
        order: vec![],
        global: Scope::NULL,
        modules,
        words,
        names,
        module_of: vec![],
        escaped: FxHashSet::default(),
        assigned: FxHashMap::default(),
        undeclared: FxHashSet::default(),
        provided: FxHashMap::default(),
        imports: vec![],
        unresolved: vec![],
        define_names: FxHashSet::default(),
        closure_defines: FxHashMap::default(),
        exported: FxHashSet::default(),
        extern_properties: FxHashSet::default(),
        to_infer: vec![],
        infer_names,
        flows: flow::Flows::default(),
        refined: reverse::Refined::default(),
        run: infer::Run::default(),
        chains: vec![],
        unbound: vec![],
        qualified: vec![],
        object_or_null: Type::NULL,
        array_of_unknown: Type::NULL,
        check_names,
        checked: check::Checked::default(),
    };
    x.make_global(root);
    x.to_infer.push(x.global);
    x.make_scopes(root, x.global);
    x.resolve_imports();
    x.t.close();
    x.finish();
    x
}

impl Typed {
    /// createInitialScope, and then what the program declares in it.
    fn make_global(&mut self, root: Node) {
        let externs = self.t.ast.first(root);
        let js = self.t.ast.next(externs);
        for n in [root, externs, js] {
            self.t.set_node_type(n, self.t.native(Native::GlobalThis));
        }
        let mut b = Before {
            reserved: vec![],
            escaped: FxHashSet::default(),
            assigned: FxHashMap::default(),
            non_nullable: FxHashSet::default(),
        };
        Walk::new(&mut self.t.ast).run(root, &mut b);
        for (of, name) in b.reserved {
            self.t.reserve(of, name);
        }
        for (table, name) in b.non_nullable {
            self.t.set_non_nullable_in(table, name);
        }
        (self.escaped, self.assigned) = (b.escaped, b.assigned);

        let s = self.t.new_scope(root, Scope::NULL);
        self.global = s;
        self.put_scope(root, s, Str(0));
        use Native::*;
        for f in [
            ArrayFunction,
            BigIntObjectFunction,
            BooleanObjectFunction,
            DateFunction,
            FunctionFunction,
            GeneratorFunction,
            IterableFunction,
            IteratorFunction,
            NumberObjectFunction,
            ObjectFunction,
            RegExpFunction,
            StringObjectFunction,
            SymbolObjectFunction,
        ] {
            let f = self.t.native(f);
            let (i, p) = (self.t.instance_type(f), self.t.prototype(f));
            for (of, ty) in [(i, f), (p, p)] {
                let name = self.t.reference_name(of).expect("a built-in type has a name");
                self.t.declare(s, name, Node::NULL, ty, false);
            }
        }
        let undefined = self.t.ast.names.add(b"undefined");
        self.t.declare(s, undefined, Node::NULL, self.t.native(Void), false);
        for x in [
            "asyncDispose",
            "asyncIterator",
            "dispose",
            "hasInstance",
            "isConcatSpreadable",
            "iterator",
            "match",
            "replace",
            "species",
            "toPrimitive",
            "toStringTag",
            "unscopables",
        ] {
            let name = self.t.ast.names.add(format!("Symbol.{x}").as_bytes());
            let ty = self.t.make_known_symbol(name);
            self.t.declare(s, name, Node::NULL, ty, false);
        }
        self.gather_provides([externs, js]);
        self.order.push(s);
        self.build(root, s);
    }

    /// gatherAllProvides.
    fn gather_provides(&mut self, roots: [Node; 2]) {
        if self.modules.is_empty() {
            return;
        }
        let Types { ast, warnings, .. } = &mut self.t;
        for p in modules::provided_names(ast, &self.words, roots, warnings) {
            if p.initialized {
                continue;
            }
            let a = &self.t.ast;
            if !p.definition.is_null() {
                if a.is_expr_assign(p.definition) {
                    let lhs = a.first(a.first(p.definition));
                    if a.token(lhs) == NAME {
                        self.undeclared.insert(lhs);
                    }
                }
            } else if !p.first.is_null() && a.is_expr_call(p.first) && !p.legacy {
                self.provided.entry(p.first).or_default().push(p.name);
            }
            if p.explicit && !p.legacy {
                self.t.set_namespace(p.name, None);
            }
        }
    }

    fn put_scope(&mut self, root: Node, s: Scope, module: Str) {
        self.scopes.insert(root, s);
        if self.module_of.len() <= s.0 as usize {
            self.module_of.resize(s.0 as usize + 1, Str(0));
        }
        self.module_of[s.0 as usize] = module;
    }

    /// createScope: the scope with this root, which is made if it is not there.
    fn scope(&mut self, root: Node, parent: Scope) -> Scope {
        if let Some(&s) = self.scopes.get(&root) {
            return s;
        }
        let module = self.words.module_of(&self.t.ast, root);
        let a = &self.t.ast;
        if module.is_some() {
            self.t.reserve(root, self.words.exports);
        } else if a.token(root) == FUNCTION && self.words.is_bundle(a, a.parent(root)) {
            self.t.unreserve(root, self.words.exports);
        }
        let s = self.t.new_scope(root, parent);
        let of = module.unwrap_or(self.module_of[parent.0 as usize]);
        self.put_scope(root, s, of);
        self.build(root, s);
        self.order.push(s);
        s
    }

    /// The first walk of TypeInferencePass, which makes the scopes that are not there yet.
    fn make_scopes(&mut self, n: Node, mut s: Scope) {
        let t = self.t.ast.token(n);
        let mut c = self.t.ast.first(n);
        match t {
            CLASS => {
                self.make_scopes(self.t.ast.next(c), s);
                s = self.scope(n, s);
                c = self.t.ast.last(n);
            }
            CLASS_MEMBERS => {
                for m in self.t.ast.children(n).collect::<Vec<_>>() {
                    if matches!(self.t.ast.token(m), COMPUTED_PROP | COMPUTED_FIELD_DEF) {
                        self.make_scopes(self.t.ast.first(m), s);
                    }
                }
                for m in self.t.ast.children(n).collect::<Vec<_>>() {
                    match self.t.ast.token(m) {
                        COMPUTED_PROP => self.make_scopes(self.t.ast.last(m), s),
                        COMPUTED_FIELD_DEF => {
                            let of = self.scope(m, s);
                            if !self.t.ast.has_one_child(m) {
                                self.make_scopes(self.t.ast.last(m), of);
                            }
                        }
                        _ => self.make_scopes(m, s),
                    }
                }
                return;
            }
            FUNCTION | MODULE_BODY | MEMBER_FIELD_DEF => s = self.scope(n, s),
            _ if self.t.ast.creates_block_scope(n) => s = self.scope(n, s),
            _ => {}
        }
        if t == FUNCTION || self.t.ast.is_static_block(n) {
            self.to_infer.push(s);
        }
        while !c.is_null() {
            self.make_scopes(c, s);
            c = self.t.ast.next(c);
        }
    }

    /// resolveWeakImportsPreResolution.
    fn resolve_imports(&mut self) {
        for i in std::mem::take(&mut self.imports) {
            let (mut ty, mut inferred, mut typedef) = (self.t.native(Native::Unknown), true, Type::NULL);
            if let Some(&s) = self.scopes.get(&i.of) {
                let v = self.t.find(s, i.name);
                if v != 0 {
                    let v = *self.t.var(v);
                    (ty, inferred, typedef) = (v.ty, v.inferred, self.t.typedef_of(v.node));
                } else {
                    let of = self.type_through_namespace(s, i.name);
                    if !of.is_null() {
                        (ty, inferred) = (of, false);
                    }
                }
            }
            let name = self.t.ast.string(i.node);
            self.t.declare(i.scope, name, i.node, ty, inferred);
            if !typedef.is_null() {
                self.t.set_typedef(i.node, typedef);
                self.t.declare_type(i.scope, name, typedef);
            }
        }
    }
    /// getTypeThroughNamespace.
    fn type_through_namespace(&mut self, s: Scope, name: Str) -> Type {
        let Some(p) = self.t.ast.names.parts(name) else {
            let v = self.t.find(s, name);
            return if v == 0 { Type::NULL } else { self.t.var(v).ty };
        };
        let of = self.type_through_namespace(s, p.owner);
        let of = if of.is_null() { of } else { self.t.to_object(of) };
        if of.is_null() { of } else { self.t.property_type(of, p.last.into()) }
    }

    /// finishAndFreeze.
    fn finish(&mut self) {
        for n in std::mem::take(&mut self.unresolved) {
            let ty = self.t.resolve(self.t.node_type(n));
            self.t.set_node_type(n, ty);
        }
        for i in (0..self.order.len()).rev() {
            for v in self.t.vars_of(self.order[i]).collect::<Vec<_>>() {
                let ty = self.t.var(v).ty;
                if !ty.is_null() {
                    self.t.var_mut(v).ty = self.t.resolve(ty);
                }
            }
        }
    }

    /// getClosureNamespaceTypeFromCall: the name of the namespace, and the root of the scope that
    /// has it.
    fn import(&self, call: Node) -> Option<(Str, Node)> {
        let a = &self.t.ast;
        let name = a.string(a.second(call));
        let &Module { kind, root } = self.modules.get(&name)?;
        let script = a.token(root) == SCRIPT;
        if kind == Kind::Provide {
            return script.then(|| (name, a.grandparent(root)));
        }
        let body = if script { a.first(root) } else { a.last(a.second(root)) };
        (!script || a.token(body) == MODULE_BODY).then_some((self.words.exports, body))
    }
}
