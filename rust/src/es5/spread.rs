//! `...` in calls and arrays (Es6RewriteSpreadExpressions), `for … of` (Es6ForOfConverter).
use super::{Files, feature};
use crate::colors::{Color, standard};
use crate::node::{Node, flag};
use crate::program::Program;
use crate::token::Token::*;

pub fn convert_spread(p: &mut Program, files: &Files) {
    for s in files.js(p, feature::SPREAD) {
        spread(p, s);
    }
}

fn spread(p: &mut Program, n: Node) {
    let mut c = p.ast.first(n);
    while !c.is_null() {
        let next = p.ast.next(c);
        spread(p, c);
        c = next;
    }
    let t = p.ast.token(n);
    if !matches!(t, ARRAYLIT | NEW | CALL) || !p.ast.children(n).any(|c| p.ast.token(c) == ITER_SPREAD) {
        return;
    }
    let new = match t {
        ARRAYLIT => {
            let groups = groups(p, n);
            join(p, groups, p.color(n))
        }
        NEW => {
            let callee = p.take_first(n);
            let mut groups = groups(p, n);
            if p.ast.token(groups[0]) != ARRAYLIT {
                groups.insert(0, array(p));
            }
            let null = p.null();
            p.add_front(groups[0], null);
            let c = p.colors.native(standard::ARRAY);
            let all = join(p, groups, c);
            let f = p.standard("Function");
            let f = p.prototype_of(f);
            let f = p.get(f, "bind", Color::UNKNOWN);
            let f = p.get(f, "apply", Color::UNKNOWN);
            let call = p.call(f, Color::UNKNOWN, &[callee, all]);
            p.colored(NEW, p.color(n), &[call])
        }
        _ => call(p, n),
    };
    p.missing_at(new, n);
    p.ast.replace(n, new);
}

fn array(p: &mut Program) -> Node {
    let c = p.colors.native(standard::ARRAY);
    p.colored(ARRAYLIT, c, &[])
}

/// extractSpreadGroups: arrays to put together.
fn groups(p: &mut Program, n: Node) -> Vec<Node> {
    let mut all = vec![];
    let mut group = Node::NULL;
    loop {
        let c = p.take_first(n);
        if c.is_null() {
            break;
        }
        if p.ast.token(c) != ITER_SPREAD {
            if group.is_null() {
                group = array(p);
            }
            p.ast.add_back(group, c);
            continue;
        }
        let e = p.take_first(c);
        if p.ast.token(e) == ARRAYLIT {
            if group.is_null() { group = e } else { p.ast.move_children(e, group) }
            continue;
        }
        if !group.is_null() {
            all.push(std::mem::take(&mut group));
        }
        let f = p.library("arrayFromIterable");
        let c = p.colors.native(standard::ARRAY);
        let call = p.call(f, c, &[e]);
        p.ast.set(call, flag::FREE_CALL, true);
        all.push(call);
    }
    if !group.is_null() {
        all.push(group);
    }
    all
}

fn join(p: &mut Program, mut groups: Vec<Node>, color: Color) -> Node {
    let first = if p.ast.token(groups[0]) == ARRAYLIT { groups.remove(0) } else { array(p) };
    if groups.is_empty() {
        return first;
    }
    let f = p.get(first, "concat", Color::TOP_OBJECT);
    p.call(f, color, &groups)
}

/// visitCallContainingSpread: `f.apply(this, [])`.
fn call(p: &mut Program, n: Node) -> Node {
    let mut callee = p.ast.first(n);
    let has_effects = p.effects().may_have(callee);
    p.ast.detach(callee);
    while p.ast.token(callee) == CAST {
        callee = p.take_first(callee);
    }
    let first = p.ast.first(n);
    let is_arguments = p.ast.has_one_child(n)
        && p.ast.token(first) == ITER_SPREAD
        && p.is_name(p.ast.first(first), "arguments");
    let all = if is_arguments {
        p.take_first(first)
    } else {
        let groups = groups(p, n);
        if let &[one] = &groups[..] {
            one
        } else {
            let c = p.colors.native(standard::ARRAY);
            join(p, groups, c)
        }
    };
    let is_method = p.ast.is_normal_get(callee) && !p.ast.has(n, flag::FREE_CALL);
    let this = if !is_method {
        p.null()
    } else if has_effects {
        let owner = p.take_first(callee);
        let name = format!("$jscomp$spread$args{}", p.unique_id(n));
        let c = p.color(owner);
        let to = p.new_name(&name, c);
        let var = p.node(VAR, &[to]);
        let s = p.ast.enclosing_statement(n);
        p.missing_at(var, s);
        p.ast.insert_before(var, s);
        let to = p.new_name(&name, c);
        let set = p.assign(to, owner);
        p.add_front(callee, set);
        p.new_name(&name, c)
    } else {
        p.copy_tree(p.ast.first(callee))
    };
    let f = p.get(callee, "apply", Color::UNKNOWN);
    p.call(f, p.color(n), &[this, all])
}

