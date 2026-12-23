//! DeadAssignmentsElimination: values of local variables that nothing reads.
//!
//! LiveVariablesAnalysis has a set of variables before and after each node of the control flow
//! graph. Only variables that an expression gives a value to matter, of which there are at most 100,
//! so that a set is one number of 128 bits.
use crate::cfg::{Branch, Cfg, NONE, RETURN_ROW};
use crate::globals::value_of_target;
use crate::names::Str;
use crate::node::{Ast, Node};
use crate::program::Program;
use crate::token::Token::*;
use crate::util::is_assignment;

/// LiveVariablesAnalysis.MAX_VARIABLES_TO_ANALYZE.
const MOST_VARIABLES: usize = 100;

#[derive(Clone, Copy, Default)]
struct Sets {
    reads: u128,
    writes: u128,
    before: u128,
    after: u128,
}

#[derive(Default)]
struct Liveness {
    cfg: Cfg,
    /// By name: 0, or `SEEN` for a variable of the function, or its bit plus one.
    bits: Vec<u8>,
    names: Vec<Str>,
    sets: Vec<Sets>,
}
const SEEN: u8 = u8::MAX;

/// What a function has, from one walk through it.
#[derive(Default)]
struct Contents {
    has_function: bool,
    has_assignment: bool,
    has_arguments: bool,
    /// Without those of catch blocks.
    variables: usize,
}

pub fn remove_dead_assignments(p: &mut Program) {
    let functions = p.changed_functions("deadAssignmentsElimination");
    let mut l = Liveness { cfg: std::mem::take(&mut p.cfg), bits: vec![0; p.ast.names.len()], ..Default::default() };
    for f in functions {
        l.function(p, f);
        l.names.drain(..).for_each(|s| l.bits[s.0 as usize] = 0);
    }
    p.cfg = l.cfg;
}

impl Liveness {
    fn see(&mut self, a: &Ast, n: Node) -> bool {
        let s = a.string(n);
        let is_new = s != Str(0) && self.bits[s.0 as usize] == 0;
        if is_new {
            self.bits[s.0 as usize] = SEEN;
            self.names.push(s);
        }
        is_new
    }
    fn look(&mut self, a: &Ast, n: Node, found: &mut Contents) {
        let mut c = a.first(n);
        while !c.is_null() && !found.has_function {
            match a.token(c) {
                FUNCTION => found.has_function = true,
                VAR | LET | CONST => a.children(c).for_each(|x| found.variables += self.see(a, x) as usize),
                NAME => found.has_arguments |= a.names.get(a.string(c)) == b"arguments",
                INC | DEC => found.has_assignment = true,
                t if is_assignment(t) && a.token(a.first(c)) == NAME => found.has_assignment = true,
                _ => {}
            }
            self.look(a, c, found);
            c = a.next(c);
        }
    }
    /// Gives bits to the variables that get a value.
    fn choose(&mut self, a: &Ast, n: Node, count: &mut u8) {
        let t = a.token(n);
        let name = match t {
            INC | DEC => a.first(n),
            NAME if a.is_name_declaration(a.parent(n)) && !a.first(n).is_null() => n,
            _ if is_assignment(t) => a.first(n),
            _ => Node::NULL,
        };
        if !name.is_null() && a.token(name) == NAME {
            let bit = &mut self.bits[a.string(name).0 as usize];
            if *bit == SEEN {
                *count += 1;
                *bit = *count;
            }
        }
        a.children(n).for_each(|c| self.choose(a, c, count));
    }

