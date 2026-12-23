//! ControlFlowAnalysis, without the functions inside of the root.
//!
//! Java makes an object for each node and edge and finds nodes in a map. Here one `Cfg` does for
//! all functions: its nodes and edges are rows of two tables, linked by row, and `row` has the row
//! of an AST node. That column is never cleared, a row that is not of the same node does not count.
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::token::Token::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Branch {
    True,
    False,
    Always,
    Exception,
    Synthetic,
}

/// The row of an edge; the list of the edges ends with this.
pub const NONE: u32 = u32::MAX;
/// The row of the implicit return, which has no AST node.
pub const RETURN_ROW: u32 = 0;

#[derive(Clone, Copy)]
pub struct Edge {
    pub from: u32,
    pub to: u32,
    pub next_out: u32,
    pub next_in: u32,
    pub branch: Branch,
}

#[derive(Clone, Copy)]
pub struct Block {
    pub node: Node,
    position: u32,
    pub first_out: u32,
    last_out: u32,
    pub first_in: u32,
    last_in: u32,
    /// 0: it has none yet.
    pub priority: u32,
    connected: bool,
}

#[derive(Default)]
pub struct Cfg {
    pub blocks: Vec<Block>,
    pub edges: Vec<Edge>,
    /// Rows by their priority, which counts from 1. The implicit return is not in it.
    pub order: Vec<u32>,
    pub entry: u32,
    row: Vec<u32>,
    root: Node,
    position: u32,
    /// Rows in the order Java makes the nodes.
    made: Vec<u32>,
    handlers: Vec<Node>,
    /// finallyMap: where control goes after the finally block of a TRY.
    finally: Vec<(Node, Node)>,
    heap: BinaryHeap<Reverse<(u32, u32)>>,
}

impl Ast {
    fn has_finally(&self, t: Node) -> bool {
        !self.next(self.second(t)).is_null()
    }
    fn is_true(&self, n: Node) -> bool {
        self.token(n) == TRUE
    }
    /// getConditionExpression, or null.
    pub fn condition(&self, n: Node) -> Node {
        match self.token(n) {
            IF | WHILE => self.first(n),
            DO => self.last(n),
            FOR => self.second(n),
            _ => Node::NULL,
        }
    }
    /// isEnteringNewCfgNode.
    pub fn enters_block(&self, n: Node) -> bool {
        let p = self.parent(n);
        match self.token(p) {
            BLOCK | ROOT | SCRIPT | TRY | SWITCH_BODY => true,
            FUNCTION => n != self.second(p),
            WHILE | DO | IF | FOR => self.condition(p) != n,
            FOR_IN | FOR_OF | FOR_AWAIT_OF | CASE | CATCH | WITH => n != self.first(p),
            _ => false,
        }
    }
    /// mayThrowException.
    pub fn may_throw(&self, n: Node) -> bool {
        match self.token(n) {
            CALL | OPTCHAIN_CALL | TAGGED_TEMPLATELIT | GETPROP | OPTCHAIN_GETPROP | GETELEM
            | OPTCHAIN_GETELEM | THROW | NEW | ASSIGN | INC | DEC | INSTANCEOF | IN | YIELD | AWAIT => true,
            FUNCTION => false,
            _ => {
                let mut c = self.first(n);
                while !c.is_null() {
                    if !self.enters_block(c) && self.may_throw(c) {
                        return true;
                    }
                    c = self.next(c);
                }
                false
            }
        }
    }
    /// computeFollowNode: what runs after n, or null at the end of a function or file.
    pub fn follow(&self, mut n: Node) -> Node {
        loop {
            let p = self.parent(n);
            if p.is_null() || self.token(p) == FUNCTION {
                return Node::NULL;
            }
            match self.token(p) {
                IF => {}
                CASE | DEFAULT_CASE => {
                    let next = self.next(p);
                    if !next.is_null() {
                        return if self.token(next) == CASE { self.second(next) } else { self.first(next) };
                    }
                }
                FOR => return self.next(self.second(p)),
                FOR_IN | FOR_OF | FOR_AWAIT_OF | WHILE | DO => return p,
                TRY if self.is_finally(n) => {}
                TRY => {
                    if self.has_finally(p) {
                        return self.fall_through(self.last(p));
                    }
                }
                _ => {
                    let next = std::iter::successors(Some(self.next(n)), |&c| Some(self.next(c)))
                        .find(|&c| c.is_null() || self.token(c) != FUNCTION)
                        .unwrap();
                    if !next.is_null() {
                        return self.fall_through(next);
                    }
                }
            }
            n = p;
        }
    }
    /// isTryFinallyNode.
    pub fn is_finally(&self, n: Node) -> bool {
        let p = self.parent(n);
        self.token(p) == TRY && self.next(self.second(p)) == n
    }
    /// getExceptionHandler: the CATCH that gets what n throws, or null.
    pub fn handler(&self, mut n: Node) -> Node {
        while !matches!(self.token(n), SCRIPT | FUNCTION) {
            let p = self.parent(n);
            if self.token(n) == BLOCK && self.token(p) == TRY && self.first(p) == n {
                let catch = self.first(self.next(n));
                if !catch.is_null() {
                    return catch;
                }
            }
            n = p;
        }
        Node::NULL
    }
    fn fall_through(&self, mut n: Node) -> Node {
        loop {
            n = match self.token(n) {
                DO | FOR => self.first(n),
                FOR_IN | FOR_OF | FOR_AWAIT_OF => return self.second(n),
                LABEL => self.last(n),
                _ => return n,
            }
        }
    }
    fn matches_label(&self, mut target: Node, label: Option<Str>) -> bool {
        let Some(label) = label else { return true };
        while self.token(target) == LABEL {
            if self.string(self.first(target)) == label {
                return true;
            }
            target = self.parent(target);
        }
        false
    }
    pub fn is_loop(&self, n: Node) -> bool {
        matches!(self.token(n), FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | DO | WHILE)
    }
    pub fn is_break_target(&self, n: Node, label: Option<Str>) -> bool {
        let is = match self.token(n) {
            SWITCH => true,
            BLOCK | IF | TRY | BREAK => label.is_some(),
            _ => self.is_loop(n),
        };
        is && self.matches_label(self.parent(n), label)
    }
    fn is_continue_target(&self, n: Node, label: Option<Str>) -> bool {
        self.is_loop(n) && self.matches_label(self.parent(n), label)
    }
}

