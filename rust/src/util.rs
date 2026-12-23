//! NodeUtil and the names of nodes: questions that only need the tree.
use crate::jsdoc::Doc;
use crate::names::{Names, Str};
use crate::node::{Ast, File, NOWHERE, Node, flag};
use crate::token::Token::{self, *};

/// What NodeUtil.getKnownValueType can tell without types.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Value {
    Undetermined,
    Null,
    Void,
    Number,
    BigInt,
    String,
    Boolean,
    Object,
}

/// DestructuredTarget: one part of a pattern.
#[derive(Clone, Copy)]
pub struct Target {
    pub pattern: Node,
    pub node: Node,
    pub default: Node,
    /// The STRING_KEY or COMPUTED_PROP of an object pattern.
    pub key: Node,
    pub rest: bool,
}

impl Ast {
    /// The script for names that no file declares, before the externs.
    pub fn synthetic_externs(&mut self, externs: Node) -> Node {
        const NAME: &str = " [synthetic:externs] ";
        let first = self.first(externs);
        if !first.is_null() && self.place(first)[0] != NOWHERE && self.file_of(self.place(first)[0]).name == NAME {
            return first;
        }
        let base = self.files.last().map_or(0, File::end);
        self.files.push(File::new(NAME.into(), String::new(), base));
        let script = self.make(SCRIPT);
        self.set_place(script, [base, 0]);
        if first.is_null() { self.add_back(externs, script) } else { self.insert_before(script, first) }
        script
    }
    pub fn is_name_declaration(&self, n: Node) -> bool {
        matches!(self.token(n), VAR | LET | CONST)
    }
    pub fn grandparent(&self, n: Node) -> Node {
        self.parent(self.parent(n))
    }
    pub fn has_one_child(&self, n: Node) -> bool {
        !self.first(n).is_null() && self.first(n) == self.last(n)
    }
    /// countAstSize.
    pub fn tree_size(&self, n: Node) -> usize {
        1 + self.children(n).map(|c| self.tree_size(c)).sum::<usize>()
    }
    pub fn child_count(&self, n: Node) -> usize {
        self.children(n).count()
    }
    /// The children; not for a loop that changes them.
    pub fn children(&self, n: Node) -> impl Iterator<Item = Node> {
        let mut c = self.first(n);
        std::iter::from_fn(move || {
            let r = c;
            if r.is_null() {
                return None;
            }
            c = self.next(r);
            Some(r)
        })
    }
    pub fn is_name_of(&self, n: Node, s: Str) -> bool {
        self.token(n) == NAME && self.string(n) == s && s != Str(0)
    }
    /// Whether n is a.b.c, given as [c, b, a].
    pub fn is_qualified_as(&self, mut n: Node, backwards: &[Str]) -> bool {
        let (root, rest) = backwards.split_last().expect("a name");
        for &s in rest {
            if self.token(n) != GETPROP || self.string(n) != s {
                return false;
            }
            n = self.first(n);
        }
        self.is_name_of(n, *root)
    }
    /// Whether both are the same a.b.c.
    pub fn is_same_qualified_name(&self, mut x: Node, mut y: Node) -> bool {
        while self.token(x) == GETPROP && self.token(y) == GETPROP && self.string(x) == self.string(y) {
            (x, y) = (self.first(x), self.first(y));
        }
        self.token(x) == NAME && self.is_name_of(y, self.string(x))
    }
    pub fn is_qualified_name(&self, mut n: Node) -> bool {
        while self.token(n) == GETPROP {
            n = self.first(n);
        }
        matches!(self.token(n), THIS | SUPER) || self.is_unscoped_name(n)
    }
    pub fn is_unscoped_name(&self, mut n: Node) -> bool {
        while self.token(n) == GETPROP {
            n = self.first(n);
        }
        self.token(n) == NAME && self.string(n) != Str(0)
    }
    /// getQualifiedName: the empty string if it has none.
    pub fn qualified_name(&mut self, n: Node) -> Str {
        match self.token(n) {
            NAME => self.string(n),
            THIS => Names::THIS,
            SUPER => Names::SUPER,
            GETPROP => {
                let owner = self.qualified_name(self.first(n));
                if owner == Str(0) { owner } else { self.names.join(owner, self.string(n)) }
            }
            _ => Str(0),
        }
    }
    /// newQName: the nodes of a.b.c.
    pub fn make_qualified_name(&mut self, name: Str) -> Node {
        match self.names.parts(name) {
            None if name == Names::THIS => self.make(THIS),
            None if name == Names::SUPER => self.make(SUPER),
            None => self.make_string(NAME, name),
            Some(p) => {
                let owner = self.make_qualified_name(p.owner);
                let n = self.make_string(GETPROP, p.last);
                self.add_back(n, owner);
                n
            }
        }
    }
    pub fn is_function_expression(&self, n: Node) -> bool {
        self.token(n) == FUNCTION && !self.is_declaration(n) && !self.is_method(n)
    }
    /// isMethodDeclaration.
    pub fn is_method(&self, n: Node) -> bool {
        let p = self.parent(n);
        self.token(n) == FUNCTION
            && match self.token(p) {
                GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF => true,
                COMPUTED_PROP => {
                    let kinds =
                        flag::COMPUTED_PROP_METHOD | flag::COMPUTED_PROP_GETTER | flag::COMPUTED_PROP_SETTER;
                    self.last(p) == n && self.flags(p) & kinds != 0
                }
                _ => false,
            }
    }
    pub fn is_class_expression(&self, n: Node) -> bool {
        self.token(n) == CLASS && !self.is_declaration(n)
    }
    pub fn is_statement(&self, n: Node) -> bool {
        !matches!(self.token(n), MODULE_BODY | SCRIPT | ROOT)
            && matches!(
                self.token(self.parent(n)),
                SCRIPT | MODULE_BODY | BLOCK | LABEL | NAMESPACE_ELEMENTS | INTERFACE_MEMBERS
            )
    }
    pub fn enclosing_statement(&self, mut n: Node) -> Node {
        while !n.is_null() && !self.is_statement(n) {
            n = self.parent(n);
        }
        n
    }
    pub fn is_control_structure(&self, n: Node) -> bool {
        matches!(
            self.token(n),
            FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | DO | WHILE | WITH | IF | LABEL | TRY | CATCH | SWITCH
                | CASE | DEFAULT_CASE
        )
    }
    pub fn is_assignment(&self, n: Node) -> bool {
        is_assignment(self.token(n))
    }
    pub fn is_expr_assign(&self, n: Node) -> bool {
        self.token(n) == EXPR_RESULT && self.token(self.first(n)) == ASSIGN
    }
    pub fn is_expr_call(&self, n: Node) -> bool {
        self.token(n) == EXPR_RESULT && self.token(self.first(n)) == CALL
    }
    pub fn is_normal_get(&self, n: Node) -> bool {
        matches!(self.token(n), GETPROP | GETELEM)
    }
    pub fn is_destructuring(&self, n: Node) -> bool {
        matches!(self.token(n), ARRAY_PATTERN | OBJECT_PATTERN)
    }
    pub fn may_be_object_key(&self, n: Node) -> bool {
        matches!(self.token(n), STRING_KEY | GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF)
    }
    pub fn is_object_key(&self, n: Node) -> bool {
        self.token(self.parent(n)) == OBJECTLIT && self.may_be_object_key(n)
    }
    /// isEs6ConstructorMemberFunctionDef; the name is "constructor".
    pub fn is_constructor_member(&self, n: Node, constructor: Str) -> bool {
        self.token(n) == MEMBER_FUNCTION_DEF
            && self.string(n) == constructor
            && self.token(self.parent(n)) == CLASS_MEMBERS
            && !self.has(n, flag::STATIC_MEMBER)
    }
    pub fn is_invocation_target(&self, n: Node) -> bool {
        let p = self.parent(n);
        matches!(self.token(p), CALL | NEW | TAGGED_TEMPLATELIT) && self.first(p) == n
    }

