//! `let` and `const` as `var` (Es6RewriteBlockScopedDeclaration), functions in blocks as
//! variables (Es6RewriteBlockScopedFunctionDeclaration).
//!
//! No name is there twice after Normalize, so what a name refers to is a matter of its text.
use super::functions::Outer;
use crate::colors::Color;
use crate::names::Str;
use crate::node::{Node, flag};
use crate::program::Program;
use crate::token::Token::*;
use rustc_hash::{FxHashMap, FxHashSet};

pub fn convert_functions(p: &mut Program) {
    let mut blocks = vec![];
    for n in (1..p.ast.len() as u32).map(Node) {
        let a = &p.ast;
        let b = a.parent(n);
        if a.token(n) == FUNCTION && a.token(b) == BLOCK && a.token(a.parent(b)) != FUNCTION && p.is_in_js(n) {
            blocks.push(b);
        }
    }
    let mut seen = FxHashSet::default();
    for b in blocks {
        if !seen.insert(b) {
            continue;
        }
        let all: Vec<Node> = p.ast.children(b).filter(|&c| p.ast.token(c) == FUNCTION).collect();
        for f in all {
            let old = p.ast.first(f);
            let name = p.copy(old);
            let var = p.node(LET, &[name]);
            p.at(var, f);
            p.ast.set_string(old, Str(0));
            p.ast.detach(f);
            p.add_front(b, var);
            p.ast.add_back(name, f);
        }
    }
}

fn is_loop(p: &Program, n: Node) -> bool {
    matches!(p.ast.token(n), FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | DO | WHILE)
}

/// The loop around n, unless there is a function before it.
fn loop_of(p: &Program, mut n: Node) -> Node {
    while !n.is_null() && !is_loop(p, n) {
        if p.ast.token(n) == FUNCTION {
            return Node::NULL;
        }
        n = p.ast.parent(n);
    }
    n
}

/// The variables of a loop that functions in it keep.
struct Loop {
    node: Node,
    name: String,
    vars: Vec<Str>,
}

#[derive(Default)]
struct Loops {
    /// The variables that are in a loop: the name in the declaration, and the loop.
    declared: FxHashMap<Str, (Node, Node)>,
    references: FxHashMap<Str, Vec<Node>>,
    loops: Vec<Loop>,
    /// The functions, and object literals with accessors, that use such variables, and of which loops.
    users: Vec<(Node, Vec<usize>)>,
}

pub fn convert_declarations(p: &mut Program) {
    let mut all = vec![];
    let mut x = Loops::default();
    let mut scripts = FxHashSet::default();
    for n in (1..p.ast.len() as u32).map(Node) {
        if !matches!(p.ast.token(n), LET | CONST) || !p.is_in_js(n) {
            continue;
        }
        all.push(n);
        let around = loop_of(p, n);
        if around.is_null() {
            continue;
        }
        let names: Vec<Node> = p.ast.children(n).collect();
        for name in names {
            if p.ast.first(name).is_null() && p.ast.token(p.ast.parent(n)) != FOR_IN {
                let undefined = p.undefined();
                p.at_tree(undefined, name);
                p.ast.add_back(name, undefined);
            }
            x.declared.insert(p.ast.string(name), (name, around));
        }
        scripts.insert(p.ast.script_of(n));
    }
    if !scripts.is_empty() {
        let mut order: Vec<Node> = scripts.into_iter().collect();
        order.sort_unstable_by_key(|s| s.0);
        for s in order {
            x.find(p, s);
        }
        if !x.loops.is_empty() {
            x.convert(p, &mut all);
        }
    }
    for n in all {
        if !p.ast.parent(n).is_null() && matches!(p.ast.token(n), LET | CONST) {
            to_var(p, n);
        }
    }
}

/// extractInlineJSDoc, maybeAddConstJSDoc.
fn move_doc(p: &mut Program, from: Node, name: Node, to: Node, with_const: bool) {
    let mut d = p.ast.doc(from);
    if d.is_none() {
        d = p.ast.doc(name);
        p.ast.clear_doc(name);
    }
    if with_const && p.ast.token(from) == CONST {
        d = Some(p.ast.docs.with_const(d));
    }
    p.set_doc(to, d);
}

