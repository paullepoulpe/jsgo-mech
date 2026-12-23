//! InlineObjectLiterals: a local variable whose value is always an object literal, of which only the
//! properties are used, is one variable for each property.
use crate::disambiguate::is_property_reflection;
use crate::names::Str;
use crate::node::{Ast, Node};
use crate::program::Program;
use crate::token::Token::*;
use crate::util::is_js_identifier;
use crate::uses::{Use, Uses, first_value, gives_value, hoist_scope, is_target};
use crate::variables::value_of;
use rustc_hash::FxHashSet;

/// The names that get an object literal in a function, by name; empty if there are none.
fn candidates(a: &Ast) -> Vec<bool> {
    let mut found = vec![];
    for n in (1..a.len() as u32).map(Node) {
        if a.token(n) != OBJECTLIT || a.parent(n).is_null() {
            continue;
        }
        let p = a.parent(n);
        let name = if a.token(p) == ASSIGN { a.first(p) } else { p };
        if a.token(name) != NAME || a.token(a.grandparent(p)) == SCRIPT || !a.is_in_program(n) {
            continue;
        }
        if found.is_empty() {
            found.resize(a.names.len(), false);
        }
        found[a.string(name).0 as usize] = true;
    }
    found
}

pub fn split_objects(p: &mut Program) {
    let wanted = candidates(&p.ast);
    if wanted.is_empty() {
        return;
    }
    let uses = Uses::of_names(&p.ast, p.js, &wanted);
    let mut stale = FxHashSet::default();
    // The last scope is the global one.
    for &s in &uses.scopes[..uses.scopes.len() - 1] {
        for &name in uses.declared(s) {
            let all = uses.of(name);
            let a = &p.ast;
            if all.is_empty() || stale.contains(&name) || a.names.get(name).starts_with(b"$super") {
                continue;
            }
            if is_property_reflection(a, all[0].node) || !can_split(a, all) {
                continue;
            }
            stale.insert(name);
            split(p, &uses, all, &mut stale);
        }
    }
}

/// isInlinableObject.
fn can_split(a: &Ast, all: &[Use]) -> bool {
    let mut known: Vec<Str> = vec![];
    let mut has_value = false;
    for u in all {
        let n = u.node;
        let p = a.parent(n);
        let around = a.parent(p);
        if matches!(a.token(p), GETPROP | OPTCHAIN_GETPROP) {
            if a.is_invocation_target(p) || a.token(around) == DELPROP {
                return false;
            }
            if !known.contains(&a.string(p)) {
                if a.token(around) != ASSIGN || a.first(around) != p {
                    return false;
                }
                known.push(a.string(p));
            }
            continue;
        }
        let is_assigned = a.token(p) == ASSIGN && a.first(p) == n && a.token(around) == EXPR_RESULT;
        if !a.is_name_declaration(p) && !is_assigned || a.is_name_declaration(p) && matches!(a.token(around), FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF)
        {
            return false;
        }
        let value = value_of(a, n);
        if value.is_null() {
            continue;
        }
        if a.token(value) != OBJECTLIT {
            return false;
        }
        for c in a.children(value) {
            if !matches!(a.token(c), STRING_KEY | MEMBER_FUNCTION_DEF) {
                return false;
            }
            known.push(a.string(c));
            // The new value may not use the object.
            let of = a.first(c);
            for u in all {
                let mut x = a.parent(u.node);
                while !matches!(a.token(x), ROOT | SCRIPT | BLOCK | MODULE_BODY) {
                    if x == of {
                        return false;
                    }
                    x = a.parent(x);
                }
            }
        }
        has_value = true;
    }
    has_value
}

/// Names in what moves: their uses are not where they were (recordStaleVarReferencesInTree).
fn names_in(a: &Ast, n: Node, stale: &mut FxHashSet<Str>) {
    if a.token(n) == NAME {
        stale.insert(a.string(n));
    }
    if a.token(n) != FUNCTION {
        a.children(n).for_each(|c| names_in(a, c, stale));
    }
}

