//! `?.` (OptionalChainRewriter), `??`, `**` and `{...x}`, before the functions are converted.
use super::{Files, feature};
use crate::colors::Color;
use crate::names::Str;
use crate::node::{Node, flag};
use crate::program::Program;
use crate::token::Token::*;

/// Calls `f` for the nodes of a tree, children first.
fn after(p: &mut Program, n: Node, f: &mut dyn FnMut(&mut Program, Node)) {
    let mut c = p.ast.first(n);
    while !c.is_null() {
        let next = p.ast.next(c);
        after(p, c, f);
        c = next;
    }
    f(p, n);
}

fn is_chain(p: &Program, n: Node) -> bool {
    matches!(p.ast.token(n), OPTCHAIN_CALL | OPTCHAIN_GETPROP | OPTCHAIN_GETELEM)
}

pub fn convert_chains(p: &mut Program, files: &Files) {
    for s in files.with(feature::CHAIN) {
        let mut chains = vec![];
        after(p, s, &mut |p, n| {
            let parent = p.ast.parent(n);
            if is_chain(p, n) && !(is_chain(p, parent) && p.ast.first(parent) == n) {
                let mut place = p.ast.enclosing_statement(n);
                if p.ast.token(p.ast.parent(place)) == LABEL {
                    place = p.ast.parent(place);
                }
                chains.push((n, place));
            }
        });
        for (chain, place) in chains {
            Chain { chain, place, deletes: vec![] }.convert(p);
        }
    }
}

struct Chain {
    chain: Node,
    place: Node,
    deletes: Vec<Node>,
}

impl Chain {
    fn convert(&mut self, p: &mut Program) {
        let parent = p.ast.parent(self.chain);
        let mut starts = vec![];
        let mut end = self.chain;
        while is_chain(p, end) {
            let mut start = end;
            while !p.ast.has(start, flag::START_OF_OPT_CHAIN) {
                start = p.ast.first(start);
            }
            starts.push(start);
            end = p.ast.first(start);
        }
        let mut first = Node::NULL;
        for s in starts.into_iter().rev() {
            let new = self.segment(p, s);
            if first.is_null() {
                first = new;
            }
        }
        if p.ast.token(parent) == CALL
            && !p.ast.has(parent, flag::FREE_CALL)
            && p.ast.first(parent) == first
            && p.ast.is_normal_get(self.chain)
        {
            let this = p.ast.first(self.chain);
            let this = self.keep(p, this);
            p.ast.detach(first);
            p.add_front(parent, this);
            let f = p.get(first, "call", Color::UNKNOWN);
            p.missing_at(f, first);
            p.add_front(parent, f);
        }
        if p.ast.token(parent) == DELPROP {
            for d in std::mem::take(&mut self.deletes) {
                let hook = p.take_first(d);
                p.ast.replace(d, hook);
            }
        }
    }

    /// rewriteInitialSegment.
    fn segment(&mut self, p: &mut Program, start: Node) -> Node {
        let mut receiver = p.ast.first(start);
        let around = p.ast.parent(self.chain);
        let is_delete = p.ast.token(around) == DELPROP;
        if is_delete {
            self.deletes.push(around);
        }
        let mut n = start;
        loop {
            let parent = p.ast.parent(n);
            let goes_on = n != self.chain && is_chain(p, parent) && !p.ast.has(parent, flag::START_OF_OPT_CHAIN);
            let t = match p.ast.token(n) {
                OPTCHAIN_CALL => CALL,
                OPTCHAIN_GETPROP => GETPROP,
                _ => GETELEM,
            };
            p.ast.set_token(n, t);
            p.ast.set(n, flag::START_OF_OPT_CHAIN, false);
            if !goes_on || p.ast.first(parent) != n {
                break;
            }
            n = parent;
        }
        let hole = p.ast.make(EMPTY);
        p.ast.replace(self.chain, hole);
        if p.ast.is_normal_get(receiver) && p.ast.token(start) == CALL && !p.ast.has(start, flag::FREE_CALL) {
            let this = p.ast.first(receiver);
            let this = self.keep(p, this);
            let callee = self.keep(p, receiver);
            receiver = p.take_first(start);
            p.add_front(start, this);
            let f = p.get(callee, "call", Color::UNKNOWN);
            p.missing_at(f, receiver);
            p.add_front(start, f);
        } else {
            let same = self.keep(p, receiver);
            receiver = p.ast.first(start);
            p.ast.replace(receiver, same);
        }
        let null = p.null();
        let is_null = p.colored(EQ, Color::BOOLEAN, &[receiver, null]);
        let (x, y) = if is_delete {
            (p.boolean(true), p.colored(DELPROP, Color::BOOLEAN, &[self.chain]))
        } else {
            (p.undefined(), self.chain)
        };
        let new = p.hook(is_null, x, y);
        p.missing_at(new, self.chain);
        p.ast.replace(hole, new);
        new
    }

