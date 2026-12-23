//! PeepholeMinimizeConditions: conditions, negations, exits and `if`.
use super::minimized::Measure;
use crate::decompose::{can_change, is_known_constant};
use crate::node::{Ast, Node};
use crate::print::precedence;
use crate::program::Program;
use crate::token::Token::{self, *};
use crate::util::{Value, is_assignment};

impl Program {
    fn is_boolean(&self, n: Node) -> bool {
        self.ast.known_value(n) == Value::Boolean
    }
    fn detached(&mut self, n: Node) -> Node {
        self.ast.detach(n);
        n
    }
    /// A new node at the place of `like`.
    fn node_at(&mut self, t: Token, children: &[Node], like: Node) -> Node {
        let n = self.node(t, children);
        self.at(n, like)
    }

    pub(super) fn minimize_conditions(&mut self, n: Node, late: bool, m: &mut Measure) -> Node {
        let a = &self.ast;
        let first = a.first(n);
        match a.token(n) {
            THROW | RETURN => self.minimize_exit(n),
            NOT => {
                self.minimize_condition(first, m);
                self.minimize_not(n)
            }
            IF => {
                self.simplify_condition(first);
                self.minimize_if(n, late, m)
            }
            EXPR_RESULT => {
                let e = self.simplify_condition(first);
                let [_, mut short] = m.minimize(&self.ast, e);
                if short.is_not() {
                    short = m.strip(&self.ast, short);
                }
                self.use_measured(e, short, m);
                n
            }
            HOOK => {
                self.simplify_condition(first);
                self.minimize_hook(n, m)
            }
            WHILE | DO => {
                self.minimize_condition(a.condition(n), m);
                n
            }
            FOR => {
                if late {
                    self.join_condition(n);
                }
                self.minimize_condition(self.ast.condition(n), m);
                n
            }
            BLOCK => {
                self.replace_ifs(n);
                n
            }
            _ => n,
        }
    }

    fn minimize_condition(&mut self, n: Node, m: &mut Measure) {
        let n = self.simplify_condition(n);
        let [plain, _] = m.minimize(&self.ast, n);
        self.use_measured(n, plain, m);
    }

    /// performConditionSubstitutions: only the truth of n matters.
    fn simplify_condition(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let t = a.token(n);
        match t {
            OR | AND => {
                let (left, right) = (a.first(n), a.last(n));
                let left = self.simplify_condition(left);
                let right = self.simplify_condition(right);
                let Some(v) = self.effects().boolean(right) else { return n };
                let keeps_left = v == (t == AND);
                let has_effect = !keeps_left && self.may_do(left);
                self.ast.detach_children(n);
                let new = if keeps_left {
                    left
                } else if has_effect {
                    self.node(COMMA, &[left, right])
                } else {
                    right
                };
                self.put(n, new)
            }
            HOOK => {
                let (condition, x, y) = (a.first(n), a.second(n), a.last(n));
                let x = self.simplify_condition(x);
                let y = self.simplify_condition(y);
                let e = self.effects();
                let (v, w) = (e.boolean(x), e.boolean(y));
                let operands = match (v, w) {
                    (Some(true), Some(false)) => [condition, Node::NULL],
                    (Some(false), Some(true)) => [Node::NULL, condition],
                    (Some(true), _) => [condition, y],
                    (_, Some(false)) => [condition, x],
                    _ if !self.may_do(condition) && !self.may_do(x) && self.ast.is_equivalent(condition, x) => [x, y],
                    _ => return n,
                };
                self.ast.detach_children(n);
                let new = match operands {
                    [c, Node::NULL] => c,
                    [Node::NULL, c] => self.node(NOT, &[c]),
                    _ => self.node(if v != Some(true) && w == Some(false) { AND } else { OR }, &operands),
                };
                self.put(n, new)
            }
            _ => {
                let Some(v) = self.effects().boolean(n) else { return n };
                let v = v as u8 as f64;
                if t == NUMBER && self.ast.number(n) == v {
                    return n;
                }
                let new = self.ast.make_number(v);
                self.put(n, new)
            }
        }
    }

    /// tryMinimizeNot.
    fn minimize_not(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let c = a.first(n);
        let t = match a.token(c) {
            EQ => NE,
            NE => EQ,
            SHEQ => SHNE,
            SHNE => SHEQ,
            NOT if self.is_boolean(a.first(c)) => {
                let new = self.take_first(c);
                return self.put(n, new);
            }
            _ => return n,
        };
        self.ast.detach(c);
        self.ast.set_token(c, t);
        self.put(n, c)
    }

