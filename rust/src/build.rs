//! AstFactory: new nodes with their colors.
use crate::colors::Color;
use crate::jsdoc::Doc;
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
    /// NodeUtil.removeChild, for statements, blocks and what is in a declaration or the head of a loop.
    pub fn remove_child(&mut self, n: Node) {
        let a = &mut self.ast;
        let parent = a.parent(n);
        let t = a.token(n);
        if a.token(parent) == TRY && a.child_count(parent) == 3 && a.last(parent) == n {
            // A finally can go only if there is a catch.
            if a.first(a.second(parent)).is_null() {
                a.detach_children(n);
            } else {
                a.detach(n);
            }
        } else if t == BLOCK {
            a.detach_children(n);
        } else if matches!(a.token(parent), ROOT | SCRIPT | BLOCK | MODULE_BODY | PARAM_LIST)
            || matches!(t, CATCH | CASE | DEFAULT_CASE | MEMBER_FUNCTION_DEF)
        {
            a.detach(n);
        } else if a.is_name_declaration(parent) || a.token(parent) == EXPR_RESULT {
            a.detach(n);
            if a.first(parent).is_null() {
                self.remove_child(parent);
            }
        } else if a.token(parent) == LABEL && a.last(parent) == n {
            a.detach(n);
            self.remove_child(parent);
        } else if a.token(parent) == FOR {
            let empty = a.make(EMPTY);
            a.replace(n, empty);
        } else {
            panic!("can not remove {t:?} of {:?}", a.token(parent));
        }
    }
    /// UniqueIdSupplier: the hash of the path and a number for it.
    pub fn unique_id(&mut self, mut n: Node) -> String {
        while self.ast.token(n) != SCRIPT {
            assert!(!n.is_null(), "a node of a file");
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
    pub fn at_tree(&mut self, n: Node, like: Node) -> Node {
        self.ast.set_place_of_tree(n, self.ast.place(like));
        n
    }
    pub fn missing_at(&mut self, n: Node, like: Node) -> Node {
        self.place_missing(n, self.ast.place(like));
        n
    }
    /// createName: names of the compiler are constant.
    pub fn new_name(&mut self, s: &str, color: Color) -> Node {
        let name = self.ast.names.add(s.as_bytes());
        let n = self.name(name, color);
        self.ast.set(n, flag::IS_CONSTANT_NAME, s.starts_with("$jscomp"));
        n
    }
    pub fn string(&mut self, s: Str) -> Node {
        let n = self.ast.make_string(STRINGLIT, s);
        self.set_color(n, Color::STRING);
        n
    }
    pub fn number(&mut self, v: f64) -> Node {
        let n = self.ast.make_number(v);
        self.set_color(n, Color::NUMBER);
        n
    }
    pub fn boolean(&mut self, v: bool) -> Node {
        self.colored(if v { TRUE } else { FALSE }, Color::BOOLEAN, &[])
    }
    pub fn null(&mut self) -> Node {
        self.colored(NULL, Color::NULL_OR_VOID, &[])
    }
    pub fn undefined(&mut self) -> Node {
        let zero = self.number(0.0);
        self.colored(VOID, Color::NULL_OR_VOID, &[zero])
    }
    pub fn get_prop(&mut self, owner: Node, property: Str, color: Color) -> Node {
        let n = self.ast.make_string(GETPROP, property);
        self.ast.add_back(n, owner);
        self.set_color(n, color);
        n
    }
    pub fn get(&mut self, owner: Node, property: &str, color: Color) -> Node {
        let property = self.ast.names.add(property.as_bytes());
        self.get_prop(owner, property, color)
    }
    pub fn key(&mut self, name: Str, value: Node) -> Node {
        let n = self.ast.make_string(STRING_KEY, name);
        self.ast.add_back(n, value);
        self.set_color(n, self.color(value));
        n
    }
    pub fn call(&mut self, callee: Node, color: Color, arguments: &[Node]) -> Node {
        let n = self.colored(CALL, color, &[callee]);
        self.ast.set(n, flag::FREE_CALL, !self.ast.is_normal_get(callee));
        for &a in arguments {
            self.ast.add_back(n, a);
        }
        n
    }
    pub fn comma(&mut self, x: Node, y: Node) -> Node {
        self.colored(COMMA, self.color(y), &[x, y])
    }
    /// `x || y`, `x && y`.
    pub fn either(&mut self, t: Token, x: Node, y: Node) -> Node {
        let c = self.colors.union(&[self.color(x), self.color(y)]);
        self.colored(t, c, &[x, y])
    }
    pub fn hook(&mut self, condition: Node, x: Node, y: Node) -> Node {
        let c = self.colors.union(&[self.color(x), self.color(y)]);
        self.colored(HOOK, c, &[condition, x, y])
    }
    /// A function without a name; its name has the color too.
    pub fn function(&mut self, parameters: Node, body: Node, color: Color) -> Node {
        let name = self.name(Str(0), color);
        self.colored(FUNCTION, color, &[name, parameters, body])
    }
    /// `value === void 0 ? otherwise : value`.
    pub fn default_value(&mut self, value: Node, otherwise: Node) -> Node {
        let undefined = self.undefined();
        let same = self.copy_tree(value);
        let is = self.colored(SHEQ, Color::BOOLEAN, &[value, undefined]);
        self.hook(is, otherwise, same)
    }
    /// IR.declaration: `to` can be a pattern.
    pub fn declaration(&mut self, t: Token, to: Node, value: Node) -> Node {
        let to = if self.ast.is_destructuring(to) { self.node(DESTRUCTURING_LHS, &[to]) } else { to };
        if !value.is_null() {
            self.ast.add_back(to, value);
        }
        self.node(t, &[to])
    }
    /// A variable of the compiler with the color of its value.
    pub fn new_variable(&mut self, t: Token, name: &str, value: Node) -> Node {
        let n = self.new_name(name, self.color(value));
        self.declaration(t, n, value)
    }
    pub fn add_front(&mut self, parent: Node, n: Node) {
        let first = self.ast.first(parent);
        if first.is_null() { self.ast.add_back(parent, n) } else { self.ast.insert_before(n, first) }
    }
    /// Before the first statement that is no function.
    pub fn add_after_functions(&mut self, block: Node, n: Node) {
        let a = &mut self.ast;
        let at = a.children(block).find(|&c| a.token(c) != FUNCTION);
        match at {
            Some(at) => a.insert_before(n, at),
            None => a.add_back(block, n),
        }
    }
    pub fn take_first(&mut self, n: Node) -> Node {
        let c = self.ast.first(n);
        if !c.is_null() {
            self.ast.detach(c);
        }
        c
    }
    /// The colors of the instances of a class, as one.
    pub fn instance_color(&mut self, c: Color) -> Color {
        let all: Vec<_> = self.parts(c).flat_map(|c| self.colors.instances(c)).collect();
        if all.is_empty() { Color::UNKNOWN } else { self.colors.union(&all) }
    }
    fn parts(&self, c: Color) -> impl Iterator<Item = Color> {
        let union = self.colors.is_union(c);
        self.colors.members(c).chain((!union).then_some(c))
    }
    pub fn prototype_of(&mut self, class: Node) -> Node {
        let all: Vec<_> = self.parts(self.color(class)).flat_map(|c| self.colors.prototypes(c)).collect();
        let c = if all.is_empty() { Color::UNKNOWN } else { self.colors.union(&all) };
        self.get(class, "prototype", c)
    }
    /// The nodes for $jscomp.NAME of a runtime library, with the colors it has there.
    pub fn library(&mut self, path: &'static str) -> Node {
        let first = self.name_of("$jscomp", Color::UNKNOWN);
        self.set_constant(first);
        let code = [self.ast.first(self.js)];
        path.split('.').fold(first, |n, s| self.property_of(n, s, &code))
    }
    /// The same for a name of the externs.
    pub fn standard(&mut self, path: &'static str) -> Node {
        let externs: Vec<Node> = self.ast.children(self.externs).collect();
        let mut words = path.split('.');
        let first = self.name_of(words.next().expect("a name"), Color::UNKNOWN);
        let d = self.declaration_of(first, &externs);
        self.set_color(first, self.color(d));
        self.ast.set(first, flag::IS_CONSTANT_NAME, self.ast.has(d, flag::IS_CONSTANT_NAME));
        words.fold(first, |n, s| self.property_of(n, s, &externs))
    }
    fn name_of(&mut self, s: &str, color: Color) -> Node {
        let s = self.ast.names.add(s.as_bytes());
        self.name(s, color)
    }
    fn property_of(&mut self, owner: Node, name: &str, files: &[Node]) -> Node {
        let n = self.get(owner, name, Color::UNKNOWN);
        let d = self.declaration_of(n, files);
        self.set_color(n, self.color(d));
        n
    }
    /// The node of a declaration of the qualified name n in one of the files.
    fn declaration_of(&mut self, n: Node, files: &[Node]) -> Node {
        let a = &self.ast;
        let mut backwards = vec![];
        let mut c = n;
        while a.token(c) == GETPROP {
            backwards.push(a.string(c));
            c = a.first(c);
        }
        backwards.push(a.string(c));
        if let Some(&d) = self.declarations.get(&backwards) {
            return d;
        }
        let find = |s: Node| match a.token(s) {
            FUNCTION | VAR | LET | CONST | CLASS => a.first(s),
            EXPR_RESULT if a.token(a.first(s)) == ASSIGN => a.first(a.first(s)),
            EXPR_RESULT => a.first(s),
            _ => Node::NULL,
        };
        let mut all = files.iter().flat_map(|&f| a.children(f)).map(find);
        let d = all.find(|&d| !d.is_null() && a.is_qualified_as(d, &backwards)).unwrap_or_else(|| {
            let words: Vec<_> = backwards.iter().rev().map(|&s| String::from_utf8_lossy(a.names.get(s))).collect();
            panic!("no declaration of {}", words.join("."))
        });
        self.declarations.insert(backwards, d);
        d
    }
    pub fn is_library(&self, n: Node, name: &str) -> bool {
        let (a, owner) = (&self.ast, self.ast.first(n));
        a.token(n) == GETPROP
            && a.names.get(a.string(n)) == name.as_bytes()
            && a.token(owner) == NAME
            && a.names.get(a.string(owner)) == b"$jscomp"
    }
    pub fn set_doc(&mut self, n: Node, d: Option<Doc>) {
        match d {
            Some(d) => self.ast.set_doc(n, d),
            None => self.ast.clear_doc(n),
        }
    }
    pub fn is_name(&self, n: Node, s: &str) -> bool {
        self.ast.token(n) == NAME && self.ast.names.get(self.ast.string(n)) == s.as_bytes()
    }
    /// What this version of the compiler does not do yet: better no output than a wrong one.
    pub fn unsupported(&self, n: Node, what: &str) -> ! {
        let place = self.ast.place(n)[0];
        let file = self.ast.file_of(place);
        let (line, column) = file.line_column(place - file.base);
        panic!("{}:{line}:{column}: not supported yet: {what}", file.name)
    }
}
