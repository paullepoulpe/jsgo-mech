//! DeclaredGlobalExternsOnWindow: `var x` in the externs is also `window.x`.
use super::Known;
use crate::jsdoc::{bit, prop};
use crate::node::{Ast, Node};
use crate::token::Token::*;

pub fn declare_on_window(a: &mut Ast, externs: Node) {
    let k = Known::new(a);
    let mut names = vec![];
    let mut has_window = false;
    find(a, &k, externs, &mut names, &mut has_window);
    for n in names {
        declare(a, &k, n, has_window);
    }
}

/// The children of a statement come first.
fn find(a: &Ast, k: &Known, n: Node, names: &mut Vec<Node>, has_window: &mut bool) {
    for c in a.children(n) {
        if a.is_control_structure(c) || matches!(a.token(c), SCRIPT | BLOCK | MODULE_BODY | SWITCH_BODY) {
            find(a, k, c, names, has_window);
        } else if a.token(c) == FUNCTION {
            names.push(a.first(c));
        } else if a.token(c) == VAR {
            for v in a.children(c).filter(|&v| a.token(v) == NAME) {
                if a.string(v) == k.window {
                    *has_window = true;
                } else if a.string(v) != k.location {
                    names.push(v);
                }
            }
        }
    }
}

fn declare(a: &mut Ast, k: &Known, n: Node, on_window: bool) {
    let name = a.string(n);
    let doc = a.best_doc(n);
    let of = if on_window { a.make_string(NAME, k.window) } else { a.make(THIS) };
    let property = a.make_string(GETPROP, name);
    a.add_back(property, of);
    let mut new = property;
    if let Some(d) = doc {
        let is_type = a.docs.has(d, bit::CONSTRUCTOR | bit::INTERFACE | bit::RECORD)
            || a.docs.get(d, prop::ENUM_PARAMETER_TYPE).is_some();
        let value = super::closure::value_of(a, n);
        let value = if is_type || a.is_namespace_declaration(n, true) {
            a.make_string(NAME, name)
        } else if a.docs.has(d, bit::CONST | bit::FINAL) && !value.is_null() && a.is_qualified_name(value) {
            a.clone_tree(value)
        } else {
            Node::NULL
        };
        if !value.is_null() {
            new = a.make(ASSIGN);
            a.add_back(new, property);
            a.add_back(new, value);
        }
        let suppressed = [k.const_.0, k.duplicate.0];
        let d = if is_type { a.docs.only_kind(d) } else { d };
        let d = a.docs.with_suppression(d, &suppressed);
        a.set_doc(new, d);
    }
    let place = a.place(n);
    a.set_place_of_tree(new, place);
    let statement = a.make(EXPR_RESULT);
    a.add_back(statement, new);
    a.add_back(a.grandparent(n), statement);
}