    fn minimize_hook(&mut self, n: Node, m: &mut Measure) -> Node {
        let a = &self.ast;
        let condition = a.first(n);
        let (x, y) = (a.next(condition), a.last(n));
        if self.is_boolean(x) && self.is_boolean(y) {
            let e = self.effects();
            let new = match (e.boolean(x), e.boolean(y)) {
                (Some(true), Some(false)) => {
                    let c = self.detached(condition);
                    if self.is_boolean(c) {
                        c
                    } else {
                        let not = self.node_at(NOT, &[c], n);
                        self.node_at(NOT, &[not], n)
                    }
                }
                (Some(false), Some(true)) => {
                    let c = self.detached(condition);
                    self.node_at(NOT, &[c], n)
                }
                _ => Node::NULL,
            };
            if !new.is_null() {
                self.put(n, new);
                return if self.ast.token(new) == NOT { self.minimize_not(new) } else { new };
            }
        }
        let [_, short] = m.minimize(&self.ast, condition);
        if short.is_not() {
            let short = m.strip(&self.ast, short);
            self.use_measured(condition, short, m);
            self.ast.detach(x);
            self.ast.add_back(n, x);
            self.changed(n);
        } else {
            self.use_measured(condition, short, m);
        }
        n
    }

    // --- exits

    /// tryRemoveRedundantExit and tryReplaceExitWithBreak, for `return` and `throw`.
    fn minimize_exit(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let e = a.first(n);
        let is_pure = e.is_null() || !can_change(a, e, &|n| is_known_constant(a, n)) && !self.may_do(e);
        let follow = a.follow(n);
        let after = skip_finally(a, follow);
        // Where nothing follows, only `return` does the same.
        let is_same = |after: Node| {
            if after.is_null() { a.token(n) == RETURN && e.is_null() } else { is_same_exit(a, n, after, self.normalized) }
        };
        if (follow == after || is_pure) && is_same(after) {
            self.changed(n);
            self.ast.detach(n);
            return Node::NULL;
        }
        let mut target = n;
        while !a.is_break_target(target, None) {
            if matches!(a.token(target), FUNCTION | SCRIPT) {
                return n;
            }
            target = a.parent(target);
        }
        let of_target = a.follow(target);
        let after_target = skip_finally(a, of_target);
        if (of_target == after_target && follow == after || is_pure) && is_same(after_target) {
            let new = self.ast.make(BREAK);
            return self.put(n, new);
        }
        n
    }

    // --- if

    /// tryReplaceIf: `if` statements that end in `return` or `throw`.
    fn replace_ifs(&mut self, block: Node) {
        let mut next = self.ast.first(block);
        while !next.is_null() {
            let a = &self.ast;
            let n = next;
            next = a.next(n);
            if a.token(n) != IF {
                continue;
            }
            let condition = a.first(n);
            let then = a.next(condition);
            let otherwise = a.next(then);
            if !otherwise.is_null() {
                if must_exit(a, then) {
                    self.ast.detach(otherwise);
                    self.ast.insert_after(otherwise, n);
                    self.changed(block);
                    // Java goes on with what was the next statement.
                }
                continue;
            }
            let returns = a.token(then) == BLOCK && a.has_one_child(then) && a.token(a.first(then)) == RETURN;
            if next.is_null() || !returns {
                continue;
            }
            if a.token(next) == IF {
                let other = a.first(next);
                let (then2, else2) = (a.next(other), a.next(a.next(other)));
                let is_or = self.is_same_tree(then, then2);
                if !is_or && (else2.is_null() || !self.is_same_tree(then, else2)) {
                    continue;
                }
                self.ast.detach(n);
                let mut condition = self.detached(condition);
                if !is_or {
                    condition = self.node_at(NOT, &[condition], condition);
                }
                let new = self.node(if is_or { OR } else { AND }, &[condition]);
                self.ast.replace(other, new);
                self.ast.add_back(new, other);
                self.changed(new);
            } else if a.token(next) == RETURN && !a.first(next).is_null() {
                let x = a.first(a.first(then));
                let x = if x.is_null() { self.void_zero(n) } else { self.detached(x) };
                let y = self.take_first(next);
                self.ast.detach(condition);
                let hook = self.node_at(HOOK, &[condition, x, y], n);
                let new = self.node(RETURN, &[hook]);
                self.ast.replace(n, new);
                self.ast.detach(next);
                self.changed(block);
                break;
            }
        }
    }

