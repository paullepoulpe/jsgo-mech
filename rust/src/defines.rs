//! ProcessDefines with Mode.OPTIMIZE: the values that the flags and CLOSURE_DEFINES give to an
//! @define; the last argument of goog.define for the others. Also ReplaceCssNames, without a map.
use crate::checks::Warning;
use crate::jsdoc::bit;
use crate::names::Str;
use crate::node::{Ast, Node};
use crate::program::Program;
use crate::token::Token::*;
use crate::typed::KNOWN_DEFINES as KNOWN;
use rustc_hash::FxHashSet;

/// Node.isEquivalentTo.
pub fn is_equivalent(a: &Ast, x: Node, y: Node) -> bool {
    let is_same = a.token(x) == a.token(y)
        && (!a.has_string(x) || a.string(x) == a.string(y))
        && (a.token(x) != NUMBER || a.number(x).to_bits() == a.number(y).to_bits());
    let (mut c, mut d) = (a.first(x), a.first(y));
    while is_same && !c.is_null() && !d.is_null() {
        if !is_equivalent(a, c, d) {
            return false;
        }
        (c, d) = (a.next(c), a.next(d));
    }
    is_same && c.is_null() && d.is_null()
}

/// What an @define at this node gives a value to: the name or the left side, and its value.
fn declaration(a: &Ast, n: Node) -> Option<(Node, Node)> {
    let (n, parent) = match a.token(n) {
        VAR | CONST if a.has_one_child(n) => (a.first(n), n),
        ASSIGN => (a.first(n), n),
        _ => (n, a.parent(n)),
    };
    let to = match a.token(parent) {
        VAR | CONST if a.token(n) == NAME => n,
        ASSIGN if a.first(parent) == n && a.is_qualified_name(n) => parent,
        _ => return None,
    };
    let mut p = parent;
    while a.token(p) != ROOT {
        if a.token(p) == FUNCTION || a.token(parent) == CONST && a.creates_block_scope(p) {
            return None;
        }
        p = a.parent(p);
    }
    Some((n, to))
}

pub fn replace_defines(p: &mut Program) {
    let (goog, define) = (p.ast.names.add(b"goog"), p.ast.names.add(b"define"));
    let mut done: FxHashSet<Str> = FxHashSet::default();
    for n in (1..p.ast.len() as u32).map(Node) {
        let a = &mut p.ast;
        if !a.doc(n).is_some_and(|d| a.docs.has(d, bit::DEFINE)) || !a.is_in_program(n) {
            continue;
        }
        let Some((name, to)) = declaration(a, n) else { continue };
        let value = a.last(to);
        let arg = a.second(value);
        let is_call = a.token(value) == CALL && a.is_qualified_as(a.first(value), &[define, goog]);
        let name = if is_call && a.token(arg) == STRINGLIT { a.string(arg) } else { a.qualified_name(name) };
        if !done.insert(name) {
            continue;
        }
        let default = if is_call && a.child_count(value) == 3 { a.next(arg) } else { Node::NULL };
        let by = p.defines.get(&name).or(p.closure_defines.get(&name)).copied().unwrap_or(default);
        if by.is_null() || by == value || !value.is_null() && is_equivalent(&p.ast, by, value) {
            continue;
        }
        let by = p.copy_tree(by);
        if value.is_null() { p.ast.add_back(to, by) } else { p.ast.replace(value, by) }
    }
    let unused: Vec<Str> = (p.defines.keys())
        .chain(p.closure_defines.keys())
        .copied()
        .filter(|n| !done.contains(n) && !p.define_names.contains(n))
        .collect();
    p.define_names = done;
    p.define_names.extend(KNOWN.map(|n| p.ast.names.add(n)));
    for n in unused {
        let text = format!("unknown @define variable {}", p.ast.names.text(n));
        p.warnings.push(Warning { pass: 0, code: "JSC_UNKNOWN_DEFINE_WARNING", node: Node::NULL, text });
    }
}

pub fn replace_css_names(p: &mut Program) {
    let (goog, get) = (p.ast.names.add(b"goog"), p.ast.names.add(b"getCssName"));
    for n in (1..p.ast.len() as u32).map(Node) {
        let a = &mut p.ast;
        if a.token(n) != CALL || !a.is_qualified_as(a.first(n), &[get, goog]) || !p.is_in_js(n) {
            continue;
        }
        let a = &mut p.ast;
        let (first, last, count) = (a.second(n), a.last(n), a.child_count(n));
        let is_nested = a.token(first) == CALL && a.is_qualified_as(a.first(first), &[get, goog]);
        let problem = match count {
            2 | 3 if a.token(last) != STRINGLIT => Some((
                "JSC_GETCSSNAME_STRING_LITERAL_EXPECTED",
                format!(
                    "goog.getCssName called with invalid argument, string literal expected.  Was \"{}\".",
                    a.token(last).name()
                ),
            )),
            3 if a.token(first) == STRINGLIT => {
                let (x, y) = (a.names.text(a.string(first)), a.names.text(a.string(last)));
                let text = format!(
                    "goog.getCssName called with invalid arguments, string literal passed as first of two \
                     arguments.  Did you mean goog.getCssName(\"{x}-{y}\")?"
                );
                Some(("JSC_GETCSSNAME_UNEXPECTED_STRING_LITERAL", text))
            }
            3 if is_nested => {
                Some(("JSC_GETCSSNAME_NESTED_CALL", "goog.getCssName: nested call is not allowed.".into()))
            }
            2 | 3 => None,
            _ => Some((
                "JSC_GETCSSNAME_NUM_ARGS",
                format!("goog.getCssName called with \"{count}\" arguments, expected 1 or 2."),
            )),
        };
        if let Some((code, text)) = problem {
            p.warnings.push(Warning { pass: 0, code, node: n, text });
            continue;
        }
        a.detach(last);
        let by = if count == 2 {
            last
        } else {
            a.detach(first);
            let s = format!("-{}", a.names.text(a.string(last)));
            let s = a.names.add(s.as_bytes());
            a.set_string(last, s);
            let sum = p.sum(first, last);
            p.at(sum, n)
        };
        p.ast.replace(n, by);
    }
}
