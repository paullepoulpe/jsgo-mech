//! The checks that go from node to node, in one walk: GatherGetterAndSetterProperties,
//! CheckTypeImportCodeReferences, VarCheck, StrictModeCheck, CheckSuper, CheckSideEffects and
//! CheckRegExp (without the syntax of regular expressions).
//!
//! Three of them only go through the program in Java, so the externs are unknown to them. The
//! externs come first in the walk: a global of the program that an extern has declared already is
//! in `also_declared`.
use super::references::declared_again;
use super::closure::Closure;
use super::metadata::Metadata;
use super::primitives::Primitives;
use super::{Known, Warning, pass};
use crate::effects::{Effects, is_simple_operator};
use crate::jsdoc::bit;
use crate::names::{Names, Str};
use crate::node::{Ast, Node, flag};
use crate::token::Token::*;
use crate::walk::{Found, VarKind, Visitor, Walk};
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Clone, Copy)]
pub struct Options {
    /// Reports the code without effect too (checkSuspiciousCode); it is always found.
    pub suspicious: bool,
}

pub const GETTER: u8 = 1;
pub const SETTER: u8 = 2;

/// What the later passes need.
#[derive(Default)]
pub struct Outcome {
    /// Properties with a getter or a setter anywhere.
    pub accessors: FxHashMap<Str, u8>,
    /// Names that VarCheck adds to the externs, and whether the program uses them.
    pub synthesized: Vec<(Str, bool)>,
    /// Declarations of a namespace in the externs that was there before.
    pub duplicates: Vec<Node>,
    /// Expressions without effect, which `protect` keeps.
    pub useless: Vec<Node>,
    /// The externs declare the function `protect` calls.
    pub has_preserve: bool,
    /// The types of goog.forwardDeclare.
    pub forward_declared: Vec<Str>,
    /// The program uses properties like RegExp.$1.
    pub regexp_globals: bool,
}

/// Where `super` is (the contexts of CheckSuper).
struct Context {
    node: Node,
    kind: Kind,
    first_call: Node,
    root_call: Node,
    this_before: Node,
    super_before: Node,
    is: u8,
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Nothing,
    Properties,
    Method,
    Constructor,
    /// An arrow function in a constructor, which is the context below it.
    Arrow,
}
const EXTENDS: u8 = 1;
const ELEMENTS: u8 = 2;
const MANY_CALLS: u8 = 4;
const RETURNS_VALUE: u8 = 8;
const RETURNS_EARLY: u8 = 16;

struct Checks<'a> {
    k: Known,
    options: Options,
    externs_end: u32,
    js: Node,
    in_js: bool,
    also_declared: FxHashMap<Str, Node>,
    undeclared: FxHashSet<Str>,
    /// Names used in the code, then the ones only the externs or the compiler need.
    used: Vec<Str>,
    needed: Vec<Str>,
    pure_externs: FxHashSet<Str>,
    /// By variable: whether it is from a goog.requireType.
    type_imports: Vec<bool>,
    contexts: Vec<Context>,
    keys: Vec<(Node, u32)>,
    out: &'a mut Vec<Warning>,
    found: Outcome,
}

const REQUIRED: [&str; 33] = [
    "AggregateError", "Array", "Error", "Float32Array", "Function", "Infinity", "Iterator", "JSCOMPILER_PRESERVE",
    "JSCompiler_renameProperty", "Map", "Math", "NaN", "Number", "Object", "Promise", "RangeError", "ReferenceError",
    "Reflect", "RegExp", "Set", "String", "SuppressedError", "Symbol", "TypeError", "WeakMap", "global", "globalThis",
    "isNaN", "parseFloat", "parseInt", "self", "undefined", "window",
];

