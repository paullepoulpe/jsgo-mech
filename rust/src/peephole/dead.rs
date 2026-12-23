//! PeepholeRemoveDeadCode: what never runs or does nothing.
use crate::node::{Ast, Node, flag};
use crate::program::Program;
use crate::token::Token::*;
use crate::util::Value;

impl Program {
    pub fn may_do(&self, n: Node) -> bool {
        self.effects().may_have(n)
    }

    /// NodeUtil.deleteNode.
    pub fn delete(&mut self, n: Node) {
        let parent = self.ast.parent(n);
        self.ast.detach(n);
        self.changed(parent);
    }
    /// Puts `by` in the place of n.
    pub fn put(&mut self, n: Node, by: Node) -> Node {
        self.ast.replace(n, by);
        self.changed(by);
        by
    }

    /// Returns what is there now, or null.
    pub(super) fn remove_dead_code(&mut self, n: Node) -> Node {
        match self.ast.token(n) {
            ASSIGN => self.fold_assignment(n),
            COMMA => self.fold_comma(n),
            SCRIPT | BLOCK => self.optimize_block(n),
            EXPR_RESULT => self.fold_statement(n),
            HOOK => self.fold_hook(n),
            SWITCH => self.optimize_switch(n),
            IF => self.fold_if(n),
            FOR => {
                let condition = self.ast.second(n);
                if self.effects().boolean(condition) == Some(true) {
                    let empty = self.ast.make(EMPTY);
                    self.put(condition, empty);
                }
                self.fold_for(n)
            }
            DO => {
                let new = self.fold_do(n);
                if self.ast.token(new) == DO { self.fold_empty_do(new) } else { new }
            }
            TRY => self.fold_try(n),
            LABEL => self.fold_label(n),
            ARRAY_PATTERN | OBJECT_PATTERN | DEFAULT_VALUE => self.unsupported(n, "patterns after ES5"),
            OPTCHAIN_GETPROP | OPTCHAIN_CALL | OPTCHAIN_GETELEM => {
                let callee = self.ast.first(n);
                if self.ast.token(callee) != NULL && !self.ast.is_undefined(callee) {
                    n
                } else if self.may_do(callee) {
                    self.ast.detach(callee);
                    self.put(n, callee)
                } else {
                    let new = self.void_zero(callee);
                    self.put(n, new)
                }
            }
            _ => n,
        }
    }

    fn fold_label(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let (name, body, parent) = (a.string(a.first(n)), a.last(n), a.parent(n));
        let is_in_label = a.token(parent) == LABEL;
        if a.token(body) == EMPTY {
            self.delete(n);
            return Node::NULL;
        }
        if a.token(body) == BLOCK && a.first(body).is_null() {
            if is_in_label {
                self.ast.detach(body);
                self.put(n, body);
            } else {
                self.delete(n);
            }
            return Node::NULL;
        }
        let only = only_interesting_child(a, body);
        let body = if only.is_null() { body } else { only };
        if a.token(body) == BREAK && a.string(a.first(body)) == name {
            if is_in_label {
                let block = self.ast.make(BLOCK);
                self.at(block, n);
                return self.put(n, block);
            }
            self.delete(n);
            return Node::NULL;
        }
        n
    }

    fn fold_try(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let body = a.first(n);
        let catch = a.next(body);
        let finally = a.next(catch);
        if a.first(catch).is_null() && (finally.is_null() || a.first(finally).is_null()) {
            self.ast.detach(body);
            return self.put(n, body);
        }
        if a.first(body).is_null() {
            self.redeclare_vars(catch);
            self.changed(n);
            if finally.is_null() {
                self.ast.detach(n);
                return finally;
            }
            self.ast.detach(finally);
            self.ast.replace(n, finally);
            return finally;
        }
        n
    }

    fn fold_assignment(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let (left, right) = (a.first(n), a.last(n));
        let is_same = a.token(left) == NAME && a.token(right) == NAME && a.string(left) == a.string(right);
        if is_same || a.is_destructuring(left) && a.first(left).is_null() {
            self.ast.detach(right);
            return self.put(n, right);
        }
        n
    }

    fn fold_statement(&mut self, n: Node) -> Node {
        let left = self.simplify_unused(self.ast.first(n));
        if !left.is_null() {
            return n;
        }
        if self.ast.token(self.ast.parent(n)) == LABEL {
            let block = self.ast.make(BLOCK);
            self.at(block, n);
            self.ast.replace(n, block);
            return block;
        }
        self.ast.detach(n);
        Node::NULL
    }

