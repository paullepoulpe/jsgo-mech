//! PeepholeOptimizationsPass: small changes, each at one node, after those in its children. The
//! functions with changes come again until there are none.
mod collect;
mod conditions;
mod dead;
mod exits;
mod fold;
mod methods;
mod minimized;
mod syntax;

use crate::node::Node;
use crate::program::Program;
use crate::token::Token::*;
use minimized::Measure;

/// Which of the peepholes run.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Peepholes {
    /// Only dead code.
    Early,
    /// Of the loops.
    All,
    /// At the end, where shorter counts more than what other passes can do with it.
    Late,
}
use Peepholes::*;

impl Peepholes {
    /// Null if there is nothing left at the place of n.
    fn optimize(self, p: &mut Program, mut n: Node, m: &mut Measure) {
        if self == Early {
            p.remove_dead_code(n);
            return;
        }
        let late = self == Late;
        if late {
            unimplemented!("StatementFusion");
        }
        if p.normalized {
            p.minimize_exits(n);
        }
        n = p.minimize_conditions(n, late, m);
        if n.is_null() {
            return;
        }
        n = p.substitute_syntax(n, late);
        n = p.known_methods(n, late);
        n = p.remove_dead_code(n);
        if n.is_null() {
            return;
        }
        n = p.fold_constants(n, late);
        if matches!(p.ast.token(n), SCRIPT | BLOCK) {
            p.collect_assignments(n);
        }
    }
    fn walk(self, p: &mut Program, n: Node, nested: bool, m: &mut Measure) {
        let mut c = p.ast.first(n);
        while !c.is_null() {
            let next = p.ast.next(c);
            if nested || p.ast.token(c) != FUNCTION {
                self.walk(p, c, nested, m);
            }
            c = next;
        }
        self.optimize(p, n, m);
    }

    pub fn run(self, p: &mut Program, name: &'static str) {
        let mut m = Measure::default();
        loop {
            match p.changes_since(name) {
                None => self.walk(p, p.js, true, &mut m),
                Some(all) if all.is_empty() => break,
                Some(all) => all.into_iter().for_each(|n| self.walk(p, n, false, &mut m)),
            }
        }
    }
}
