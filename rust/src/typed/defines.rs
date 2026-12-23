//! ProcessDefines, the part that checks. The names with an @define come from the comments; no
//! other name is looked at, except those that the value of a define uses.
//! Not in it: the zones of Angular.
use super::Typed;
use crate::checks::Warning;
use crate::checks::metadata::is_valid_qualified_name;
use crate::globals::Globals;
use crate::jsdoc::{Doc, bit, prop};
use crate::names::Str;
use crate::node::{Ast, NOWHERE, Node};
use crate::token::Token::*;
use crate::types::Native;
use rustc_hash::{FxHashMap, FxHashSet};

struct Words {
    goog: Str,
    define: Str,
    closure_defines: Str,
}

struct Define {
    name: Str,
    global: u32,
    /// The use of the name that declares it.
    declaration: Node,
    /// The name or the assignment that has the value.
    parent: Node,
    value: Node,
}

pub const KNOWN: [&[u8]; 7] = [
    b"COMPILED",
    b"goog.DEBUG",
    b"$jscomp.ASSUME_ES5",
    b"$jscomp.ASSUME_ES6",
    b"$jscomp.ASSUME_ES2020",
    b"$jscomp.ISOLATE_POLYFILLS",
    b"$jscomp.INSTRUMENT_ASYNC_CONTEXT",
];

struct Defines<'a> {
    a: &'a mut Ast,
    g: &'a mut Globals,
    k: Words,
    externs_end: u32,
    calls: FxHashSet<Node>,
    all: Vec<Define>,
    by_name: FxHashMap<Str, usize>,
    /// Whether the value of a global constant can be the value of a define. In work: no.
    constants: FxHashMap<u32, bool>,
    out: Vec<Warning>,
}

/// Node.getLocation.
fn location(a: &Ast, n: Node) -> String {
    let at = a.place(n)[0];
    if at == NOWHERE {
        return "null:-1:-1".into();
    }
    let f = a.file_of(at);
    let (line, column) = f.line_column(at - f.base);
    format!("{}:{line}:{column}", f.name)
}

