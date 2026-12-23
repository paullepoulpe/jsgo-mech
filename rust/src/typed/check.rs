//! TypeCheck and InferJSDocInfo: what the program does against the types it has.
//!
//! One walk, in the order of NodeTraversal. A scope is only looked up when something asks for a
//! name. What InferJSDocInfo's own walks look for is noted down on the way: nodes with a comment
//! that says something of a type or a property.
use super::*;
use crate::jsdoc::Doc;
use crate::token::Token;
use crate::types::registry::Defined;
use crate::types::{Class, Context, Key, List, Tri};

macro_rules! names {
    ($($field:ident $text:literal)*) => {
        pub(super) struct CheckNames { $(pub $field: Str,)* typeofs: [Str; 9] }
        impl CheckNames {
            pub fn new(a: &mut Ast) -> CheckNames {
                CheckNames {
                    $($field: a.names.add($text.as_bytes()),)*
                    typeofs: [
                        "number", "string", "boolean", "undefined", "function", "object", "symbol",
                        "unknown", "bigint",
                    ]
                    .map(|s| a.names.add(s.as_bytes())),
                }
            }
        }
    };
}
names! {
    prototype "prototype" constructor "constructor" proto "__proto__" to_string "toString" goog "goog"
    is_array_like "isArrayLike" is_object "isObject" is_array "isArray" array "Array" super_class "superClass_"
    inherits "inherits" jscomp "$jscomp" jscomp_inherits "$jscomp$inherits" next "next" value "value"
    undefined "undefined"
}

/// Where the walk is.
#[derive(Clone, Copy, Default)]
struct At {
    /// The root of the scope, and the scope if something asked for it.
    root: Node,
    scope: Scope,
    function: Node,
}

/// What the walk keeps, and what comes of it.
#[derive(Default)]
pub struct Checked {
    at: At,
    in_externs: bool,
    pub(super) bitwisable: Type,
    /// SubtypingMode.IGNORE_NULL_UNDEFINED, for code from J2CL.
    pub(super) ignore_null: bool,
    /// Also the warnings that are off if no option asks for them.
    pub all_warnings: bool,
    /// Nodes whose comment is to be attached to a type or a property.
    documented: Vec<Node>,
    /// Types that are known to be well formed, a bit each; and those without a bad key.
    pub(super) well_formed: Vec<u64>,
    good_keys: Vec<u64>,
    /// TypeMismatch: where, found, required.
    pub mismatches: Vec<(Node, Type, Type)>,
    /// getJSTypeBeforeCast.
    pub before_cast: Vec<(Node, Type)>,
    /// Expressions with a type, without one, and with an unknown one.
    pub typed: u32,
    pub untyped: u32,
    pub unknown: u32,
}

pub(super) fn bit_of(bits: &[u64], t: Type) -> bool {
    bits.get(t.0 as usize / 64).is_some_and(|w| w >> (t.0 % 64) & 1 != 0)
}
pub(super) fn put_bit(bits: &mut Vec<u64>, t: Type) {
    let i = t.0 as usize / 64;
    if bits.len() <= i {
        bits.resize(i + 1, 0);
    }
    bits[i] |= 1 << (t.0 % 64);
}

fn operator(t: Token) -> &'static str {
    match t {
        BITOR => "|",
        BITXOR => "^",
        BITAND => "&",
        LSH => "<<",
        RSH => ">>",
        URSH => ">>>",
        ADD | POS => "+",
        SUB | NEG => "-",
        MUL => "*",
        DIV => "/",
        MOD => "%",
        EXPONENT => "**",
        BITNOT => "~",
        ASSIGN_BITOR => "|=",
        ASSIGN_BITXOR => "^=",
        ASSIGN_BITAND => "&=",
        ASSIGN_LSH => "<<=",
        ASSIGN_RSH => ">>=",
        ASSIGN_URSH => ">>>=",
        ASSIGN_ADD => "+=",
        ASSIGN_SUB => "-=",
        ASSIGN_MUL => "*=",
        ASSIGN_EXPONENT => "**=",
        ASSIGN_DIV => "/=",
        ASSIGN_MOD => "%=",
        _ => unreachable!("not a binary operator"),
    }
}

impl Typed {
    /// TypeCheck.process.
    pub fn check(&mut self) {
        let root = self.t.scope_root(self.global);
        let externs = self.t.ast.first(root);
        let js = self.t.ast.next(externs);
        let bits = [Native::String, Native::Number, Native::Boolean, Native::Null, Native::Void];
        self.checked.bitwisable = self.t.join_all(&bits.map(|n| self.t.native(n)));
        for (n, in_externs) in [(externs, true), (js, false)] {
            self.checked.in_externs = in_externs;
            self.checked.at = At { root, scope: self.global, function: Node::NULL };
            self.check_node(n);
            for n in std::mem::take(&mut self.checked.documented) {
                self.attach_doc(n);
            }
        }
    }

    // --- the walk

    fn check_node(&mut self, n: Node) {
        match self.t.ast.token(n) {
            FUNCTION => self.check_function(n),
            CLASS => self.check_class(n),
            CLASS_MEMBERS => self.check_members(n),
            SCRIPT => {
                let a = &self.t.ast;
                if a.doc(n).is_some_and(|d| a.docs.has(d, bit::TYPE_SUMMARY)) {
                    return;
                }
                self.checked.ignore_null = a.file_of(a.place(n)[0]).name.ends_with(".java.js");
                self.check_children(n);
            }
            MODULE_BODY => {
                let at = self.enter(n);
                self.check_children(n);
                self.visit_node(n);
                self.checked.at = at;
                return;
            }
            BLOCK | FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | SWITCH_BODY if self.t.ast.creates_block_scope(n) => {
                let at = self.enter(n);
                self.check_children(n);
                self.checked.at = at;
            }
            _ => self.check_children(n),
        }
        self.visit_node(n);
    }
    fn check_children(&mut self, n: Node) {
        let mut c = self.t.ast.first(n);
        while !c.is_null() {
            self.check_node(c);
            c = self.t.ast.next(c);
        }
    }
    fn enter(&mut self, root: Node) -> At {
        let function = self.checked.at.function;
        std::mem::replace(&mut self.checked.at, At { root, scope: Scope::NULL, function })
    }
    fn scope_here(&mut self) -> Scope {
        if self.checked.at.scope.is_null() {
            self.checked.at.scope = self.scopes[&self.checked.at.root];
        }
        self.checked.at.scope
    }
    pub(super) fn is_global_here(&self) -> bool {
        self.checked.at.scope == self.global
    }

    fn check_function(&mut self, n: Node) {
        let name = self.t.ast.first(n);
        let s = self.t.ast.string(name);
        if s != Str(0) {
            let here = self.scope_here();
            let v = self.t.find(here, s);
            let v = (v != 0).then(|| *self.t.var(v));
            let masks = v.is_some_and(|v| {
                !matches!(self.t.class(v.ty), Class::Function | Class::No | Class::NoObject)
                    && (v.scope == here || self.t.container_scope(v.scope) == self.t.container_scope(here))
                    && !self.t.ast.is_suppressed(v.node, &self.names.suppress)
            });
            if masks {
                let text = format!("function {} masks variable (IE bug)", self.t.ast.names.text(s));
                self.t.warn("JSC_FUNCTION_MASKS_VARIABLE", n, text);
            }
        }
        let declaration = self.t.ast.is_declaration(n);
        if declaration {
            self.check_node(name);
        }
        let at = self.enter(n);
        self.checked.at.function = n;
        if !declaration {
            self.check_node(name);
        }
        let params = self.t.ast.next(name);
        self.check_node(params);
        self.check_node(self.t.ast.next(params));
        self.checked.at = at;
    }
    fn check_class(&mut self, n: Node) {
        let a = &self.t.ast;
        let name = a.first(n);
        let extends = a.next(name);
        let members = a.next(extends);
        let declaration = a.is_declaration(n);
        self.check_node(extends);
        if declaration {
            self.check_node(name);
        }
        let at = self.enter(n);
        if !declaration {
            self.check_node(name);
        }
        self.check_node(members);
        self.checked.at = at;
    }
    fn check_members(&mut self, n: Node) {
        let mut c = self.t.ast.first(n);
        while !c.is_null() {
            if matches!(self.t.ast.token(c), COMPUTED_PROP | COMPUTED_FIELD_DEF) {
                self.check_node(self.t.ast.first(c));
            }
            c = self.t.ast.next(c);
        }
        let mut c = self.t.ast.first(n);
        while !c.is_null() {
            let (first, last) = (self.t.ast.first(c), self.t.ast.last(c));
            match self.t.ast.token(c) {
                COMPUTED_PROP => {
                    self.check_node(last);
                    self.visit_node(c);
                }
                t @ (COMPUTED_FIELD_DEF | MEMBER_FIELD_DEF) => {
                    let at = self.enter(c);
                    if !last.is_null() && (t == MEMBER_FIELD_DEF || first != last) {
                        self.check_node(last);
                    }
                    self.visit_node(c);
                    self.checked.at = at;
                }
                _ => self.check_node(c),
            }
            c = self.t.ast.next(c);
        }
    }

    // --- what every node gets

    pub(super) fn ensure(&mut self, n: Node, ty: Type) {
        if self.t.node_type(n).is_null() {
            self.t.set_node_type(n, ty);
        }
    }
    fn ensure_native(&mut self, n: Node, ty: Native) {
        self.ensure(n, self.t.native(ty));
    }
    fn ensure_any(&mut self, n: Node) {
        self.ensure_native(n, Native::Unknown);
    }

