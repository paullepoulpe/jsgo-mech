//! ProcessClosureProvidesAndRequires: goog.provide becomes the objects that it makes.
//!
//! Only statements outside of functions count, so only they are looked at.
//! Not in it: to keep goog.provide (for bundles).
use crate::chunks::Chunk;
use crate::colors::Color;
use crate::names::Str;
use crate::node::{Node, flag};
use crate::program::Program;
use crate::token::Token::*;
use rustc_hash::FxHashMap;

struct Provided {
    name: Str,
    /// The first goog.provide that needs it; null for `goog`.
    first: Node,
    explicit: Node,
    /// The statement that gives it a value.
    definition: Node,
    /// What stands for it at the end.
    replacement: Node,
    first_chunk: Chunk,
    chunk: Option<Chunk>,
    has_value: bool,
}

struct Words {
    goog: Str,
    provide: Str,
    require: Str,
    require_type: Str,
    forward: Str,
}

struct Provides<'a> {
    p: &'a mut Program,
    k: Words,
    all: Vec<Provided>,
    by_name: FxHashMap<Str, u32>,
    remove: Vec<Node>,
    chunk: Chunk,
    is_extern: bool,
}

/// Runs the pass; exportSymbol keeps the names of the variables it is for.
pub fn rewrite_provides(p: &mut Program) {
    let names = &mut p.ast.names;
    let k = Words {
        goog: names.add(b"goog"),
        provide: names.add(b"provide"),
        require: names.add(b"require"),
        require_type: names.add(b"requireType"),
        forward: names.add(b"forwardDeclare"),
    };
    let export = names.add(b"exportSymbol");
    let a = &mut p.ast;
    for n in (1..a.len() as u32).map(Node) {
        if a.token(n) == CALL && a.is_qualified_as(a.first(n), &[export, k.goog]) {
            let arg = a.second(n);
            if !arg.is_null() && a.token(arg) == STRINGLIT && a.is_in_program(n) {
                let name = a.string(arg);
                let root = a.names.parts(name).map_or(name, |p| p.root);
                p.exported.insert(root);
            }
        }
    }
    let goog = k.goog;
    let (externs, js) = (p.externs, p.js);
    let mut x = Provides {
        p,
        k,
        all: vec![],
        by_name: FxHashMap::default(),
        remove: vec![],
        chunk: Chunk(0),
        is_extern: true,
    };
    x.add(goog, Node::NULL, None);
    for root in [externs, js] {
        x.is_extern = root == externs;
        let mut s = x.p.ast.first(root);
        while !s.is_null() {
            x.chunk = x.p.chunk(s);
            x.statements(s, true);
            s = x.p.ast.next(s);
        }
    }
    for i in 0..x.all.len() {
        x.replace(i);
    }
    for n in x.remove {
        x.p.ast.detach(n);
    }
}