    /// isExpressionResultUsed.
    pub fn is_result_used(&self, n: Node) -> bool {
        let p = self.parent(n);
        match self.token(p) {
            BLOCK | EXPR_RESULT => false,
            CAST => self.is_result_used(p),
            HOOK | AND | OR | COALESCE => self.first(p) == n || self.is_result_used(p),
            COMMA => {
                let (first, last, g) = (self.first(p), self.last(p), self.parent(p));
                if matches!(self.token(g), CALL | TAGGED_TEMPLATELIT)
                    && self.first(g) == p
                    && first == n
                    && self.next(first) == last
                    && (matches!(self.token(last), GETPROP | GETELEM | OPTCHAIN_GETPROP | OPTCHAIN_GETELEM)
                        || (self.token(last) == NAME && self.names.get(self.string(last)) == b"eval"))
                {
                    return true;
                }
                first != n && self.is_result_used(p)
            }
            FOR => self.second(p) == n,
            _ => true,
        }
    }

    // --- where a value goes

    pub fn is_lhs_by_destructuring(&self, n: Node) -> bool {
        matches!(self.token(n), NAME | GETPROP | GETELEM) && self.is_pattern_part(n)
    }
    fn is_pattern_part(&self, n: Node) -> bool {
        let p = self.parent(n);
        match self.token(p) {
            ARRAY_PATTERN | ITER_REST | OBJECT_REST => true,
            COMPUTED_PROP => self.first(p) != n && self.token(self.parent(p)) == OBJECT_PATTERN,
            STRING_KEY => self.token(self.parent(p)) == OBJECT_PATTERN,
            DEFAULT_VALUE => self.first(p) == n && self.is_pattern_part(p),
            _ => false,
        }
    }
    pub fn is_lvalue(&self, n: Node) -> bool {
        if !matches!(self.token(n), NAME | GETPROP | GETELEM) {
            return false;
        }
        let p = self.parent(n);
        match self.token(p) {
            IMPORT_SPEC => self.last(p) == n,
            VAR | LET | CONST | ITER_REST | OBJECT_REST | PARAM_LIST | IMPORT | INC | DEC | CATCH => true,
            CLASS | FUNCTION | DEFAULT_VALUE | FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF => self.first(p) == n,
            ARRAY_PATTERN | STRING_KEY | COMPUTED_PROP => self.is_lhs_by_destructuring(n),
            t => is_assignment(t) && self.first(p) == n,
        }
    }
    /// The declaration or the assignment that a name in a pattern belongs to (getDeclaringParent).
    pub fn declaring_parent(&self, mut n: Node) -> Node {
        loop {
            let mut p = self.parent(n);
            if matches!(self.token(p), DEFAULT_VALUE | ITER_REST | OBJECT_REST) {
                p = self.parent(p);
            }
            n = match self.token(p) {
                ARRAY_PATTERN | OBJECT_PATTERN => p,
                COMPUTED_PROP | STRING_KEY if self.token(self.parent(p)) == OBJECT_PATTERN => self.parent(p),
                _ => {
                    let p = self.parent(n);
                    return match self.token(p) {
                        DEFAULT_VALUE | ITER_REST | OBJECT_REST | DESTRUCTURING_LHS => self.parent(p),
                        IMPORT_SPEC => self.grandparent(p),
                        _ => p,
                    };
                }
            };
        }
    }
    /// Every name in a pattern, a list or a declaration (visitLhsNodesInNode).
    pub fn lhs_names(&self, n: Node, out: &mut Vec<Node>) {
        match self.token(n) {
            NAME | IMPORT_STAR | GETPROP | GETELEM => out.push(n),
            DESTRUCTURING_LHS | DEFAULT_VALUE | CATCH | ITER_REST | OBJECT_REST | CAST => {
                self.lhs_names(self.first(n), out)
            }
            IMPORT_SPEC | COMPUTED_PROP | STRING_KEY => self.lhs_names(self.last(n), out),
            IMPORT => {
                self.lhs_names(self.first(n), out);
                self.lhs_names(self.second(n), out);
            }
            FOR_IN | FOR_OF | FOR_AWAIT_OF => self.lhs_names(self.first(n), out),
            t if is_assignment(t) => self.lhs_names(self.first(n), out),
            EMPTY => {}
            _ => {
                let mut c = self.first(n);
                while !c.is_null() {
                    self.lhs_names(c, out);
                    c = self.next(c);
                }
            }
        }
    }

