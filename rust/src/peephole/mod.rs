//! PeepholeOptimizationsPass: small changes, each at one node, after those in its children. The
//! functions with changes come again until there are none.
mod dead;

use crate::node::Node;
use crate::program::Program;
use crate::token::Token::*;

/// Which of the peepholes run.
#[derive(Clone, Copy)]
pub struct Peepholes {
    pub dead_code: bool,
}

impl Peepholes {
    /// Null if there is nothing left at the place of n.
    fn optimize(self, p: &mut Program, mut n: Node) {
        if self.dead_code {
            n = p.remove_dead_code(n);
        }
        let _ = n;
    }
    fn walk(self, p: &mut Program, n: Node, nested: bool) {
        let mut c = p.ast.first(n);
        while !c.is_null() {
            let next = p.ast.next(c);
            if nested || p.ast.token(c) != FUNCTION {
                self.walk(p, c, nested);
            }
            c = next;
        }
        self.optimize(p, n);
    }

    pub fn run(self, p: &mut Program, name: &'static str) {
        loop {
            match p.changes_since(name) {
                None => self.walk(p, p.js, true),
                Some(all) if all.is_empty() => break,
                Some(all) => all.into_iter().for_each(|n| self.walk(p, n, false)),
            }
        }
    }
}