impl Cfg {
    pub fn compute(&mut self, a: &Ast, root: Node) {
        self.build(a, root);
        self.blocks[RETURN_ROW as usize].position = u32::MAX;
        self.prioritize();
    }
    /// The same without the order of the blocks.
    pub fn build(&mut self, a: &Ast, root: Node) {
        for v in [&mut self.order, &mut self.made] {
            v.clear();
        }
        self.blocks.clear();
        self.edges.clear();
        self.handlers.clear();
        self.finally.clear();
        if self.row.len() < a.len() {
            self.row.resize(a.len(), 0);
        }
        self.root = root;
        self.position = 0;
        self.row_of(Node::NULL);
        self.entry = self.row_of(a.fall_through(root));
        self.connected(RETURN_ROW);
        self.connected(self.entry);
        self.walk(a, root);
    }
    pub fn out_edges(&self, block: u32) -> impl Iterator<Item = u32> {
        let mut e = self.blocks[block as usize].first_out;
        std::iter::from_fn(move || {
            let r = e;
            (r != NONE).then(|| {
                e = self.edges[r as usize].next_out;
                r
            })
        })
    }

    /// The rows of the graph's nodes. A block that is not among them has no edges.
    pub fn rows(&self) -> &[u32] {
        &self.made
    }

    /// The row of a node that is in the graph.
    pub fn find(&self, n: Node) -> Option<u32> {
        let i = *self.row.get(n.0 as usize)?;
        self.blocks.get(i as usize).is_some_and(|b| b.node == n && b.connected).then_some(i)
    }