    pub fn target(&self, n: Node) -> Target {
        let (mut key, mut rest) = (Node::NULL, false);
        let value = match self.token(n) {
            STRING_KEY => {
                key = n;
                self.first(n)
            }
            COMPUTED_PROP => {
                key = n;
                self.second(n)
            }
            ITER_REST | OBJECT_REST => {
                rest = true;
                self.first(n)
            }
            _ => n,
        };
        let (node, default) = if self.token(value) == DEFAULT_VALUE && !rest {
            (self.first(value), self.second(value))
        } else {
            (value, Node::NULL)
        };
        Target { pattern: self.parent(n), node, default, key, rest }
    }

    /// getBestLValue: what the value n is assigned to, or null.
    pub fn best_lvalue(&self, mut n: Node) -> Node {
        loop {
            let p = self.parent(n);
            match self.token(n) {
                FUNCTION | CLASS if self.is_declaration(n) => return self.first(n),
                CLASS_MEMBERS => {}
                _ => match self.token(p) {
                    NAME => return p,
                    ASSIGN => return self.first(p),
                    COMPUTED_PROP | STRING_KEY | GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF => return p,
                    HOOK | COMMA if self.first(p) != n => {}
                    OR | AND | CAST => {}
                    _ => return Node::NULL,
                },
            }
            n = p;
        }
    }
    pub fn best_lvalue_owner(&self, n: Node) -> Node {
        if n.is_null() || self.parent(n).is_null() {
            Node::NULL
        } else if self.may_be_object_key(n) || self.token(n) == COMPUTED_PROP {
            self.best_lvalue(self.parent(n))
        } else if self.is_normal_get(n) {
            self.first(n)
        } else {
            Node::NULL
        }
    }
    pub fn best_lvalue_root(&self, mut n: Node) -> Node {
        while !n.is_null() {
            n = match self.token(n) {
                STRING_KEY => self.best_lvalue(self.parent(n)),
                GETPROP | GETELEM => self.first(n),
                THIS | SUPER | NAME => return n,
                _ => return Node::NULL,
            };
        }
        n
    }
    /// getBestLValueName: the empty string if it has none.
    pub fn best_lvalue_name(&mut self, n: Node) -> Str {
        if n.is_null() || self.parent(n).is_null() {
            return Str(0);
        }
        let p = self.parent(n);
        if self.token(p) == CLASS_MEMBERS && self.token(n) != COMPUTED_PROP {
            let mut class = self.name_of(self.parent(p));
            if class == Str(0) {
                return class;
            }
            if !self.has(n, flag::STATIC_MEMBER) {
                class = self.names.join(class, Names::PROTOTYPE);
            }
            return self.names.join(class, self.string(n));
        }
        if self.may_be_object_key(n) {
            let owner = self.best_lvalue(p);
            if owner.is_null() {
                return Str(0);
            }
            let owner = self.best_lvalue_name(owner);
            if owner == Str(0) || !is_js_identifier(self.names.get(self.string(n))) {
                return Str(0);
            }
            return self.names.join(owner, self.string(n));
        }
        self.qualified_name(n)
    }
    /// NodeUtil.getName of a function or a class.
    pub fn name_of(&mut self, n: Node) -> Str {
        let p = self.parent(n);
        let name = match self.token(p) {
            NAME => p,
            ASSIGN => self.first(p),
            _ => self.first(n),
        };
        self.qualified_name(name)
    }