pub fn check_names(ast: &mut Ast, root: Node, externs_end: u32, meta: &Metadata, options: Options, out: &mut Vec<Warning>) -> Outcome {
    let k = Known::new(ast);
    let required = REQUIRED.map(|s| ast.names.add(s.as_bytes()));
    let ast_js = ast.last(root);
    let c = Checks {
        k,
        options,
        externs_end,
        js: ast_js,
        in_js: false,
        also_declared: Default::default(),
        undeclared: Default::default(),
        used: vec![],
        needed: vec![],
        pure_externs: Default::default(),
        type_imports: vec![],
        contexts: vec![],
        keys: vec![],
        out,
        found: Outcome::default(),
    };
    let mut w = Walk::new(ast);
    let mut both = Both(c, Both(Closure::new(k, meta, ast_js), Primitives::new(k, meta, externs_end)));
    w.run(root, &mut both);
    let Both(mut c, Both(closure, mut primitives)) = both;
    c.out.extend(closure.out);
    c.out.append(&mut primitives.out);
    let globals: FxHashSet<Str> = w.vars_of(0).map(|v| v.name).collect();
    c.needed.extend(required.iter().filter(|s| !globals.contains(s) && !c.undeclared.contains(s)));
    let mut seen = FxHashSet::default();
    let needed: FxHashSet<Str> = c.needed.iter().copied().collect();
    // Java has the needs of the externs before it meets the first name.
    c.found.synthesized.extend(c.used.iter().filter(|s| !needed.contains(s)).map(|&s| (s, true)));
    c.found.synthesized.extend(c.needed.iter().filter(|&&s| seen.insert(s)).map(|&s| (s, false)));
    c.found.forward_declared = std::mem::take(&mut primitives.forward_declared);
    let found = c.found;
    primitives.apply(ast);
    found
}

/// Two visitors on one walk.
struct Both<A, B>(A, B);
impl<A: Visitor, B: Visitor> Visitor for Both<A, B> {
    fn enter_scope(&mut self, w: &mut Walk) {
        self.0.enter_scope(w);
        self.1.enter_scope(w);
    }
    fn exit_scope(&mut self, w: &mut Walk) {
        self.0.exit_scope(w);
        self.1.exit_scope(w);
    }
    fn should_traverse(&mut self, w: &mut Walk, n: Node) -> bool {
        self.0.should_traverse(w, n) && self.1.should_traverse(w, n)
    }
    fn visit(&mut self, w: &mut Walk, n: Node) {
        self.0.visit(w, n);
        self.1.visit(w, n);
    }
    fn redeclared(&mut self, w: &mut Walk, scope: u32, n: Node) {
        self.0.redeclared(w, scope, n);
        self.1.redeclared(w, scope, n);
    }
}

/// CheckSideEffects.protectSideEffects: JSCOMPILER_PRESERVE(n) for n.
pub fn protect(ast: &mut Ast, useless: &[Node]) {
    let name = ast.names.add(b"JSCOMPILER_PRESERVE");
    for &n in useless {
        let place = ast.place(n);
        let f = ast.make_string(NAME, name);
        ast.set(f, flag::IS_CONSTANT_NAME, true);
        let call = ast.make(CALL);
        ast.set(call, flag::FREE_CALL, true);
        ast.set_place(f, place);
        ast.set_place(call, place);
        ast.add_back(call, f);
        ast.replace(n, call);
        ast.add_back(call, n);
    }
}

fn is_type_import(a: &Ast, k: &Known, name: Node) -> bool {
    let p = a.parent(name);
    let d = if a.token(p) == STRING_KEY { a.grandparent(a.parent(p)) } else { p };
    if !a.is_name_declaration(d) || !a.has_one_child(d) {
        return false;
    }
    let value = a.last(a.first(d));
    !value.is_null() && a.token(value) == CALL && a.is_qualified_as(a.first(value), &[k.require_type, k.goog])
}