    /// trySimplifyUnusedResult: what is left of an expression whose value nobody uses, or null.
    pub(super) fn simplify_unused(&mut self, e: Node) -> Node {
        let mut parts = vec![];
        if self.collect_effects(e, &mut parts) {
            return e;
        }
        if parts.is_empty() {
            self.delete(e);
            return Node::NULL;
        }
        if parts[0] == e {
            self.changed(e);
            return e;
        }
        let mut all = self.take_expression(parts[0]);
        for &x in &parts[1..] {
            let x = self.take_expression(x);
            all = self.node(COMMA, &[all, x]);
            self.at(all, x);
        }
        self.ast.insert_before(all, e);
        self.delete(e);
        all
    }

    /// trySimplifyUnusedResultInternal: the parts of n that do something. Whether n can stay as it is.
    fn collect_effects(&mut self, n: Node, parts: &mut Vec<Node>) -> bool {
        match self.ast.token(n) {
            OPTCHAIN_GETELEM | OPTCHAIN_GETPROP | OPTCHAIN_CALL => {
                if !self.may_do(n) {
                    return false;
                }
                parts.push(n);
                has_fixed_parent(&self.ast, n)
            }
            HOOK => {
                let x = self.simplify_unused(self.ast.second(n));
                let y = self.simplify_unused(self.ast.last(n));
                if x.is_null() && y.is_null() {
                    self.collect_effects(self.ast.first(n), parts);
                    return false;
                }
                parts.push(n);
                if x.is_null() || y.is_null() {
                    self.ast.set_token(n, if x.is_null() { OR } else { AND });
                    return false;
                }
                has_fixed_parent(&self.ast, n)
            }
            AND | OR | COALESCE => {
                if self.simplify_unused(self.ast.last(n)).is_null() {
                    self.collect_effects(self.ast.first(n), parts);
                    return false;
                }
                parts.push(n);
                has_fixed_parent(&self.ast, n)
            }
            FUNCTION => false,
            MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF => self.unsupported(n, "class fields after ES5"),
            _ => {
                if self.effects().may_have_itself(n) {
                    parts.push(n);
                    return has_fixed_parent(&self.ast, n);
                }
                let mut c = self.ast.first(n);
                if c.is_null() {
                    return false;
                }
                let mut is_fixed = has_fixed_parent(&self.ast, n);
                while !c.is_null() {
                    is_fixed &= self.collect_effects(c, parts);
                    c = self.ast.next(c);
                }
                is_fixed
            }
        }
    }

    /// asDetachedExpression.
    fn take_expression(&mut self, n: Node) -> Node {
        let around = match self.ast.token(n) {
            ITER_SPREAD => ARRAYLIT,
            OBJECT_SPREAD => OBJECTLIT,
            _ => {
                self.ast.detach(n);
                return n;
            }
        };
        self.ast.detach(n);
        let new = self.node(around, &[n]);
        self.at(new, n)
    }

    fn remove_unnamed_break(&mut self, n: Node) {
        if !n.is_null() && self.ast.token(n) == BREAK && self.ast.first(n).is_null() {
            self.delete(n);
        }
    }

    /// tryRemoveSwitchWithSingleCase.
    fn unwrap_switch(&mut self, n: Node, keep_condition: bool) -> Node {
        let a = &self.ast;
        let block = a.last(a.first(a.second(n)));
        self.remove_unnamed_break(self.ast.last(block));
        let a = &self.ast;
        let is_break = |x: Node| a.token(x) == BREAK && a.first(x).is_null();
        if a.any(block, &is_break, &|x| a.token(x) != FUNCTION) {
            return n;
        }
        if keep_condition {
            let condition = self.take_first(n);
            let s = self.node(EXPR_RESULT, &[condition]);
            self.at(s, n);
            self.ast.insert_before(s, n);
        }
        self.ast.detach(block);
        self.put(n, block)
    }