fn split(p: &mut Program, uses: &Uses, all: &[Use], stale: &mut FxHashSet<Str>) {
    // computeVarList: the properties and their variables.
    let mut variables: Vec<(Str, Str)> = vec![];
    let mut add = |p: &mut Program, property: Str| {
        if variables.iter().any(|v| v.0 == property) {
            return;
        }
        let s = p.ast.names.text(property);
        let s = if is_js_identifier(s.as_bytes()) { &s } else { "string_key" };
        let name = format!("JSCompiler_object_inline_{s}_{}", p.next_name);
        p.next_name += 1;
        variables.push((property, p.ast.names.add(name.as_bytes())));
    };
    for u in all {
        let owner = p.ast.parent(u.node);
        if gives_value(&p.ast, u.node) {
            let mut c = value_of(&p.ast, u.node);
            if !c.is_null() {
                c = p.ast.first(c);
            }
            while !c.is_null() {
                add(p, p.ast.string(c));
                c = p.ast.next(c);
            }
        } else if !p.ast.is_name_declaration(owner) {
            add(p, p.ast.string(owner));
        }
    }
    let of = |property: Str| variables.iter().find(|v| v.0 == property).expect("a variable for the property").1;

    let first = first_value(&p.ast, all);
    let first = first.filter(|&i| uses.is_well_defined(&p.ast, all) && p.ast.is_name_declaration(p.ast.parent(all[i].node)));
    let mut values: Vec<(Str, Node)> = vec![];
    let place = if let Some(i) = first {
        let mut c = p.ast.first(value_of(&p.ast, all[i].node));
        while !c.is_null() {
            let v = p.take_first(c);
            let s = p.ast.string(c);
            match values.iter_mut().find(|x| x.0 == s) {
                Some(x) => x.1 = v,
                None => values.push((s, v)),
            }
            c = p.ast.next(c);
        }
        p.ast.parent(all[i].node)
    } else {
        let declaration = all.iter().find(|u| p.ast.is_name_declaration(p.ast.parent(u.node))).expect("a declaration");
        p.ast.first(hoist_scope(&p.ast, declaration.node))
    };
    for &(property, name) in &variables {
        let value = values.iter().find(|v| v.0 == property).map_or(Node::NULL, |v| v.1);
        let new = p.ast.make_string(NAME, name);
        if !value.is_null() {
            names_in(&p.ast, value, stale);
            p.ast.add_back(new, value);
        }
        let var = p.node(VAR, &[new]);
        p.place_missing(var, p.ast.place(if value.is_null() { place } else { value }));
        p.ast.insert_before(var, place);
        p.changed(place);
    }
    if first.is_some() {
        p.changed(p.ast.parent(place));
        p.ast.detach(place);
    }
    for (i, u) in all.iter().enumerate() {
        if Some(i) == first {
            continue;
        }
        p.changed(u.node);
        let owner = p.ast.parent(u.node);
        if is_target(&p.ast, u.node) {
            assign_all(p, u.node, &variables, stale);
        } else if p.ast.is_name_declaration(owner) {
            p.ast.detach(owner);
        } else {
            let new = p.ast.make_string(NAME, of(p.ast.string(owner)));
            p.ast.replace(owner, new);
        }
    }
}

/// replaceAssignmentExpression: `x = {a: 1}` is `x_a = 1, x_b = void 0, true`.
fn assign_all(p: &mut Program, n: Node, variables: &[(Str, Str)], stale: &mut FxHashSet<Str>) {
    let value = value_of(&p.ast, n);
    names_in(&p.ast, value, stale);
    let mut rest = variables.to_vec();
    let mut all: Vec<(Str, Node)> = vec![];
    let mut c = p.ast.first(value);
    while !c.is_null() {
        let s = p.ast.string(c);
        let v = p.take_first(c);
        all.push((variables.iter().find(|x| x.0 == s).expect("a variable for the property").1, v));
        rest.retain(|x| x.0 != s);
        c = p.ast.next(c);
    }
    for (_, name) in rest {
        let zero = p.ast.make_number(0.0);
        all.push((name, p.node(VOID, &[zero])));
    }
    let mut new = Node::NULL;
    for (name, v) in all {
        let to = p.ast.make_string(NAME, name);
        let one = p.node(ASSIGN, &[to, v]);
        new = if new.is_null() { one } else { p.node(COMMA, &[new, one]) };
    }
    let last = p.ast.make(TRUE);
    new = if new.is_null() { last } else { p.node(COMMA, &[new, last]) };
    let old = p.ast.parent(n);
    p.place_missing(new, p.ast.place(old));
    if p.ast.is_name_declaration(old) {
        new = p.statement(new);
    }
    p.ast.replace(old, new);
}