/// handleLetConstDeclarationList. After Normalize only one in a loop has several names.
fn to_var(p: &mut Program, n: Node) {
    let parent = p.ast.parent(n);
    let name = p.ast.first(n);
    if p.ast.token(parent) == FOR_IN {
        let var = p.copy_tree(n);
        p.ast.set_token(var, VAR);
        let target = p.copy(p.ast.first(var));
        move_doc(p, n, name, var, false);
        p.ast.replace(n, target);
        return before_loop(p, var, parent);
    }
    let is_for = p.ast.token(parent) == FOR;
    let empty = p.ast.make(EMPTY);
    p.at(empty, n);
    loop {
        let name = p.take_first(n);
        if name.is_null() {
            break;
        }
        let var = p.node(VAR, &[name]);
        p.at(var, n);
        move_doc(p, n, name, var, !is_for);
        if is_for { before_loop(p, var, parent) } else { p.ast.insert_before(var, n) }
    }
    if is_for { p.ast.replace(n, empty) } else { p.ast.detach(n) }
}

fn before_loop(p: &mut Program, s: Node, mut around: Node) {
    while p.ast.token(p.ast.parent(around)) == LABEL {
        around = p.ast.parent(around);
    }
    p.ast.insert_before(s, around);
}

impl Loops {
    /// The references, and the outermost function between each and the loop of its variable.
    fn find(&mut self, p: &mut Program, n: Node) {
        if p.ast.token(n) == NAME && let Some(&(_, around)) = self.declared.get(&p.ast.string(n)) {
            let name = p.ast.string(n);
            self.references.entry(name).or_default().push(n);
            let (mut outer, mut c) = (Node::NULL, n);
            while c != around {
                if p.ast.token(c) == FUNCTION {
                    outer = c;
                }
                c = p.ast.parent(c);
            }
            if !outer.is_null() {
                if matches!(p.ast.token(p.ast.parent(outer)), GETTER_DEF | SETTER_DEF) {
                    outer = p.ast.grandparent(outer);
                    assert!(p.ast.token(outer) == OBJECTLIT, "an object literal");
                }
                let i = self.loops.iter().position(|l| l.node == around).unwrap_or_else(|| {
                    let name = format!("$jscomp$loop${}", p.unique_id(n));
                    self.loops.push(Loop { node: around, name, vars: vec![] });
                    self.loops.len() - 1
                });
                if !self.loops[i].vars.contains(&name) {
                    self.loops[i].vars.push(name);
                }
                match self.users.iter_mut().find(|u| u.0 == outer) {
                    Some(u) if u.1.contains(&i) => {}
                    Some(u) => u.1.push(i),
                    None => self.users.push((outer, vec![i])),
                }
            }
        }
        let mut c = p.ast.first(n);
        while !c.is_null() {
            self.find(p, c);
            c = p.ast.next(c);
        }
    }

    /// transformLoopClosure.
    fn convert(&mut self, p: &mut Program, all: &mut Vec<Node>) {
        let mut wrappers = vec![];
        for (n, loops) in std::mem::take(&mut self.users) {
            if p.ast.token(n) == OBJECTLIT {
                let mut body = p.ast.parent(n);
                while !matches!(p.ast.token(body), FUNCTION | SCRIPT) {
                    body = p.ast.parent(body);
                }
                if p.ast.token(body) == FUNCTION {
                    body = p.ast.last(body);
                }
                let mut outer = Outer::new(p, body, false);
                outer.update(p, n);
                outer.declare(p);
                all.extend(p.ast.children(body).filter(|&c| matches!(p.ast.token(c), LET | CONST)));
            }
            let mut names = vec![];
            for i in loops {
                let object = &self.loops[i].name;
                names.push((object, format!("{object}$jscomp$loop_param${}", p.unique_id(n))));
            }
            let params: Vec<Node> = names.iter().map(|n| p.new_name(&n.1, Color::TOP_OBJECT)).collect();
            let arguments: Vec<Node> = names.iter().map(|n| p.new_name(n.0, Color::TOP_OBJECT)).collect();
            let params = p.node(PARAM_LIST, &params);
            let back = p.node(RETURN, &[]);
            let body = p.node(BLOCK, &[back]);
            let f = p.function(params, body, Color::TOP_OBJECT);
            let call = p.call(f, p.color(n), &arguments);
            p.ast.set(call, flag::FREE_CALL, true);
            p.missing_at(call, n);
            p.ast.replace(n, call);
            p.ast.add_back(back, n);
            for (object, param) in names {
                let [object, param] = [object, &param].map(|s| p.ast.names.add(s.as_bytes()));
                wrappers.push((body, object, param));
            }
        }
        for i in 0..self.loops.len() {
            self.convert_loop(p, i);
        }
        for (body, object, param) in wrappers {
            rename(p, body, object, param);
        }
    }

