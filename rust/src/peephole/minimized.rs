//! MinimizedCondition: a condition and its negation, each as short as De Morgan's laws make them.
//! What they would look like is measured first; new nodes are only made for the one that is used.
use crate::node::{Ast, Node};
use crate::print::precedence;
use crate::program::Program;
use crate::token::Token::{self, *};

const NONE: u8 = u8::MAX;

/// MeasuredNode: a node as it is (`children` is NONE), or one with the children given here.
#[derive(Clone, Copy)]
pub struct Measured {
    node: Node,
    token: Token,
    /// Not `node` itself but a new one at its place.
    is_new: bool,
    children: u8,
    child: [u32; 3],
    len: u32,
    changed: bool,
}

impl Measured {
    pub fn is_not(&self) -> bool {
        self.token == NOT
    }
    pub fn is_below(&self, limit: i32) -> bool {
        precedence(self.token) < limit
    }
}

#[derive(Default)]
pub struct Measure {
    all: Vec<Measured>,
}

pub struct Minimized {
    positive: u32,
    negative: u32,
}

impl Measure {
    fn push(&mut self, m: Measured) -> u32 {
        self.all.push(m);
        self.all.len() as u32 - 1
    }
    fn len(&self, m: u32) -> u32 {
        self.all[m as usize].len
    }
    fn plain(&mut self, a: &Ast, n: Node) -> u32 {
        self.push(Measured { node: n, token: a.token(n), is_new: false, children: NONE, child: [0; 3], len: 0, changed: false })
    }
    fn change(&mut self, m: u32) -> u32 {
        let x = self.all[m as usize];
        if x.changed { m } else { self.push(Measured { changed: true, ..x }) }
    }
    /// addNode.
    fn with(&mut self, node: Node, token: Token, is_new: bool, children: &[u32]) -> u32 {
        let (mut len, mut changed, mut child) = ((token == NOT) as u32, false, [0; 3]);
        let limit = precedence(token);
        for (i, &c) in children.iter().enumerate() {
            let x = &self.all[c as usize];
            len += x.len + 2 * x.is_below(limit) as u32;
            changed |= x.changed;
            child[i] = c;
        }
        self.push(Measured { node, token, is_new, children: children.len() as u8, child, len, changed })
    }
    fn not(&mut self, m: u32) -> u32 {
        let new = self.with(self.all[m as usize].node, NOT, true, &[m]);
        self.change(new)
    }
    /// normalizeChildren.
    fn open(&mut self, a: &Ast, m: u32) -> Measured {
        let mut x = self.all[m as usize];
        if x.children == NONE {
            x.children = 0;
            for c in a.children(x.node) {
                x.child[x.children as usize] = self.plain(a, c);
                x.children += 1;
            }
        }
        x
    }
    fn without_not(&mut self, a: &Ast, m: u32) -> u32 {
        let x = self.open(a, m);
        self.change(x.child[0])
    }
    fn negate(&mut self, a: &Ast, m: u32) -> u32 {
        let token = match self.all[m as usize].token {
            EQ => NE,
            NE => EQ,
            SHEQ => SHNE,
            SHNE => SHEQ,
            NOT => return self.without_not(a, m),
            _ => return self.not(m),
        };
        let x = self.open(a, m);
        self.push(Measured { token, is_new: true, changed: true, ..x })
    }
    fn best(&self, x: u32, y: u32) -> u32 {
        let is_first = if self.len(x) == self.len(y) { self.all[y as usize].changed } else { self.len(x) < self.len(y) };
        if is_first { x } else { y }
    }

    /// computeMinimizedCondition.
    fn compute(&mut self, a: &Ast, n: Node) -> Minimized {
        let t = a.token(n);
        let (positive, negative) = match t {
            NOT => {
                let c = self.compute(a, a.first(n));
                let kept = self.with(n, t, false, &[c.positive]);
                let positive = self.best(kept, c.negative);
                let negated = self.negate(a, c.negative);
                (positive, self.best(negated, c.positive))
            }
            AND | OR => {
                let (x, y) = (self.compute(a, a.first(n)), self.compute(a, a.last(n)));
                let both = self.with(n, t, false, &[x.positive, y.positive]);
                let other = self.with(n, if t == AND { OR } else { AND }, true, &[x.negative, y.negative]);
                let (not_other, not_both) = (self.negate(a, other), self.negate(a, both));
                let positive = self.best(both, not_other);
                let other = self.change(other);
                (positive, self.best(not_both, other))
            }
            HOOK => {
                let condition = self.plain(a, a.first(n));
                let (x, y) = (self.compute(a, a.second(n)), self.compute(a, a.last(n)));
                let positive = self.with(n, t, false, &[condition, x.positive, y.positive]);
                (positive, self.with(n, t, false, &[condition, x.negative, y.negative]))
            }
            COMMA => {
                let left = self.plain(a, a.first(n));
                let y = self.compute(a, a.last(n));
                (self.with(n, t, false, &[left, y.positive]), self.with(n, t, false, &[left, y.negative]))
            }
            _ => {
                let m = self.plain(a, n);
                (m, self.negate(a, m))
            }
        };
        Minimized { positive, negative: self.change(negative) }
    }

    /// The two results of getMinimized: without a leading NOT if possible, and with one allowed.
    pub fn minimize(&mut self, a: &Ast, n: Node) -> [Measured; 2] {
        self.all.clear();
        if !matches!(a.token(n), NOT | AND | OR | HOOK | COMMA) {
            let m = self.plain(a, n);
            return [self.all[m as usize]; 2];
        }
        let c = self.compute(a, n);
        let positive = self.all[c.positive as usize];
        let short = if positive.is_not() || positive.len <= self.len(c.negative) { c.positive } else { self.not(c.negative) };
        [positive, self.all[short as usize]]
    }
    /// withoutNot of a result.
    pub fn strip(&mut self, a: &Ast, m: Measured) -> Measured {
        assert!(m.is_not());
        let m = self.push(m);
        let m = self.without_not(a, m);
        self.all[m as usize]
    }
}

impl Program {
    /// Puts a result in the place of the condition that it was made of.
    pub(super) fn use_measured(&mut self, old: Node, m: Measured, from: &Measure) -> Node {
        if old == m.node && !m.is_new && !m.changed {
            return old;
        }
        let new = self.build_measured(m, from);
        if new != old {
            self.loosen(new);
            self.ast.replace(old, new);
        }
        self.changed(new);
        new
    }
    fn loosen(&mut self, n: Node) {
        if !self.ast.parent(n).is_null() {
            self.ast.detach(n);
        }
    }
    fn build_measured(&mut self, m: Measured, from: &Measure) -> Node {
        let n = if m.is_new {
            let new = self.ast.make(m.token);
            self.at(new, m.node)
        } else {
            m.node
        };
        if m.children != NONE {
            self.ast.detach_children(n);
            for &c in &m.child[..m.children as usize] {
                let c = self.build_measured(from.all[c as usize], from);
                self.loosen(c);
                self.ast.add_back(n, c);
            }
        }
        n
    }
}
