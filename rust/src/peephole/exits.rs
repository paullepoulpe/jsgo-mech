//! MinimizeExitPoints: a jump to where control goes anyway is not needed, and what follows an `if`
//! with such a jump can be its other branch.
use crate::names::Str;
use crate::node::{Ast, Node};
use crate::program::Program;
use crate::token::Token::{self, *};

/// A jump: BREAK, CONTINUE or RETURN, with a label or none.
#[derive(Clone, Copy)]
struct Exit {
    token: Token,
    label: Option<Str>,
}

impl Program {
    pub(super) fn minimize_exits(&mut self, n: Node) {
        assert!(self.normalized);
        let a = &self.ast;
        let exit = |token| Exit { token, label: None };
        match a.token(n) {
            LABEL => {
                let label = Some(a.string(a.first(n)));
                self.exits(a.last(n), Exit { token: BREAK, label });
            }
            FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | WHILE => self.exits(a.last(n), exit(CONTINUE)),
            DO => {
                self.exits(a.first(n), exit(CONTINUE));
                if self.effects().boolean(self.ast.last(n)) == Some(false) {
                    self.exits(self.ast.first(n), exit(BREAK));
                }
            }
            BLOCK if a.token(a.parent(n)) == FUNCTION => self.exits(n, exit(RETURN)),
            SWITCH => self.switch_exits(n, exit(BREAK)),
            _ => {}
        }
    }

    /// tryMinimizeExits.
    fn exits(&mut self, n: Node, exit: Exit) {
        let a = &self.ast;
        if matches(a, n, exit) {
            self.changed(n);
            self.remove_child(n);
            return;
        }
        match a.token(n) {
            IF => {
                let then = a.second(n);
                self.exits(then, exit);
                // The branch could be gone.
                let otherwise = self.ast.next(then);
                if !otherwise.is_null() {
                    self.exits(otherwise, exit);
                }
            }
            TRY => {
                let body = a.first(n);
                let catch = a.first(a.next(body));
                self.exits(body, exit);
                if !catch.is_null() {
                    self.exits(self.ast.last(catch), exit);
                }
            }
            LABEL => self.exits(a.last(n), exit),
            SWITCH if exit.token != BREAK || exit.label.is_some() => self.switch_exits(n, exit),
            BLOCK => {
                let mut c = a.first(n);
                while !c.is_null() {
                    if self.ast.token(c) == IF {
                        let then = self.ast.second(c);
                        self.branch_exits(then, self.ast.next(then), c, exit);
                        let then = self.ast.second(c);
                        let otherwise = self.ast.next(then);
                        if !otherwise.is_null() {
                            self.branch_exits(otherwise, then, c, exit);
                        }
                    }
                    c = self.ast.next(c);
                }
                loop {
                    let c = self.ast.last(n);
                    if c.is_null() {
                        break;
                    }
                    self.exits(c, exit);
                    if c == self.ast.last(n) {
                        break;
                    }
                }
            }
            _ => {}
        }
    }

    fn switch_exits(&mut self, n: Node, exit: Exit) {
        let mut c = self.ast.first(self.ast.second(n));
        while !c.is_null() {
            let (body, next) = (self.ast.last(c), self.ast.next(c));
            if next.is_null() {
                self.exits(body, exit);
            } else {
                self.case_exits(body, exit);
            }
            c = next;
        }
    }
    /// tryMinimizeSwitchCaseExits: what is before the `break` of a case that is not the last one.
    fn case_exits(&mut self, body: Node, exit: Exit) {
        let last = self.ast.last(body);
        if last.is_null() || self.ast.token(last) != BREAK || !self.ast.first(last).is_null() {
            return;
        }
        while self.ast.first(body) != last {
            let c = self.ast.previous(last);
            self.exits(c, exit);
            if self.ast.first(body) == last || c == self.ast.previous(last) {
                break;
            }
        }
    }

    /// tryMinimizeIfBlockExits: `other` is null if there is no else.
    fn branch_exits(&mut self, from: Node, other: Node, n: Node, exit: Exit) {
        let a = &self.ast;
        let last = if a.token(from) == BLOCK { a.last(from) } else { from };
        if last.is_null() || !matches(a, last, exit) || a.next(n).is_null() {
            return;
        }
        let to = if !other.is_null() && a.token(other) == BLOCK {
            other
        } else {
            let new = self.ast.make(BLOCK);
            self.at(new, n);
            if other.is_null() {
                self.ast.add_back(n, new);
            } else {
                self.ast.replace(other, new);
                if self.ast.token(other) != EMPTY {
                    self.ast.add_back(new, other);
                }
            }
            new
        };
        loop {
            let c = self.ast.next(n);
            if c.is_null() {
                break;
            }
            self.ast.detach(c);
            if self.ast.token(c) == FUNCTION {
                self.add_front(to, c);
            } else {
                self.ast.add_back(to, c);
            }
        }
        self.changed(n);
    }
}

fn matches(a: &Ast, n: Node, exit: Exit) -> bool {
    let c = a.first(n);
    a.token(n) == exit.token
        && match exit.label {
            None => c.is_null(),
            Some(s) => !c.is_null() && a.string(c) == s,
        }
}