impl Visitor for Checks<'_> {
    fn enter_scope(&mut self, w: &mut Walk) {
        for i in self.type_imports.len()..w.vars.len() {
            let v = w.vars[i];
            self.type_imports.push(v.kind == VarKind::Declared && is_type_import(w.ast, &self.k, v.node));
        }
    }

    fn redeclared(&mut self, w: &mut Walk, scope: u32, n: Node) {
        self.redeclare(w, scope, n)
    }

    fn should_traverse(&mut self, w: &mut Walk, n: Node) -> bool {
        if n == self.js {
            self.in_js = true;
            self.open(n, Kind::Nothing);
        }
        if self.in_js {
            match w.ast.token(n) {
                FUNCTION => self.open_function(w.ast, n),
                MEMBER_FIELD_DEF => self.open(n, Kind::Properties),
                BLOCK if w.ast.is_static_block(n) => self.open(n, Kind::Properties),
                _ => {}
            }
        }
        true
    }

    fn visit(&mut self, w: &mut Walk, n: Node) {
        match w.ast.token(n) {
            NAME if w.ast.string(n) != Names::EMPTY => self.name(w, n),
            GETPROP if self.in_js => self.property(w.ast, n),
            CALL => {
                self.accessor_call(w.ast, n);
                if self.in_js && w.ast.token(w.ast.first(n)) == SUPER {
                    self.super_call(w.ast, w.ast.first(n));
                }
            }
            GETTER_DEF => self.accessor(w.ast.string(n), GETTER),
            SETTER_DEF => self.accessor(w.ast.string(n), SETTER),
            ASSIGN => {
                let target = w.ast.first(n);
                if w.ast.token(target) == NAME {
                    let s = w.ast.string(target);
                    if s == self.k.arguments {
                        let text = "the \"arguments\" object cannot be reassigned in strict mode";
                        self.strict("JSC_ARGUMENTS_ASSIGNMENT", n, text.into());
                    } else if s == self.k.eval {
                        let text = "the \"eval\" object cannot be reassigned in strict mode";
                        self.strict("JSC_EVAL_ASSIGNMENT", n, text.into());
                    }
                }
            }
            // VarCheck has declared every name by now.
            DELPROP if w.ast.token(w.ast.first(n)) == NAME => {
                let text = "variables, functions, and arguments cannot be deleted in strict mode";
                self.strict("JSC_DELETE_VARIABLE", n, text.into());
            }
            OBJECTLIT => self.members(w.ast, n),
            CLASS => self.members(w.ast, w.ast.last(n)),
            WITH => {
                if !w.ast.doc(n).is_some_and(|d| w.ast.docs.suppressions(d).any(|s| s == self.k.with)) {
                    let text = "The with statement cannot be used in strict mode.";
                    self.strict("JSC_USE_OF_WITH", n, text.into());
                }
            }
            FUNCTION if !self.in_js => {
                if w.ast.best_doc(n).is_some_and(|d| w.ast.docs.has(d, bit::NOSIDEEFFECTS)) {
                    let name = w.ast.name_of(n);
                    self.pure_externs.insert(name);
                }
            }
            _ if !self.in_js => {}
            SUPER => self.super_use(w.ast, n),
            THIS => {
                let c = self.contexts.last_mut().expect("a context");
                if c.kind == Kind::Constructor && c.first_call.is_null() {
                    c.this_before = n;
                }
            }
            RETURN => {
                let c = self.contexts.last_mut().expect("a context");
                if !w.ast.first(n).is_null() {
                    c.is |= RETURNS_VALUE;
                }
                if c.root_call.is_null() {
                    c.is |= RETURNS_EARLY;
                }
            }
            EXPR_RESULT => self.unused(w, w.ast.first(n)),
            BLOCK => {
                let mut c = w.ast.first(n);
                while !c.is_null() {
                    self.unused(w, c);
                    c = w.ast.next(c);
                }
            }
            FOR => {
                let (first, second) = (w.ast.first(n), w.ast.second(n));
                self.unused(w, first);
                self.unused(w, w.ast.next(second));
            }
            COMMA => {
                let first = w.ast.first(n);
                if !w.ast.is_result_used(first) {
                    self.unused(w, first);
                }
            }
            _ => {}
        }
        if self.contexts.last().is_some_and(|c| c.node == n) {
            self.close(w.ast);
        }
    }
}

// --- VarCheck