    fn visit_node(&mut self, n: Node) {
        self.expect_well_formed(n);
        let a = &self.t.ast;
        let (p, first, token) = (a.parent(n), a.first(n), a.token(n));
        let mut typeable = true;
        match token {
            CAST => self.cast(n, first),
            NAME => typeable = self.check_name(n, p),
            COMMA => self.ensure(n, self.type_of(a.last(n))),
            THIS => {
                if self.t.node_type(n).is_null() {
                    let s = self.scope_here();
                    let ty = self.t.scope_this(s);
                    self.ensure(n, ty);
                }
            }
            NULL => self.ensure_native(n, Native::Null),
            NUMBER => self.ensure_native(n, Native::Number),
            BIGINT => self.ensure_native(n, Native::BigInt),
            GETTER_DEF | SETTER_DEF => {}
            ARRAYLIT => self.ensure_native(n, Native::Array),
            REGEXP => self.ensure_native(n, Native::RegExp),
            GETPROP => {
                self.check_get_prop(n, first);
                let a = &self.t.ast;
                typeable = !(a.token(p) == ASSIGN && a.first(p) == n);
            }
            OPTCHAIN_GETPROP => {
                let of = self.type_of(first);
                if self.t.is_dict(of) {
                    self.t.warn("JSC_ILLEGAL_PROPERTY_ACCESS", first, "Cannot do '?.' access on a dict".into());
                } else if !self.t.is_unknown(of) {
                    self.check_get_prop_access(n, first, of);
                }
                self.ensure_any(n);
            }
            OPTCHAIN_GETELEM => {
                let of = self.type_of(first);
                if self.t.is_null_type(of) || self.t.is_void(of) {
                    self.ensure_native(n, Native::Void);
                } else {
                    self.check_get_elem(n, first);
                }
            }
            GETELEM => {
                self.check_get_elem(n, first);
                typeable = false;
            }
            VAR | LET | CONST => {
                self.check_vars(n);
                typeable = false;
            }
            NEW => self.check_new(n, first),
            OPTCHAIN_CALL => self.check_call(n, first),
            CALL => {
                typeable = a.token(p) != EXPR_RESULT;
                self.check_call(n, first);
            }
            RETURN => {
                self.check_return(n, first);
                typeable = false;
            }
            YIELD => self.check_yield(n, first),
            DEC | INC => {
                self.check_creation(first);
                let (ty, of) = (self.type_of(n), self.type_of(first));
                if self.t.is_number(ty) {
                    self.expect_number(first, of, "increment/decrement");
                    self.ensure_native(n, Native::Number);
                } else {
                    self.expect_bigint_or_number(first, of, "increment/decrement");
                }
            }
            VOID => self.ensure_native(n, Native::Void),
            STRINGLIT | TYPEOF | TEMPLATELIT | TEMPLATELIT_STRING => self.ensure_native(n, Native::String),
            TAGGED_TEMPLATELIT => {
                self.check_tag(n, first);
                self.ensure_any(n);
            }
            BITNOT => {
                let (ty, of) = (self.type_of(n), self.type_of(first));
                if self.t.is_number(ty) {
                    if !self.t.matches(of, Context::Number) {
                        self.bad_bits(n, "~", of);
                    } else {
                        self.expect_number_strict(n, of, "bitwise NOT");
                    }
                    self.ensure_native(n, Native::Number);
                } else {
                    self.expect_bigint_or_number(n, of, "bitwise NOT");
                }
            }
            POS => {
                if self.t.is_no_type(self.type_of(n)) {
                    let text = format!("unary operator + cannot be applied to {}", self.t.text(self.type_of(first)));
                    self.t.warn("JSC_BAD_TYPE_FOR_UNARY_OPERATION", n, text);
                } else {
                    self.ensure_native(n, Native::Number);
                }
            }
            NEG => {
                let (ty, of) = (self.type_of(n), self.type_of(first));
                if self.t.is_number(ty) {
                    self.expect_number(n, of, "sign operator");
                    self.ensure_native(n, Native::Number);
                } else {
                    self.expect_bigint_or_number(n, of, "unary minus operator");
                }
            }
            EQ | NE | SHEQ | SHNE => self.check_equality(n, token, first),
            LT | LE | GT | GE => self.check_comparison(n, first),
            IN => {
                let right = a.next(first);
                let (l, r) = (self.type_of(first), self.type_of(right));
                self.expect_string_or_symbol(first, l, "left side of 'in'");
                self.expect_object(n, r, "'in' requires an object");
                self.check_in_struct(right, r);
                self.ensure_native(n, Native::Boolean);
            }
            INSTANCEOF => {
                let right = a.next(first);
                let (l, r) = (self.type_of(first), self.type_of(right));
                let r = self.t.restrict_not_null_or_undefined(r);
                self.expect_any_object(first, l, "deterministic instanceof yields false");
                self.expect_actual_object(right, r, "instanceof requires an object");
                self.ensure_native(n, Native::Boolean);
            }
            ASSIGN | ASSIGN_OR | ASSIGN_AND | ASSIGN_COALESCE => {
                let ty = self.type_of(a.next(first));
                self.check_target(n, first, ty, a.doc(n), "assignment");
                self.ensure(n, ty);
                typeable = false;
            }
            ASSIGN_LSH | ASSIGN_RSH | ASSIGN_URSH | ASSIGN_DIV | ASSIGN_MOD | ASSIGN_BITOR | ASSIGN_BITXOR
            | ASSIGN_BITAND | ASSIGN_SUB | ASSIGN_ADD | ASSIGN_MUL | ASSIGN_EXPONENT => {
                self.check_creation(first);
                self.check_operator(n, token, first);
            }
            LSH | RSH | URSH | DIV | MOD | BITOR | BITXOR | BITAND | SUB | ADD | MUL | EXPONENT => {
                self.check_operator(n, token, first);
            }
            TRUE | FALSE | NOT | DELPROP => self.ensure_native(n, Native::Boolean),
            CASE => {
                let mut on = a.first(a.parent(p));
                if on == p {
                    on = Node::NULL;
                }
                let (of, ty) = (self.type_of(on), self.type_of(first));
                if !self.t.can_test_shallow_equality(of, ty) {
                    self.mismatch(first, "case expression doesn't match switch", ty, of);
                }
                typeable = false;
            }
            WITH => {
                self.expect_object(first, self.type_of(first), "with requires an object");
                typeable = false;
            }
            FUNCTION => self.check_function_type(n),
            CLASS => self.check_class_type(n),
            MODULE_BODY => self.check_module(n),
            DYNAMIC_IMPORT => {
                self.ensure_native(n, Native::Promise);
                let ty = self.t.node_type(first);
                if ty.is_null() {
                    self.ensure_native(first, Native::String);
                } else {
                    self.expect_not_null(first, ty, "dynamic import specifier", Native::String);
                }
            }
            ARRAY_PATTERN => {
                self.ensure_any(n);
                self.expect_iterable(n, self.type_of(n), "array pattern destructuring requires an Iterable");
            }
            OBJECT_PATTERN => self.check_object_pattern(n),
            DEFAULT_VALUE => {
                let value = a.next(first);
                let ty = self.type_of(value);
                self.check_target(n, first, ty, None, "default value has wrong type");
                match self.t.ast.token(first) {
                    ARRAY_PATTERN => {
                        self.expect_iterable(value, ty, "array pattern destructuring requires an Iterable");
                    }
                    OBJECT_PATTERN => {
                        self.expect_object(value, ty, "cannot destructure a 'null' or 'undefined' default value");
                    }
                    _ => {}
                }
                typeable = false;
            }
            CLASS_MEMBERS => {
                let class = self.t.function(self.t.node_type(p));
                let of = self.t.instance_type(class);
                let mut c = first;
                while !c.is_null() {
                    self.check_key(c, p, of);
                    if matches!(self.t.ast.token(c), GETTER_DEF | SETTER_DEF) {
                        self.check_accessor(c, class);
                    }
                    c = self.t.ast.next(c);
                }
                typeable = false;
            }
            FOR_IN => {
                let of = a.next(first);
                self.check_in_struct(of, self.type_of(of));
                typeable = false;
            }
            FOR_OF | FOR_AWAIT_OF => {
                self.ensure_any(a.next(first));
                typeable = false;
            }
            SUPER | NEW_TARGET | IMPORT_META | AWAIT | AND | HOOK | OR | COALESCE => self.ensure_any(n),
            OBJECTLIT => {
                let above = self.t.node_type(p);
                if !above.is_null() && self.t.class(above) == Class::Enum {
                    self.ensure(n, above);
                } else {
                    self.ensure_any(n);
                }
                let of = self.type_of(n);
                let mut c = first;
                while !c.is_null() {
                    self.check_key(c, n, of);
                    c = self.t.ast.next(c);
                }
            }
            ITER_SPREAD | OBJECT_SPREAD => {
                self.ensure_any(first);
                if token == ITER_SPREAD {
                    self.expect_iterable(first, self.type_of(first), "Spread operator only applies to Iterable types");
                }
                typeable = false;
            }
            _ => typeable = false,
        }
        let a = &self.t.ast;
        if a.token(p) == FUNCTION && token != BLOCK && a.last(p) == n {
            self.check_implicit_return(n);
        }
        if matches!(self.t.ast.token(p), FOR_OF | FOR_AWAIT_OF) && self.t.ast.first(p) == n {
            self.check_for_of(p, n);
        }
        if typeable && !self.checked.in_externs {
            let ty = self.t.node_type(n);
            if ty.is_null() {
                self.checked.untyped += 1;
            } else if self.t.is_unknown(ty) {
                self.checked.unknown += 1;
            } else {
                self.checked.typed += 1;
            }
        }
        if let Some(d) = self.t.ast.doc(n) {
            self.check_doc_types(n, d);
        }
        self.note_doc(n, p, token);
    }

    fn cast(&mut self, n: Node, of: Node) {
        let is_literal = self.t.ast.token(of) == OBJECTLIT;
        let (from, to) = (self.type_of(of), self.type_of(n));
        if !is_literal {
            self.expect_can_cast(n, to, from);
        }
        self.ensure(n, to);
        self.checked.before_cast.push((of, from));
        let r = self.t.restrict_not_null_or_undefined(to);
        if self.t.is_subtype(r, from) || is_literal {
            self.t.set_node_type(of, to);
        }
    }
    fn check_name(&mut self, n: Node, p: Node) -> bool {
        let a = &self.t.ast;
        let is_first = a.first(p) == n;
        let of_function = a.token(p) == FUNCTION && is_first;
        if of_function && a.string(n) == Str(0) {
            return false;
        }
        let reports = !(of_function
            || matches!(a.token(p), CATCH | PARAM_LIST | VAR | LET | CONST)
            || (is_first && matches!(a.token(p), FOR_IN | FOR_OF | FOR_AWAIT_OF)));
        if self.t.node_type(n).is_null() {
            let s = self.scope_here();
            let v = self.t.find(s, self.t.ast.string(n));
            let ty = if v == 0 { self.t.native(Native::Unknown) } else { self.t.var(v).ty };
            self.t.set_node_type(n, ty);
        }
        reports
    }

    // --- operators