impl Defines<'_> {
    fn warn(&mut self, code: &'static str, node: Node, text: impl Into<String>) {
        self.out.push(Warning { pass: 0, code, node, text: text.into() });
    }

    fn is_define_call(&self, n: Node) -> bool {
        !n.is_null()
            && self.a.token(n) == CALL
            && self.a.is_qualified_as(self.a.first(n), &[self.k.define, self.k.goog])
    }

    fn is_from_externs(&self, n: Node) -> bool {
        let at = self.a.place(n)[0];
        at < self.externs_end
    }

    /// verifyGoogDefine.
    fn verify(&mut self, call: Node) -> bool {
        self.calls.insert(call);
        let a = &*self.a;
        let (mut p, arg) = (a.parent(call), a.second(call));
        let mut f = p;
        while !f.is_null() && a.token(f) != FUNCTION {
            f = a.parent(f);
        }
        if !f.is_null() {
            let text = "Closure primitive methods (goog.provide, goog.require, goog.define, etc) must be called at \
                        file scope.";
            self.warn("JSC_INVALID_CLOSURE_CALL_ERROR", call, text);
            return false;
        }
        if a.token(p) == ASSIGN && a.token(a.parent(p)) == EXPR_RESULT
            || a.token(p) == NAME && a.is_name_declaration(a.parent(p))
        {
            p = a.parent(p);
        } else {
            let text = "The result of a goog.define call must be assigned as an isolated statement.";
            self.warn("JSC_DEFINE_CALL_WITHOUT_ASSIGNMENT", call, text);
            return false;
        }
        let f = a.first(call);
        const METHOD: &str = "method \"goog.define\"";
        if arg.is_null() {
            self.warn("JSC_NULL_ARGUMENT_ERROR", f, format!("{METHOD} called without an argument"));
            return false;
        }
        if a.token(arg) != STRINGLIT {
            self.warn("JSC_INVALID_ARGUMENT_ERROR", f, format!("{METHOD} called with invalid argument"));
            return false;
        }
        if !self.is_from_externs(arg) {
            let value = a.next(arg);
            if value.is_null() {
                self.warn("JSC_NULL_ARGUMENT_ERROR", f, format!("{METHOD} called without an argument"));
                return false;
            }
            if !a.next(value).is_null() {
                self.warn("JSC_TOO_MANY_ARGUMENTS_ERROR", f, format!("{METHOD} called with more than one argument"));
                return false;
            }
        }
        let name = a.names.get(a.string(arg));
        if !is_valid_qualified_name(name) {
            let text = format!("\"{}\" is not a valid JS identifier name", a.names.text(a.string(arg)));
            self.warn("JSC_INVALID_DEFINE_NAME_ERROR", arg, text);
            return false;
        }
        let documented = if a.token(p) == EXPR_RESULT { a.first(p) } else { p };
        if !a.doc(documented).is_some_and(|d| a.docs.has(d, bit::DEFINE)) {
            self.warn("JSC_INVALID_MISSING_DEFINE_ANNOTATION", p, "Missing @define annotation");
            return false;
        }
        true
    }

    /// The names whose comment is the one of `n` and which it declares in the global scope.
    fn declared(&mut self, n: Node, d: Doc, out: &mut Vec<(u32, u32, Doc)>) {
        let mut stack = vec![n];
        while let Some(x) = stack.pop() {
            let a = &mut *self.a;
            if matches!(a.token(x), FUNCTION | CLASS) {
                stack.push(a.first(x));
                continue;
            }
            if matches!(a.token(x), NAME | GETPROP) && a.is_qualified_name(x) && a.best_doc(x) == Some(d) {
                let name = a.qualified_name(x);
                let g = self.g.find(&mut a.names, name);
                if g != 0 {
                    let r = self.g.refs_of(g).find(|&r| self.g.at(r).node == x);
                    if let Some(r) = r
                        && self.g.at(r).what.is_set_from_global()
                    {
                        out.push((g, r, d));
                    }
                }
            }
            if !matches!(a.token(x), GETPROP | OBJECTLIT) {
                stack.extend(self.a.children(x));
            }
        }
    }

    fn collect(&mut self, docs: &[(Node, Doc)], known: &mut FxHashSet<Doc>) {
        let mut found = vec![];
        for &(n, d) in docs {
            self.declared(n, d, &mut found);
        }
        // In the order of the names; of each, the first use that declares it.
        found.sort_unstable_by_key(|x| (x.0, x.1));
        found.dedup_by_key(|x| x.0);
        for (global, r, d) in found {
            known.insert(d);
            let a = &*self.a;
            let node = self.g.at(r).node;
            let p = a.parent(node);
            let parent = match a.token(p) {
                VAR | CONST => node,
                ASSIGN if a.first(p) == node => p,
                _ => Node::NULL,
            };
            let value = if parent.is_null() { parent } else { a.last(parent) };
            let name = if self.is_define_call(value) && self.verify(value) {
                self.a.string(self.a.second(value))
            } else {
                self.g.full_name(&mut self.a.names, global)
            };
            let mut sets = self.g.total_sets(global);
            let mut declaration = node;
            if let Some(&i) = self.by_name.get(&name) {
                declaration = self.all[i].declaration;
                sets += self.g.total_sets(self.all[i].global);
            } else {
                self.by_name.insert(name, self.all.len());
                self.all.push(Define { name, global, declaration, parent, value });
            }
            if sets > 1 {
                let at = location(self.a, declaration);
                let text = format!("@define {} has already been set at {at}.", self.a.names.text(name));
                let others: Vec<Node> =
                    self.g.refs_of(global).map(|r| self.g.at(r)).filter(|r| r.what.is_set()).map(|r| r.node).collect();
                for n in others.into_iter().filter(|&n| n != declaration) {
                    self.warn("JSC_NON_CONST_DEFINE", n, text.clone());
                }
            }
        }
    }

    /// getConstantDeclValue.
    fn constant_value(&self, n: Node) -> Node {
        let a = &*self.a;
        let p = a.parent(n);
        let is_const = || a.best_doc(n).is_some_and(|d| a.docs.is_constant(d));
        match (a.token(n), a.token(p)) {
            (NAME, CONST) => a.first(n),
            (NAME, VAR) if is_const() => a.first(n),
            (GETPROP, ASSIGN) if is_const() => a.next(n),
            _ => Node::NULL,
        }
    }

    /// validDefineValueExpressions has the node.
    fn is_valid_name(&mut self, n: Node) -> bool {
        let name = self.a.qualified_name(n);
        let g = self.g.find(&mut self.a.names, name);
        let r = if g == 0 { None } else { self.g.refs_of(g).map(|r| self.g.at(r)).find(|r| r.node == n) };
        let Some(r) = r else { return false };
        if self.all.iter().any(|d| d.global == g) {
            return !r.what.is_set();
        }
        if let Some(&v) = self.constants.get(&g) {
            return v;
        }
        let x = *self.g.name(g);
        if self.g.total_sets(g) != 1 || x.global_sets != 1 {
            return false;
        }
        self.constants.insert(g, false);
        let value = self.constant_value(self.g.at(x.declaration).node);
        let is_valid = self.is_valid(value);
        self.constants.insert(g, is_valid);
        is_valid
    }

    /// isValidDefineValue.
    fn is_valid(&mut self, n: Node) -> bool {
        if n.is_null() {
            return false;
        }
        let (first, last) = (self.a.first(n), self.a.last(n));
        match self.a.token(n) {
            STRINGLIT | NUMBER | TRUE | FALSE => true,
            AND | OR | COALESCE | ADD | BITAND | BITNOT | BITOR | BITXOR | DIV | EQ | EXPONENT | GE | GT | LE | LSH
            | LT | MOD | MUL | NE | RSH | SHEQ | SHNE | SUB | URSH => self.is_valid(first) && self.is_valid(last),
            HOOK => self.is_valid(first) && self.is_valid(self.a.next(first)) && self.is_valid(last),
            NOT | NEG | POS => self.is_valid(first),
            NAME | GETPROP if self.a.is_qualified_name(n) => self.is_valid_name(n),
            CALL if self.is_define_call(n) => self.a.child_count(n) != 3 || self.is_valid(last),
            _ => false,
        }
    }

    /// ClosureDefinesCollector.
    fn closure_defines(&mut self, names: &[Node], replacements: &mut FxHashMap<Str, Node>) {
        for &n in names {
            let a = &*self.a;
            let p = a.parent(n);
            let mut up = a.parent(p);
            if a.is_name_declaration(p) && a.first(p) == n && a.token(up) == SCRIPT {
                let value = a.first(n);
                if a.token(value) == OBJECTLIT {
                    for key in a.children(value).collect::<Vec<_>>() {
                        let value = self.a.first(key);
                        self.closure_define(key, value, p, replacements);
                    }
                }
            } else if a.token(p) == GETELEM && a.first(p) == n && a.token(up) == ASSIGN && a.first(up) == p {
                let assign = up;
                while a.token(up) == ASSIGN {
                    up = a.parent(up);
                }
                if a.token(up) == EXPR_RESULT && a.token(a.parent(up)) == SCRIPT {
                    let (key, value) = (a.second(p), a.second(assign));
                    self.closure_define(key, value, assign, replacements);
                }
            }
        }
    }
    fn closure_define(&mut self, key: Node, value: Node, at: Node, replacements: &mut FxHashMap<Str, Node>) {
        let a = &*self.a;
        let is_valid = match a.token(value) {
            STRINGLIT | NUMBER | TRUE | FALSE => true,
            NEG => a.token(a.first(value)) == NUMBER,
            _ => false,
        };
        if !is_valid || !matches!(a.token(key), STRING_KEY | STRINGLIT) {
            return self.warn("JSC_CLOSURE_DEFINES_ERROR", at, "Invalid CLOSURE_DEFINES definition");
        }
        let name = a.string(key);
        if let Some(old) = replacements.insert(name, value) {
            let (name, old) = (self.a.names.text(name), location(self.a, old));
            let text = format!("Multiple CLOSURE_DEFINES definitions for {name}. First occurrence: {old}");
            self.warn("JSC_CLOSURE_DEFINES_MULTIPLE", at, text);
        }
    }
}