    /// The node with the comment that is meant for n (getBestJSDocInfoNode), or null.
    pub fn best_doc_node(&self, mut n: Node) -> Node {
        loop {
            if self.token(n) == EXPR_RESULT {
                n = self.first(n);
                continue;
            }
            if self.doc(n).is_some() {
                return n;
            }
            let p = self.parent(n);
            if p.is_null() {
                return p;
            }
            match self.token(p) {
                NAME | EXPORT | VAR | LET | CONST | DECLARE | ASSIGN | OR | AND => {}
                STRING_KEY | GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF | COMPUTED_PROP => return p,
                FUNCTION | CLASS if self.first(p) == n => {}
                HOOK | COMMA if self.first(p) != n => {}
                _ => return n,
            }
            n = p;
        }
    }
    pub fn best_doc(&self, n: Node) -> Option<Doc> {
        let n = self.best_doc_node(n);
        if n.is_null() { None } else { self.doc(n) }
    }

    pub fn known_value(&self, n: Node) -> Value {
        let both = |a: Node, b: Node| {
            let (a, b) = (self.known_value(a), self.known_value(b));
            if a == b { a } else { Value::Undetermined }
        };
        let big = |n: Node| self.known_value(n) == Value::BigInt;
        let number = |b| if b { Value::BigInt } else { Value::Number };
        match self.token(n) {
            CAST => self.known_value(self.first(n)),
            ASSIGN | COMMA => self.known_value(self.last(n)),
            AND | OR | COALESCE | ASSIGN_OR | ASSIGN_AND | ASSIGN_COALESCE => {
                both(self.first(n), self.last(n))
            }
            HOOK => both(self.second(n), self.last(n)),
            ADD => {
                let last = self.known_value(self.last(n));
                if last == Value::String {
                    return last;
                }
                let first = self.known_value(self.first(n));
                if first == Value::String {
                    return first;
                }
                let open = |v| matches!(v, Value::Object | Value::Undetermined);
                if open(first) || open(last) {
                    return Value::Undetermined;
                }
                number(first == Value::BigInt || last == Value::BigInt)
            }
            ASSIGN_ADD if self.known_value(self.last(n)) == Value::String => Value::String,
            NAME => match self.names.get(self.string(n)) {
                b"undefined" => Value::Void,
                b"NaN" | b"Infinity" => Value::Number,
                _ => Value::Undetermined,
            },
            ASSIGN_BITOR | ASSIGN_BITXOR | ASSIGN_BITAND | ASSIGN_LSH | ASSIGN_RSH | ASSIGN_URSH
            | ASSIGN_SUB | ASSIGN_MUL | ASSIGN_EXPONENT | ASSIGN_DIV | ASSIGN_MOD => number(big(self.last(n))),
            BIGINT => Value::BigInt,
            BITOR | BITXOR | BITAND | LSH | RSH | SUB | MUL | MOD | DIV | EXPONENT => {
                number(big(self.first(n)) || big(self.last(n)))
            }
            BITNOT | NEG => number(big(self.first(n))),
            INC | DEC | URSH | POS | NUMBER => Value::Number,
            TRUE | FALSE | EQ | NE | SHEQ | SHNE | LT | GT | LE | GE | IN | INSTANCEOF | NOT | DELPROP => {
                Value::Boolean
            }
            TYPEOF | STRINGLIT | TEMPLATELIT => Value::String,
            NULL => Value::Null,
            VOID => Value::Void,
            FUNCTION | NEW | ARRAYLIT | OBJECTLIT | REGEXP => Value::Object,
            _ => Value::Undetermined,
        }
    }