    fn bad_bits(&mut self, n: Node, op: &str, ty: Type) {
        let text = format!("operator {op} cannot be applied to {}", self.t.text(ty));
        self.t.warn("JSC_BAD_TYPE_FOR_BIT_OPERATION", n, text);
    }
    fn check_equality(&mut self, n: Node, token: Token, left: Node) {
        let right = self.t.ast.next(left);
        for (of, value) in [(left, right), (right, left)] {
            if self.t.ast.token(of) == TYPEOF {
                let s = self.t.ast.string(value);
                if self.t.ast.token(value) == STRINGLIT && !self.check_names.typeofs.contains(&s) {
                    let text = format!("unknown type: {}", self.t.ast.names.text(s));
                    self.t.warn("JSC_UNKNOWN_TYPEOF_VALUE", value, text);
                }
                break;
            }
        }
        let (l, r) = (self.type_of(left), self.type_of(right));
        let (a, b) = (self.t.restrict_not_null_or_undefined(l), self.t.restrict_not_null_or_undefined(r));
        let result = match token {
            EQ | NE => match self.t.test_equality(a, b) {
                Tri::Unknown => None,
                x => Some((x == Tri::True) == (token == EQ)),
            },
            _ => (!self.t.can_test_shallow_equality(a, b)).then_some(token == SHNE),
        };
        if let Some(x) = result {
            let text =
                format!("condition always evaluates to {x}\nleft : {}\nright: {}", self.t.text(l), self.t.text(r));
            self.t.warn("JSC_DETERMINISTIC_TEST", n, text);
        }
        self.ensure_native(n, Native::Boolean);
    }
    fn check_comparison(&mut self, n: Node, left: Node) {
        let right = self.t.ast.next(left);
        let (l, r) = (self.type_of(left), self.type_of(right));
        if self.t.is_unknown(r) {
            self.expect_comparable(left, l, "left side of comparison");
        } else if self.t.is_unknown(l) {
            self.expect_comparable(right, r, "right side of comparison");
        } else if self.t.is_bigint_or_number(r) {
            self.expect_bigint_or_number(left, l, "left side of numeric comparison");
        } else if self.t.is_bigint_or_number(l) {
            self.expect_bigint_or_number(right, r, "right side of numeric comparison");
        } else {
            if !self.t.is_subtype(l, r) && !self.t.is_subtype(r, l) {
                self.bad_operand(n, "expected matching types in comparison", r, l);
            }
            if !self.t.matches(l, Context::Number) || !self.t.matches(r, Context::Number) {
                for (n, ty, msg) in [(left, l, "left side of comparison"), (right, r, "right side of comparison")] {
                    self.expect_string(n, ty, msg);
                    self.expect_not_null(n, ty, msg, Native::String);
                }
            }
        }
        self.ensure_native(n, Native::Boolean);
    }
    fn check_in_struct(&mut self, n: Node, ty: Type) {
        if self.t.is_struct(ty) {
            self.t.warn("JSC_IN_USED_WITH_STRUCT", n, "Cannot use the IN operator with structs".into());
        }
    }
    fn check_operator(&mut self, n: Node, op: Token, left: Node) {
        let ty = self.type_of(n);
        let right = self.t.ast.next(left);
        let (l, r) = (self.type_of(left), self.type_of(right));
        if self.t.is_no_type(ty) {
            let text = format!(
                "operator {} cannot be applied to {} and {}",
                operator(op),
                self.t.text(l),
                self.t.text(r)
            );
            return self.t.warn("JSC_BAD_TYPES_FOR_BINARY_OPERATION", n, text);
        }
        let sides = [(left, l), (right, r)];
        match op {
            ADD | ASSIGN_ADD => {}
            ASSIGN_LSH | ASSIGN_RSH | LSH | RSH | ASSIGN_URSH | URSH => {
                if self.t.is_number(ty) {
                    for (side, ty) in sides {
                        if !self.t.matches(ty, Context::Number) {
                            self.bad_bits(side, operator(op), ty);
                        } else {
                            self.expect_number_strict(n, ty, &format!("operator {}", operator(op)));
                        }
                    }
                } else {
                    self.expect_bigint_or_number(left, l, "left operand");
                    self.expect_bigint_or_number(right, r, "right operand");
                }
            }
            ASSIGN_BITAND | ASSIGN_BITXOR | ASSIGN_BITOR | BITAND | BITXOR | BITOR => {
                let messages = ["bad left operand to bitwise operator", "bad right operand to bitwise operator"];
                let number = self.t.is_number(ty);
                for ((side, ty), msg) in sides.into_iter().zip(messages) {
                    if number { self.expect_bits(side, ty, msg) } else { self.expect_bigint_or_number(side, ty, msg) }
                }
            }
            _ => {
                let number = self.t.is_number(ty);
                for ((side, ty), msg) in sides.into_iter().zip(["left operand", "right operand"]) {
                    if number { self.expect_number(side, ty, msg) } else { self.expect_bigint_or_number(side, ty, msg) }
                }
            }
        }
        self.ensure_any(n);
    }

    // --- assignments

    /// checkCanAssignToWithScope.
    fn check_target(&mut self, at: Node, target: Node, ty: Type, d: Option<Doc>, msg: &str) {
        if !self.t.ast.is_destructuring(target) {
            return self.check_assignment(at, target, ty, d, msg);
        }
        let mut c = self.t.ast.first(target);
        // Java evaluates all types first.
        let mut all = Vec::new();
        while !c.is_null() {
            if self.t.ast.token(c) != EMPTY {
                let x = self.t.ast.target(c);
                let mut ty = self.target_type(&x, ty);
                if !x.default.is_null() && !self.t.is_unknown(ty) {
                    let r = self.t.restrict_not_undefined(ty);
                    ty = self.t.join_all(&[r, self.type_of(x.default)]);
                }
                all.push((x.node, ty));
            }
            c = self.t.ast.next(c);
        }
        for (n, ty) in all {
            self.check_target(at, n, ty, None, msg);
        }
    }
    /// checkCanAssignToNameGetpropOrGetelem.
    fn check_assignment(&mut self, at: Node, target: Node, ty: Type, d: Option<Doc>, msg: &str) {
        let a = &self.t.ast;
        let token = a.token(target);
        let object = a.first(target);
        if matches!(token, GETPROP | GETELEM) {
            self.check_readonly(target, object);
        }
        if token == GETPROP {
            let of = self.type_of(object);
            let name = self.t.ast.string(target);
            if self.t.ast.token(object) == GETPROP && self.t.ast.string(object) == self.check_names.prototype {
                let class = self.type_of(self.t.ast.first(object));
                if self.t.is_interface(class) {
                    self.check_interface_member(object, target);
                }
            }
            self.check_enum_alias(d, ty, at);
            self.check_creation(target);
            if name == self.check_names.prototype {
                if self.t.is_constructor(of) {
                    self.expect_object(at, ty, "cannot override prototype with non-object");
                }
                return;
            }
            let o = self.t.restrict_not_null_or_undefined(of);
            let o = self.t.to_object(o);
            let expected = self.declared_property(o, name.into());
            self.check_inheritance_of_assignment(at, object, name.into(), d, expected);
            if !self.t.is_unknown(expected) {
                if !self.is_implicit_cast(o, name) {
                    self.expect_property(at, ty, expected, object, Some(name));
                }
                return;
            }
        } else if token == GETELEM {
            let key = self.t.known_symbol(self.t.node_type(self.t.ast.next(object)));
            if !key.is_null() {
                let of = self.type_of(object);
                let o = self.t.restrict_not_null_or_undefined(of);
                let o = self.t.to_object(o);
                let expected = self.declared_property(o, Key::symbol(key));
                self.check_inheritance_of_assignment(at, object, Key::symbol(key), d, expected);
            }
        }
        let mut to = self.type_of(target);
        if self.t.ast.is_qualified_name(target) {
            let name = self.name_of(target);
            let s = self.scope_here();
            let v = self.t.find(s, name);
            if v != 0 {
                let v = *self.t.var(v);
                if v.inferred {
                    return;
                }
                let mut root = target;
                while self.t.ast.token(root) == GETPROP {
                    root = self.t.ast.first(root);
                }
                if self.t.ast.token(root) == THIS && s != v.scope {
                    return;
                }
                if !v.ty.is_null() {
                    to = v.ty;
                }
            }
        }
        self.expect_assignable(at, ty, to, msg);
    }
    fn check_enum_alias(&mut self, d: Option<Doc>, ty: Type, at: Node) {
        let Some(d) = d else { return };
        let declared = self.t.ast.docs.ty(d, prop::ENUM_PARAMETER_TYPE);
        let e = if declared.is_null() { Type::NULL } else { self.t.enum_type(ty) };
        if e.is_null() {
            return;
        }
        let of = self.t.primitive(self.t.elements_type(e));
        let s = self.scope_here();
        let to = self.t.evaluate(declared, s);
        self.expect_assignable(at, of, to, "incompatible enum element types");
    }
    fn check_readonly(&mut self, target: Node, object: Node) {
        let ty = self.t.node_type(object);
        if ty.is_null() {
            return;
        }
        let read_only = self.t.native(Native::ReadonlyArray);
        let u = self.t.union(ty);
        let n = if u.is_null() { 1 } else { self.t.alternates(u).len() };
        for i in 0..n {
            let x = if u.is_null() {
                ty
            } else {
                let l = self.t.alternates(u);
                self.t.at(l, i)
            };
            let raw = self.raw(x);
            if self.t.equal(read_only, x) || (raw != x && self.t.equal(read_only, raw)) {
                let text = format!("Should not assign to a property of readonly type '{}'", self.t.text(x));
                return self.t.warn("JSC_PROPERTY_ASSIGNMENT_TO_READONLY_VALUE", target, text);
            }
        }
    }
    /// The type that a templatized type is of, or the type itself.
    pub(super) fn raw(&self, t: Type) -> Type {
        let x = self.t.templatized(t);
        if x.is_null() { t } else { self.t.referenced(x) }
    }
    /// checkPropCreation.
    fn check_creation(&mut self, target: Node) {
        if self.t.ast.token(target) != GETPROP {
            return;
        }
        let object = self.t.ast.first(target);
        let of = self.type_of(object);
        if self.t.is_empty_type(of) || self.t.is_unknown(of) {
            return;
        }
        let kind = self.t.can_property_be_defined(of, self.t.ast.string(target));
        if kind == Defined::Known {
            return;
        }
        if self.t.is_struct(of) {
            let r = self.t.restrict_not_null_or_undefined(of);
            if self.t.is_union(r) {
                if self.checked.all_warnings {
                    let text = "Cannot add a property to an instance of union type.";
                    self.t.warn("JSC_ILLEGAL_PROPERTY_CREATION_ON_UNION_TYPE", target, text.into());
                }
            } else {
                let text = "Cannot add a property to a struct instance after it is constructed. \
                            (If you already declared the property, make sure to give it a type.)";
                self.t.warn("JSC_ILLEGAL_PROPERTY_CREATION", target, text.into());
            }
        } else if !self.t.is_subtype(of, self.t.native(Native::NullVoid)) {
            self.missing_property(object, of, target, kind, true);
        }
    }
    /// getPropertyTypeIfDeclared.
    fn declared_property(&mut self, o: Type, k: Key) -> Type {
        if !o.is_null() && self.t.has_property(o, k) && !self.t.is_property_inferred(o, k) {
            self.t.property_type(o, k)
        } else {
            self.t.native(Native::Unknown)
        }
    }
    fn is_implicit_cast(&mut self, mut o: Type, name: Str) -> bool {
        while !o.is_null() {
            let p = self.t.own_slot(o, name.into());
            if p != 0 && self.t.prop_doc(p).is_some_and(|d| self.t.ast.docs.has(d, bit::IMPLICITCAST)) {
                return true;
            }
            o = self.t.implicit_prototype(o);
        }
        false
    }