    fn row_of(&mut self, n: Node) -> u32 {
        let i = self.row[n.0 as usize];
        if self.blocks.get(i as usize).is_some_and(|b| b.node == n) {
            return i;
        }
        let i = self.blocks.len() as u32;
        self.row[n.0 as usize] = i;
        self.blocks.push(Block {
            node: n,
            position: 0,
            first_out: NONE,
            last_out: NONE,
            first_in: NONE,
            last_in: NONE,
            priority: 0,
            connected: false,
        });
        i
    }
    fn connected(&mut self, row: u32) {
        if !std::mem::replace(&mut self.blocks[row as usize].connected, true) {
            self.made.push(row);
        }
    }
    fn has_edge(&self, from: u32, branch: Branch, to: u32) -> bool {
        self.out_edges(from).any(|e| {
            let e = &self.edges[e as usize];
            e.to == to && e.branch == branch
        })
    }
    /// connectIfNotFound: an edge the other way counts too.
    fn edge(&mut self, from: Node, branch: Branch, to: Node) {
        let (from, to) = (self.row_of(from), self.row_of(to));
        self.connected(from);
        self.connected(to);
        if self.has_edge(from, branch, to) || self.has_edge(to, branch, from) {
            return;
        }
        let e = self.edges.len() as u32;
        self.edges.push(Edge { from, to, next_out: NONE, next_in: NONE, branch });
        let last = std::mem::replace(&mut self.blocks[from as usize].last_out, e);
        if last == NONE {
            self.blocks[from as usize].first_out = e;
        } else {
            self.edges[last as usize].next_out = e;
        }
        let last = std::mem::replace(&mut self.blocks[to as usize].last_in, e);
        if last == NONE {
            self.blocks[to as usize].first_in = e;
        } else {
            self.edges[last as usize].next_in = e;
        }
    }
    fn after_finally(&mut self, t: Node, to: Node) {
        if !self.finally.contains(&(t, to)) {
            self.finally.push((t, to));
        }
    }

    /// The blocks get their numbers in the order of the program as far as they can be reached.
    fn prioritize(&mut self) {
        self.heap.push(Reverse((0, self.entry)));
        while let Some(Reverse((_, i))) = self.heap.pop() {
            if self.blocks[i as usize].priority != 0 {
                continue;
            }
            self.give_priority(i);
            let mut e = self.blocks[i as usize].first_out;
            while e != NONE {
                let to = self.edges[e as usize].to;
                let b = &self.blocks[to as usize];
                if b.priority == 0 {
                    self.heap.push(Reverse((b.position, to)));
                }
                e = self.edges[e as usize].next_out;
            }
        }
        for i in 0..self.made.len() {
            let i = self.made[i];
            if self.blocks[i as usize].priority == 0 {
                self.give_priority(i);
            }
        }
    }
    fn give_priority(&mut self, i: u32) {
        if i == RETURN_ROW {
            self.blocks[i as usize].priority = u32::MAX;
        } else {
            self.order.push(i);
            self.blocks[i as usize].priority = self.order.len() as u32;
        }
    }