    fn optimize_switch(&mut self, n: Node) -> Node {
        let body = self.ast.second(n);
        let default = self.optimize_default(n);
        let condition = self.ast.first(n);
        if (default.is_null() || self.ast.token(self.ast.last(body)) == DEFAULT_CASE) && self.has_literal_tags(body) {
            let (mut c, mut previous, mut found) = (self.ast.first(body), Node::NULL, false);
            while !c.is_null() {
                let next = self.ast.next(c);
                let tag = self.ast.first(c);
                found = !found && self.effects().compare(SHEQ, condition, tag) == Some(true);
                if !found && !self.may_do(tag) && self.is_useless_case(c, previous, default) {
                    self.remove_case(n, c);
                } else {
                    previous = c;
                }
                c = next;
            }
            if self.ast.is_literal_value(condition, false) {
                let (mut c, mut is_match) = (self.ast.first(body), false);
                while !c.is_null() {
                    let next = self.ast.next(c);
                    match self.effects().compare(SHEQ, condition, self.ast.first(c)) {
                        Some(false) => self.remove_case(n, c),
                        v => {
                            is_match = v.is_some();
                            break;
                        }
                    }
                    c = next;
                }
                if is_match && !c.is_null() {
                    let (first, block) = (c, self.ast.last(c));
                    while !c.is_null() {
                        let from = self.ast.last(c);
                        let end = self.ast.last(from);
                        let is_exit = !end.is_null() && is_exit(&self.ast, end);
                        if is_exit {
                            self.remove_unnamed_break(end);
                        }
                        let next = self.ast.next(c);
                        if c != first {
                            self.ast.move_children(from, block);
                            self.delete(c);
                        }
                        c = next;
                        if is_exit {
                            break;
                        }
                    }
                    while !c.is_null() {
                        let next = self.ast.next(c);
                        self.remove_case(n, c);
                        c = next;
                    }
                    if self.ast.next(body).is_null() {
                        return self.unwrap_switch(n, false);
                    }
                }
            }
        }
        let first = self.ast.first(body);
        if first.is_null() {
            self.ast.detach(condition);
            let s = self.node(EXPR_RESULT, &[condition]);
            self.at(s, n);
            self.put(n, s)
        } else if self.ast.next(first).is_null() && self.ast.token(first) == DEFAULT_CASE {
            self.unwrap_switch(n, self.may_do(condition))
        } else {
            n
        }
    }

    /// tryOptimizeDefaultCase: the default case, or null if there is none now.
    fn optimize_default(&mut self, n: Node) -> Node {
        let body = self.ast.second(n);
        let (mut c, mut last) = (self.ast.first(body), Node::NULL);
        while !c.is_null() {
            let a = &self.ast;
            if a.token(c) == DEFAULT_CASE {
                let mut x = if last.is_null() { a.first(body) } else { a.next(last) };
                while x != c {
                    let next = self.ast.next(x);
                    self.remove_case(n, x);
                    x = next;
                }
                if self.is_useless_case(c, last, c) {
                    self.remove_case(n, c);
                    return Node::NULL;
                }
                return c;
            }
            if !a.first(a.last(c)).is_null() || self.may_do(a.first(c)) {
                last = c;
            }
            c = self.ast.next(c);
        }
        Node::NULL
    }

    fn remove_case(&mut self, switch: Node, c: Node) {
        self.redeclare_vars(c);
        self.ast.detach(c);
        self.changed(switch);
    }

    fn is_useless_case(&self, c: Node, previous: Node, default: Node) -> bool {
        let a = &self.ast;
        if a.last(a.parent(c)) != c && !previous.is_null() {
            let end = a.last(a.last(previous));
            if end.is_null() || !is_exit(a, end) {
                return false;
            }
        }
        let mut x = c;
        while !x.is_null() {
            if a.token(x) != DEFAULT_CASE && self.may_do(a.first(x)) {
                return false;
            }
            for s in a.children(a.last(x)) {
                match a.token(s) {
                    BREAK => return a.first(s).is_null() && (default.is_null() || default == x),
                    VAR if a.has_one_child(s) && a.first(a.first(s)).is_null() => {}
                    _ => return false,
                }
            }
            x = a.next(x);
        }
        true
    }

    fn has_literal_tags(&self, body: Node) -> bool {
        let a = &self.ast;
        a.children(body).all(|c| a.token(c) == DEFAULT_CASE || a.is_literal_value(a.first(c), false))
    }

    fn fold_comma(&mut self, n: Node) -> Node {
        let right = self.ast.last(n);
        let left = self.simplify_unused(self.ast.first(n));
        if !left.is_null() && self.may_do(left) {
            return n;
        }
        self.ast.detach(right);
        self.put(n, right)
    }