    // --- inheritance

    /// checkPropertyInheritanceOnAssignment.
    fn check_inheritance_of_assignment(&mut self, at: Node, object: Node, k: Key, d: Option<Doc>, ty: Type) {
        let a = &self.t.ast;
        let of_prototype = a.token(object) == GETPROP && a.string(object) == self.check_names.prototype;
        let class = self.t.function(self.type_of(if of_prototype { a.first(object) } else { object }));
        if class.is_null() || !self.t.has_instance_type(class) {
            return;
        }
        if of_prototype {
            self.check_nominal(at, class, k, d, ty);
            self.check_abstract(at, class, d);
        } else {
            self.check_prototypal(at, class, k, d, ty);
        }
    }
    fn check_class_member(&mut self, key: Node, k: Key, class: Type) {
        if self.t.ast.has(key, flag::STATIC_MEMBER) {
            let ty = self.t.property_type(class, k);
            self.check_prototypal(key, class, k, self.t.ast.doc(key), ty);
        } else {
            self.check_member(key, k, class, self.t.instance_type(class));
        }
    }
    /// checkPropertyInheritance.
    fn check_member(&mut self, key: Node, k: Key, class: Type, of: Type) {
        if class.is_null() || !self.t.has_instance_type(class) {
            return;
        }
        let ty = self.t.property_type(of, k);
        let d = self.t.ast.doc(key);
        self.check_nominal(self.t.ast.first(key), class, k, d, ty);
        self.check_abstract(key, class, d);
    }
    fn says_override(&self, d: Option<Doc>) -> bool {
        d.is_some_and(|d| self.t.ast.docs.has(d, bit::OVERRIDE))
    }
    pub(super) fn key_text(&self, k: Key) -> String {
        self.t.ast.names.text(self.t.shown_name(k))
    }
    pub(super) fn reference_text(&mut self, t: Type) -> String {
        self.t.reference_name(t).map_or("null".into(), |s| self.t.ast.names.text(s))
    }
    fn display_text(&mut self, t: Type) -> String {
        self.t.display_name(t).unwrap_or("null".into())
    }
    /// getOwnerInstanceType and isOwnedByInterface.
    pub(super) fn owner_of(&self, slot: u32) -> (Type, bool) {
        let o = self.t.prop(slot).owner;
        let f = self.t.owner_function(o);
        if f.is_null() { (o, self.t.is_interface(o)) } else { (self.t.instance_type(f), self.t.is_interface(f)) }
    }
    /// checkDeclaredPropertyAgainstNominalInheritance.
    fn check_nominal(&mut self, at: Node, class: Type, k: Key, d: Option<Doc>, ty: Type) {
        if k == self.check_names.proto.into() || k == self.check_names.constructor.into() {
            return;
        }
        if self.t.is_interface(class) || self.has_unknown_supertype(class) {
            return;
        }
        let overrides = self.says_override(d);
        let mut found = false;
        let above = self.t.super_constructor(class);
        if !above.is_null() {
            let slot = self.t.closest(self.t.instance_type(above), k);
            if slot != 0 && !self.owner_of(slot).1 {
                found = true;
                let of = self.owner_of(slot).0;
                if !self.t.prop(slot).inferred() {
                    if self.checked.all_warnings && !overrides {
                        let p = self.t.prototype(class);
                        let instance = self.t.instance_type(class);
                        if self.t.has_own_property(p, k) || self.t.has_own_property(instance, k) {
                            let text = format!(
                                "property {} already defined on superclass {}; use @override to override it",
                                self.key_text(k),
                                self.reference_text(of)
                            );
                            self.t.warn("JSC_HIDDEN_SUPERCLASS_PROPERTY", at, text);
                        }
                    }
                    self.check_property_type(at, self.t.type_of_this(class), of, k, ty);
                }
            }
        }
        let start = self.t.push_all_interfaces(class);
        for i in start..self.t.stack_len() {
            let x = self.t.stack_at(i);
            if self.t.is_unknown(x) || self.t.is_empty_type(x) {
                continue;
            }
            let slot = self.t.closest(x, k);
            if slot != 0 {
                found = true;
                if self.checked.all_warnings && !overrides {
                    let of = self.owner_of(slot).0;
                    let text = format!(
                        "property {} already defined on interface {}; use @override to override it",
                        self.key_text(k),
                        self.reference_text(of)
                    );
                    self.t.warn("JSC_HIDDEN_INTERFACE_PROPERTY", at, text);
                }
            }
        }
        self.t.pop_to(start);
        if !found && overrides {
            let of = self.reference_text(self.t.instance_type(class));
            let text = format!("property {} not defined on any superclass of {of}", self.key_text(k));
            self.t.warn("JSC_UNKNOWN_OVERRIDE", at, text);
        }
    }
    /// checkDeclaredPropertyAgainstPrototypalInheritance.
    fn check_prototypal(&mut self, at: Node, class: Type, k: Key, d: Option<Doc>, ty: Type) {
        let overrides = self.says_override(d);
        let mut of = self.t.implicit_prototype(class);
        while !of.is_null() && !self.t.has_own_property(of, k) {
            of = self.t.implicit_prototype(of);
        }
        if of.is_null() {
            if overrides && !self.t.is_loose(class) {
                let text =
                    format!("property {} not defined on any supertype of {}", self.key_text(k), self.t.text(class));
                self.t.warn("JSC_UNKNOWN_PROTOTYPAL_OVERRIDE", at, text);
            }
            return;
        }
        if !overrides && self.checked.all_warnings {
            let text = format!(
                "property {} already defined on supertype {}; use @override to override it",
                self.key_text(k),
                self.t.text(of)
            );
            self.t.warn("JSC_PROTOTYPAL_HIDDEN_SUPERCLASS_PROPERTY", at, text);
        }
        let original = self.t.property_type(of, k);
        if !self.t.is_subtype(ty, original) {
            let text = format!(
                "mismatch of the {} property type and the type of the property it overrides from supertype {}\n\
                 original: {}\noverride: {}",
                self.key_text(k),
                self.t.text(of),
                self.t.text(original),
                self.t.text(ty)
            );
            self.t.warn("JSC_HIDDEN_PROTOTYPAL_SUPERTYPE_PROPERTY_MISMATCH", at, text);
        }
    }
    /// checkAbstractMethodInConcreteClass.
    fn check_abstract(&mut self, at: Node, class: Type, d: Option<Doc>) {
        if d.is_some_and(|d| self.t.ast.docs.has(d, bit::ABSTRACT))
            && self.t.is_constructor(class)
            && !self.t.is_abstract(class)
        {
            let text = "Abstract methods can only appear in abstract classes. Please declare the class as @abstract";
            self.t.warn("JSC_ABSTRACT_METHOD_IN_CONCRETE_CLASS", at, text.into());
        }
    }
    fn has_unknown_supertype(&mut self, mut class: Type) -> bool {
        loop {
            let p = self.t.prototype(class);
            let above = self.t.implicit_prototype(p);
            if above.is_null() {
                return false;
            }
            if self.t.is_unknown(above) || self.t.is_empty_type(above) {
                return true;
            }
            class = self.t.constructor(above);
            if class.is_null() {
                return false;
            }
        }
    }

    // --- literals and patterns

    fn check_object_pattern(&mut self, n: Node) {
        let of = self.type_of(n);
        self.expect_object(n, of, "cannot destructure 'null' or 'undefined'");
        let mut c = self.t.ast.first(n);
        while !c.is_null() {
            let a = &self.t.ast;
            match a.token(c) {
                COMPUTED_PROP => self.expect_index(c, a.first(c), of, self.type_of(a.first(c))),
                STRING_KEY if a.has(c, flag::QUOTED) => {
                    if self.t.is_struct(of) {
                        self.t.warn("JSC_ILLEGAL_PROPERTY_ACCESS", c, "Cannot do quoted access on a struct".into());
                    }
                }
                STRING_KEY => {
                    if self.t.is_dict(of) {
                        self.t.warn("JSC_ILLEGAL_PROPERTY_ACCESS", c, "Cannot do unquoted access on a dict".into());
                    }
                    let a = &self.t.ast;
                    let p = a.parent(n);
                    let object =
                        if matches!(a.token(p), ASSIGN | DESTRUCTURING_LHS) { a.next(n) } else { Node::NULL };
                    let ty = self.type_of(a.target(c).node);
                    self.check_access(of, c, ty, object);
                }
                _ => {}
            }
            c = self.t.ast.next(c);
        }
        self.ensure_any(n);
    }
    /// visitObjectOrClassLiteralKey.
    fn check_key(&mut self, key: Node, owner: Node, of: Type) {
        if self.t.is_extern(owner) {
            return self.ensure_any(key);
        }
        let a = &self.t.ast;
        let is_class = a.token(owner) == CLASS;
        let token = a.token(key);
        let first = a.first(key);
        if matches!(token, COMPUTED_PROP | COMPUTED_FIELD_DEF) {
            let ty = self.type_of(first);
            self.expect_index(key, first, of, ty);
            let symbol = self.t.known_symbol(ty);
            if symbol.is_null() {
                return;
            }
            let k = Key::symbol(symbol);
            if is_class {
                let class = self.t.function(self.t.node_type(owner));
                self.check_class_member(key, k, class);
            } else {
                let o = self.t.restrict_not_null_or_undefined(of);
                let o = self.t.to_object(o);
                let expected = self.declared_property(o, k);
                let value = self.type_of(self.t.ast.second(key));
                self.expect_property(key, expected, value, owner, Some(self.t.shown_name(k)));
            }
            return;
        }
        if token == BLOCK {
            return;
        }
        let quoted = a.has_string(key) && a.has(key, flag::QUOTED);
        let what = if is_class { "class" } else { "object literal" };
        let bad = if quoted {
            self.t.is_struct(of).then_some("struct")
        } else {
            (self.t.is_dict(of) && !self.t.ast.is_constructor_member(key, self.check_names.constructor))
                .then_some("dict")
        };
        if let Some(kind) = bad {
            let code = if is_class { "JSC_ILLEGAL_CLASS_KEY" } else { "JSC_ILLEGAL_OBJLIT_KEY" };
            self.t.warn(code, key, format!("Illegal key, the {what} is a {kind}"));
        }
        if token == OBJECT_SPREAD {
            return;
        }
        if first.is_null() {
            return self.ensure_any(key);
        }
        let ty = self.key_type(key, self.type_of(first));
        let ty = if ty.is_null() { self.t.native(Native::Unknown) } else { ty };
        let mut to = self.type_of(key);
        let e = self.t.enum_element(to);
        if !e.is_null() {
            to = self.t.primitive(e);
        }
        let name = self.t.ast.string(key);
        if self.expect_property(key, ty, to, owner, Some(name)) {
            self.ensure(key, ty);
        } else {
            self.ensure_any(key);
        }
        if is_class {
            let class = self.t.function(self.t.node_type(owner));
            self.check_class_member(key, name.into(), class);
        } else {
            let o = self.t.to_object(of);
            if !o.is_null() {
                self.check_member(key, name.into(), self.t.owner_function(o), o);
            }
        }
    }
    /// checkGetterOrSetterType.
    fn check_accessor(&mut self, key: Node, class: Type) {
        let a = &self.t.ast;
        let is_getter = a.token(key) == GETTER_DEF;
        let name = a.string(key);
        let f = self.t.function(self.t.node_type(a.last(key)));
        let ty = if !is_getter {
            self.t.param(self.t.params(f), 0).ty
        } else if self.t.is_return_inferred(f) {
            self.t.native(Native::Unknown)
        } else {
            self.t.return_type(f)
        };
        let of = if self.t.ast.has(key, flag::STATIC_MEMBER) { class } else { self.t.prototype(class) };
        let official = self.t.property_type(of, name.into());
        if !self.t.equal(ty, official) {
            let (get, set) = if is_getter { (ty, official) } else { (official, ty) };
            let text = format!(
                "The types of the getter and setter for property '{}' do not match.\ngetter type is: {}\n\
                 setter type is: {}",
                self.t.ast.names.text(name),
                self.t.text(get),
                self.t.text(set)
            );
            self.t.warn("JSC_CONFLICTING_GETTER_SETTER_TYPE", key, text);
        }
    }

