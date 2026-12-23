//! GatherExternProperties and ClosureCodeRemoval.
use crate::colors::{CLOSURE_ASSERT, Color};
use crate::jsdoc::{bit, prop};
use crate::names::Str;
use crate::node::{Ast, Node};
use crate::program::Program;
use crate::token::Token::*;

/// The names of all properties in the externs.
pub fn gather_extern_properties(p: &mut Program) {
    fn visit(p: &mut Program, n: Node) {
        let a = &p.ast;
        let is_property = match a.token(n) {
            GETPROP | MEMBER_FUNCTION_DEF | MEMBER_FIELD_DEF | GETTER_DEF | SETTER_DEF => true,
            STRING_KEY => a.token(a.parent(n)) == OBJECTLIT,
            _ => false,
        };
        if is_property {
            p.extern_properties.insert(a.string(n));
        }
        let mut c = a.first(n);
        while !c.is_null() {
            visit(p, c);
            c = p.ast.next(c);
        }
    }
    visit(p, p.externs);
}

/// Abstract methods, and calls of goog.asserts.
pub fn remove_closure_code(p: &mut Program) {
    let names = &mut p.ast.names;
    let (names, asserts) = ([names.add(b"abstractMethod"), names.add(b"goog")], names.add(b"asserts"));
    let mut x = Found { methods: vec![], calls: vec![], names, asserts };
    x.find(p, p.js);
    for n in x.methods {
        // What is assigned to several names goes from all.
        let value = p.ast.last(n);
        let mut last = n;
        let mut up = p.ast.parent(n);
        loop {
            if p.ast.token(up) == EXPR_RESULT {
                p.ast.detach(up);
                break;
            }
            p.ast.detach(value);
            p.ast.replace(last, value);
            if p.ast.token(up) != ASSIGN || !p.ast.is_qualified_name(p.ast.first(up)) {
                break;
            }
            last = up;
            up = p.ast.parent(up);
        }
    }
    for n in x.calls {
        let parent = p.ast.parent(n);
        if p.ast.token(parent) == EXPR_RESULT {
            p.ast.detach(parent);
            continue;
        }
        let first = p.ast.second(n);
        let new = if first.is_null() {
            let new = p.undefined();
            p.ast.set_place_of_tree(new, p.ast.place(n));
            p.set_color(new, Color::NULL);
            p.set_color(p.ast.first(new), Color::NULL);
            new
        } else {
            p.ast.detach(first);
            p.set_color(first, p.color(n));
            first
        };
        p.ast.replace(n, new);
    }
}

struct Found {
    methods: Vec<Node>,
    calls: Vec<Node>,
    names: [Str; 2],
    asserts: Str,
}
impl Found {
    fn find(&mut self, p: &Program, n: Node) {
        let a = &p.ast;
        a.children(n).for_each(|c| self.find(p, c));
        match a.token(n) {
            ASSIGN => {
                let (to, value) = (a.first(n), a.last(n));
                let is_abstract = |d| a.docs.has(d, bit::ABSTRACT) && !a.docs.has(d, bit::CONSTRUCTOR);
                if a.is_qualified_as(value, &self.names) && a.is_qualified_name(to)
                    || is_empty_function(a, value) && a.doc(n).is_some_and(is_abstract)
                {
                    self.methods.push(n);
                }
            }
            CALL => {
                let c = p.color(a.first(n));
                if c != Color::NULL && p.colors.flags(c) & CLOSURE_ASSERT != 0 || self.is_assertion(a, a.first(n)) {
                    self.calls.push(n);
                }
            }
            _ => {}
        }
    }

    /// AssertionFunctionLookup.lookupByCallee.
    fn is_assertion(&self, a: &Ast, f: Node) -> bool {
        a.token(f) == GETPROP
            && a.is_qualified_as(a.first(f), &[self.asserts, self.names[1]])
            && matches!(
                a.names.get(a.string(f)),
                b"assert"
                    | b"assertArray"
                    | b"assertBoolean"
                    | b"assertElement"
                    | b"assertFunction"
                    | b"assertInstanceof"
                    | b"assertNumber"
                    | b"assertObject"
                    | b"assertString"
            )
    }
}

fn is_empty_function(a: &Ast, n: Node) -> bool {
    a.token(n) == FUNCTION && a.is_function_expression(n) && a.first(a.last(n)).is_null()
}

/// ReplaceIdGenerators: there are none in the programs so far.
pub fn replace_id_generators(p: &mut Program) {
    for n in (1..p.ast.len() as u32).map(Node) {
        if p.ast.doc(n).is_some_and(|d| p.ast.docs.get(d, prop::ID_GENERATOR).is_some()) && p.is_in_js(n) {
            p.unsupported(n, "an id generator");
        }
    }
}