    fn place(&mut self, n: Node) {
        let i = self.row_of(n);
        self.blocks[i as usize].position = self.position;
        self.position += 1;
    }
    /// shouldTraverse.
    fn enters(&mut self, a: &Ast, n: Node) -> bool {
        match a.token(n) {
            FUNCTION if n != self.root => return false,
            FUNCTION => {
                self.handlers.push(n);
                return true;
            }
            TRY => {
                self.handlers.push(n);
                return true;
            }
            _ => {}
        }
        if n == self.root {
            return true;
        }
        let p = a.parent(n);
        match a.token(p) {
            FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF => {
                if !a.next(n).is_null() {
                    self.place(n);
                    return false;
                }
                return true;
            }
            DO => return n != a.second(p),
            IF | WHILE | WITH | SWITCH | CASE | CATCH | LABEL => return n != a.first(p),
            FUNCTION => return a.next(n).is_null(),
            CLASS | COMPUTED_PROP | CONTINUE | BREAK | EXPR_RESULT | VAR | LET | CONST | EXPORT | IMPORT
            | RETURN | THROW | MEMBER_FUNCTION_DEF | MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF => return false,
            TRY => {
                let catch = a.second(p);
                if (n == catch && !a.has_finally(p)) || a.next(catch) == n {
                    self.handlers.pop();
                }
            }
            _ => {}
        }
        let above = a.parent(p);
        !(a.token(above) == FUNCTION && a.has(above, flag::ARROW_FN) && a.token(p) != BLOCK)
    }
    fn walk(&mut self, a: &Ast, n: Node) {
        if !self.enters(a, n) {
            return;
        }
        self.place(n);
        let mut c = a.first(n);
        while !c.is_null() {
            self.walk(a, c);
            c = a.next(c);
        }
        self.visit(a, n);
    }
    fn visit(&mut self, a: &Ast, n: Node) {
        use Branch::*;
        let first = a.first(n);
        match a.token(n) {
            IF => {
                let then = a.next(first);
                let other = a.next(then);
                self.edge(n, True, a.fall_through(then));
                let other = if other.is_null() { self.follow(a, n) } else { a.fall_through(other) };
                self.edge(n, False, other);
                self.throws(a, n, first);
            }
            WHILE | DO => {
                let (cond, body) = if a.token(n) == DO { (a.next(first), first) } else { (first, a.next(first)) };
                self.edge(n, True, a.fall_through(body));
                if !a.is_true(cond) {
                    let to = self.follow(a, n);
                    self.edge(n, False, to);
                }
                self.throws(a, n, cond);
            }
            FOR => {
                let cond = a.next(first);
                let step = a.next(cond);
                self.edge(first, Always, n);
                self.edge(n, True, a.fall_through(a.next(step)));
                if a.token(cond) != EMPTY && !a.is_true(cond) {
                    let to = self.follow(a, n);
                    self.edge(n, False, to);
                }
                self.edge(step, Always, n);
                self.throws(a, first, first);
                self.throws(a, n, cond);
                self.throws(a, step, step);
            }
            FOR_IN | FOR_OF | FOR_AWAIT_OF => {
                let of = a.next(first);
                self.edge(of, Always, n);
                self.edge(n, True, a.fall_through(a.next(of)));
                let to = self.follow(a, n);
                self.edge(n, False, to);
                if a.token(n) == FOR_IN { self.throws(a, n, of) } else { self.throws_always(a, n) }
            }
            SWITCH => {
                let body = a.last(n);
                self.edge(n, Always, body);
                let first_child = a.first(body);
                let mut next = first_child;
                while !next.is_null() && !matches!(a.token(next), CASE | EMPTY) {
                    next = a.next(next);
                }
                if next.is_null() {
                    next = if first_child.is_null() { self.follow(a, n) } else { first_child };
                }
                self.edge(body, Always, next);
                self.throws(a, n, first);
            }
            CASE => {
                self.edge(n, True, a.next(first));
                let mut next = a.next(n);
                while !next.is_null() && a.token(next) != CASE {
                    next = a.next(next);
                }
                if next.is_null() {
                    next = a.first(a.parent(n));
                    while !next.is_null() && a.token(next) != DEFAULT_CASE {
                        next = a.next(next);
                    }
                }
                let next = if next.is_null() { self.follow(a, n) } else { next };
                self.edge(n, False, next);
                self.throws(a, n, first);
            }
            DEFAULT_CASE | TRY => self.edge(n, Always, first),
            CATCH => self.edge(n, Always, a.last(n)),
            WITH => {
                self.edge(n, Always, a.last(n));
                self.throws(a, n, first);
            }
            BLOCK | ROOT | SCRIPT | MODULE_BODY => self.statements(a, n),
            FUNCTION => {
                self.edge(n, Always, a.fall_through(a.last(n)));
                self.handlers.pop();
            }
            THROW => self.throws(a, n, n),
            BREAK => self.breaks(a, n),
            CONTINUE => self.continues(a, n),
            RETURN => self.returns(a, n),
            SWITCH_BODY | LABEL | CLASS_MEMBERS | MEMBER_FUNCTION_DEF | MEMBER_FIELD_DEF
            | COMPUTED_FIELD_DEF => {}
            _ => {
                let to = self.follow(a, n);
                self.edge(n, Always, to);
                self.throws(a, n, n);
            }
        }
    }
    fn statements(&mut self, a: &Ast, n: Node) {
        let p = a.parent(n);
        let mut c = a.first(n);
        let is_block = a.token(n) == BLOCK;
        // The place for a CATCH that is not there.
        if is_block && a.token(p) == TRY && a.second(p) == n && a.token(c) != CATCH {
            return;
        }
        while !c.is_null() && a.token(c) == FUNCTION {
            c = a.next(c);
        }
        let to = if c.is_null() { self.follow(a, n) } else { a.fall_through(c) };
        self.edge(n, Branch::Always, to);
        if p.is_null() {
            return;
        }
        match a.token(p) {
            DEFAULT_CASE | CASE | TRY => {}
            ROOT => {
                if a.token(n) == ROOT && !a.next(n).is_null() {
                    self.edge(n, Branch::Always, a.next(n));
                }
            }
            _ if is_block && a.has(n, flag::SYNTHETIC) => {
                let to = self.follow(a, n);
                self.edge(n, Branch::Synthetic, to);
            }
            _ => {}
        }
    }
    /// The jump that ends at `to` leaves the finally block of `last`, or comes from n itself.
    fn jump(&mut self, n: Node, last: Node, to: Node) {
        if last == n {
            self.edge(n, Branch::Always, to);
        } else {
            self.after_finally(last, to);
        }
    }
    fn breaks(&mut self, a: &Ast, n: Node) {
        let label = (!a.first(n).is_null()).then(|| a.string(a.first(n)));
        let (mut cur, mut previous, mut last) = (n, Node::NULL, n);
        while !a.is_break_target(cur, label) {
            if a.token(cur) == TRY && a.has_finally(cur) && a.last(cur) != previous {
                self.jump(n, last, a.fall_through(a.last(cur)));
                last = cur;
            }
            previous = cur;
            cur = a.parent(cur);
            if cur.is_null() {
                return;
            }
        }
        let to = self.follow(a, cur);
        self.jump(n, last, to);
    }
    fn continues(&mut self, a: &Ast, n: Node) {
        let label = (!a.first(n).is_null()).then(|| a.string(a.first(n)));
        let (mut cur, mut previous, mut last) = (n, Node::NULL, n);
        while !a.is_continue_target(cur, label) {
            if a.token(cur) == TRY && a.has_finally(cur) && a.last(cur) != previous {
                self.jump(n, last, a.last(cur));
                last = cur;
            }
            previous = cur;
            cur = a.parent(cur);
        }
        let to = if a.token(cur) == FOR { a.next(a.second(cur)) } else { cur };
        self.jump(n, last, to);
    }
    fn returns(&mut self, a: &Ast, n: Node) {
        let mut last = n;
        for i in (0..self.handlers.len()).rev() {
            let h = self.handlers[i];
            if a.token(h) == FUNCTION {
                break;
            }
            if a.has_finally(h) {
                self.jump(n, last, a.last(h));
                last = h;
            }
        }
        if !a.first(n).is_null() {
            self.throws(a, n, a.first(n));
        }
        self.jump(n, last, Node::NULL);
    }