impl Checks<'_> {
    fn warn(&mut self, pass: u8, code: &'static str, node: Node, text: String) {
        self.out.push(Warning { pass, code, node, text });
    }
    fn strict(&mut self, code: &'static str, n: Node, text: String) {
        self.warn(pass::STRICT, code, n, text);
    }

    fn name(&mut self, w: &mut Walk, n: Node) {
        let a = &*w.ast;
        let s = a.string(n);
        let found = w.var(s);
        let p = a.parent(n);
        if !self.in_js {
            if s == self.k.preserve {
                self.found.has_preserve = true;
            }
            self.extern_name(w, n, found);
        }
        if found == Found::Nothing && !self.undeclared.contains(&s) && !is_elsewhere(a, n) {
            self.undeclared.insert(s);
            self.used.push(s);
            if a.token(p) != TYPEOF && s != self.k.unaware {
                let text = format!("variable {} is undeclared", a.names.text(s));
                self.warn(pass::VARS, "JSC_UNDEFINED_VARIABLE", n, text);
            }
        }
        if !self.in_js {
            return;
        }
        if let Found::Var(v) = found {
            let mut of = w.vars[v as usize].node;
            let mut import = self.type_imports[v as usize];
            if v < w.vars_of_global() && a.is_extern(of, self.externs_end) {
                of = self.also_declared.get(&s).copied().unwrap_or(Node::NULL);
                import = !of.is_null() && is_type_import(a, &self.k, of);
            }
            if import && of != n {
                let text = format!(
                    "Cannot reference goog.requireType()'d name {} outside of a type annotation.",
                    a.names.text(s)
                );
                self.warn(pass::TYPE_IMPORT, "JSC_TYPE_IMPORT_CODE_REFERENCE", n, text);
            }
        }
        if s == self.k.regexp && !self.is_known_in_js(w, s) {
            self.regexp(a, n);
        }
        let first = a.first(p) == n;
        let declared = match a.token(p) {
            LET | CONST | VAR | CATCH => true,
            FUNCTION => first,
            PARAM_LIST => a.token(a.parent(p)) == FUNCTION,
            _ => false,
        };
        if declared && s == self.k.eval {
            self.strict("JSC_EVAL_DECLARATION", n, "\"eval\" cannot be redeclared in strict mode".into());
        } else if declared && s == self.k.arguments {
            self.strict("JSC_ARGUMENTS_DECLARATION", n, "\"arguments\" cannot be redeclared in strict mode".into());
        }
    }

    /// Whether the program itself declares the name.
    fn is_known_in_js(&self, w: &Walk, s: Str) -> bool {
        match w.var(s) {
            Found::Nothing => false,
            Found::Arguments(_) => true,
            Found::Var(v) => {
                let v = w.vars[v as usize];
                v.scope != 0
                    || v.kind != VarKind::Declared
                    || !w.ast.is_extern(v.node, self.externs_end)
                    || self.also_declared.contains_key(&s)
            }
        }
    }

    /// NameRefInExternsCheck.
    fn extern_name(&mut self, w: &Walk, n: Node, found: Found) {
        let a = &*w.ast;
        let s = a.string(n);
        let (p, up) = (a.parent(n), a.grandparent(n));
        let unknown = match found {
            Found::Nothing => true,
            Found::Arguments(_) => false,
            Found::Var(v) => {
                let v = w.vars[v as usize];
                v.kind == VarKind::GoogNamespace || !a.is_extern(v.node, self.externs_end)
            }
        };
        match a.token(p) {
            VAR | LET | CONST | FUNCTION | CLASS | PARAM_LIST | DEFAULT_VALUE | ITER_REST | OBJECT_REST
            | ARRAY_PATTERN => return,
            STRING_KEY if a.token(up) == OBJECT_PATTERN => return,
            GETPROP => {
                if unknown && !a.is_qualified_as(p, &[self.k.forward_declare, self.k.goog]) {
                    let text = format!("name {} is not defined in the externs.", a.names.text(s));
                    self.warn(pass::VARS, "JSC_UNDEFINED_EXTERN_VAR_ERROR", n, text);
                    self.needed.push(s);
                }
                return;
            }
            ASSIGN if a.last(p) == n && a.is_qualified_name(a.first(p)) => return,
            NAME if a.is_name_declaration(up) => return,
            OR if a.is_namespace_declaration(up, true) => return,
            _ => {}
        }
        let text = format!(
            "accessing name {} in externs has no effect. Perhaps you forgot to add a var keyword?",
            a.names.text(s)
        );
        self.warn(pass::VARS, "JSC_NAME_REFERENCE_IN_EXTERNS", n, text);
        if unknown {
            self.needed.push(s);
        }
    }

    /// RedeclarationCheckHandler.
    fn redeclare(&mut self, w: &mut Walk, scope: u32, n: Node) {
        let a = &*w.ast;
        let name = a.string(n);
        let first = match w.var(name) {
            Found::Var(v) if w.vars[v as usize].kind == VarKind::Declared => w.vars[v as usize].node,
            _ => Node::NULL,
        };
        if scope == 0 && !a.is_extern(n, self.externs_end) && a.is_extern(first, self.externs_end) {
            self.also_declared.entry(name).or_insert(n);
        }
        let p = a.declaring_parent(n);
        let of = if first.is_null() { ROOT } else { a.token(a.declaring_parent(first)) };
        let block_scoped = matches!(a.token(p), CLASS | CONST | LET)
            || matches!(of, CLASS | CONST | LET)
            || (of == FUNCTION && scope != 0 && a.token(p) == FUNCTION);
        if block_scoped {
            let text = format!(
                "Block-scoped variable {} declared more than once. First occurrence: {}",
                a.names.text(name),
                a.location(first)
            );
            return self.warn(pass::VARS, "JSC_BLOCK_SCOPED_DECL_MULTIPLY_DECLARED_ERROR", n, text);
        }
        if scope == 0 {
            if of == CATCH && a.token(p) == CATCH {
                return;
            }
            if a.is_extern_namespace(n, self.externs_end) {
                return self.found.duplicates.push(p);
            }
            if !a.is_suppressed(first, &[self.k.duplicate, self.k.check_types, self.k.missing_sources]) {
                let text = declared_again(a, name, first);
                self.warn(pass::VARS, "JSC_VAR_MULTIPLY_DECLARED_ERROR", n, text);
            }
        } else if name == self.k.arguments && !a.is_name_declaration(a.parent(n)) {
            let text = "Shadowing \"arguments\" is not allowed";
            self.warn(pass::VARS, "JSC_VAR_ARGUMENTS_SHADOWED_ERROR", n, text.into());
        }
    }

    // --- CheckRegExp

    fn regexp(&mut self, a: &Ast, n: Node) {
        let p = a.parent(n);
        let first = a.first(p) == n;
        let fine = match a.token(p) {
            NEW | CALL => first,
            INSTANCEOF => !first,
            EQ | NE | SHEQ | SHNE | CASE => true,
            GETPROP => {
                first
                    && !matches!(
                        a.names.get(a.string(p)),
                        b"$1" | b"$2" | b"$3" | b"$4" | b"$5" | b"$6" | b"$7" | b"$8" | b"$9" | b"$_" | b"$input"
                            | b"input" | b"lastMatch" | b"lastParen" | b"leftContext" | b"rightContext" | b"global"
                            | b"ignoreCase" | b"lastIndex" | b"multiline" | b"source"
                    )
            }
            _ => false,
        };
        if !fine {
            let text = "References to the global RegExp object prevents optimization of regular expressions.";
            self.warn(pass::REGEXP, "JSC_REGEXP_REFERENCE", n, text.into());
            self.found.regexp_globals = true;
        }
    }

    // --- StrictModeCheck

    fn property(&mut self, a: &Ast, n: Node) {
        let s = a.string(n);
        if (s != self.k.callee && s != self.k.caller) || !a.is_name_of(a.first(n), self.k.arguments) {
            return;
        }
        if s == self.k.callee {
            let text = "\"arguments.callee\" cannot be used in strict mode";
            self.strict("JSC_ARGUMENTS_CALLEE_FORBIDDEN", n, text.into());
        } else {
            let text = "\"arguments.caller\" cannot be used in strict mode";
            self.strict("JSC_ARGUMENTS_CALLER_FORBIDDEN", n, text.into());
        }
    }

    /// checkObjectLiteralOrClass.
    fn members(&mut self, a: &Ast, n: Node) {
        self.keys.clear();
        for c in a.children(n) {
            let t = a.token(c);
            if matches!(t, EMPTY | COMPUTED_PROP | OBJECT_SPREAD | COMPUTED_FIELD_DEF | BLOCK) {
                continue;
            }
            let key = a.string(c).0 << 2 | (a.is_static(c) as u32) << 1;
            if t != SETTER_DEF {
                self.keys.push((c, key));
            }
            if t != GETTER_DEF {
                self.keys.push((c, key | 1));
            }
        }
        if self.keys.len() < 2 {
            return;
        }
        // Java goes backwards: every one but the last of its name is a duplicate.
        let mut keys = std::mem::take(&mut self.keys);
        keys.sort_by_key(|k| k.1);
        for pair in keys.windows(2).filter(|p| p[0].1 == p[1].1) {
            let text = format!(
                "Class or object literal contains duplicate member \"{}\". In non-strict code, the last duplicate \
                 will overwrite the others.",
                a.names.text(a.string(pair[0].0))
            );
            self.strict("JSC_DUPLICATE_MEMBER", pair[0].0, text);
        }
        self.keys = keys;
    }

    // --- GatherGetterAndSetterProperties

    fn accessor(&mut self, name: Str, kind: u8) {
        *self.found.accessors.entry(name).or_default() |= kind;
    }
    fn accessor_call(&mut self, a: &Ast, n: Node) {
        let f = a.first(n);
        if a.token(f) != GETPROP {
            return;
        }
        let s = a.string(f);
        let k = self.k;
        if s != k.define_property && s != k.define_properties && s != k.create {
            return;
        }
        let object = a.first(f);
        let is_object = a.is_name_of(object, k.object)
            || a.is_qualified_as(object, &[k.object, k.global, k.jscomp])
            || a.is_qualified_as(object, &[k.object, k.jscomp_global]);
        if !is_object || a.child_count(n) != if s == k.define_property { 4 } else { 3 } {
            return;
        }
        let args = a.next(a.next(f));
        if s == k.define_property {
            if a.token(args) == STRINGLIT {
                self.descriptor(a, a.string(args), a.next(args));
            }
        } else if a.token(args) == OBJECTLIT {
            for c in a.children(args).filter(|&c| a.token(c) == STRING_KEY) {
                self.descriptor(a, a.string(c), a.first(c));
            }
        }
    }
    fn descriptor(&mut self, a: &Ast, name: Str, d: Node) {
        if a.token(d) != OBJECTLIT {
            return;
        }
        for c in a.children(d).filter(|&c| matches!(a.token(c), STRING_KEY | MEMBER_FUNCTION_DEF)) {
            if a.string(c) == self.k.get {
                self.accessor(name, GETTER);
            } else if a.string(c) == self.k.set {
                self.accessor(name, SETTER);
            }
        }
    }

    // --- CheckSideEffects

    /// For an expression or a statement whose result is not used, and the parts of it that are the
    /// result.
    fn unused(&mut self, w: &mut Walk, n: Node) {
        let a = &*w.ast;
        let t = a.token(n);
        match t {
            EMPTY | EXPR_RESULT | BLOCK => return,
            COMMA => return self.unused(w, a.last(n)),
            HOOK => {
                let second = a.second(n);
                let third = a.next(second);
                self.unused(w, second);
                self.unused(w, third);
            }
            AND | OR | COALESCE => self.unused(w, a.last(n)),
            CAST => self.unused(w, a.first(n)),
            _ => {}
        }
        let a = &*w.ast;
        if t == VOID || (a.doc(n).is_some() && a.is_qualified_name(n)) {
            return;
        }
        let simple = is_simple_operator(t) || matches!(t, GETPROP | GETELEM);
        if simple || !(Effects { ast: a, regexps: false, colors: &[] }).may_have(n) {
            if self.options.suspicious {
                let text = match t {
                    STRINGLIT | TEMPLATELIT => "Is there a missing '+' on the previous line?".into(),
                    _ if simple => {
                        format!("The result of the '{}' operator is not being used.", t.name().to_lowercase())
                    }
                    _ => "This code lacks side-effects. Is there a bug?".into(),
                };
                self.warn(pass::EFFECTS, "JSC_USELESS_CODE", n, format!("Suspicious code. {text}"));
            }
            if !a.is_statement(n) {
                self.found.useless.push(n);
            }
        } else if t == CALL && !self.pure_externs.is_empty() {
            let mut root = a.first(n);
            if !matches!(a.token(root), NAME | GETPROP) {
                return;
            }
            let name = w.ast.qualified_name(root);
            if name == Names::EMPTY || !self.pure_externs.contains(&name) {
                return;
            }
            while w.ast.token(root) == GETPROP {
                root = w.ast.first(root);
            }
            if w.ast.token(root) == NAME && self.is_known_in_js(w, w.ast.string(root)) {
                return;
            }
            self.found.useless.push(n);
            if self.options.suspicious {
                let text = format!(
                    "Suspicious code. The result of the extern function call '{}' is not being used.",
                    w.ast.names.text(name)
                );
                self.warn(pass::EFFECTS, "JSC_USELESS_CODE", n, text);
            }
        }
    }
}