impl Typed {
    /// ProcessDefines with Mode.CHECK.
    pub fn check_defines(&mut self, g: &mut Globals) -> Vec<Warning> {
        let root = self.t.scope_root(self.global);
        let js = self.t.ast.last(root);
        let a = &mut self.t.ast;
        let k = Words {
            goog: a.names.add(b"goog"),
            define: a.names.add(b"define"),
            closure_defines: a.names.add(b"CLOSURE_DEFINES"),
        };
        let (mut docs, mut calls, mut names) = (vec![], vec![], vec![]);
        for n in (1..a.len() as u32).map(Node) {
            if let Some(d) = a.doc(n)
                && a.docs.has(d, bit::DEFINE)
                && a.is_in_program(n)
            {
                docs.push((n, d));
            }
            match a.token(n) {
                CALL if a.is_qualified_as(a.first(n), &[k.define, k.goog]) && a.is_in_program(n) => calls.push(n),
                NAME if a.string(n) == k.closure_defines && a.is_in_program(n) => names.push(n),
                _ => {}
            }
        }
        let is_js = |a: &Ast, mut n: Node| {
            while a.token(n) != SCRIPT {
                n = a.parent(n);
            }
            a.parent(n) == js
        };
        names.retain(|&n| is_js(a, n));
        names.sort_by_key(|&n| a.place(n)[0]);
        let mut x = Defines {
            externs_end: self.t.externs_end,
            a,
            g,
            k,
            calls: FxHashSet::default(),
            all: vec![],
            by_name: FxHashMap::default(),
            constants: FxHashMap::default(),
            out: vec![],
        };
        x.closure_defines(&names, &mut self.closure_defines);
        let mut known = FxHashSet::default();
        x.collect(&docs, &mut known);

        // reportInvalidDefineLocations.
        for (n, d) in docs {
            if is_js(x.a, n) && known.insert(d) {
                let text = "@define must be initialized on a static qualified name in global or module scope";
                x.warn("JSC_INVALID_DEFINE_LOCATION", n, text);
            }
        }
        for n in calls {
            if !x.calls.contains(&n) && is_js(x.a, n) {
                x.verify(n);
            }
        }
        for n in names {
            let a = &*x.a;
            let p = a.parent(n);
            if a.is_name_declaration(p) || a.token(p) == GETELEM && a.token(a.parent(p)) == ASSIGN {
                let mut s = p;
                while !a.creates_scope(s) {
                    s = a.parent(s);
                }
                if a.token(s) != ROOT {
                    let text = "CLOSURE_DEFINES definition must be in top-level global scope";
                    x.warn("JSC_NON_GLOBAL_CLOSURE_DEFINES_ERROR", n, text);
                }
            }
        }

        // validateDefineDeclarations.
        let mut types = vec![];
        for i in 0..x.all.len() {
            let Define { name, declaration, parent, value, .. } = x.all[i];
            let at = [value, parent, declaration].into_iter().find(|n| !n.is_null()).expect("a declaration");
            let text = x.a.names.text(name);
            if !x.is_define_call(value) && !KNOWN.contains(&text.as_bytes()) && !text.starts_with("$jscomp.") {
                let text = format!(
                    "The const declaration for @define '{text}' must be initialized with a call to goog.define()."
                );
                x.warn("JSC_DEFINE_WITHOUT_GOOG_DEFINE", at, text);
            }
            if parent.is_null() || !x.is_from_externs(parent) && !x.is_valid(value) {
                x.warn("JSC_INVALID_DEFINE_VALUE", at, format!("invalid initialization value for @define {text}"));
            }
            types.push((declaration, x.a.best_doc(declaration)));
        }
        self.define_names.extend(x.all.iter().map(|d| d.name));
        let mut out = x.out;
        self.define_names.extend(KNOWN.map(|n| self.t.ast.names.add(n)));
        let primitive = self.t.native(Native::NumberStringBoolean);
        for (n, d) in types {
            let e = d.map_or(Node::NULL, |d| self.t.ast.docs.ty(d, prop::TYPE));
            let is_valid = !e.is_null() && {
                let ty = self.t.evaluate(e, self.global);
                !self.t.is_unknown(ty) && self.t.is_subtype(ty, primitive)
            };
            if !is_valid {
                let text = "@define tag only permits primitive types".into();
                out.push(Warning { pass: 0, code: "JSC_INVALID_DEFINE_TYPE", node: n, text });
            }
        }
        out
    }
}
