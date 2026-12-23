//! The tree the compiler works on: com.google.javascript.rhino.Node as a number, with its fields
//! in columns. What a walk down the tree reads of many nodes (token; next and first) is packed
//! densely; the rest has columns of its own.
use crate::jsdoc::{Doc, Docs, units_of};
use crate::names::{Names, Str};
use crate::token::Token;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Hash)]
pub struct Node(pub u32);

impl Node {
    pub const NULL: Node = Node(0);
    pub fn is_null(self) -> bool {
        self.0 == 0
    }
    fn i(self) -> usize {
        self.0 as usize
    }
}

/// The boolean properties (Node.Prop).
pub mod flag {
    pub const IS_PARENTHESIZED: u32 = 1 << 0;
    pub const INCRDECR: u32 = 1 << 1;
    pub const QUOTED: u32 = 1 << 2;
    pub const SYNTHETIC: u32 = 1 << 3;
    pub const ADDED_BLOCK: u32 = 1 << 4;
    pub const IS_CONSTANT_NAME: u32 = 1 << 5;
    pub const IS_NAMESPACE: u32 = 1 << 6;
    pub const USE_STRICT: u32 = 1 << 7;
    pub const DIRECT_EVAL: u32 = 1 << 8;
    pub const FREE_CALL: u32 = 1 << 9;
    pub const STATIC_MEMBER: u32 = 1 << 10;
    pub const GENERATOR_FN: u32 = 1 << 11;
    pub const ARROW_FN: u32 = 1 << 12;
    pub const ASYNC_FN: u32 = 1 << 13;
    pub const YIELD_ALL: u32 = 1 << 14;
    // Of calls, where the four above mean nothing: what they do not do. See purity.rs.
    pub const NO_GLOBAL_CHANGE: u32 = 1 << 11;
    pub const NO_THIS_CHANGE: u32 = 1 << 12;
    pub const NO_ARGUMENT_CHANGE: u32 = 1 << 13;
    pub const NO_THROW: u32 = 1 << 14;
    pub const NO_EFFECTS: u32 = 15 << 11;
    pub const EXPORT_DEFAULT: u32 = 1 << 15;
    pub const EXPORT_ALL_FROM: u32 = 1 << 16;
    pub const COMPUTED_PROP_METHOD: u32 = 1 << 17;
    pub const COMPUTED_PROP_GETTER: u32 = 1 << 18;
    pub const COMPUTED_PROP_SETTER: u32 = 1 << 19;
    pub const GOOG_MODULE: u32 = 1 << 20;
    pub const ES6_MODULE: u32 = 1 << 21;
    pub const IS_SHORTHAND_PROPERTY: u32 = 1 << 22;
    pub const START_OF_OPT_CHAIN: u32 = 1 << 23;
    pub const TRAILING_COMMA: u32 = 1 << 24;
    pub const PRIVATE_IDENTIFIER: u32 = 1 << 25;
    /// InferConsts: the name is assigned once.
    pub const INFERRED_CONST: u32 = 1 << 26;
    /// Of a function: it has a return with a value.
    pub const RETURNS_VALUE: u32 = 1 << 27;
    /// Of a name that is declared: as a constant, in words or with @const.
    pub const DECLARED_CONST: u32 = 1 << 27;
    /// Node.REFLECTED_OBJECT.
    pub const REFLECTED: u32 = 1 << 28;
    /// The color comes from a cast.
    pub const COLOR_FROM_CAST: u32 = 1 << 29;
    /// Of a parameter: the function does not use it.
    pub const UNUSED_PARAMETER: u32 = 1 << 30;
    /// The node has JSDoc: look for it in `Docs` only then.
    pub const HAS_DOC: u32 = 1 << 31;
}

/// A source file. The files of a program follow each other in one range of positions, so a
/// node's position also says which file it is from.
pub struct File {
    pub name: String,
    pub text: String,
    pub base: u32,
    end: u32,
    ascii: bool,
    lines: Vec<u32>,
}

/// The columns that a line of a file without a text can have.
const WIDTH: u32 = 1024;

