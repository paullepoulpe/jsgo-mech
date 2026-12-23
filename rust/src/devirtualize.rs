//! DevirtualizeMethods: a method that a program has only once is a function with one more parameter.
use crate::calls::References;
use crate::jsdoc::bit;
use crate::names::{Names, Str};
use crate::node::{Ast, Node, flag};
use crate::program::Program;
use crate::token::Token::*;

pub fn devirtualize(p: &mut Program) {
    let r = References::new(p);
    let mut functions = vec![];
    let mut definitions = vec![];
    let mut calls = vec![];
    for i in 0..r.properties.len() {
        definitions.clear();
        functions.clear();
        calls.clear();
        for &n in &r.properties.nodes[r.properties.of(i)] {
            let before = functions.len();
            p.ast.functions_of(n, &mut functions);
            if functions.len() == before { &mut calls } else { &mut definitions }.push(n);
        }
        let Some(&definition) = definitions.first() else { continue };
        let a = &p.ast;
        if calls.is_empty()
            || !definitions.iter().all(|&n| is_method(p, &r.declared, n))
            || !functions.iter().all(|&f| can_move(a, f))
        {
            continue;
        }
        let chunk = p.chunk(definition);
        let can_change = |&n: &Node| {
            let call = a.parent(n);
            if !a.is_invocation_target(n) || a.token(call) != CALL {
                return false;
            }
            let c = p.chunk(n);
            c == chunk || p.chunks.depends_on(c, chunk)
        };
        if !calls.iter().all(can_change) || !functions[1..].iter().all(|&f| p.is_same_tree(f, functions[0])) {
            continue;
        }
        rewrite(p, r.properties.names[i], definition, &calls);
    }
}

/// isPrototypeOrStaticMethodDefinition.
fn is_method(p: &Program, declared: &[Node], n: Node) -> bool {
    let a = &p.ast;
    let around = a.parent(n);
    match a.token(n) {
        GETPROP => {
            if a.first(around) != n || !a.is_expr_assign(a.parent(around)) || a.token(a.last(around)) != FUNCTION {
                return false;
            }
            let of = a.first(n);
            match a.token(of) {
                GETPROP => a.string(of) == Names::PROTOTYPE,
                NAME => {
                    let d = declared[a.string(of).0 as usize];
                    let is = bit::CONSTRUCTOR | bit::INTERFACE | bit::RECORD;
                    !d.is_null() && a.best_doc(d).is_some_and(|d| a.docs.has(d, is))
                }
                _ => false,
            }
        }
        STRING_KEY => {
            let to = a.first(a.parent(around));
            a.next(to) == around
                && a.token(a.parent(around)) == ASSIGN
                && a.token(to) == GETPROP
                && a.string(to) == Names::PROTOTYPE
                && a.token(a.first(n)) == FUNCTION
        }
        MEMBER_FUNCTION_DEF => p.unsupported(n, "methods after ES5"),
        _ => false,
    }
}

/// isEligibleDefinitionFunction.
fn can_move(a: &Ast, f: Node) -> bool {
    if a.has(f, flag::ARROW_FN) {
        return false;
    }
    let mut n = a.parent(f);
    while !n.is_null() {
        if a.is_control_structure(n) || matches!(a.token(n), AND | OR | FUNCTION | BLOCK) {
            return false;
        }
        n = a.parent(n);
    }
    !a.has_arguments(f)
}

impl Ast {
    /// doesFunctionReferenceOwnArgumentsObject.
    pub fn has_arguments(&self, f: Node) -> bool {
        fn has(a: &Ast, n: Node, name: Str) -> bool {
            a.token(n) == NAME && a.string(n) == name
                || (a.token(n) != FUNCTION || a.has(n, flag::ARROW_FN)) && a.children(n).any(|c| has(a, c, name))
        }
        let Some(name) = self.names.find(b"arguments") else { return false };
        !self.has(f, flag::ARROW_FN) && self.children(f).skip(1).any(|c| has(self, c, name))
    }
}

fn rewrite(p: &mut Program, method: Str, definition: Node, calls: &[Node]) {
    let doc = p.ast.best_doc(definition);
    let is_constant = doc.is_some_and(|d| p.ast.docs.is_constant(d));
    let mut name = b"JSCompiler_StaticMethods_".to_vec();
    name.extend_from_slice(p.ast.names.get(method));
    let new_name = p.ast.names.add(&name);
    name.extend_from_slice(b"$self");
    let this = p.ast.names.add(&name);
    for &n in calls {
        let call = p.ast.parent(n);
        let of = p.ast.first(n);
        p.ast.detach(of);
        p.ast.replace(n, of);
        let f = p.name(new_name, p.color(n));
        p.at(f, n);
        p.ast.set(f, flag::IS_CONSTANT_NAME, is_constant);
        p.add_front(call, f);
        p.ast.set(call, flag::FREE_CALL, true);
        p.changed(call);
    }
    let statement = p.ast.enclosing_statement(definition);
    let (f, old) = if p.ast.token(definition) == GETPROP {
        (p.ast.next(definition), statement)
    } else {
        (p.ast.first(definition), definition)
    };
    let name = p.ast.make_string(NAME, new_name);
    p.ast.set(name, flag::IS_CONSTANT_NAME, is_constant);
    let var = p.node(VAR, &[name]);
    p.at_tree(var, definition);
    p.ast.insert_before(var, statement);
    p.set_doc(var, doc);
    p.ast.detach(f);
    p.ast.add_back(name, f);
    let parameters = p.ast.second(f);
    let first = p.ast.make_string(NAME, this);
    p.at(first, f);
    p.add_front(parameters, first);
    p.changed(parameters);
    p.replace_this(parameters, this);
    p.replace_this(p.ast.last(f), this);
    p.delete(old);
    p.changed(var);
}

impl Program {
    /// replaceReferencesToThis.
    fn replace_this(&mut self, n: Node, by: Str) {
        if self.ast.token(n) == FUNCTION && !self.ast.has(n, flag::ARROW_FN) {
            return;
        }
        let mut c = self.ast.first(n);
        while !c.is_null() {
            let next = self.ast.next(c);
            if self.ast.token(c) == THIS {
                let new = self.name(by, self.color(c));
                self.at(new, c);
                self.put(c, new);
            } else {
                self.replace_this(c, by);
            }
            c = next;
        }
    }
}