    fn optimize_block(&mut self, n: Node) -> Node {
        let mut c = self.ast.first(n);
        while !c.is_null() {
            let next = self.ast.next(c);
            let a = &self.ast;
            let must_stay = a.token(c) == BLOCK && a.has(c, flag::SYNTHETIC) || a.token(c) == SCRIPT;
            if !must_stay && !self.may_do(c) {
                self.delete(c);
            } else if is_exit(a, c) {
                self.remove_after(c);
                break;
            } else {
                self.optimize_after_assignment(c);
            }
            c = next;
        }
        let a = &self.ast;
        let parent = a.parent(n);
        if a.has(n, flag::SYNTHETIC) || a.token(n) == SCRIPT || parent.is_null() {
            return n;
        }
        if self.merge_block(n) {
            self.changed(parent);
            return Node::NULL;
        }
        n
    }

    /// NodeUtil.tryMergeBlock.
    pub fn merge_block(&mut self, n: Node) -> bool {
        let a = &mut self.ast;
        if !matches!(a.token(a.parent(n)), ROOT | SCRIPT | BLOCK | MODULE_BODY) || !self.normalized && !can_merge(a, n) {
            return false;
        }
        loop {
            let c = a.first(n);
            if c.is_null() {
                break;
            }
            a.detach(c);
            a.insert_before(c, n);
        }
        a.detach(n);
        true
    }

    /// removeFollowingNodes: nothing after n runs. Functions are there from the start.
    fn remove_after(&mut self, n: Node) {
        let parent = self.ast.parent(n);
        let (mut c, mut is_changed) = (self.ast.next(n), false);
        while !c.is_null() {
            let next = self.ast.next(c);
            if self.ast.token(c) != FUNCTION {
                self.redeclare_vars(c);
                assert!(!matches!(self.ast.token(c), LET | CONST | CLASS), "ES5");
                self.ast.detach(c);
                is_changed = true;
            }
            c = next;
        }
        if is_changed {
            self.changed(parent);
        }
    }

    /// NodeUtil.redeclareVarsInsideBranch: a variable stays there when its declaration goes.
    pub fn redeclare_vars(&mut self, n: Node) {
        let a = &self.ast;
        if a.is_statement(n) && matches!(a.token(n), EXPR_RESULT | RETURN | THROW | BREAK | CONTINUE | EMPTY | DEBUGGER) {
            return;
        }
        fn find(a: &Ast, n: Node, out: &mut Vec<Node>) {
            if a.token(n) == VAR {
                a.lhs_names(n, out);
            } else if a.token(n) != FUNCTION && a.is_statement(n) || matches!(a.token(n), CASE | DEFAULT_CASE | SWITCH_BODY | CATCH | BLOCK) {
                a.children(n).for_each(|c| find(a, c, out));
            }
        }
        let mut names = vec![];
        find(a, n, &mut names);
        if names.is_empty() {
            return;
        }
        let mut root = a.parent(n);
        while !matches!(a.token(root), SCRIPT | MODULE_BODY | FUNCTION) {
            root = a.parent(root);
        }
        if a.token(root) == FUNCTION {
            root = a.last(root);
        }
        let mut done = rustc_hash::FxHashSet::default();
        for name in names {
            let s = self.ast.string(name);
            if !done.insert(s) {
                continue;
            }
            let new = self.ast.make_string(NAME, s);
            self.at(new, name);
            self.ast.set(new, flag::IS_CONSTANT_NAME, self.ast.has(name, flag::IS_CONSTANT_NAME));
            let var = self.node(VAR, &[new]);
            self.at(var, name);
            self.add_front(root, var);
        }
    }