    fn minimize_if(&mut self, n: Node, late: bool, m: &mut Measure) -> Node {
        let a = &self.ast;
        let condition = a.first(n);
        if a.is_literal(condition) {
            return n;
        }
        let then = a.next(condition);
        let otherwise = a.next(then);
        let [plain, short] = m.minimize(a, condition);
        let limit = precedence(AND);
        if otherwise.is_null() {
            if is_expression_block(a, then) {
                let e = a.first(then);
                let is_assignment_to_property = |n: Node| a.token(n) == GETPROP && a.token(a.parent(n)) == ASSIGN;
                if !late && a.any(e, &is_assignment_to_property, &|n| a.token(n) != FUNCTION) {
                    self.use_measured(condition, plain, m);
                    return n;
                }
                if !short.is_not() && short.is_below(limit) && precedence(a.token(a.first(e))) < limit {
                    self.use_measured(condition, short, m);
                    return n;
                }
                let (operator, used) = if short.is_not() { (OR, m.strip(a, short)) } else { (AND, short) };
                let c = self.use_measured(condition, used, m);
                self.ast.detach(c);
                let e = self.take_first(e);
                let new = self.node_at(operator, &[c, e], n);
                let new = self.statement(new);
                return self.put(n, new);
            }
            let inner = a.first(then);
            if a.token(then) == BLOCK && a.has_one_child(then) && a.token(inner) == IF {
                let other = a.first(inner);
                let body = a.next(other);
                if a.next(body).is_null() && !(plain.is_below(limit) && precedence(a.token(other)) < limit) {
                    let place = a.place(condition);
                    let c = self.use_measured(condition, plain, m);
                    self.ast.detach_children(n);
                    self.ast.detach(other);
                    self.ast.detach(body);
                    let new = self.node(AND, &[c, other]);
                    self.ast.set_place(new, place);
                    self.ast.add_back(n, new);
                    self.ast.add_back(n, body);
                    self.changed(n);
                    return n;
                }
            }
            self.use_measured(condition, plain, m);
            return n;
        }
        self.remove_repeated(n, then, otherwise);
        let a = &self.ast;
        if short.is_not() && !takes_else(a, otherwise) {
            let short = m.strip(a, short);
            self.use_measured(condition, short, m);
            self.ast.detach(then);
            self.ast.add_back(n, then);
            self.changed(n);
            return n;
        }
        let returned = |b: Node| {
            let r = a.first(b);
            let is = a.token(b) == BLOCK && a.has_one_child(b) && a.token(r) == RETURN;
            if is { a.first(r) } else { Node::NULL }
        };
        let (x, y) = (returned(then), returned(otherwise));
        if !x.is_null() && !y.is_null() {
            let hook = self.hook_of(n, short, m, x, y);
            let new = self.node(RETURN, &[hook]);
            return self.put(n, new);
        }
        let expression = |b: Node| if is_expression_block(a, b) { a.first(a.first(b)) } else { Node::NULL };
        let (x, y) = (expression(then), expression(otherwise));
        if !x.is_null() && !y.is_null() {
            let t = a.token(x);
            let to = a.first(x);
            if t == a.token(y)
                && is_assignment(t)
                && self.is_same_tree(to, a.first(y))
                && !self.effects().may_change_state(to)
                && (!self.may_do(condition) || t == ASSIGN && self.ast.token(to) == NAME)
            {
                let (value, other) = (self.ast.last(x), self.ast.last(y));
                self.ast.detach(to);
                let hook = self.hook_of(n, short, m, value, other);
                let new = self.node_at(t, &[to, hook], x);
                let new = self.statement(new);
                return self.put(n, new);
            }
            let hook = self.hook_of(n, short, m, x, y);
            let new = self.node(EXPR_RESULT, &[hook]);
            return self.put(n, new);
        }
        // One of them declares a variable, the other one assigns to it.
        let variable = |b: Node| {
            let v = a.first(b);
            let is = a.token(b) == BLOCK && a.has_one_child(b) && a.token(v) == VAR && a.has_one_child(v);
            if is { a.first(v) } else { Node::NULL }
        };
        let assigns = |e: Node, v: Node| {
            !e.is_null()
                && !v.is_null()
                && a.token(e) == ASSIGN
                && !a.first(v).is_null()
                && a.token(a.first(e)) == NAME
                && a.string(a.first(e)) == a.string(v)
        };
        let (v, w) = (variable(then), variable(otherwise));
        let (name, values) = if assigns(y, v) {
            (v, [a.first(v), a.last(y)])
        } else if assigns(x, w) {
            (w, [a.last(x), a.first(w)])
        } else {
            self.use_measured(condition, plain, m);
            return n;
        };
        let hook = self.hook_of(n, short, m, values[0], values[1]);
        let var = self.ast.parent(name);
        self.ast.detach(var);
        self.ast.add_back(name, hook);
        self.put(n, var)
    }
    /// The condition of an IF and two values, which are taken from where they are.
    fn hook_of(&mut self, n: Node, short: super::minimized::Measured, m: &Measure, x: Node, y: Node) -> Node {
        let c = self.use_measured(self.ast.first(n), short, m);
        for n in [c, x, y] {
            self.ast.detach(n);
        }
        self.node_at(HOOK, &[c, x, y], n)
    }

