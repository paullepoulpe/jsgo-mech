//! AstFactory: new nodes with their colors.
use crate::colors::Color;
use crate::names::Str;
use crate::node::{NOWHERE, Node, flag};
use crate::program::Program;
use crate::token::Token::{self, *};

impl Program {
    pub fn node(&mut self, t: Token, children: &[Node]) -> Node {
        let n = self.ast.make(t);
        for &c in children {
            self.ast.add_back(n, c);
        }
        n
    }
    pub fn colored(&mut self, t: Token, color: Color, children: &[Node]) -> Node {
        let n = self.node(t, children);
        self.set_color(n, color);
        n
    }
    pub fn name(&mut self, s: Str, color: Color) -> Node {
        let n = self.ast.make_string(NAME, s);
        self.set_color(n, color);
        n
    }
    pub fn assign(&mut self, to: Node, value: Node) -> Node {
        self.colored(ASSIGN, self.color(value), &[to, value])
    }
    /// The sum of two values that can be anything.
    pub fn sum(&mut self, x: Node, y: Node) -> Node {
        let c = self.colors.union(&[Color::BIGINT, Color::STRING, Color::NUMBER]);
        self.colored(ADD, c, &[x, y])
    }
    /// The places of what has none yet (srcrefTreeIfMissing).
    pub fn place_missing(&mut self, n: Node, place: [u32; 2]) {
        if self.ast.place(n)[0] == NOWHERE {
            self.ast.set_place(n, place);
        }
        let mut c = self.ast.first(n);
        while !c.is_null() {
            self.place_missing(c, place);
            c = self.ast.next(c);
        }
    }
    /// Gives one node the place of another one (srcref).
    pub fn at(&mut self, n: Node, like: Node) -> Node {
        self.ast.set_place(n, self.ast.place(like));
        n
    }
    /// NodeUtil.newExpr.
    pub fn statement(&mut self, e: Node) -> Node {
        let n = self.node(EXPR_RESULT, &[e]);
        self.at(n, e)
    }
    /// Node.cloneNode, without the children.
    pub fn copy(&mut self, n: Node) -> Node {
        let c = self.ast.copy(n);
        self.set_color(c, self.color(n));
        c
    }
    /// Node.cloneTree.
    pub fn copy_tree(&mut self, n: Node) -> Node {
        let new = self.copy(n);
        let mut c = self.ast.first(n);
        while !c.is_null() {
            let x = self.copy_tree(c);
            self.ast.add_back(new, x);
            c = self.ast.next(c);
        }
        new
    }
    /// UniqueIdSupplier: the hash of the path and a number for it.
    pub fn unique_id(&mut self, mut n: Node) -> String {
        while self.ast.token(n) != SCRIPT {
            n = self.ast.parent(n);
        }
        let path = &self.ast.file_of(self.ast.place(n)[0]).name;
        let h = path.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32));
        let count = self.unique.entry(h).or_default();
        let id = *count;
        *count += 1;
        // Java's -Integer.MIN_VALUE is itself.
        if h < 0 { format!("m{}${id}", h.wrapping_neg()) } else { format!("{h}${id}") }
    }
    pub fn set_constant(&mut self, n: Node) {
        self.ast.set(n, flag::IS_CONSTANT_NAME, true);
    }
}