    // --- interfaces and classes

    /// visitInterfacePropertyAssignment.
    fn check_interface_member(&mut self, object: Node, target: Node) {
        let a = &self.t.ast;
        let bad = "interface members can only be empty property declarations, empty functions, or goog.abstractMethod";
        let code = "JSC_INVALID_INTERFACE_MEMBER_DECLARATION";
        if a.token(a.parent(target)) != ASSIGN {
            return self.t.warn(code, object, bad.into());
        }
        let value = a.second(a.parent(target));
        if !self.t.is_function(self.type_of(value)) {
            self.t.warn(code, object, bad.into());
        }
        let a = &self.t.ast;
        if a.token(value) == FUNCTION {
            let body = a.last(value);
            let empty = a.token(body) == BLOCK && a.children(body).all(|n| a.token(n) == EMPTY);
            if !empty {
                let text = "interface member functions must have an empty body";
                self.t.warn("JSC_INTERFACE_METHOD_NOT_EMPTY", object, text.into());
            }
        }
    }
    fn best_name(&mut self, n: Node) -> String {
        let l = self.t.ast.best_lvalue(n);
        let name = self.t.ast.best_lvalue_name(l);
        if name != Str(0) {
            return self.t.ast.names.text(name);
        }
        let [at, _] = self.t.ast.place(n);
        let f = self.t.ast.file_of(at);
        format!("<anonymous@{}:{}>", f.name, f.line_column(at - f.base).0)
    }
    fn check_function_type(&mut self, n: Node) {
        let p = self.t.ast.parent(n);
        if self.t.ast.is_constructor_member(p, self.check_names.constructor) {
            return;
        }
        let f = self.t.function(self.t.node_type(n));
        if self.t.is_constructor(f) {
            return self.check_constructor(n, f);
        } else if self.t.is_interface(f) {
            return self.check_interface(n, f);
        }
        let flags = self.t.ast.flags(n);
        let ret = self.t.return_type(f);
        let (what, msg) = match (flags & flag::ASYNC_FN != 0, flags & flag::GENERATOR_FN != 0) {
            (true, true) => (
                Native::AsyncGenerator,
                "An async generator function must return a (supertype of) AsyncGenerator",
            ),
            (false, true) => (Native::Generator, "A generator function must return a (supertype of) Generator"),
            (true, false) => return self.expect_async_return(n, ret),
            _ => return,
        };
        let what = self.t.native(what);
        if !self.t.is_subtype(what, ret) {
            self.mismatch(n, msg, ret, what);
        }
    }
    fn cannot_extend(&mut self, n: Node, kind: &str) {
        let text = format!("{} cannot extend this type; {kind}s can only extend {kind}s", self.best_name(n));
        self.t.warn("JSC_CONFLICTING_EXTENDED_TYPE", n, text);
    }
    fn check_class_type(&mut self, n: Node) {
        let f = self.t.function(self.t.node_type(n));
        let extends = self.t.ast.second(n);
        if self.t.ast.token(extends) != EMPTY {
            let above = self.t.node_type(extends);
            if self.t.is_constructor(above) || self.t.is_interface(above) {
                self.expect_extends(n, f, self.t.function(above));
            } else if !self.t.is_unknown(above) {
                self.cannot_extend(n, if self.t.is_constructor(f) { "constructor" } else { "interface" });
            }
        }
        if self.t.is_constructor(f) { self.check_constructor(n, f) } else { self.check_interface(n, f) }
    }
    fn check_constructor(&mut self, n: Node, f: Type) {
        let above = self.t.super_constructor(f);
        let is_class = |x: &Typed, f: Type| {
            let s = x.t.source(f);
            !s.is_null() && x.t.ast.token(s) == CLASS
        };
        if !above.is_null() && self.t.is_interface(above) {
            return self.cannot_extend(n, "constructor");
        }
        if !above.is_null() {
            if self.t.ast.token(n) == FUNCTION && is_class(self, above) && !is_class(self, f) {
                let text = format!("ES5 class {} cannot extend ES6 class {}", self.display_text(f), self.display_text(above));
                self.t.warn("JSC_ES5_CLASS_EXTENDING_ES6_CLASS", n, text);
            }
            let kinds = if self.t.makes_dicts(f) && self.t.makes_structs(above) {
                Some(("dict", "struct"))
            } else if self.t.makes_structs(f) && self.t.makes_dicts(above) {
                Some(("struct", "dict"))
            } else {
                None
            };
            if let Some((a, b)) = kinds {
                let text =
                    format!("@{a} class {} cannot extend @{b} class {}", self.display_text(f), self.display_text(above));
                self.t.warn("JSC_DICT_EXTEND_STRUCT_TYPE", n, text);
            }
        }
        let l = self.t.own_implemented(f);
        for i in 0..l.len() {
            let x = self.t.at(l, i);
            let o = self.t.to_object(x);
            let class = if o.is_null() { o } else { self.t.constructor(o) };
            if o.is_null() || (!class.is_null() && !self.t.is_interface(class)) {
                self.t.warn("JSC_IMPLEMENTS_NON_INTERFACE", n, "can only implement interfaces".into());
            }
            let raw = self.raw(x);
            if (0..i).any(|j| self.t.equal(self.raw(self.t.at(l, j)), raw)) {
                let text = format!(
                    "Cannot @implement the same interface more than once\nRepeated interface: {}",
                    self.t.text(raw)
                );
                self.t.warn("JSC_SAME_INTERFACE_MULTIPLE_IMPLEMENTS", n, text);
            }
        }
        self.expect_interface_properties(n, f);
        if !self.t.is_abstract(f) {
            self.expect_abstract_methods(n, f);
        }
    }
    fn check_interface(&mut self, n: Node, f: Type) {
        let l = self.t.extended_interfaces(f);
        for i in 0..l.len() {
            let class = self.t.constructor(self.t.at(l, i));
            if !class.is_null() && !self.t.is_interface(class) {
                self.cannot_extend(n, "interface");
            }
        }
        if l.len() > 1 {
            let mut all: Vec<(Key, Type)> = Vec::new();
            for i in 0..l.len() {
                let mut own = Vec::new();
                self.check_conflicts(n, &all, &mut own, self.t.at(l, i));
                for (k, of) in own {
                    match all.iter_mut().find(|x| x.0 == k) {
                        Some(x) => x.1 = of,
                        None => all.push((k, of)),
                    }
                }
            }
        }
        let path = self.t.extends_loop(f);
        if let Some(&first) = path.first() {
            let names: Vec<String> = path.iter().map(|&f| self.display_text(f)).collect();
            let text = format!("extends loop involving {}, loop: {}", self.display_text(first), names.join(" -> "));
            self.t.warn("JSC_INTERFACE_EXTENDS_LOOP", n, text);
        }
        self.expect_interface_properties(n, f);
    }
    /// checkInterfaceConflictProperties.
    fn check_conflicts(&mut self, n: Node, all: &[(Key, Type)], own: &mut Vec<(Key, Type)>, of: Type) {
        let p = self.t.implicit_prototype(of);
        let keys = if p.is_null() { vec![] } else { self.t.own_keys(p) };
        for k in keys {
            match own.iter_mut().find(|x| x.0 == k) {
                Some(x) => x.1 = of,
                None => own.push((k, of)),
            }
            let Some(&(_, other)) = all.iter().find(|x| x.0 == k) else { continue };
            let (a, b) = (self.t.property_type(of, k), self.t.property_type(other, k));
            let (f, g) = (self.t.function(a), self.t.function(b));
            if self.fits(a, b)
                || self.fits(b, a)
                || (!f.is_null() && !g.is_null() && self.t.equal_calls(f, g))
            {
                continue;
            }
            let text = format!(
                "Interface {} has a property {} with incompatible types in its super interfaces {} and {}",
                self.best_name(n),
                self.key_text(k),
                self.t.text(other),
                self.t.text(of)
            );
            self.t.warn("JSC_INCOMPATIBLE_EXTENDED_PROPERTY_TYPE", n, text);
        }
        let l = self.t.ctor_extended_interfaces(of);
        for i in 0..l.len() {
            self.check_conflicts(n, all, own, self.t.at(l, i));
        }
    }

