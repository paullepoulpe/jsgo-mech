//! Default values and patterns (Es6RewriteDestructuring), rest parameters (Es6RewriteRestParameters).
use super::{Files, classes, feature};
use crate::colors::{Color, standard};
use crate::jsdoc::bit;
use crate::node::{Node, flag};
use crate::program::Program;
use crate::token::Token::*;

pub fn convert_patterns(p: &mut Program, files: &mut Files) {
    let mut x = Patterns { p, files, script: Node::NULL, count: 0 };
    for s in x.files.with(feature::PATTERN) {
        if x.p.ast.parent(s) == x.p.js {
            x.script = s;
            x.visit(s);
        }
    }
}

struct Patterns<'a> {
    p: &'a mut Program,
    files: &'a mut Files,
    script: Node,
    count: u32,
}

impl Patterns<'_> {
    fn visit(&mut self, n: Node) {
        if self.p.ast.token(n) == PARAM_LIST {
            self.parameters(n);
        }
        let mut c = self.p.ast.first(n);
        while !c.is_null() {
            let next = self.p.ast.next(c);
            self.visit(c);
            c = next;
        }
        self.pattern(n);
    }

    fn next(&mut self) -> String {
        self.count += 1;
        format!("$jscomp$destructuring$var{}", self.count - 1)
    }

    /// `spot`: the last of the statements that were made for the parameters before.
    fn insert(&mut self, body: Node, spot: Node, s: Node) {
        if spot.is_null() { self.p.add_after_functions(body, s) } else { self.p.ast.insert_after(s, spot) }
    }

    /// pullDestructuringOutOfParams.
    fn parameters(&mut self, list: Node) {
        let body = self.p.ast.last(self.p.ast.parent(list));
        let mut spot = Node::NULL;
        let mut param = self.p.ast.first(list);
        while !param.is_null() {
            let next = self.p.ast.next(param);
            let p = &mut *self.p;
            let inner = p.ast.first(param);
            if p.ast.token(param) == DEFAULT_VALUE {
                let to = p.take_first(param);
                let value = p.take_first(param);
                let doc = p.ast.doc(to);
                p.ast.clear_doc(to);
                let is_name = p.ast.token(to) == NAME;
                let is_nothing = is_name
                    && match p.ast.token(value) {
                        NAME => p.is_name(value, "undefined"),
                        VOID => p.ast.is_immutable(p.ast.first(value)),
                        _ => false,
                    };
                let mut new = to;
                if !is_nothing {
                    if !is_name {
                        let color = p.color(to);
                        let name = self.next();
                        new = self.p.new_name(&name, color);
                    }
                    let p = &mut *self.p;
                    let same = p.copy(new);
                    let value = p.default_value(same, value);
                    let s = if is_name {
                        let to = p.copy(to);
                        let set = p.assign(to, value);
                        p.node(EXPR_RESULT, &[set])
                    } else {
                        p.declaration(VAR, to, value)
                    };
                    p.missing_at(s, param);
                    self.insert(body, spot, s);
                    spot = if is_name { s } else { self.assign(s) };
                }
                self.p.ast.replace(param, new);
                self.p.set_doc(new, doc);
            } else {
                let is_rest = p.ast.token(param) == ITER_REST;
                let pattern = if is_rest { inner } else { param };
                if p.ast.is_destructuring(pattern) {
                    let (color, doc) = (p.color(pattern), p.ast.doc(pattern));
                    let name = self.next();
                    let p = &mut *self.p;
                    let new = p.new_name(&name, color);
                    p.set_doc(new, doc);
                    p.ast.replace(pattern, new);
                    let same = p.new_name(&name, color);
                    let s = p.declaration(VAR, pattern, same);
                    p.missing_at(s, pattern);
                    self.insert(body, spot, s);
                    spot = self.assign(s);
                }
            }
            param = next;
        }
    }

    /// rewriteVarDestructuringDeclaration: variables, and a statement that sets them.
    fn assign(&mut self, var: Node) -> Node {
        let p = &mut *self.p;
        let lhs = p.ast.first(var);
        let mut names = vec![];
        p.ast.lhs_names(lhs, &mut names);
        for n in names {
            let new = p.ast.make_string(NAME, p.ast.string(n));
            p.at(new, n);
            p.ast.set(new, flag::IS_CONSTANT_NAME, p.ast.has(n, flag::IS_CONSTANT_NAME));
            let one = p.node(VAR, &[new]);
            p.at(one, n);
            p.ast.insert_before(one, var);
        }
        let to = p.take_first(lhs);
        let value = p.take_first(lhs);
        let set = p.assign(to, value);
        p.at(set, var);
        let s = p.node(EXPR_RESULT, &[set]);
        p.at(s, var);
        p.ast.replace(var, s);
        s
    }

    /// visitPattern.
    fn pattern(&mut self, n: Node) {
        let a = &self.p.ast;
        if !a.is_destructuring(n) {
            return;
        }
        let parent = a.parent(n);
        let around = a.parent(parent);
        match a.token(parent) {
            DESTRUCTURING_LHS if a.token(a.parent(around)) == FOR => {
                self.p.unsupported(n, "a pattern in the head of a loop")
            }
            DESTRUCTURING_LHS if matches!(a.token(a.parent(around)), FOR_IN | FOR_OF) => self.in_loop(n),
            DESTRUCTURING_LHS => self.replace(n, a.next(n), around, around),
            ASSIGN if a.token(around) == EXPR_RESULT => self.replace(n, a.next(n), parent, around),
            ASSIGN => self.wrap(parent),
            FOR_IN | FOR_OF => self.p.unsupported(n, "a pattern in the head of a loop"),
            CATCH => {
                let name = self.next();
                let p = &mut *self.p;
                let c = p.color(n);
                let block = p.ast.next(n);
                let new = p.new_name(&name, c);
                p.ast.replace(n, new);
                let same = p.new_name(&name, c);
                let var = p.declaration(LET, n, same);
                p.add_front(block, var);
            }
            _ => {}
        }
    }

    /// visitDestructuringPatternInEnhancedForInnerVars.
    fn in_loop(&mut self, n: Node) {
        let name = self.next();
        let p = &mut *self.p;
        let c = p.color(n);
        let lhs = p.ast.parent(n);
        let declaration = p.ast.parent(lhs);
        let block = p.ast.last(p.ast.parent(declaration));
        let new = p.new_name(&name, c);
        p.at(new, n);
        p.ast.replace(lhs, new);
        p.ast.detach(n);
        let same = p.new_name(&name, c);
        let inner = p.declaration(p.ast.token(declaration), n, same);
        p.missing_at(inner, n);
        let outer = p.node(BLOCK, &[inner]);
        p.ast.replace(block, outer);
        p.ast.add_back(outer, block);
    }

    /// wrapAssignOrDestructuringInCallToArrow.
    fn wrap(&mut self, assign: Node) {
        let name = self.next();
        let p = &mut *self.p;
        let to = p.take_first(assign);
        let value = p.take_first(assign);
        let c = p.color(value);
        let param = p.new_name(&name, c);
        let parameters = p.node(PARAM_LIST, &[param]);
        let same = p.new_name(&name, c);
        let set = p.assign(to, same);
        let s = p.node(EXPR_RESULT, &[set]);
        let same = p.new_name(&name, c);
        let back = p.node(RETURN, &[same]);
        let body = p.node(BLOCK, &[s, back]);
        let f = p.function(parameters, body, Color::UNKNOWN);
        p.ast.set(f, flag::ARROW_FN, true);
        let call = p.call(f, c, &[value]);
        p.missing_at(call, assign);
        p.ast.replace(assign, call);
        self.files.add(self.script, feature::ARROW);
        self.replace(to, self.p.ast.next(to), set, s);
    }

    /// replacePattern. `parent` is the declaration or the assignment, `s` its statement.
    fn replace(&mut self, n: Node, value: Node, parent: Node, s: Node) {
        self.p.ast.detach(value);
        if self.p.ast.token(n) == ARRAY_PATTERN {
            self.replace_array(n, value, parent, s)
        } else {
            self.replace_object(n, value, parent, s)
        }
        self.p.ast.detach(s);
    }

    fn set(&mut self, to: Node, value: Node, parent: Node, like: Node, s: Node) {
        let p = &mut *self.p;
        let t = p.ast.token(parent);
        let new = if t == ASSIGN {
            let set = p.assign(to, value);
            p.node(EXPR_RESULT, &[set])
        } else {
            p.declaration(t, to, value)
        };
        p.missing_at(new, like);
        p.ast.insert_before(new, s);
        self.pattern(to);
    }

    /// A variable for a value that can be missing, and the value with the default one.
    fn with_default(&mut self, value: Node, otherwise: Node, like: Node, s: Node) -> Node {
        let name = self.next();
        let p = &mut *self.p;
        let c = p.color(value);
        let var = p.new_variable(VAR, &name, value);
        p.missing_at(var, like);
        p.ast.insert_before(var, s);
        let same = p.new_name(&name, c);
        p.default_value(same, otherwise)
    }

    fn replace_object(&mut self, n: Node, value: Node, parent: Node, s: Node) {
        let name = self.next();
        let p = &mut *self.p;
        let color = p.color(n);
        let is_const = p.ast.token(parent) == CONST;
        let to = p.new_name(&name, color);
        let var = p.declaration(VAR, to, value);
        p.missing_at(var, n);
        if is_const {
            let d = p.ast.docs.of_bits(bit::CONST);
            p.ast.set_doc(var, d);
        }
        p.ast.insert_before(var, s);
        let mut c = p.ast.first(n);
        while !c.is_null() {
            let p = &mut *self.p;
            let next = p.ast.next(c);
            let key = match p.ast.token(c) {
                COMPUTED_PROP => p.take_first(c),
                STRING_KEY if p.ast.has(c, flag::QUOTED) => {
                    let s = p.ast.string(c);
                    p.string(s)
                }
                STRING_KEY => Node::NULL,
                _ => p.unsupported(c, "the rest of an object pattern"),
            };
            let is_computed = p.ast.token(c) == COMPUTED_PROP;
            let mut to = p.take_first(c);
            let mut otherwise = Node::NULL;
            if p.ast.token(to) == DEFAULT_VALUE {
                let first = p.take_first(to);
                otherwise = p.take_first(to);
                to = first;
            }
            let own = if is_computed && otherwise.is_null() { p.color(to) } else { color };
            let owner = p.new_name(&name, own);
            let mut value = if key.is_null() {
                p.get_prop(owner, p.ast.string(c), color)
            } else {
                p.colored(GETELEM, Color::UNKNOWN, &[owner, key])
            };
            if !otherwise.is_null() {
                value = self.with_default(value, otherwise, c, s);
            }
            if is_const {
                self.p.set_constant(to);
            }
            self.set(to, value, parent, c, s);
            c = next;
        }
    }

    fn replace_array(&mut self, n: Node, value: Node, parent: Node, s: Node) {
        let name = self.next();
        let p = &mut *self.p;
        let color = p.colors.native(standard::ITERATOR);
        let f = p.library("makeIterator");
        let call = p.call(f, color, &[value]);
        p.ast.set(call, flag::FREE_CALL, true);
        let var = p.new_variable(VAR, &name, call);
        p.missing_at(var, n);
        p.ast.insert_before(var, s);
        let step = |p: &mut Program, method: Color| {
            let owner = p.new_name(&name, color);
            p.at(owner, n);
            let f = p.get(owner, "next", method);
            p.call(f, Color::UNKNOWN, &[])
        };
        let mut c = p.ast.first(n);
        while !c.is_null() {
            let p = &mut *self.p;
            let next = p.ast.next(c);
            match p.ast.token(c) {
                EMPTY => {
                    let call = step(p, Color::TOP_OBJECT);
                    let e = p.node(EXPR_RESULT, &[call]);
                    p.missing_at(e, c);
                    p.ast.insert_before(e, s);
                }
                DEFAULT_VALUE => {
                    let call = step(p, Color::UNKNOWN);
                    let value = p.get(call, "value", Color::UNKNOWN);
                    let (to, otherwise) = (p.take_first(c), p.take_first(c));
                    let value = self.with_default(value, otherwise, c, s);
                    self.set(to, value, parent, n, s);
                }
                ITER_REST => {
                    let to = p.take_first(c);
                    let f = p.library("arrayFromIterator");
                    let owner = p.new_name(&name, color);
                    p.at(owner, n);
                    let result = p.colors.native(standard::ARRAY);
                    let call = p.call(f, result, &[owner]);
                    p.ast.set(call, flag::FREE_CALL, true);
                    self.set(to, call, parent, n, s);
                }
                _ => {
                    p.ast.detach(c);
                    let call = step(p, Color::UNKNOWN);
                    let value = p.get(call, "value", p.color(c));
                    self.set(c, value, parent, n, s);
                }
            }
            c = next;
        }
    }
}

pub fn convert_rest(p: &mut Program, files: &Files) {
    for s in files.with(feature::REST) {
        if p.ast.parent(s) == p.js {
            rest(p, s);
        }
    }
}

fn rest(p: &mut Program, n: Node) {
    let mut c = p.ast.first(n);
    while !c.is_null() {
        let next = p.ast.next(c);
        rest(p, c);
        c = next;
    }
    if p.ast.token(n) != ITER_REST {
        return;
    }
    let list = p.ast.parent(n);
    let body = p.ast.next(list);
    let index = p.ast.children(list).position(|c| c == n).expect("a parameter");
    p.ast.detach(n);
    if p.ast.first(body).is_null() {
        return;
    }
    let name = p.ast.first(n);
    let f = p.library("getRestArguments");
    let f = p.get(f, "apply", Color::UNKNOWN);
    let index = p.number(index as f64);
    let arguments = classes::arguments(p);
    let call = p.call(f, p.color(name), &[index, arguments]);
    let text = String::from_utf8_lossy(p.ast.names.get(p.ast.string(name))).into_owned();
    let var = p.new_variable(LET, &text, call);
    p.missing_at(var, body);
    p.add_after_functions(body, var);
}