    /// tryRemoveRepeatedStatements: what both branches do last comes after the IF.
    fn remove_repeated(&mut self, n: Node, then: Node, otherwise: Node) {
        let parent = self.ast.parent(n);
        if !self.normalized || !matches!(self.ast.token(parent), SCRIPT | BLOCK | MODULE_BODY | ROOT) {
            return;
        }
        loop {
            let (x, y) = (self.ast.last(then), self.ast.last(otherwise));
            if x.is_null() || y.is_null() || !self.is_same_tree(x, y) {
                return;
            }
            self.ast.detach(x);
            self.ast.detach(y);
            self.ast.insert_after(x, n);
            self.changed(parent);
        }
    }

    /// tryJoinForCondition: a loop whose body starts with `if (x) break;`.
    fn join_condition(&mut self, n: Node) {
        let a = &self.ast;
        let first = a.first(a.last(n));
        if first.is_null() || a.token(first) != IF {
            return;
        }
        let then = a.second(first);
        let exit = a.first(then);
        if exit.is_null() || a.token(exit) != BREAK || !a.first(exit).is_null() {
            return;
        }
        let otherwise = a.next(then);
        if otherwise.is_null() {
            self.redeclare_vars(then);
            self.ast.detach(first);
        } else {
            self.ast.detach(otherwise);
            self.ast.replace(first, otherwise);
        }
        let c = self.take_first(first);
        let not = self.node_at(NOT, &[c], c);
        let condition = self.ast.condition(n);
        if self.ast.token(condition) == EMPTY {
            self.put(condition, not);
        } else {
            let new = self.ast.make(AND);
            self.put(condition, new);
            self.ast.add_back(new, condition);
            self.ast.add_back(new, not);
        }
    }
}

fn skip_finally(a: &Ast, mut n: Node) -> Node {
    while !n.is_null() && a.is_finally(n) {
        n = a.follow(n);
    }
    n
}
/// areMatchingExits. A value can only be the same if the names are unique.
fn is_same_exit(a: &Ast, x: Node, y: Node, normalized: bool) -> bool {
    if !normalized && !a.first(x).is_null() {
        return false;
    }
    let throws = a.token(x) == THROW || !a.first(x).is_null() && !a.is_literal(a.last(x));
    a.is_equivalent(x, y) && (!throws || a.handler(x) == a.handler(y))
}
/// statementMustExitParent.
fn must_exit(a: &Ast, mut n: Node) -> bool {
    while a.token(n) == BLOCK && !a.first(n).is_null() {
        n = a.last(n);
    }
    matches!(a.token(n), THROW | RETURN)
}
/// isFoldableExpressBlock: IE calls event handlers only in their own statement.
fn is_expression_block(a: &Ast, n: Node) -> bool {
    let e = a.first(n);
    if a.token(n) != BLOCK || !a.has_one_child(n) || a.token(e) != EXPR_RESULT {
        return false;
    }
    if !matches!(a.token(a.first(e)), CALL | OPTCHAIN_CALL) {
        return true;
    }
    let f = a.first(a.first(e));
    match a.token(f) {
        GETELEM | OPTCHAIN_GETELEM => false,
        GETPROP | OPTCHAIN_GETPROP => !a.names.get(a.string(f)).starts_with(b"on"),
        _ => true,
    }
}
/// consumesDanglingElse.
fn takes_else(a: &Ast, mut n: Node) -> bool {
    loop {
        match a.token(n) {
            IF if a.next(a.second(n)).is_null() => return true,
            BLOCK if !a.has_one_child(n) => return false,
            IF | BLOCK | WITH | WHILE | FOR | FOR_IN => n = a.last(n),
            _ => return false,
        }
    }
}