    /// computeFollowNode.
    fn follow(&mut self, a: &Ast, from: Node) -> Node {
        let mut n = from;
        loop {
            let p = a.parent(n);
            if p.is_null() || a.token(p) == FUNCTION || n == self.root {
                return Node::NULL;
            }
            match a.token(p) {
                IF => {}
                CASE | DEFAULT_CASE => {
                    let next = a.next(p);
                    if !next.is_null() {
                        return if a.token(next) == CASE { a.second(next) } else { a.first(next) };
                    }
                }
                FOR => return a.next(a.second(p)),
                FOR_IN | FOR_OF | FOR_AWAIT_OF | WHILE | DO => return p,
                TRY => {
                    if a.next(a.second(p)) != n {
                        if a.has_finally(p) {
                            return a.fall_through(a.last(p));
                        }
                    } else {
                        for i in 0..self.finally.len() {
                            if self.finally[i].0 == p {
                                self.edge(from, Branch::Exception, self.finally[i].1);
                            }
                        }
                    }
                }
                _ => {
                    let mut next = a.next(n);
                    while !next.is_null() && a.token(next) == FUNCTION {
                        next = a.next(next);
                    }
                    if !next.is_null() {
                        return a.fall_through(next);
                    }
                }
            }
            n = p;
        }
    }

    fn throws(&mut self, a: &Ast, from: Node, what: Node) {
        if !self.handlers.is_empty() && a.may_throw(what) {
            self.throws_always(a, from);
        }
    }
    /// connectToPossibleExceptionHandlerUnconditionally.
    fn throws_always(&mut self, a: &Ast, from: Node) {
        let mut last = from;
        for i in (0..self.handlers.len()).rev() {
            let h = self.handlers[i];
            if a.token(h) == FUNCTION {
                return;
            }
            let catch = a.second(h);
            let mut above = a.parent(last);
            while above != h && above != catch && !above.is_null() {
                above = a.parent(above);
            }
            let catches = a.token(a.first(catch)) == CATCH && above != catch;
            let to = if catches { catch } else { a.last(h) };
            if last == from {
                self.edge(from, Branch::Exception, to);
                if catches {
                    return;
                }
            } else {
                self.after_finally(last, to);
            }
            last = h;
        }
    }
}