/// isNonlocalModuleExportName.
fn is_elsewhere(a: &Ast, n: Node) -> bool {
    let p = a.parent(n);
    match a.token(p) {
        IMPORT_SPEC => a.first(p) == n,
        EXPORT_SPEC => a.first(p) != n || !a.second(a.grandparent(p)).is_null(),
        _ => false,
    }
}

// --- CheckSuper

impl Checks<'_> {
    fn open(&mut self, node: Node, kind: Kind) {
        let no = Node::NULL;
        self.contexts.push(Context {
            node,
            kind,
            first_call: no,
            root_call: no,
            this_before: no,
            super_before: no,
            is: 0,
        });
    }
    fn open_function(&mut self, a: &Ast, n: Node) {
        if a.is_method(n) {
            let member = a.parent(n);
            if !a.is_constructor_member(member, self.k.constructor) {
                return self.open(n, Kind::Method);
            }
            self.open(n, Kind::Constructor);
            let class = a.grandparent(member);
            let elements = a.children(a.last(class)).any(|c| {
                !a.is_static(c)
                    && (matches!(a.token(c), MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF)
                        || a.has(c, flag::PRIVATE_IDENTIFIER))
            });
            let c = self.contexts.last_mut().expect("a context");
            c.is = (a.token(a.second(class)) != EMPTY) as u8 * EXTENDS | elements as u8 * ELEMENTS;
        } else if !a.has(n, flag::ARROW_FN) {
            self.open(n, Kind::Nothing);
        } else if self.contexts.last().is_some_and(|c| c.kind == Kind::Constructor) {
            self.open(n, Kind::Arrow);
        }
    }

    fn super_use(&mut self, a: &Ast, n: Node) {
        let p = a.parent(n);
        if a.first(p) == n && a.token(p) == CALL {
            return;
        }
        if a.first(p) != n || !a.is_normal_get(p) {
            let text = "'super' may only be used in a call or property access";
            return self.warn(pass::SUPER, "JSC_INVALID_SUPER_USAGE", n, text.into());
        }
        let last = self.contexts.len() - 1;
        match self.contexts[last].kind {
            Kind::Nothing => {
                let text = "'super' may only be accessed within a method";
                self.warn(pass::SUPER, "JSC_INVALID_SUPER_ACCESS", n, text.into());
            }
            Kind::Properties | Kind::Method => {}
            kind => {
                let c = &mut self.contexts[last - (kind == Kind::Arrow) as usize];
                if c.first_call.is_null() {
                    c.super_before = n;
                }
            }
        }
    }

    /// n is the `super` of super().
    fn super_call(&mut self, a: &Ast, n: Node) {
        let last = self.contexts.len() - 1;
        let c = &mut self.contexts[last];
        match c.kind {
            Kind::Constructor => {
                if c.first_call.is_null() {
                    c.first_call = n;
                } else {
                    c.is |= MANY_CALLS;
                }
                let call = a.parent(n);
                if c.root_call.is_null()
                    && a.parent(a.enclosing_statement(call)) == a.last(c.node)
                    && runs_once(a, call)
                {
                    c.root_call = n;
                }
            }
            Kind::Arrow => {
                let c = &mut self.contexts[last - 1];
                for call in [&mut c.first_call, &mut c.root_call] {
                    if call.is_null() {
                        *call = n;
                    }
                }
                let text = "closure-compiler does not allow calls to `super()` in arrow functions";
                self.warn(pass::SUPER, "JSC_SUPER_CALL_IN_ARROW", n, text.into());
            }
            Kind::Method => {
                let member = a.parent(c.node);
                let of_class = a.token(a.parent(member)) == CLASS_MEMBERS;
                if of_class && a.token(member) != COMPUTED_PROP {
                    let name = a.names.text(a.string(member));
                    let text = format!("super() not allowed here. Did you mean super.{name}?");
                    return self.warn(pass::SUPER, "JSC_INVALID_SUPER_CALL_WITH_SUGGESTION", n, text);
                }
                self.invalid_call(n);
            }
            _ => self.invalid_call(n),
        }
    }
    fn invalid_call(&mut self, n: Node) {
        let text = "super() not allowed except in the constructor of a subclass";
        self.warn(pass::SUPER, "JSC_INVALID_SUPER_CALL", n, text.into());
    }

    fn close(&mut self, a: &Ast) {
        let c = self.contexts.pop().expect("a context");
        if c.kind != Kind::Constructor {
            return;
        }
        if c.is & EXTENDS == 0 {
            if !c.first_call.is_null() {
                self.invalid_call(c.first_call);
            }
            return;
        }
        let member = a.parent(c.node);
        if c.first_call.is_null() {
            if c.is & RETURNS_VALUE != 0 {
                let text = "constructor returns a value without calling super()";
                self.warn(pass::SUPER, "JSC_RETURN_WITHOUT_CALL_TO_SUPER", member, text.into());
            } else {
                let text = "constructor is missing a call to super()";
                self.warn(pass::SUPER, "JSC_MISSING_CALL_TO_SUPER", member, text.into());
            }
        } else if c.is & ELEMENTS != 0 && (c.root_call.is_null() || c.is & (RETURNS_EARLY | MANY_CALLS) != 0) {
            let text = "constructor of a class with instance fields or private members must call super() \
                        unconditionally once in a root-level statement before any return";
            self.warn(pass::SUPER, "JSC_MISSING_ROOT_LEVEL_CALL_TO_SUPER", member, text.into());
        }
        if !c.this_before.is_null() {
            let text = "cannot access this before calling super()";
            self.warn(pass::SUPER, "JSC_THIS_BEFORE_SUPER", c.this_before, text.into());
        }
        if !c.super_before.is_null() {
            let text = "cannot access super properties before calling super()";
            self.warn(pass::SUPER, "JSC_SUPER_ACCESS_BEFORE_SUPER_CONSTRUCTOR", c.super_before, text.into());
        }
    }
}

/// isExecutedExactlyOnce.
fn runs_once(a: &Ast, mut n: Node) -> bool {
    loop {
        let p = a.parent(n);
        match a.token(p) {
            IF | HOOK | AND | OR | COALESCE | ASSIGN_OR | ASSIGN_AND | ASSIGN_COALESCE | OPTCHAIN_GETELEM
            | OPTCHAIN_CALL | DEFAULT_VALUE | FOR
                if a.first(p) != n =>
            {
                return false;
            }
            FOR_IN | FOR_OF | FOR_AWAIT_OF if a.second(p) != n => return false,
            TRY if a.child_count(p) != 3 || a.last(p) != n => return false,
            WHILE | DO | CASE | DEFAULT_CASE => return false,
            SCRIPT | FUNCTION => return true,
            _ => {}
        }
        n = p;
    }
}