    // --- access to properties

    fn check_get_prop(&mut self, n: Node, object: Node) {
        let of = self.type_of(object);
        if self.t.is_dict(of) {
            self.t.warn("JSC_ILLEGAL_PROPERTY_ACCESS", n, "Cannot do '.' access on a dict".into());
        } else if self.expect_not_null(n, of, "No properties on this expression", Native::Object) {
            self.check_get_prop_access(n, object, of);
        }
        self.ensure_any(n);
    }
    /// checkPropertyAccessForGetProp.
    fn check_get_prop_access(&mut self, n: Node, object: Node, of: Type) {
        let ty = self.type_of(n);
        let f = self.t.function(ty);
        if !f.is_null() && self.t.is_abstract(f) && !self.t.is_constructor(f) {
            let a = &self.t.ast;
            let p = a.parent(n);
            let assigned = a.token(p) == ASSIGN && a.first(p) == n;
            let of_super = match a.token(object) {
                SUPER => true,
                GETPROP => {
                    let s = a.string(object);
                    s == self.check_names.prototype || s == self.check_names.super_class
                }
                _ => false,
            };
            if !assigned && of_super {
                let text = format!("Abstract super method {} cannot be dereferenced", self.display_text(f));
                self.t.warn("JSC_ABSTRACT_SUPER_METHOD_NOT_USABLE", n, text);
            }
        }
        self.check_access(of, n, ty, object);
    }
    /// checkPropertyAccess.
    fn check_access(&mut self, of: Type, n: Node, ty: Type, object: Node) {
        let unknown = self.t.native(Native::Unknown);
        if ty == unknown || self.t.equal(ty, unknown) {
            let of = self.t.autobox(of);
            let o = self.t.to_object(of);
            if o.is_null() {
                self.check_loose_access(of, n, object, false);
            } else if !self.t.has_property(o, self.t.ast.string(n).into()) || self.t.equal(o, unknown) {
                if self.t.class(o) == Class::Enum {
                    let text = format!("element {} does not exist on this enum", self.t.ast.names.text(self.t.ast.string(n)));
                    self.t.warn("JSC_INEXISTENT_ENUM_ELEMENT", n, text);
                } else {
                    self.check_loose_access(o, n, object, false);
                }
            }
        } else if self.t.ast.token(n) != STRING_KEY && self.t.is_union(of) {
            let a = &self.t.ast;
            let p = a.parent(n);
            let changes = matches!(a.token(p), INC | DEC) || crate::util::is_assignment(a.token(p));
            if !(changes && a.first(p) == n) {
                self.check_loose_access(of, n, object, true);
            }
        }
    }
    /// checkPropertyAccessHelper.
    fn check_loose_access(&mut self, of: Type, n: Node, object: Node, strict: bool) {
        let a = &self.t.ast;
        let is_get = a.token(n) != STRING_KEY;
        let p = a.parent(n);
        if self.t.is_empty_type(of) || (is_get && a.token(p) == TYPEOF) {
            return;
        }
        let kind = self.t.can_property_be_defined(of, a.string(n));
        if kind == Defined::Known {
            return;
        }
        let loose = kind != Defined::Unknown;
        if loose && self.t.is_unknown(of) {
            return;
        }
        let strict = strict || loose || (is_get && !self.t.is_struct(of) && {
            let a = &self.t.ast;
            let assigned = a.token(p) == ASSIGN && a.first(p) == n;
            ((assigned || a.token(p) == EXPR_RESULT) && a.is_qualified_name(n)) || self.is_property_test(n)
        });
        self.missing_property(object, of, n, kind, strict);
    }
    /// isPropertyTest and isPropertyAbsenceTest.
    fn is_property_test(&self, n: Node) -> bool {
        let a = &self.t.ast;
        let k = &self.check_names;
        let p = a.parent(n);
        let first = a.first(p) == n;
        let token = a.token(p);
        match token {
            CALL => {
                let f = a.first(p);
                let of = |of, all: &[Str]| a.is_name_of(a.first(f), of) && all.contains(&a.string(f));
                !first
                    && a.token(f) == GETPROP
                    && (of(k.goog, &[k.is_array_like, k.is_object]) || of(k.array, &[k.is_array]))
            }
            IF | WHILE => first,
            DO => a.last(p) == n,
            FOR => a.second(p) == n,
            INSTANCEOF | TYPEOF | AND | OR | COALESCE | OPTCHAIN_GETPROP => true,
            NE | SHNE | EQ | SHEQ => {
                let other = if first { a.second(p) } else { a.first(p) };
                a.token(other) == VOID
                    || a.is_name_of(other, k.undefined)
                    || (matches!(token, NE | EQ) && a.token(other) == NULL)
            }
            OPTCHAIN_CALL | OPTCHAIN_GETELEM | HOOK => first,
            NOT => a.token(a.parent(p)) == OR && a.first(a.parent(p)) == p,
            CAST => self.is_presence_test(p),
            _ => false,
        }
    }
    /// Under a cast only isPropertyTest goes on.
    fn is_presence_test(&self, n: Node) -> bool {
        !matches!(self.t.ast.token(self.t.ast.parent(n)), EQ | SHEQ) && self.is_property_test(n)
    }
    fn missing_property(&mut self, object: Node, of: Type, n: Node, kind: Defined, strict: bool) {
        let all = self.checked.all_warnings;
        let (code, text) = if strict {
            if !all {
                return;
            }
            if kind == Defined::LooseUnion {
                ("JSC_STRICT_INEXISTENT_UNION_PROPERTY", "not defined on all member types of")
            } else {
                ("JSC_STRICT_INEXISTENT_PROPERTY", "never defined on")
            }
        } else if self.t.is_unknown(of) || self.t.is_all(of) || self.t.equal(of, self.t.native(Native::Object)) {
            if !all {
                return;
            }
            ("JSC_POSSIBLE_INEXISTENT_PROPERTY", "never defined on")
        } else {
            ("JSC_INEXISTENT_PROPERTY", "never defined on")
        };
        let on = if object.is_null() { self.t.text(of) } else { self.readable(object, true) };
        let mut text = format!("Property {} {text} {on}", self.t.ast.names.text(self.t.ast.string(n)));
        if code == "JSC_POSSIBLE_INEXISTENT_PROPERTY" {
            text += "\n\nThis property is accessed on a \"loose\" type, but is not defined anywhere in the program, \
                     so it must not exist.";
        }
        self.t.warn(code, n, text);
    }
    fn check_get_elem(&mut self, n: Node, object: Node) {
        let index = self.t.ast.last(n);
        // Java takes the object of an optional chain for the index when it reports.
        let at = if self.t.ast.token(n) == GETELEM { index } else { object };
        self.expect_index(n, at, self.type_of(object), self.type_of(index));
        self.ensure_any(n);
    }

    // --- variables and loops

    fn check_vars(&mut self, n: Node) {
        let a = &self.t.ast;
        if matches!(a.token(a.parent(n)), FOR_OF | FOR_IN | FOR_AWAIT_OF) {
            return;
        }
        let of_all = if a.has_one_child(n) { a.doc(n) } else { None };
        let mut c = a.first(n);
        while !c.is_null() {
            let a = &self.t.ast;
            let value = a.first(c);
            if a.token(c) != NAME {
                let ty = self.type_of(a.next(value));
                self.check_target(c, value, ty, None, "initializing variable");
            } else if !value.is_null() {
                let ty = self.type_of(value);
                let d = a.doc(c).or(of_all);
                self.check_enum_alias(d, ty, value);
                self.check_target(value, c, ty, d, "initializing variable");
            }
            c = self.t.ast.next(c);
        }
    }
    fn check_for_of(&mut self, n: Node, mut target: Node) {
        let of = self.t.ast.second(n);
        let ty = self.type_of(of);
        let element = if self.t.ast.token(n) == FOR_AWAIT_OF {
            let msg = "Can only async iterate over a (non-null) Iterable or AsyncIterable type";
            match self.expect_iterable_or_async(of, ty, msg) {
                Some(x) => x,
                None => return,
            }
        } else {
            self.expect_iterable(of, ty, "Can only iterate over a (non-null) Iterable type");
            self.iterated(ty)
        };
        if self.t.ast.is_name_declaration(target) {
            target = self.t.ast.first(target);
        }
        if self.t.ast.token(target) == DESTRUCTURING_LHS {
            target = self.t.ast.first(target);
        }
        let d = self.t.ast.doc(target);
        self.check_target(n, target, element, d, "declared type of for-of loop variable does not match inferred type");
    }
    fn iterated(&mut self, ty: Type) -> Type {
        let o = self.t.autobox(ty);
        let key = self.t.keys().iterable[0];
        self.t.resolved_template(o, key)
    }

    // --- calls