    fn function(&mut self, p: &mut Program, f: Node) {
        let a = &p.ast;
        let body = a.last(f);
        let mut found = Contents::default();
        self.look(a, body, &mut found);
        if found.has_function || !found.has_assignment {
            return;
        }
        let own = !a.is_declaration(f) && a.string(a.first(f)) != Str(0);
        let count = found.variables + own as usize + a.child_count(a.second(f));
        if count > MOST_VARIABLES {
            return;
        }
        if !found.has_arguments {
            a.children(a.second(f)).for_each(|c| {
                self.see(a, c);
            });
        }
        if own {
            self.see(a, a.first(f));
        }
        // Java never touches what the coding convention exports.
        for &s in &self.names {
            if a.names.get(s).starts_with(b"$super") {
                self.bits[s.0 as usize] = 0;
            }
        }
        let mut count = 0;
        self.choose(a, body, &mut count);
        if count == 0 {
            return;
        }
        self.analyze(a, f);
        for i in 0..self.cfg.rows().len() {
            let row = self.cfg.rows()[i];
            let sets = self.sets[row as usize];
            let n = self.cfg.blocks[row as usize].node;
            if row == RETURN_ROW {
                continue;
            }
            let n = match p.ast.token(n) {
                IF | WHILE | DO | FOR => p.ast.condition(n),
                FOR_IN | FOR_OF | FOR_AWAIT_OF => continue,
                SWITCH | CASE | RETURN => p.ast.first(n),
                _ => n,
            };
            if !n.is_null() {
                self.remove(p, n, n, sets);
            }
        }
    }

    fn bit(&self, a: &Ast, name: Node) -> u128 {
        match self.bits[a.string(name).0 as usize] {
            0 | SEEN => 0,
            i => 1 << (i - 1),
        }
    }
    fn analyze(&mut self, a: &Ast, f: Node) {
        self.cfg.compute(a, f);
        self.sets.clear();
        self.sets.resize(self.cfg.blocks.len(), Sets::default());
        for &row in &self.cfg.order {
            let throws = self.cfg.out_edges(row).any(|e| self.cfg.edges[e as usize].branch == Branch::Exception);
            let mut s = Sets::default();
            self.find(a, self.cfg.blocks[row as usize].node, throws, &mut s);
            s.before = s.reads;
            self.sets[row as usize] = s;
        }
        loop {
            let mut changed = false;
            for &row in self.cfg.order.iter().rev() {
                let mut after = 0;
                let mut e = self.cfg.blocks[row as usize].first_out;
                while e != NONE {
                    let edge = self.cfg.edges[e as usize];
                    after |= self.sets[edge.to as usize].before;
                    e = edge.next_out;
                }
                let s = &mut self.sets[row as usize];
                let before = after & !s.writes | s.reads;
                changed |= before != s.before;
                (s.before, s.after) = (before, after);
            }
            if !changed {
                return;
            }
        }
    }
    /// computeGenKill.
    fn find(&self, a: &Ast, n: Node, maybe: bool, s: &mut Sets) {
        let t = a.token(n);
        match t {
            SCRIPT | ROOT | FUNCTION | BLOCK => {}
            WHILE | DO | IF | FOR => self.find(a, a.condition(n), maybe, s),
            FOR_IN | FOR_OF | FOR_AWAIT_OF => {
                let to = a.first(n);
                self.find(a, if a.is_name_declaration(to) { a.last(to) } else { to }, maybe, s);
            }
            VAR | LET | CONST => {
                for c in a.children(n).filter(|&c| !a.first(c).is_null()) {
                    self.find(a, a.first(c), maybe, s);
                    if !maybe {
                        s.writes |= self.bit(a, c);
                    }
                }
            }
            NAME => s.reads |= self.bit(a, n),
            _ if is_assignment(t) && a.token(a.first(n)) == NAME => {
                let bit = self.bit(a, a.first(n));
                if !maybe {
                    s.writes |= bit;
                }
                if t != ASSIGN {
                    s.reads |= bit;
                }
                self.find(a, a.last(n), maybe, s);
            }
            _ => {
                let first = a.first(n);
                let is_choice = matches!(t, AND | OR | COALESCE | HOOK);
                a.children(n).for_each(|c| self.find(a, c, maybe || is_choice && c != first, s));
            }
        }
    }