impl File {
    pub fn new(name: String, text: String, base: u32) -> File {
        let b = text.as_bytes();
        let ascii = b.is_ascii();
        let mut lines = vec![0];
        for i in memchr::memchr3_iter(b'\n', b'\r', 0xE2, b) {
            let n = match b[i] {
                b'\r' if b.get(i + 1) == Some(&b'\n') => continue, // the \n is next
                b'\n' | b'\r' => 1,
                _ if b[i + 1] == 0x80 && (b[i + 2] == 0xA8 || b[i + 2] == 0xA9) => 3,
                _ => continue,
            };
            lines.push((i + n) as u32);
        }
        let end = base + text.len() as u32 + 1;
        File { name, text, base, end, ascii, lines }
    }
    /// A file of which only the lines and columns are known, not the text.
    pub fn with_lines(name: String, base: u32) -> File {
        File { name, text: String::new(), base, end: base, ascii: true, lines: vec![] }
    }
    /// Where the next file can begin.
    pub fn end(&self) -> u32 {
        self.end
    }
    /// The end of a file without a text, by the last place in it.
    pub fn set_end(&mut self, last: u32) {
        self.end = last + WIDTH;
    }
    /// The place, after the base, in a file without a text.
    pub fn offset(line: u32, column: u32) -> u32 {
        assert!(column < WIDTH);
        line * WIDTH + column
    }

    /// The number of UTF-16 units of a piece of the text, which is how Java counts.
    pub fn units(&self, start: u32, end: u32) -> u32 {
        if self.ascii || start >= end {
            return end.saturating_sub(start);
        }
        // The name a JSDoc type gets by default can go past the end.
        let b = self.text.as_bytes();
        let to = b.len().min(end as usize);
        let past = end as usize - to;
        (b[start as usize..to].iter().map(|&b| units_of(b)).sum::<usize>() + past) as u32
    }

    /// The line, from 1, and the column, from 0, of an offset.
    pub fn line_column(&self, offset: u32) -> (u32, u32) {
        if self.lines.is_empty() {
            return (offset / WIDTH, offset % WIDTH);
        }
        let l = self.lines.partition_point(|&s| s <= offset);
        (l as u32, self.units(self.lines[l - 1], offset))
    }
}

/// No position.
pub const NOWHERE: u32 = u32::MAX;

#[derive(Default)]
pub struct Ast {
    pub names: Names,
    pub files: Vec<File>,
    pub numbers: Vec<f64>,
    pub docs: Docs,
    /// TEMPLATELIT_STRING: the raw text and the cooked one, if the escapes are valid.
    pub templates: Vec<(Str, Option<Str>)>,
    token: Vec<Token>,
    links: Vec<[Node; 2]>, // next, first
    parent: Vec<Node>,
    prev: Vec<Node>, // of a first child: the last child
    payload: Vec<u32>,
    flags: Vec<u32>,
    place: Vec<[u32; 2]>, // position, length in bytes
}

impl Ast {
    pub fn new() -> Ast {
        let mut a = Ast::default();
        a.make(Token::EMPTY); // node 0 is null
        a
    }

    pub fn make(&mut self, t: Token) -> Node {
        let n = Node(self.token.len() as u32);
        self.token.push(t);
        self.links.push([Node::NULL; 2]);
        self.parent.push(Node::NULL);
        self.prev.push(Node::NULL);
        self.payload.push(0);
        self.flags.push(0);
        self.place.push([NOWHERE, 0]);
        n
    }

    pub fn make_string(&mut self, t: Token, s: Str) -> Node {
        let n = self.make(t);
        self.payload[n.i()] = s.0;
        n
    }

    pub fn make_number(&mut self, v: f64) -> Node {
        let n = self.make(Token::NUMBER);
        self.payload[n.i()] = self.numbers.len() as u32;
        self.numbers.push(v);
        n
    }

    pub fn make_template_string(&mut self, raw: Str, cooked: Option<Str>) -> Node {
        let n = self.make(Token::TEMPLATELIT_STRING);
        self.payload[n.i()] = self.templates.len() as u32;
        self.templates.push((raw, cooked));
        n
    }

