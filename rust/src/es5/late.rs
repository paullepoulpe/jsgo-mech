//! LateEs6ToEs3Converter: computed properties, methods of object literals, templates.
use crate::colors::{Color, standard};
use crate::jsdoc::bit;
use crate::names::Str;
use crate::node::{Node, flag};
use crate::program::Program;
use crate::token::Token::*;

pub fn convert(p: &mut Program, script: Node) {
    let mut place = p.ast.first(script);
    visit(p, script, &mut place);
}

/// `place`: before which statement the first arguments of tags go.
fn visit(p: &mut Program, n: Node, place: &mut Node) {
    let mut c = p.ast.first(n);
    while !c.is_null() {
        let next = p.ast.next(c);
        visit(p, c, place);
        c = next;
    }
    let parent = p.ast.parent(n);
    match p.ast.token(n) {
        ASSIGN if p.is_library(p.ast.first(n), "createTemplateTagFirstArgWithRaw") => {
            if p.ast.token(p.ast.last(n)) == FUNCTION {
                *place = p.ast.next(parent);
            }
        }
        OBJECTLIT if p.ast.children(n).any(|c| p.ast.token(c) == COMPUTED_PROP) => computed(p, n),
        MEMBER_FUNCTION_DEF if p.ast.token(parent) == OBJECTLIT => {
            let like = p.ast.first(p.ast.first(n));
            let f = p.take_first(n);
            let k = p.key(p.ast.string(n), f);
            p.set_doc(k, p.ast.doc(n));
            p.ast.replace(n, k);
            p.at(k, like);
        }
        TAGGED_TEMPLATELIT => tagged(p, n, *place),
        TEMPLATELIT if p.ast.token(parent) != TAGGED_TEMPLATELIT => template(p, n),
        _ => {}
    }
}

/// visitObjectWithComputedProperty.
fn computed(p: &mut Program, n: Node) {
    let color = p.color(n);
    let mut all = vec![];
    let mut c = p.ast.first(n);
    while !c.is_null() {
        let next = p.ast.next(c);
        if p.ast.flags(c) & (flag::COMPUTED_PROP_GETTER | flag::COMPUTED_PROP_SETTER) != 0 {
            p.unsupported(c, "a computed getter or setter of an object literal");
        }
        if !matches!(p.ast.token(c), GETTER_DEF | SETTER_DEF) {
            p.ast.detach(c);
            all.push(c);
        }
        c = next;
    }
    let name = format!("$jscomp$compprop{}", p.unique_id(n));
    let mut result = p.new_name(&name, color);
    for &c in all.iter().rev() {
        let owner = p.new_name(&name, color);
        let (to, value) = if p.ast.token(c) == COMPUTED_PROP {
            let (key, value) = (p.take_first(c), p.take_first(c));
            (p.colored(GETELEM, Color::UNKNOWN, &[owner, key]), value)
        } else {
            let value = p.take_first(c);
            if p.ast.has(c, flag::QUOTED) {
                p.ast.set_token(c, STRINGLIT);
                p.set_color(c, Color::STRING);
                p.ast.set(c, flag::QUOTED, false);
                (p.colored(GETELEM, Color::UNKNOWN, &[owner, c]), value)
            } else {
                (p.get_prop(owner, p.ast.string(c), Color::STRING), value)
            }
        };
        let set = p.assign(to, value);
        result = p.comma(set, result);
    }
    let s = p.ast.enclosing_statement(n);
    let to = p.new_name(&name, color);
    let var = if matches!(p.ast.token(s), FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | DO | WHILE) {
        super::wrap(p, n, |p, n| {
            let to = p.new_name(&name, color);
            let set = p.assign(to, n);
            let e = p.comma(set, result);
            p.missing_at(e, n)
        });
        p.node(VAR, &[to])
    } else {
        p.missing_at(result, n);
        p.ast.replace(n, result);
        p.declaration(VAR, to, n)
    };
    p.missing_at(var, s);
    p.ast.insert_before(var, s);
}

fn cooked(p: &mut Program, n: Node) -> Str {
    p.ast.template(n).1.expect("the text of a template")
}

/// visitTemplateLiteral.
fn template(p: &mut Program, n: Node) {
    let count = p.ast.child_count(n);
    let first = p.take_first(n);
    let start = cooked(p, first);
    let text = p.string(start);
    if count == 1 {
        return p.ast.replace(n, text);
    }
    let part = p.take_first(n);
    let part = p.take_first(part);
    let mut sum = p.sum(text, part);
    for i in 2..count {
        let c = p.take_first(n);
        let part = if p.ast.token(c) == TEMPLATELIT_STRING {
            let s = cooked(p, c);
            if s == Str(0) {
                continue;
            }
            if i == 2 && start == Str(0) {
                sum = p.ast.second(sum);
                p.ast.detach(sum);
            }
            p.string(s)
        } else {
            p.take_first(c)
        };
        sum = p.sum(sum, part);
    }
    p.missing_at(sum, n);
    p.ast.replace(n, sum);
}

/// visitTaggedTemplateLiteral.
fn tagged(p: &mut Program, n: Node, place: Node) {
    let literal = p.ast.last(n);
    let texts: Vec<_> = p.ast.children(literal).filter(|&c| p.ast.token(c) == TEMPLATELIT_STRING).collect();
    let texts: Vec<_> = texts.into_iter().map(|c| p.ast.template(c)).collect();
    let color = p.colors.native(standard::I_TEMPLATE_ARRAY);
    let list = p.colored(ARRAYLIT, color, &[]);
    for t in &texts {
        let s = match t.1 {
            Some(s) => p.string(s),
            None => p.undefined(),
        };
        p.ast.add_back(list, s);
    }
    let call = if texts.iter().all(|t| t.1 == Some(t.0)) {
        let f = p.library("createTemplateTagFirstArg");
        p.call(f, color, &[list])
    } else {
        let c = p.colors.native(standard::ARRAY);
        let raw = p.colored(ARRAYLIT, c, &[]);
        for t in &texts {
            let s = p.string(t.0);
            p.ast.add_back(raw, s);
        }
        let f = p.library("createTemplateTagFirstArgWithRaw");
        p.call(f, color, &[list, raw])
    };
    let name = format!("$jscomp$templatelit${}", p.unique_id(n));
    let var = p.new_variable(VAR, &name, call);
    let d = p.ast.docs.of_bits(bit::NOINLINE);
    p.ast.set_doc(var, d);
    p.missing_at(var, n);
    p.ast.insert_before(var, place);
    let argument = p.copy(p.ast.first(var));
    let tag = p.take_first(n);
    let new = p.call(tag, p.color(n), &[argument]);
    let subs: Vec<Node> = p.ast.children(literal).filter(|&c| p.ast.token(c) != TEMPLATELIT_STRING).collect();
    for c in subs {
        let e = p.take_first(c);
        p.ast.add_back(new, e);
    }
    p.missing_at(new, literal);
    p.ast.replace(n, new);
}
