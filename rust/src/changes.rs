//! ChangeTracker: which functions and files changed, so that a pass that runs again looks only at them.
use crate::node::{Ast, Node};
use crate::program::Program;
use crate::token::Token::*;
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Default)]
pub struct Changes {
    /// The changed functions and files, in order; one can be there more than once.
    all: Vec<Node>,
    /// How many there were when a pass last asked.
    seen: FxHashMap<&'static str, usize>,
    last_seen: usize,
    /// In a loop: how many there were after a pass last ran.
    after: Option<FxHashMap<&'static str, usize>>,
    /// Of all reports.
    pub count: u32,
}

fn add_functions(a: &Ast, n: Node, out: &mut Vec<Node>) {
    if a.token(n) == FUNCTION {
        out.push(n);
    }
    let mut c = a.first(n);
    while !c.is_null() {
        if !a.first(c).is_null() {
            add_functions(a, c, out);
        }
        c = a.next(c);
    }
}

/// getChangeScopeForNode.
fn scope_of(a: &Ast, mut n: Node) -> Node {
    if a.token(n) != SCRIPT {
        n = a.parent(n);
    }
    while !matches!(a.token(n), FUNCTION | SCRIPT) {
        n = a.parent(n);
        assert!(!n.is_null(), "a change in the program");
    }
    n
}

impl Changes {
    pub fn enter_loop(&mut self) {
        self.after = Some(FxHashMap::default());
    }
    pub fn leave_loop(&mut self) {
        self.after = None;
    }
    pub fn ran(&mut self, pass: &'static str) {
        self.last_seen = self.all.len();
        if let Some(after) = &mut self.after {
            after.insert(pass, self.last_seen);
        }
    }
}

impl Program {
    /// The functions that changed after the pass ran in this loop, or all; hasScopeChanged.
    pub fn changed_functions(&self, pass: &str) -> Vec<Node> {
        let c = &self.changes;
        let mut out = vec![];
        match c.after.as_ref().and_then(|x| x.get(pass)) {
            Some(&start) => {
                let mut done = FxHashSet::default();
                out.extend(c.all[start..].iter().copied().filter(|&n| done.insert(n) && self.ast.is_in_program(n)));
                out.retain(|&n| self.ast.token(n) == FUNCTION);
            }
            None => add_functions(&self.ast, self.js, &mut out),
        }
        out
    }
    /// reportChangeToEnclosingScope.
    pub fn changed(&mut self, n: Node) {
        let s = scope_of(&self.ast, n);
        self.changed_scope(s);
    }
    pub fn changed_scope(&mut self, s: Node) {
        let c = &mut self.changes;
        c.count += 1;
        if c.all.len() == c.last_seen || c.all.last() != Some(&s) {
            c.all.push(s);
        }
    }
    /// markNewScopesChanged.
    pub fn new_functions(&mut self, n: Node) {
        if self.ast.token(n) == FUNCTION {
            self.changed_scope(n);
        }
        let mut c = self.ast.first(n);
        while !c.is_null() {
            self.new_functions(c);
            c = self.ast.next(c);
        }
    }
    /// getChangedScopeNodesForPass: None if the pass runs for the first time.
    pub fn changes_since(&mut self, pass: &'static str) -> Option<Vec<Node>> {
        let c = &mut self.changes;
        c.last_seen = c.all.len();
        let start = c.seen.insert(pass, c.last_seen)?;
        let mut done = FxHashSet::default();
        let mut out: Vec<Node> = c.all[start..].iter().rev().copied().filter(|&n| done.insert(n)).collect();
        out.reverse();
        out.retain(|&n| self.ast.is_in_program(n));
        Some(out)
    }
}