    /// Takes away the nodes from `len` on, which nothing refers to.
    pub fn truncate(&mut self, len: usize) {
        self.token.truncate(len);
        self.links.truncate(len);
        self.parent.truncate(len);
        self.prev.truncate(len);
        self.payload.truncate(len);
        self.flags.truncate(len);
        self.place.truncate(len);
    }

    pub fn doc(&self, n: Node) -> Option<Doc> {
        if self.has(n, flag::HAS_DOC) { self.docs.of(n.0) } else { None }
    }
    pub fn set_doc(&mut self, n: Node, d: Doc) {
        self.set(n, flag::HAS_DOC, true);
        self.docs.put(n.0, d);
    }

    pub fn len(&self) -> usize {
        self.token.len()
    }
    pub fn is_empty(&self) -> bool {
        self.token.len() <= 1
    }
    pub fn token(&self, n: Node) -> Token {
        self.token[n.i()]
    }
    pub fn next(&self, n: Node) -> Node {
        self.links[n.i()][0]
    }
    pub fn first(&self, n: Node) -> Node {
        self.links[n.i()][1]
    }
    pub fn last(&self, n: Node) -> Node {
        let f = self.first(n);
        if f.is_null() { f } else { self.prev[f.i()] }
    }
    pub fn previous(&self, n: Node) -> Node {
        if self.first(self.parent(n)) == n { Node::NULL } else { self.prev[n.i()] }
    }
    pub fn parent(&self, n: Node) -> Node {
        self.parent[n.i()]
    }
    pub fn string(&self, n: Node) -> Str {
        Str(self.payload[n.i()])
    }
    pub fn set_string(&mut self, n: Node, s: Str) {
        self.payload[n.i()] = s.0;
    }
    pub fn number(&self, n: Node) -> f64 {
        self.numbers[self.payload[n.i()] as usize]
    }
    /// A copy of the node keeps the old number.
    pub fn set_number(&mut self, n: Node, v: f64) {
        self.payload[n.i()] = self.numbers.len() as u32;
        self.numbers.push(v);
    }
    pub fn template(&self, n: Node) -> (Str, Option<Str>) {
        self.templates[self.payload[n.i()] as usize]
    }
    pub fn flags(&self, n: Node) -> u32 {
        self.flags[n.i()]
    }
    pub fn set_token(&mut self, n: Node, t: Token) {
        self.token[n.i()] = t;
    }
    pub fn clear_doc(&mut self, n: Node) {
        self.set(n, flag::HAS_DOC, false);
    }
    pub fn has(&self, n: Node, f: u32) -> bool {
        self.flags[n.i()] & f != 0
    }
    pub fn set(&mut self, n: Node, f: u32, on: bool) {
        if on {
            self.flags[n.i()] |= f;
        } else {
            self.flags[n.i()] &= !f;
        }
    }
    pub fn place(&self, n: Node) -> [u32; 2] {
        self.place[n.i()]
    }
    pub fn set_place(&mut self, n: Node, p: [u32; 2]) {
        self.place[n.i()] = p;
    }
    pub fn has_string(&self, n: Node) -> bool {
        use Token::*;
        matches!(
            self.token(n),
            NAME | STRINGLIT | GETPROP | OPTCHAIN_GETPROP | STRING_KEY | GETTER_DEF | SETTER_DEF
                | MEMBER_FUNCTION_DEF | MEMBER_FIELD_DEF | LABEL_NAME | IMPORT_STAR | BIGINT
        )
    }

    pub fn add_back(&mut self, parent: Node, child: Node) {
        debug_assert!(self.parent(child).is_null() && self.next(child).is_null());
        self.parent[child.i()] = parent;
        let first = self.first(parent);
        if first.is_null() {
            self.links[parent.i()][1] = child;
            self.prev[child.i()] = child;
        } else {
            let last = self.prev[first.i()];
            self.links[last.i()][0] = child;
            self.prev[child.i()] = last;
            self.prev[first.i()] = child;
        }
    }