    /// getSubExprNameNode: a variable that is set to `n` where that is. Returns its name.
    fn keep(&mut self, p: &mut Program, n: Node) -> Node {
        let name = format!("$jscomp$optchain$tmp{}", p.unique_id(self.place));
        let to = p.new_name(&name, Color::NULL_OR_VOID);
        let var = p.node(LET, &[to]);
        p.at_tree(var, n);
        p.ast.insert_before(var, self.place);
        p.ast.set(n, flag::DIRECT_EVAL, false);
        let set = super::wrap(p, n, |p, n| {
            let to = p.new_name(&name, p.color(n));
            let set = p.assign(to, n);
            p.missing_at(set, n)
        });
        p.copy(p.ast.first(set))
    }
}

pub fn convert_coalesce(p: &mut Program, files: &Files) {
    for s in files.js(p, feature::COALESCE) {
        after(p, s, &mut |p, n| {
            if p.ast.token(n) != COALESCE {
                return;
            }
            let name = format!("$jscomp$nullish$tmp{}", p.unique_id(n));
            let place = p.ast.enclosing_statement(n);
            let (left, right) = (p.take_first(n), p.take_first(n));
            let to = p.new_name(&name, Color::NULL_OR_VOID);
            let var = p.node(LET, &[to]);
            p.missing_at(var, left);
            let c = p.color(left);
            let to = p.new_name(&name, c);
            let set = p.assign(to, left);
            let null = p.null();
            let is = p.colored(NE, Color::BOOLEAN, &[set, null]);
            p.missing_at(is, left);
            let same = p.new_name(&name, c);
            p.at(same, left);
            let new = p.hook(is, same, right);
            p.ast.insert_before(var, place);
            p.ast.replace(n, new);
        });
    }
}

/// RewriteObjectSpread.
pub fn convert_object_spread(p: &mut Program, files: &Files) {
    for s in files.js(p, feature::OBJECT_SPREAD) {
        after(p, s, &mut |p, n| {
            let all: Vec<Node> = p.ast.children(n).collect();
            if p.ast.token(n) != OBJECTLIT || !all.iter().any(|&c| p.ast.token(c) == OBJECT_SPREAD) {
                return;
            }
            let f = p.library("assign");
            let first = p.colored(OBJECTLIT, Color::TOP_OBJECT, &[]);
            let new = p.call(f, p.color(n), &[first]);
            p.ast.set(new, flag::FREE_CALL, true);
            let mut group = Node::NULL;
            for c in all {
                if p.ast.token(c) == OBJECT_SPREAD {
                    let e = p.take_first(c);
                    p.ast.add_back(new, e);
                    group = Node::NULL;
                } else {
                    if group.is_null() {
                        group = p.colored(OBJECTLIT, Color::TOP_OBJECT, &[]);
                        p.ast.add_back(new, group);
                    }
                    p.ast.detach(c);
                    p.ast.add_back(group, c);
                }
            }
            p.missing_at(new, n);
            p.ast.replace(n, new);
        });
    }
}

/// Es7RewriteExponentialOperator.
pub fn convert_exponent(p: &mut Program, files: &Files) {
    for s in files.js(p, feature::EXPONENT) {
        after(p, s, &mut |p, n| {
            let t = p.ast.token(n);
            if !matches!(t, EXPONENT | ASSIGN_EXPONENT) {
                return;
            }
            if p.color(n) == Color::BIGINT {
                p.unsupported(n, "** of a BigInt");
            }
            let place = p.ast.enclosing_statement(n);
            let (left, right) = (p.take_first(n), p.take_first(n));
            let power = |p: &mut Program, x: Node| {
                let f = p.standard("Math.pow");
                p.call(f, Color::NUMBER, &[x, right])
            };
            let new = if t == EXPONENT {
                power(p, left)
            } else if p.ast.token(left) == NAME {
                let same = p.copy(left);
                let value = power(p, same);
                p.assign(left, value)
            } else {
                let id = p.unique_id(n);
                let keep = |p: &mut Program, prefix: &str, e: Node| {
                    let name = format!("{prefix}{id}");
                    let to = p.new_name(&name, Color::NULL_OR_VOID);
                    let var = p.node(LET, &[to]);
                    p.at_tree(var, n);
                    p.ast.insert_before(var, place);
                    let to = p.new_name(&name, p.color(e));
                    p.at(to, e);
                    let set = p.assign(to, e);
                    p.at(set, e);
                    (set, p.copy(to))
                };
                let e = p.take_first(left);
                let (owner, same) = keep(p, "$jscomp$exp$assign$tmp", e);
                let color = p.color(left);
                let (to, value) = if p.ast.token(left) == GETPROP {
                    let s: Str = p.ast.string(left);
                    (p.get_prop(owner, s, color), p.get_prop(same, s, color))
                } else {
                    let e = p.take_first(left);
                    let (key, same_key) = keep(p, "$jscomp$exp$assign$tmpindex", e);
                    (p.colored(GETELEM, color, &[owner, key]), p.colored(GETELEM, color, &[same, same_key]))
                };
                p.at(to, left);
                p.at(value, left);
                let value = power(p, value);
                p.assign(to, value)
            };
            p.missing_at(new, n);
            p.ast.replace(n, new);
        });
    }
}