    /// The property of the loop object, instead of the variable at `like`.
    fn property(&self, p: &mut Program, i: usize, like: Node) -> Node {
        let object = p.new_name(&self.loops[i].name, Color::TOP_OBJECT);
        let n = p.get_prop(object, p.ast.string(like), p.color(like));
        p.at_tree(n, like)
    }

    fn convert_loop(&self, p: &mut Program, i: usize) {
        let around = self.loops[i].node;
        let t = p.ast.token(around);
        let next = p.colored(OBJECTLIT, Color::TOP_OBJECT, &[]);
        for name in &self.loops[i].vars {
            let declared = self.declared[name].0;
            let in_head = p.ast.grandparent(declared) == around;
            let value = if in_head { self.property(p, i, declared) } else { p.undefined() };
            let k = p.key(*name, value);
            p.ast.add_back(next, k);
        }
        let to = p.new_name(&self.loops[i].name, Color::TOP_OBJECT);
        let update = p.assign(to, next);
        let to = p.new_name(&self.loops[i].name, Color::TOP_OBJECT);
        let empty = p.colored(OBJECTLIT, Color::TOP_OBJECT, &[]);
        let var = p.declaration(VAR, to, empty);
        p.at_tree(var, around);
        before_loop(p, var, around);
        if t == FOR {
            let first = p.ast.first(around);
            let empty = p.ast.make(EMPTY);
            p.ast.replace(first, empty);
            if p.ast.token(first) != EMPTY {
                let s = if p.ast.is_name_declaration(first) { first } else { p.statement(first) };
                before_loop(p, s, around);
            }
            let step = p.ast.next(p.ast.second(around));
            if p.ast.token(step) == EMPTY {
                p.missing_at(update, around);
                p.ast.replace(step, update);
            } else {
                super::wrap(p, step, |p, step| {
                    let e = p.comma(update, step);
                    p.missing_at(e, around)
                });
            }
        } else {
            let s = p.node(EXPR_RESULT, &[update]);
            p.missing_at(s, around);
            let body = if t == DO { p.ast.first(around) } else { p.ast.last(around) };
            p.add_front(body, s);
        }
        for name in &self.loops[i].vars {
            for &n in &self.references[name] {
                let parent = p.ast.parent(n);
                if t == FOR_IN && p.ast.first(around) == parent {
                    let to = self.property(p, i, n);
                    let value = p.copy(n);
                    let set = p.assign(to, value);
                    let s = p.node(EXPR_RESULT, &[set]);
                    p.missing_at(s, n);
                    p.ast.insert_after(s, p.ast.first(p.ast.last(around)));
                } else if p.ast.is_name_declaration(parent) {
                    self.declaration(p, i, n);
                } else {
                    let new = self.property(p, i, n);
                    p.ast.replace(n, new);
                }
            }
        }
    }

    /// replaceDeclarationWithProperty.
    fn declaration(&self, p: &mut Program, i: usize, n: Node) {
        let old = p.ast.parent(n);
        if p.ast.token(old) != VAR {
            to_var(p, old);
        }
        let var = p.ast.parent(n);
        if p.ast.first(n).is_null() {
            return p.ast.detach(var);
        }
        let to = self.property(p, i, n);
        let value = p.take_first(n);
        let set = p.assign(to, value);
        move_doc(p, var, n, var, false);
        p.set_doc(set, p.ast.doc(var));
        let s = p.node(EXPR_RESULT, &[set]);
        p.missing_at(s, var);
        p.ast.replace(var, s);
    }
}

fn rename(p: &mut Program, n: Node, from: Str, to: Str) {
    if p.ast.is_name_of(n, from) {
        return p.ast.set_string(n, to);
    }
    let mut c = p.ast.first(n);
    while !c.is_null() {
        rename(p, c, from, to);
        c = p.ast.next(c);
    }
}