    /// Gives the tree one place (srcrefTree).
    pub fn set_place_of_tree(&mut self, n: Node, place: [u32; 2]) {
        self.set_place(n, place);
        let mut c = self.first(n);
        while !c.is_null() {
            self.set_place_of_tree(c, place);
            c = self.next(c);
        }
    }
    /// A copy without a parent and without children. It has the same comment.
    pub fn copy(&mut self, n: Node) -> Node {
        let new = self.make(self.token(n));
        self.payload[new.i()] = self.payload[n.i()];
        self.place[new.i()] = self.place[n.i()];
        self.flags[new.i()] = self.flags[n.i()] & !flag::HAS_DOC;
        if let Some(d) = self.doc(n) {
            self.set_doc(new, d);
        }
        new
    }
    pub fn clone_tree(&mut self, n: Node) -> Node {
        let new = self.copy(n);
        let mut c = self.first(n);
        while !c.is_null() {
            let copy = self.clone_tree(c);
            self.add_back(new, copy);
            c = self.next(c);
        }
        new
    }

    pub fn detach_children(&mut self, n: Node) {
        while !self.first(n).is_null() {
            self.detach(self.first(n));
        }
    }
    pub fn detach(&mut self, n: Node) {
        let (parent, next, prev) = (self.parent(n), self.next(n), self.prev[n.i()]);
        let first = self.first(parent);
        if first == n {
            self.links[parent.i()][1] = next;
        } else {
            self.links[prev.i()][0] = next;
        }
        if !next.is_null() {
            self.prev[next.i()] = prev;
        } else if first != n {
            self.prev[first.i()] = prev;
        }
        self.links[n.i()][0] = Node::NULL;
        self.prev[n.i()] = Node::NULL;
        self.parent[n.i()] = Node::NULL;
    }

    /// `n` has no parent, `at` has one.
    pub fn insert_before(&mut self, n: Node, at: Node) {
        let (parent, prev) = (self.parent(at), self.prev[at.i()]);
        self.parent[n.i()] = parent;
        self.links[n.i()][0] = at;
        self.prev[n.i()] = prev;
        self.prev[at.i()] = n;
        if self.first(parent) == at {
            self.links[parent.i()][1] = n;
        } else {
            self.links[prev.i()][0] = n;
        }
    }
    pub fn insert_after(&mut self, n: Node, at: Node) {
        let next = self.next(at);
        if next.is_null() { self.add_back(self.parent(at), n) } else { self.insert_before(n, next) }
    }

    /// Puts `by`, which has no parent, in the place of `old`.
    pub fn replace(&mut self, old: Node, by: Node) {
        if self.place[by.i()][0] == NOWHERE {
            self.place[by.i()] = self.place[old.i()];
        }
        let (parent, next, prev) = (self.parent(old), self.next(old), self.prev[old.i()]);
        self.parent[by.i()] = parent;
        self.links[by.i()][0] = next;
        self.prev[by.i()] = if prev == old { by } else { prev };
        let first = self.first(parent);
        if first == old {
            self.links[parent.i()][1] = by;
        } else {
            self.links[prev.i()][0] = by;
        }
        if !next.is_null() {
            self.prev[next.i()] = by;
        } else if first != old {
            self.prev[first.i()] = by;
        }
        self.links[old.i()][0] = Node::NULL;
        self.prev[old.i()] = Node::NULL;
        self.parent[old.i()] = Node::NULL;
    }

    /// Moves the children of `from` to the end of `to`.
    pub fn move_children(&mut self, from: Node, to: Node) {
        let mut c = self.first(from);
        while !c.is_null() {
            let next = self.next(c);
            self.detach(c);
            self.add_back(to, c);
            c = next;
        }
    }

    pub fn file_of(&self, position: u32) -> &File {
        &self.files[self.files.partition_point(|f| f.base <= position) - 1]
    }

    /// The bytes of the columns and of the side tables, without the source texts.
    pub fn memory(&self) -> (usize, usize) {
        let columns = self.token.capacity()
            + 4 * (self.parent.capacity()
                + self.prev.capacity()
                + self.payload.capacity()
                + self.flags.capacity())
            + 8 * (self.links.capacity() + self.place.capacity());
        let side = self.names.memory() + 8 * self.numbers.capacity() + 12 * self.templates.capacity();
        let side = side + self.docs.memory();
        (columns, side)
    }
}