    fn check_new(&mut self, n: Node, class: Node) {
        let ty = self.type_of(class);
        let ty = self.t.restrict_not_null_or_undefined(ty);
        let fits = self.t.is_constructor(ty) || self.t.is_empty_type(ty) || self.t.is_unknown(ty);
        if !fits
            || self.t.equal(ty, self.t.native(Native::SymbolObjectFunction))
            || self.t.equal(ty, self.t.native(Native::BigIntObjectFunction))
        {
            let text = format!("cannot instantiate non-constructor, found type: {}", self.t.text(ty));
            self.t.warn("JSC_NOT_A_CONSTRUCTOR", n, text);
            return self.ensure_any(n);
        }
        let f = self.t.function(ty);
        if f.is_null() || !self.t.has_instance_type(f) {
            return self.ensure_any(n);
        }
        if self.t.is_abstract(f) {
            self.t.warn("JSC_INSTANTIATE_ABSTRACT_CLASS", n, "cannot instantiate abstract class".into());
        }
        let first = self.first_arg(n);
        self.check_arguments(n, f, first, 0);
        let ty = self.t.instance_type(f);
        self.ensure(n, if ty.is_null() { self.t.native(Native::Unknown) } else { ty });
    }
    /// checkCallConventions: goog.inherits and $jscomp.inherits.
    fn check_inherits(&mut self, n: Node, f: Node) {
        let k = &self.check_names;
        let a = &self.t.ast;
        let last = match a.token(f) {
            GETPROP | NAME => a.string(f),
            _ => return,
        };
        let is_call = a.token(f) == GETPROP && last == k.inherits
            || a.token(f) == NAME && a.names.get(last).ends_with(b"$inherits");
        if !is_call || a.child_count(n) < 3 {
            return;
        }
        let (sub, sup) = (a.next(f), a.next(a.next(f)));
        let by_jscomp = a.child_count(n) == 3
            && (last == k.jscomp_inherits && a.token(f) == NAME || a.is_qualified_as(f, &[k.inherits, k.jscomp]));
        let fits = |n| if by_jscomp { a.is_qualified_name(n) } else { a.is_unscoped_name(n) };
        if !fits(sub) || !fits(sup) {
            return;
        }
        let with_goog = a.is_qualified_as(f, &[k.inherits, k.goog]);
        let s = self.scope_here();
        let [(_, above), (class, below)] = [sup, sub].map(|n| {
            let name = self.name_of(n);
            let ty = self.t.look_up(s, name);
            let ty = if ty.is_null() { ty } else { self.t.dereference(ty) };
            let f = if ty.is_null() { ty } else { self.t.function(ty) };
            if f.is_null() || !self.t.is_constructor(f) { (f, Type::NULL) } else { (f, self.t.instance_type(f)) }
        });
        if above.is_null() || below.is_null() || self.t.is_empty_type(above) || self.t.is_empty_type(below) {
            return;
        }
        let source = self.t.source(class);
        if with_goog && !source.is_null() && self.t.ast.token(source) == CLASS {
            let text = "Do not use goog.inherits with ES6 classes. Use the ES6 `extends` keyword to inherit instead.";
            self.t.warn("JSC_ES6_CLASS_EXTENDING_CLASS_WITH_GOOG_INHERITS", n, text.into());
        }
        self.expect_super_type(n, above, below);
    }
    fn check_call(&mut self, n: Node, callee: Node) {
        self.check_inherits(n, callee);
        let ty = self.type_of(callee);
        let ty = self.t.restrict_not_null_or_undefined(ty);
        if !self.t.can_be_called(ty) {
            self.not_callable(n, ty);
            return self.ensure_any(n);
        }
        let f = self.t.function(ty);
        if f.is_null() {
            return self.ensure_any(n);
        }
        let ret = self.t.return_type(f);
        let callee_token = self.t.ast.token(callee);
        if self.t.is_constructor(f)
            && !self.t.is_native_object(f)
            && (self.t.is_unknown(ret) || self.t.is_void(ret))
            && callee_token != SUPER
        {
            let text = format!("Constructor {} should be called with the \"new\" keyword", self.t.text(ty));
            self.t.warn("JSC_CONSTRUCTOR_NOT_CALLABLE", n, text);
        }
        if self.t.is_ordinary_function(f)
            && !matches!(callee_token, GETPROP | GETELEM | OPTCHAIN_GETPROP | OPTCHAIN_GETELEM)
        {
            let this = self.t.type_of_this(f);
            let fits = self.t.is_unknown(this) || self.t.is_all(this) || self.t.is_void(this) || {
                let o = self.t.to_object(this);
                !o.is_null() && self.t.is_native_object(o)
            };
            if !fits {
                let text = format!("\"{}\" must be called with a \"this\" type", self.t.text(f));
                self.t.warn("JSC_EXPECTED_THIS_TYPE", n, text);
            }
        }
        let first = self.first_arg(n);
        self.check_arguments(n, f, first, 0);
        self.ensure(n, ret);
    }
    fn not_callable(&mut self, n: Node, ty: Type) {
        let text = format!("{} expressions are not callable", self.t.text(ty));
        self.t.warn("JSC_NOT_FUNCTION_TYPE", n, text);
    }
    /// checkArgumentsMatchParameters, for the parameters from `skip` on.
    fn check_arguments(&mut self, call: Node, f: Type, mut arg: Node, skip: usize) {
        let l = self.t.params(f);
        let (mut spread, mut count, mut next) = (false, skip, skip);
        let mut to = None;
        let mut checks = true;
        while !arg.is_null() {
            if self.t.ast.token(arg) == ITER_SPREAD {
                spread = true;
                checks = false;
            } else {
                count += 1;
            }
            if checks {
                if next < l.len() {
                    to = Some(self.t.param(l, next));
                    next += 1;
                } else if !to.is_some_and(|p| p.variadic) {
                    checks = false;
                }
            }
            if let (true, Some(to)) = (checks, to) {
                let ty = self.type_of(arg);
                if !self.t.is_subtype(ty, to.ty) {
                    let of = self.readable(self.t.ast.first(call), false);
                    let msg = format!("actual parameter {count} of {of} does not match formal parameter");
                    self.mismatch(arg, &msg, ty, to.ty);
                }
            }
            arg = self.next_arg(call, arg);
        }
        let (min, max) = (self.t.min_arity(f), self.t.max_arity(f));
        if count > max || (!spread && count < min) {
            let count = if spread { format!("at least {count}") } else { count.to_string() };
            self.wrong_count(call, &count, min, (max != usize::MAX).then_some(max));
        }
    }
    fn wrong_count(&mut self, call: Node, count: &str, min: usize, max: Option<usize>) {
        let of = self.readable(self.t.ast.first(call), false);
        let more = max.map_or(String::new(), |max| format!(" and no more than {max} argument(s)"));
        let text = format!(
            "Function {of}: called with {count} argument(s). Function requires at least {min} argument(s){more}."
        );
        self.t.warn("JSC_WRONG_ARGUMENT_COUNT", call, text);
    }
    fn check_tag(&mut self, n: Node, tag: Node) {
        let ty = self.t.restrict_not_null_or_undefined(self.t.node_type(tag));
        if !self.t.can_be_called(ty) {
            return self.not_callable(n, ty);
        }
        let f = self.t.function(ty);
        if f.is_null() {
            return;
        }
        let l = self.t.params(f);
        let first = self.first_arg(n);
        if l.is_empty() {
            let (mut count, mut c) = (1, first);
            while !c.is_null() {
                count += 1;
                c = self.next_arg(n, c);
            }
            return self.wrong_count(n, &count.to_string(), 0, Some(0));
        }
        let to = self.t.restrict_not_null_or_undefined(self.t.param(l, 0).ty);
        let strings = self.t.native(Native::ITemplateArray);
        if !self.t.is_subtype(strings, to) {
            self.mismatch(tag, "Invalid type for the first parameter of tag function", to, strings);
        }
        self.check_arguments(n, f, first, 1);
    }

    // --- return and yield

    /// createAsyncReturnableType.
    fn async_returnable(&mut self, ty: Type) -> Type {
        let (unknown, thenable) = (self.t.native(Native::Unknown), self.t.native(Native::IThenable));
        let of_unknown = self.t.templatized_with(thenable, &[unknown]);
        let u = self.t.union(ty);
        let l = if u.is_null() { self.t.list_of(&[ty]) } else { self.t.alternates(u) };
        let key = self.t.keys().thenable;
        let mut all = Vec::new();
        for i in 0..l.len() {
            let x = self.t.at(l, i);
            if self.t.is_subtype(x, of_unknown) {
                let x = self.t.restrict_not_null_or_undefined(x);
                all.push(self.t.resolved_template(x, key));
            }
        }
        if all.is_empty() {
            return unknown;
        }
        let of = self.t.join_all(&all);
        let promise = self.t.templatized_with(thenable, &[of]);
        self.t.join_all(&[of, promise])
    }
    fn async_yieldable(&mut self, ty: Type) -> Type {
        let of = self.awaited(ty);
        let promise = self.t.templatized_with(self.t.native(Native::IThenable), &[of]);
        self.async_returnable(promise)
    }
    fn is_fn(&self, f: Node, flag: u32) -> bool {
        self.t.ast.has(f, flag)
    }
    fn check_implicit_return(&mut self, n: Node) {
        // The scope of the function is left already.
        let node = self.checked.at.function;
        let f = self.t.function(self.type_of(node));
        if f.is_null() {
            return;
        }
        let mut to = self.t.return_type(f);
        if self.is_fn(node, flag::ASYNC_FN) {
            to = self.async_returnable(to);
        }
        self.expect_assignable(n, self.type_of(n), to, "inconsistent return type");
    }
    fn check_return(&mut self, n: Node, value: Node) {
        let node = self.checked.at.function;
        let f = self.t.function(self.type_of(node));
        if f.is_null() {
            return;
        }
        let mut to = self.t.return_type(f);
        if self.is_fn(node, flag::GENERATOR_FN) {
            to = self.returned_by(to);
            if self.is_fn(node, flag::ASYNC_FN) {
                to = self.async_yieldable(to);
            }
        } else if self.is_fn(node, flag::ASYNC_FN) {
            to = self.async_returnable(to);
        } else if self.t.is_void(to) && self.t.is_constructor(f) {
            if value.is_null() {
                return;
            }
            to = self.t.instance_type(f);
        }
        let (at, ty) = if value.is_null() {
            (n, self.t.native(Native::Void))
        } else {
            (value, self.type_of(value))
        };
        self.expect_assignable(at, ty, to, "inconsistent return type");
    }
    /// JsIterables.getElementType.
    fn yielded_by(&mut self, iterable: Type) -> Type {
        let o = self.t.autobox(iterable);
        let k = self.t.keys();
        let keys = [k.iterable[0], k.iterator[0], k.iterator_like[0], k.async_iterable[0], k.async_iterator[0]];
        if let Some(k) = keys.into_iter().find(|&k| self.t.has_template_key(o, k)) {
            return self.t.resolved_template(o, k);
        }
        let next = self.t.find_property_type(iterable, self.check_names.next.into());
        let f = if next.is_null() { next } else { self.t.function(next) };
        if !f.is_null() {
            let of = self.t.find_property_type(self.t.return_type(f), self.check_names.value.into());
            if !of.is_null() {
                return of;
            }
        }
        self.t.native(Native::Unknown)
    }
    fn check_yield(&mut self, n: Node, value: Node) {
        let node = self.checked.at.function;
        let is_async = self.is_fn(node, flag::ASYNC_FN);
        let f = self.t.function(self.type_of(node));
        let mut to = self.t.native(Native::Unknown);
        if !f.is_null() {
            to = self.yielded_by(self.t.return_type(f));
            if is_async {
                to = self.async_yieldable(to);
            }
        }
        let (at, mut ty) = if value.is_null() {
            (n, self.t.native(Native::Void))
        } else {
            (value, self.type_of(value))
        };
        if self.t.ast.has(n, flag::YIELD_ALL) {
            if is_async {
                let msg = "Expression yield* expects an iterable or async iterable";
                match self.expect_iterable_or_async(n, ty, msg) {
                    Some(x) => ty = x,
                    None => return,
                }
            } else {
                if !self.expect_iterable(n, ty, "Expression yield* expects an iterable") {
                    return;
                }
                ty = self.iterated(ty);
            }
        }
        self.expect_assignable(at, ty, to, "Yielded type does not match declared return type.");
    }