    /// tryRemoveAssignment.
    fn remove(&self, p: &mut Program, n: Node, root: Node, s: Sets) {
        let a = &p.ast;
        let t = a.token(n);
        let around = a.parent(n);
        let is_declared = a.is_name_declaration(around);
        if !(is_assignment(t) || matches!(t, INC | DEC) || is_declared) {
            let mut c = a.first(n);
            while !c.is_null() {
                let next = p.ast.next(c);
                if !p.ast.enters_block(c) {
                    self.remove(p, c, root, s);
                }
                c = next;
            }
            return;
        }
        if a.token(around) == CONST {
            return;
        }
        let lhs = if is_declared { n } else { a.first(n) };
        let mut value = value_of_target(a, lhs);
        if !value.is_null() {
            self.remove(p, value, root, s);
            value = value_of_target(&p.ast, lhs);
        }
        if is_declared && !p.ast.next(lhs).is_null() {
            self.remove(p, p.ast.next(lhs), root, s);
        }
        let a = &p.ast;
        if is_declared && (value.is_null() || a.is_loop(a.parent(around))) || a.token(lhs) != NAME {
            return;
        }
        let bit = self.bit(a, lhs);
        if bit == 0 {
            return;
        }
        if t == ASSIGN && a.is_name_of(value, a.string(lhs)) {
            p.ast.detach(value);
            p.put(n, value);
            return;
        }
        if s.after & bit != 0 || s.before & bit != 0 && is_read_later(a, n, root, a.string(lhs)) {
            return;
        }
        if is_declared {
            p.ast.detach(value);
            let statement = p.statement(value);
            p.ast.insert_after(statement, around);
        } else if t == ASSIGN {
            p.ast.detach(value);
            p.ast.replace(n, value);
        } else if is_assignment(t) {
            p.ast.detach(value);
            p.ast.detach(lhs);
            let new = p.node(crate::decompose::operator_of(t), &[lhs, value]);
            p.ast.replace(n, new);
        } else if a.token(around) == EXPR_RESULT {
            let zero = p.ast.make_number(0.0);
            p.at(zero, n);
            let new = p.node(VOID, &[zero]);
            p.ast.replace(n, new);
        } else if a.token(around) == FOR && a.condition(around) != n {
            let new = p.ast.make(EMPTY);
            p.ast.replace(n, new);
        } else {
            return;
        }
        p.changed(around);
    }
}

/// VariableLiveness: what happens first to a variable, if something surely does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum First {
    Nothing,
    Read,
    Write,
}
use First::{Nothing, Read, Write};

/// isVariableStillLiveWithinExpression.
fn is_read_later(a: &Ast, mut n: Node, root: Node, name: Str) -> bool {
    while n != root {
        let p = a.parent(n);
        let after = || std::iter::successors(Some(a.next(n)), |&c| Some(a.next(c))).take_while(|c| !c.is_null());
        let state = match a.token(p) {
            HOOK => {
                let (x, y) = (a.next(n), a.next(a.next(n)));
                if x.is_null() || y.is_null() { Nothing } else { first_of_either(a, x, y, name) }
            }
            t => {
                let state = after().map(|c| first_use(a, c, name)).find(|&s| s != Nothing).unwrap_or(Nothing);
                let is_choice = matches!(t, OR | AND | COALESCE);
                if is_choice && a.first(p) == n && state == Write { Nothing } else { state }
            }
        };
        match state {
            Read => return true,
            Write => return false,
            Nothing => n = p,
        }
    }
    false
}
/// isVariableReadBeforeKill.
fn first_use(a: &Ast, n: Node, name: Str) -> First {
    if a.enters_block(n) {
        return Nothing;
    }
    let p = a.parent(n);
    match a.token(n) {
        NAME if a.string(n) == name => {
            if a.token(p) == ASSIGN && a.first(p) == n {
                if first_use(a, a.next(n), name) == Read { Read } else { Write }
            } else {
                Read
            }
        }
        OR | AND | COALESCE => match first_use(a, a.first(n), name) {
            Nothing if first_use(a, a.last(n), name) == Read => Read,
            first => first,
        },
        HOOK => match first_use(a, a.first(n), name) {
            Nothing => first_of_either(a, a.second(n), a.last(n), name),
            first => first,
        },
        _ => a.children(n).map(|c| first_use(a, c, name)).find(|&s| s != Nothing).unwrap_or(Nothing),
    }
}
/// checkHookBranchReadBeforeKill.
fn first_of_either(a: &Ast, x: Node, y: Node, name: Str) -> First {
    match (first_use(a, x, name), first_use(a, y, name)) {
        (Read, _) | (_, Read) => Read,
        (Write, Write) => Write,
        _ => Nothing,
    }
}