    /// Whether n is in the scope of `@suppress {name}` for one of the names.
    pub fn is_suppressed(&self, mut n: Node, names: &[Str]) -> bool {
        while !n.is_null() {
            let t = self.token(n);
            let p = self.parent(n);
            let d = match t {
                SCRIPT => self.doc(n),
                FUNCTION | CLASS | VAR | LET | CONST | STRING_KEY | GETTER_DEF | SETTER_DEF
                | MEMBER_FUNCTION_DEF | COMPUTED_PROP | MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF => self.best_doc(n),
                _ if self.token(p) == EXPR_RESULT => self.best_doc(n),
                _ => None,
            };
            if d.is_some_and(|d| self.docs.suppressions(d).any(|s| names.contains(&s))) {
                return true;
            }
            n = p;
        }
        false
    }
}

pub fn is_assignment(t: Token) -> bool {
    matches!(
        t,
        ASSIGN | ASSIGN_BITOR | ASSIGN_BITXOR | ASSIGN_BITAND | ASSIGN_LSH | ASSIGN_RSH | ASSIGN_URSH
            | ASSIGN_ADD | ASSIGN_SUB | ASSIGN_MUL | ASSIGN_EXPONENT | ASSIGN_DIV | ASSIGN_MOD | ASSIGN_OR
            | ASSIGN_AND | ASSIGN_COALESCE
    )
}

/// TokenStream.isJSIdentifier.
pub fn is_js_identifier(s: &[u8]) -> bool {
    if s.is_ascii() {
        let word = |&c: &u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'$';
        return !s.is_empty() && !s[0].is_ascii_digit() && s.iter().all(word);
    }
    let Ok(s) = str::from_utf8(s) else { return false };
    let start = |c: char| c == '$' || c == '_' || c.is_alphabetic();
    s.starts_with(start) && s.chars().all(|c| start(c) || c.is_numeric())
}