    /// tryOptimizeConditionalAfterAssign: `x = 1; if (x) …`.
    fn optimize_after_assignment(&mut self, n: Node) {
        let a = &self.ast;
        let next = a.next(n);
        if next.is_null() {
            return;
        }
        let first = a.first(n);
        let (name, value) = if a.is_expr_assign(n) && a.token(a.first(first)) == NAME {
            (a.first(first), a.last(first))
        } else if a.is_name_declaration(n) && a.has_one_child(n) && !a.first(first).is_null() {
            (first, a.last(first))
        } else {
            return;
        };
        let conditional = match a.token(next) {
            IF => next,
            EXPR_RESULT if matches!(a.token(a.first(next)), HOOK | AND | OR | COALESCE) => a.first(next),
            _ => return,
        };
        let condition = a.first(conditional);
        if a.token(name) != NAME || a.token(condition) != NAME || a.string(name) != a.string(condition) {
            return;
        }
        let new = if a.token(conditional) == COALESCE {
            match a.known_value(value) {
                Value::Undetermined => return,
                Value::Null | Value::Void => self.void_zero(condition),
                _ => self.ast.make_number(0.0),
            }
        } else {
            let Some(v) = a.boolean_value(value) else { return };
            self.plain_boolean(v)
        };
        self.put(condition, new);
    }

    fn fold_if(&mut self, n: Node) -> Node {
        let parent = self.ast.parent(n);
        let mut condition = self.ast.first(n);
        let mut then = self.ast.next(condition);
        let mut otherwise = self.ast.next(then);
        if !otherwise.is_null() && !self.may_do(otherwise) {
            self.ast.detach(otherwise);
            self.changed(n);
            otherwise = Node::NULL;
        }
        if !otherwise.is_null() && !self.may_do(then) {
            self.ast.detach(otherwise);
            self.ast.replace(then, otherwise);
            let not = self.ast.make(NOT);
            self.ast.replace(condition, not);
            self.ast.add_back(not, condition);
            self.changed(n);
            (condition, then, otherwise) = (not, otherwise, Node::NULL);
        }
        if otherwise.is_null() && !self.may_do(then) {
            if self.may_do(condition) {
                self.ast.detach(condition);
                let s = self.statement(condition);
                return self.put(n, s);
            }
            self.remove_child(n);
            self.changed(parent);
            return Node::NULL;
        }
        let Some(value) = self.ast.boolean_value(condition) else { return n };
        if self.may_do(condition) {
            if !value && otherwise.is_null() {
                otherwise = self.ast.make(BLOCK);
                self.at(otherwise, n);
                self.ast.add_back(n, otherwise);
            }
            let new = self.plain_boolean(value);
            self.ast.replace(condition, new);
            let keep = if value { then } else { otherwise };
            let s = self.statement(condition);
            self.add_front(keep, s);
            self.changed(keep);
        }
        if otherwise.is_null() && !value {
            self.redeclare_vars(n);
            self.remove_child(n);
            self.changed(parent);
            return Node::NULL;
        }
        let (keep, remove) = if value { (then, otherwise) } else { (otherwise, then) };
        if !remove.is_null() {
            self.redeclare_vars(remove);
        }
        self.ast.detach(keep);
        self.put(n, keep)
    }

    fn fold_hook(&mut self, n: Node) -> Node {
        let condition = self.ast.first(n);
        let (x, y) = (self.ast.second(n), self.ast.last(n));
        let value = self.ast.boolean_value(condition);
        if value.is_none() && !self.is_same_tree(x, y) {
            return n;
        }
        let keep = if value == Some(false) { y } else { x };
        let has_effects = self.may_do(condition);
        self.ast.detach_children(n);
        let mut new = keep;
        if has_effects {
            new = self.node(COMMA, &[condition, keep]);
            self.at(new, n);
        }
        self.put(n, new)
    }

    fn fold_for(&mut self, mut n: Node) -> Node {
        let first = self.ast.first(n);
        let condition = self.ast.next(first);
        let step = self.ast.next(condition);
        let has_step = self.ast.token(step) != EMPTY;
        if self.ast.token(first) != EMPTY && !self.ast.is_name_declaration(first) && self.simplify_unused(first).is_null() {
            let empty = self.ast.make(EMPTY);
            self.at(empty, n);
            self.add_front(n, empty);
        }
        if has_step && self.simplify_unused(step).is_null() {
            let empty = self.ast.make(EMPTY);
            self.at(empty, n);
            self.ast.insert_after(empty, condition);
        }
        if self.ast.token(self.ast.first(n)) != EMPTY || self.ast.boolean_value(condition) != Some(false) {
            return n;
        }
        let mut parent = self.ast.parent(n);
        self.redeclare_vars(n);
        if self.may_do(condition) {
            self.ast.detach(condition);
            let mut s = self.statement(condition);
            if self.ast.token(parent) == LABEL {
                let block = self.node(BLOCK, &[s]);
                s = self.at(block, condition);
            }
            self.ast.replace(n, s);
        } else {
            while self.ast.token(parent) == LABEL {
                n = parent;
                parent = self.ast.parent(n);
            }
            self.ast.detach(n);
        }
        self.changed(parent);
        Node::NULL
    }

