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
    /// Of all reports.
    pub count: u32,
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

impl Program {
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