impl Provides<'_> {
    fn add(&mut self, name: Str, first: Node, chunk: Option<Chunk>) -> usize {
        self.by_name.insert(name, self.all.len() as u32);
        self.all.push(Provided {
            name,
            first,
            explicit: Node::NULL,
            definition: Node::NULL,
            replacement: Node::NULL,
            first_chunk: chunk.unwrap_or(Chunk(0)),
            chunk,
            has_value: false,
        });
        self.all.len() - 1
    }
    fn update_chunk(&mut self, i: usize) {
        let c = &mut self.all[i].chunk;
        // The externs are in no chunk.
        if !self.is_extern {
            *c = Some(c.map_or(self.chunk, |c| self.p.chunks.common(c, self.chunk)));
        }
    }

    fn statements(&mut self, of: Node, is_global: bool) {
        let mut n = self.p.ast.first(of);
        while !n.is_null() {
            let a = &mut self.p.ast;
            match a.token(n) {
                EXPR_RESULT => {
                    let e = a.first(n);
                    if a.token(e) == CALL {
                        self.call(n, e);
                    } else {
                        let of = if a.token(e) == ASSIGN { a.first(e) } else { e };
                        if (of != e || self.is_extern) && a.is_qualified_name(of) {
                            let name = a.qualified_name(of);
                            self.define(name, n);
                        }
                    }
                }
                VAR => self.declaration(n),
                LET | CONST if is_global => self.declaration(n),
                IF | FOR | WHILE | DO | TRY | SWITCH | SWITCH_BODY | WITH | LABEL | BLOCK | CATCH | CASE
                | DEFAULT_CASE | FOR_IN | FOR_OF | FOR_AWAIT_OF => {
                    let stays = is_global && !a.creates_block_scope(n);
                    self.statements(n, stays);
                }
                _ => {}
            }
            n = self.p.ast.next(n);
        }
    }
    fn declaration(&mut self, n: Node) {
        let mut x = self.p.ast.first(n);
        while !x.is_null() {
            if self.p.ast.token(x) == NAME {
                self.define(self.p.ast.string(x), n);
            }
            x = self.p.ast.next(x);
        }
    }
    fn define(&mut self, name: Str, n: Node) {
        if let Some(&i) = self.by_name.get(&name) {
            let i = i as usize;
            if self.all[i].definition.is_null() || self.p.ast.token(n) != EXPR_RESULT {
                self.all[i].definition = n;
                self.update_chunk(i);
            }
        }
    }

    fn call(&mut self, statement: Node, call: Node) {
        let a = &self.p.ast;
        let (f, arg) = (a.first(call), a.second(call));
        if a.token(f) != GETPROP
            || !a.is_name_of(a.first(f), self.k.goog)
            || arg.is_null()
            || a.token(arg) != STRINGLIT
            || !a.next(arg).is_null()
        {
            return;
        }
        let what = a.string(f);
        if what == self.k.require || what == self.k.require_type || what == self.k.forward {
            self.remove.push(statement);
        } else if what == self.k.provide {
            self.provide(statement, call, a.string(arg));
        }
    }
    fn provide(&mut self, statement: Node, call: Node, name: Str) {
        let i = if let Some(&i) = self.by_name.get(&name) {
            let i = i as usize;
            if !self.all[i].explicit.is_null() {
                return;
            }
            self.update_chunk(i);
            i
        } else {
            self.prefixes(statement, name);
            let i = self.add(name, statement, Some(self.chunk));
            self.all[i].has_value = self.p.is_provided_already(self.p.ast.best_doc(call));
            i
        };
        self.all[i].explicit = statement;
    }
    fn prefixes(&mut self, statement: Node, name: Str) {
        let Some(p) = self.p.ast.names.parts(name) else { return };
        self.prefixes(statement, p.owner);
        match self.by_name.get(&p.owner) {
            Some(&i) => self.update_chunk(i as usize),
            None => {
                self.add(p.owner, statement, Some(self.chunk));
            }
        }
    }

    fn replace(&mut self, i: usize) {
        let Provided { first, explicit, definition, has_value, .. } = self.all[i];
        if first.is_null() {
            self.all[i].replacement = definition;
            return;
        }
        if !definition.is_null() && !explicit.is_null() {
            self.all[i].replacement = definition;
            let a = &mut self.p.ast;
            let e = a.first(definition);
            if a.token(definition) == EXPR_RESULT && a.token(e) == ASSIGN {
                let name = a.first(e);
                if a.token(name) == NAME {
                    self.all[i].replacement = self.to_var(definition, e, name);
                } else {
                    a.set(definition, flag::IS_NAMESPACE, true);
                }
            }
        } else if !has_value {
            self.make_object(i);
        }
        if !explicit.is_null() {
            self.p.ast.detach(explicit);
        }
    }
    fn to_var(&mut self, statement: Node, assign: Node, name: Node) -> Node {
        let a = &mut self.p.ast;
        let value = a.next(name);
        a.detach(name);
        a.detach(value);
        let var = a.make(VAR);
        a.set_place(var, a.place(statement));
        a.add_back(name, value);
        a.add_back(var, name);
        if let Some(d) = a.doc(assign) {
            a.set_doc(var, d);
        }
        a.set(var, flag::IS_NAMESPACE, true);
        a.replace(statement, var);
        var
    }
    /// createNamespaceInitialization and what it calls.
    fn make_object(&mut self, i: usize) {
        let Provided { name, first, definition, first_chunk, chunk, .. } = self.all[i];
        let a = &mut self.p.ast;
        let value = a.make(OBJECTLIT);
        let parts = a.names.parts(name);
        let mut colored = vec![(value, Color::TOP_OBJECT)];
        let (statement, documented) = if parts.is_none() {
            let (var, n) = (a.make(VAR), a.make_string(NAME, name));
            a.add_back(n, value);
            a.add_back(var, n);
            (var, var)
        } else {
            let (lhs, assign, statement) = (a.make_qualified_name(name), a.make(ASSIGN), a.make(EXPR_RESULT));
            let mut n = lhs;
            while !n.is_null() {
                colored.push((n, Color::UNKNOWN));
                n = a.first(n);
            }
            a.add_back(assign, lhs);
            a.add_back(assign, value);
            a.add_back(statement, assign);
            colored.push((assign, Color::TOP_OBJECT));
            (statement, assign)
        };
        a.set(statement, flag::IS_NAMESPACE, true);
        if definition.is_null() {
            let d = a.docs.constant();
            a.set_doc(documented, d);
        }
        // At the last word in the string of the goog.provide.
        let call = a.first(first);
        let mut place = a.place(first);
        if a.token(first) == EXPR_RESULT && a.token(call) == CALL {
            let last = parts.map_or(name, |p| p.last);
            let shift = a.names.utf8_len(name) - a.names.utf8_len(last);
            place = [a.place(a.last(call))[0] + shift + 1, a.names.utf8_len(last)];
        }
        a.set_place_of_tree(statement, place);
        for (n, c) in colored {
            self.p.set_color(n, c);
        }
        let chunk = chunk.expect("a chunk");
        if first_chunk == chunk {
            self.p.ast.insert_before(statement, first);
        } else if let Some(p) = parts {
            let owner = self.all[self.by_name[&p.owner] as usize].replacement;
            self.p.ast.insert_after(statement, owner);
        } else {
            let script = self.p.first_script(chunk);
            self.p.ast.add_back(script, statement);
        }
        self.all[i].replacement = statement;
    }
}