    /// tryFoldDoAway.
    fn fold_do(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let (block, condition, parent) = (a.first(n), a.last(n), a.parent(n));
        if a.boolean_value(condition) != Some(false) || a.token(parent) == LABEL || has_unnamed_jump(a, block) {
            return n;
        }
        self.ast.detach(block);
        self.ast.replace(n, block);
        if self.may_do(condition) {
            self.ast.detach(condition);
            let s = self.statement(condition);
            self.ast.insert_after(s, block);
        }
        self.changed(parent);
        block
    }

    fn fold_empty_do(&mut self, n: Node) -> Node {
        let (body, condition) = (self.ast.first(n), self.ast.last(n));
        if self.ast.token(body) != BLOCK || !self.ast.first(body).is_null() {
            return n;
        }
        let (x, y) = (self.ast.make(EMPTY), self.ast.make(EMPTY));
        self.at(x, n);
        self.at(y, n);
        self.ast.detach_children(n);
        let new = self.node(FOR, &[x, condition, y, body]);
        self.put(n, new)
    }
}

fn only_interesting_child(a: &Ast, block: Node) -> Node {
    if a.token(block) != BLOCK {
        return Node::NULL;
    }
    if a.has_one_child(block) {
        return a.first(block);
    }
    let mut all = a
        .children(block)
        .filter(|&c| a.token(c) != BLOCK || !a.has(c, flag::SYNTHETIC) || !a.first(c).is_null());
    let first = all.next();
    first.filter(|_| all.next().is_none()).unwrap_or(Node::NULL)
}

fn has_fixed_parent(a: &Ast, n: Node) -> bool {
    let p = a.parent(n);
    match a.token(p) {
        AND | COMMA | HOOK | OR | COALESCE => true,
        ARRAYLIT | OBJECTLIT => matches!(a.token(n), ITER_SPREAD | OBJECT_SPREAD),
        _ => a.is_statement(p),
    }
}

fn is_exit(a: &Ast, n: Node) -> bool {
    match a.token(n) {
        BREAK | CONTINUE | RETURN | THROW => true,
        SWITCH => {
            let body = a.second(n);
            a.children(body).all(|c| {
                let block = a.last(c);
                a.first(block).is_null() && !a.next(c).is_null() || is_block_exit(a, block)
            }) && a.children(body).any(|c| a.token(c) == DEFAULT_CASE)
        }
        TRY => {
            let catch = a.second(n);
            let finally = a.next(catch);
            !finally.is_null() && is_block_exit(a, finally)
                || is_block_exit(a, a.first(n))
                    && (a.first(catch).is_null() || is_block_exit(a, a.last(a.first(catch))))
        }
        _ => false,
    }
}

/// isUnconditionalBlockExit.
fn is_block_exit(a: &Ast, block: Node) -> bool {
    let last = a.last(block);
    let is_simple = |c: Node| match a.token(c) {
        BREAK => !a.first(c).is_null(),
        RETURN | THROW => true,
        FUNCTION | VAR | LET | CONST | EXPR_RESULT => c != last,
        _ => false,
    };
    !last.is_null() && a.children(block).all(is_simple)
}

/// NodeUtil.canMergeBlock.
fn can_merge(a: &Ast, block: Node) -> bool {
    a.children(block).all(|c| match a.token(c) {
        LABEL => can_merge(a, c),
        CONST | LET | CLASS | FUNCTION => false,
        _ => true,
    })
}

/// hasUnnamedBreakOrContinue.
pub(super) fn has_unnamed_jump(a: &Ast, n: Node) -> bool {
    let enter = |x: Node, switch: bool| match a.token(x) {
        BLOCK | IF | LABEL | TRY | CATCH | CASE | DEFAULT_CASE | SWITCH_BODY => true,
        SWITCH => switch,
        _ => false,
    };
    a.any(n, &|x| a.token(x) == BREAK && a.first(x).is_null(), &|x| enter(x, false))
        || a.any(n, &|x| a.token(x) == CONTINUE && a.first(x).is_null(), &|x| enter(x, true))
}