    // --- modules

    fn check_module(&mut self, n: Node) {
        let Some(name) = self.words.module_of(&self.t.ast, n) else { return };
        if self.modules.get(&name).is_none_or(|m| m.kind != Kind::Legacy) {
            return;
        }
        let at = self.t.ast.first(n);
        let ty = self.t.node_type(n);
        let Some(p) = self.t.ast.names.parts(name) else {
            let v = self.t.find(self.global, name);
            let to = self.t.var(v).ty;
            self.expect_assignable(at, ty, to, "legacy goog.module export");
            return;
        };
        let of = self.t.look_up(self.global, p.owner);
        let of = if of.is_null() { of } else { self.t.to_object(of) };
        if of.is_null() {
            return;
        }
        let to = self.t.property_type(of, p.last.into());
        self.expect_property_of(at, ty, to, of, validate::Owner::Name(p.owner), Some(p.last));
    }

    // --- types in comments

    fn check_doc_types(&mut self, n: Node, d: Doc) {
        const WITH_TYPES: u64 =
            1 << prop::TYPE | 1 << prop::RETURN_TYPE | 1 << prop::TYPEDEF_TYPE | 1 << prop::PARAMETERS;
        if self.t.ast.docs.keys(d) & WITH_TYPES == 0 {
            return;
        }
        for p in [prop::TYPE, prop::RETURN_TYPE, prop::TYPEDEF_TYPE] {
            self.check_doc_type(n, self.t.ast.docs.ty(d, p));
        }
        let count = self.t.ast.docs.list(d, prop::PARAMETERS).len();
        for i in (1..count).step_by(2) {
            self.check_doc_type(n, Node(self.t.ast.docs.list(d, prop::PARAMETERS)[i]));
        }
    }
    /// checkTypeContainsObjectWithBadKey.
    fn check_doc_type(&mut self, n: Node, root: Node) {
        let ty = if root.is_null() { Type::NULL } else { self.t.node_type(root) };
        if ty.is_null() || bit_of(&self.checked.good_keys, ty) {
            return;
        }
        let bad = self.find_bad_key(ty, &mut Vec::new());
        if bad.is_null() {
            return put_bit(&mut self.checked.good_keys, ty);
        }
        let text = format!(
            "Object type \"{}\" contains non-stringifiable key and it may lead to an error. Please use ES6 Map \
             instead or implement your own Map structure.",
            self.t.text(bad)
        );
        self.t.warn("JSC_NON_STRINGIFIABLE_OBJECT_KEY", n, text);
    }
    fn find_bad_key(&mut self, ty: Type, seen: &mut Vec<Type>) -> Type {
        if seen.iter().any(|&x| self.t.equal(x, ty)) {
            return Type::NULL;
        }
        seen.push(ty);
        let templatized = self.t.templatized(ty);
        if !templatized.is_null() {
            let key = self.t.keys().object_index;
            if self.t.has_template_key(ty, key) {
                let k = self.t.resolved_template(ty, key);
                if !self.can_be_key(k) {
                    return ty;
                }
            }
        }
        let u = self.t.union(ty);
        let l = if u.is_null() { List::default() } else { self.t.alternates(u) };
        for i in 0..l.len() {
            let bad = self.find_bad_key(self.t.at(l, i), seen);
            if !bad.is_null() {
                return bad;
            }
        }
        if !templatized.is_null() {
            let l = self.t.template_types(templatized);
            for i in 0..l.len() {
                let bad = self.find_bad_key(self.t.at(l, i), seen);
                if !bad.is_null() {
                    return bad;
                }
            }
        }
        if self.t.is_ordinary_function(ty) {
            let f = self.t.function(ty);
            let l = self.t.params(f);
            for i in 0..l.len() {
                let bad = self.find_bad_key(self.t.param(l, i).ty, seen);
                if !bad.is_null() {
                    return bad;
                }
            }
            return self.find_bad_key(self.t.return_type(f), seen);
        }
        Type::NULL
    }
    /// isReasonableObjectPropertyKey.
    fn can_be_key(&mut self, ty: Type) -> bool {
        if self.t.is_unknown(ty)
            || self.t.is_number(ty)
            || self.t.is_string(ty)
            || self.t.is_symbol(ty)
            || self.t.class(ty) == Class::Boolean
            || self.t.is_plain_native(ty)
            || self.t.is_interface(ty)
            || self.t.is_record(ty)
            || self.t.is_null_type(ty)
            || self.t.is_void(ty)
        {
            return true;
        }
        let e = self.t.enum_element(ty);
        if !e.is_null() {
            return self.can_be_key(self.t.primitive(e));
        }
        let x = self.t.templatized(ty);
        if !x.is_null() && self.t.is_array(self.t.referenced(x)) {
            let l = self.t.template_types(x);
            return self.can_be_key(self.t.at(l, 0));
        }
        if self.t.class(ty) == Class::Named {
            return self.can_be_key(self.t.referenced(ty));
        }
        let u = self.t.union(ty);
        if !u.is_null() {
            let l = self.t.alternates(u);
            return (0..l.len()).all(|i| self.can_be_key(self.t.at(l, i)));
        }
        if !self.t.is_object(ty) {
            return false;
        }
        let mut o = self.t.to_object(ty);
        let class = self.t.constructor(o);
        if !class.is_null() && self.t.is_interface(class) {
            return true;
        }
        loop {
            let p = self.t.own_slot(o, self.check_names.to_string.into());
            if p != 0 {
                return self.t.is_function(self.t.prop(p).ty);
            }
            o = self.t.implicit_prototype(o);
            if o.is_null() || self.t.is_native_object(o) {
                return false;
            }
        }
    }

    // --- InferJSDocInfo

    /// Whether the comment at n or above it is one for the type or the property it names.
    fn note_doc(&mut self, n: Node, p: Node, token: Token) {
        let a = &self.t.ast;
        let has = |n: Node| a.has(n, flag::HAS_DOC);
        let is_first = || a.first(p) == n;
        let noted = match token {
            NAME => match a.token(p) {
                VAR | LET | CONST => has(n) || has(p),
                FUNCTION | CLASS => has(p) && is_first() && a.is_declaration(p),
                ASSIGN => has(p) && is_first(),
                _ => false,
            },
            STRING_KEY | GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF | MEMBER_FIELD_DEF | COMPUTED_PROP
            | COMPUTED_FIELD_DEF => has(n),
            GETPROP => match a.token(p) {
                ASSIGN => has(p) && is_first(),
                EXPR_RESULT => has(n),
                _ => false,
            },
            _ => false,
        };
        if noted {
            self.checked.documented.push(n);
        }
    }
    fn attach_doc(&mut self, n: Node) {
        let a = &self.t.ast;
        let p = a.parent(n);
        let doc = a.doc(n).or(a.doc(p));
        let value = match a.token(p) {
            ASSIGN => a.next(n),
            VAR | LET | CONST => a.first(n),
            _ => Node::NULL,
        };
        let alias = if value.is_null() || !a.is_qualified_name(value) { Type::NULL } else { self.t.node_type(value) };
        match a.token(n) {
            NAME => {
                let of_parent = matches!(a.token(p), FUNCTION | CLASS);
                let d = if a.token(p) == ASSIGN { a.doc(p) } else { doc };
                let ty = self.t.node_type(if of_parent { p } else { n });
                self.attach_to_type(ty, alias, d.unwrap(), self.t.ast.string(n));
            }
            GETPROP => {
                let d = if a.token(p) == ASSIGN { a.doc(p) } else { a.doc(n) }.unwrap();
                let docs = &a.docs;
                let declares = docs.has(d, super::infer::DECLARES | bit::CONST)
                    || docs.keys(d) & infer::DECLARES_BY != 0;
                let ty = self.t.node_type(a.first(n));
                let of = if !declares || ty.is_null() { Type::NULL } else { self.t.dereference(ty) };
                if of.is_null() {
                    return;
                }
                let k = Key::from(self.t.ast.string(n));
                self.attach_to_property(of, k, d);
                let ty = self.t.property_type(of, k);
                let name = self.name_of(n);
                self.attach_to_type(ty, alias, d, name);
            }
            token => {
                let d = a.doc(n).unwrap();
                let above = a.token(p);
                let of = if above == CLASS_MEMBERS {
                    let ty = self.t.node_type(a.parent(p));
                    let class = if ty.is_null() { ty } else { self.t.function(ty) };
                    if class.is_null() {
                        return;
                    }
                    if self.t.ast.has(n, flag::STATIC_MEMBER) {
                        class
                    } else if token == MEMBER_FIELD_DEF {
                        self.t.instance_type(class)
                    } else {
                        self.t.prototype(class)
                    }
                } else {
                    let ty = self.t.node_type(p);
                    if ty.is_null() { ty } else { self.t.dereference(ty) }
                };
                if of.is_null() {
                    return;
                }
                let k = if matches!(token, COMPUTED_FIELD_DEF | COMPUTED_PROP) {
                    let ty = self.t.node_type(self.t.ast.first(n));
                    let symbol = if ty.is_null() { ty } else { self.t.known_symbol(ty) };
                    if symbol.is_null() {
                        return;
                    }
                    Key::symbol(symbol)
                } else {
                    self.t.ast.string(n).into()
                };
                self.attach_to_property(of, k, d);
            }
        }
    }
    fn attach_to_property(&mut self, of: Type, k: Key, d: Doc) {
        if self.t.has_own_property(of, k) {
            let p = self.t.slot(of, k);
            if p == 0 || self.t.prop_doc(p).is_none() {
                self.t.set_property_doc(of, k, d);
            }
        }
    }
    /// attachJSDocInfoToNominalTypeOrShape.
    fn attach_to_type(&mut self, ty: Type, alias: Type, d: Doc, name: Str) {
        let o = if ty.is_null() { ty } else { self.t.dereference(ty) };
        if o.is_null() || self.t.doc(o).is_some() || (!alias.is_null() && self.t.equal(o, alias)) {
            return;
        }
        let e = self.t.enum_type(o);
        let of = if self.t.is_constructor(o) || self.t.is_interface(o) {
            if self.t.reference_name(o) != Some(name) {
                return;
            }
            self.t.instance_type(self.t.function(o))
        } else if !e.is_null() {
            let of = self.t.elements_type(e);
            if self.t.reference_name(of) != Some(name) {
                return;
            }
            of
        } else if !self.t.is_native_object(o) && self.t.is_function(o) {
            o
        } else {
            return;
        };
        self.t.set_doc(o, Some(d));
        self.t.set_doc(of, Some(d));
    }
}