pub fn convert_for_of(p: &mut Program, files: &Files) {
    let mut names = 0;
    for s in files.js(p, feature::LOOP_OF) {
        for_of(p, s, &mut names);
    }
}

fn for_of(p: &mut Program, n: Node, names: &mut u8) {
    let mut c = p.ast.first(n);
    while !c.is_null() {
        let next = p.ast.next(c);
        for_of(p, c, names);
        c = next;
    }
    if p.ast.token(n) != FOR_OF {
        return;
    }
    let (variable, iterable, body) = (p.take_first(n), p.take_first(n), p.take_first(n));
    let doc = p.ast.doc(variable);
    let iterator = format!("$jscomp$iter${}", p.unique_id(n));
    let is_declaration = p.ast.is_name_declaration(variable);
    let mut result = format!("$jscomp$key${}$", p.unique_id(n));
    let name = if is_declaration { p.ast.first(variable) } else { variable };
    if p.ast.token(name) == NAME {
        result += &String::from_utf8_lossy(p.ast.names.get(p.ast.string(name)));
    } else {
        // DefaultNameGenerator has the letters first.
        assert!(*names < 26, "more loops than letters");
        result.push((b'a' + *names) as char);
        *names += 1;
    }
    let color = p.colors.native(standard::ITERATOR);
    let step = |p: &mut Program| {
        let i = p.new_name(&iterator, color);
        let f = p.get(i, "next", Color::UNKNOWN);
        p.call(f, Color::UNKNOWN, &[])
    };
    let f = p.library("makeIterator");
    let make = p.call(f, color, &[iterable]);
    p.ast.set(make, flag::FREE_CALL, true);
    let to = p.new_name(&iterator, color);
    let first = p.declaration(VAR, to, make);
    p.missing_at(first, iterable);
    let to = p.new_name(&result, Color::UNKNOWN);
    let value = step(p);
    let second = p.declaration(VAR, to, value);
    p.missing_at(second, iterable);
    let r = p.new_name(&result, Color::UNKNOWN);
    let done = p.get(r, "done", Color::BOOLEAN);
    let condition = p.colored(NOT, Color::BOOLEAN, &[done]);
    let to = p.new_name(&result, Color::UNKNOWN);
    let value = step(p);
    let increment = p.assign(to, value);
    let r = p.new_name(&result, Color::UNKNOWN);
    let value = p.get(r, "value", p.color(name));
    let set = if is_declaration {
        let to = p.name(p.ast.string(name), p.color(name));
        let is_constant = p.ast.has(name, flag::IS_CONSTANT_NAME)
            || p.ast.token(variable) == CONST
            || p.ast.names.get(p.ast.string(name)).starts_with(b"$jscomp");
        p.ast.set(to, flag::IS_CONSTANT_NAME, is_constant);
        let d = p.declaration(p.ast.token(variable), to, value);
        p.set_doc(d, doc);
        d
    } else {
        p.ast.clear_doc(variable);
        let set = p.assign(variable, value);
        p.set_doc(set, doc);
        p.node(EXPR_RESULT, &[set])
    };
    let new_body = p.node(BLOCK, &[set, body]);
    p.at(new_body, body);
    let empty = p.ast.make(EMPTY);
    let mut inner = p.node(FOR, &[empty, condition, increment, new_body]);
    p.missing_at(inner, n);
    let f = p.library("iteratorClose");
    let (i, r) = (p.new_name(&iterator, color), p.new_name(&result, Color::UNKNOWN));
    let close = p.call(f, Color::NULL_OR_VOID, &[i, r]);
    p.missing_at(close, n);
    let close = p.statement(close);
    let mut place = n;
    while p.ast.token(p.ast.parent(place)) == LABEL {
        place = p.ast.parent(place);
        let label = p.copy(p.ast.first(place));
        inner = p.node(LABEL, &[label, inner]);
    }
    let block = p.node(BLOCK, &[inner]);
    let (handler, finally) = (p.ast.make(BLOCK), p.node(BLOCK, &[close]));
    let new = p.node(TRY, &[block, handler, finally]);
    p.missing_at(new, n);
    p.ast.replace(place, new);
    p.ast.insert_before(first, new);
    p.ast.insert_before(second, new);
}
