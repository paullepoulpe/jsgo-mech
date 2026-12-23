//! The checks after the types: CheckSuspiciousCode, CheckDuplicateCase, CheckGlobalThis,
//! CheckUnreachableCode, CheckMissingReturn, ConstCheck and J2clChecksPass.
//!
//! Java walks through the program for each group. Here one look at the kinds of the nodes, in the
//! order they were made, finds all there is to check, except for the constants, which need the
//! scopes. So the warnings are not in the order of the program; the compiler sorts them anyway.
use super::Typed;
use crate::cfg::{Branch, Cfg, NONE, RETURN_ROW};
use crate::checks::Warning;
use crate::jsdoc::{bit, prop};
use crate::names::Str;
use crate::node::{Ast, NOWHERE, Node, flag};
use crate::print::{Options, print_to};
use crate::token::Token::{self, *};
use crate::types::{Class, Native, Type};
use crate::util::Value;
use crate::value::Tri;
use crate::walk::{Found, VarKind, Visitor, Walk};

/// The names of the passes, for `Warning::pass`.
pub const PASSES: [&str; 4] = ["suspiciousCode", "checkControlFlow", "checkConsts", "j2clChecksPass"];
const SUSPICIOUS: u8 = 0;
const FLOW: u8 = 1;
const CONSTS: u8 = 2;
const J2CL: u8 = 3;

/// Types whose values are not to be compared by reference, with the file they are from.
const BY_REFERENCE: [(&str, &str); 3] = [
    ("java.lang.Integer", "java/lang/Integer.impl.java.js"),
    ("java.lang.Float", "java/lang/Float.impl.java.js"),
    ("goog.math.Long", "javascript/closure/math/long.js"),
];

#[derive(Default)]
struct Scratch {
    cfg: Cfg,
    /// By the row of the graph.
    reached: Vec<bool>,
    stack: Vec<u32>,
    cases: Vec<((u8, u64), Node)>,
    text: Vec<u8>,
    /// Statements reported as unreachable.
    unreachable: Vec<Node>,
    out: Vec<Warning>,
}

impl Scratch {
    fn warn(&mut self, pass: u8, code: &'static str, node: Node, text: impl Into<String>) {
        self.out.push(Warning { pass, code, node, text: text.into() });
    }

    /// CheckUnreachableCode for one graph.
    fn check_reachable(&mut self, a: &Ast) {
        self.reach(a, self.cfg.entry, true);
        let mut left: Vec<(u32, u32, u32)> = vec![];
        for &row in self.cfg.rows() {
            let n = self.cfg.blocks[row as usize].node;
            if !self.reached[row as usize]
                && !n.is_null()
                && a.place(n)[0] != NOWHERE
                && !matches!(a.token(n), EMPTY | BREAK)
            {
                left.push((a.place(n)[0], depth(a, n), row));
            }
        }
        left.sort_unstable();
        // Only the first one of a piece of code; what comes after it counts as reached then.
        let start = self.unreachable.len();
        for (_, _, row) in left {
            let n = self.cfg.blocks[row as usize].node;
            if !self.reached[row as usize] && !is_inside(a, n, &self.unreachable[start..]) {
                self.unreachable.push(n);
                self.reach(a, row, false);
            }
        }
    }
    /// Marks what can be reached from there.
    fn reach(&mut self, a: &Ast, from: u32, conditions: bool) {
        self.reached.resize(self.cfg.blocks.len(), false);
        self.reached[from as usize] = true;
        self.stack.push(from);
        while let Some(row) = self.stack.pop() {
            let b = self.cfg.blocks[row as usize];
            let mut e = b.first_out;
            while e != NONE {
                let edge = self.cfg.edges[e as usize];
                e = edge.next_out;
                if !self.reached[edge.to as usize] && (!conditions || can_go(a, b.node, edge.branch)) {
                    self.reached[edge.to as usize] = true;
                    self.stack.push(edge.to);
                }
            }
        }
    }

    /// CheckMissingReturn: whether the end of the function can be reached without a return.
    fn can_reach_end(&mut self, a: &Ast, fail: [Str; 3]) -> bool {
        let mut e = self.cfg.blocks[RETURN_ROW as usize].first_in;
        let mut all_return = true;
        while e != NONE {
            let edge = self.cfg.edges[e as usize];
            let n = self.cfg.blocks[edge.from as usize].node;
            all_return &= a.token(n) == RETURN || always_throws(a, n, fail);
            e = edge.next_in;
        }
        if all_return {
            return false;
        }
        // CheckPathsBetweenNodes does without the edges back to a block it comes from. Every
        // block has a way to it without them.
        self.reached.clear();
        self.reached.resize(self.cfg.blocks.len(), false);
        self.stack.push(self.cfg.entry);
        self.reached[self.cfg.entry as usize] = true;
        while let Some(row) = self.stack.pop() {
            let b = self.cfg.blocks[row as usize];
            if a.token(b.node) == RETURN {
                continue;
            }
            if row == RETURN_ROW {
                self.stack.clear();
                return true;
            }
            let mut e = b.first_out;
            while e != NONE {
                let edge = self.cfg.edges[e as usize];
                e = edge.next_out;
                if edge.branch != Branch::Exception
                    && !self.reached[edge.to as usize]
                    && can_go(a, b.node, edge.branch)
                {
                    self.reached[edge.to as usize] = true;
                    self.stack.push(edge.to);
                }
            }
        }
        false
    }

    fn check_cases(&mut self, a: &mut Ast, switch: Node) {
        let body = a.second(switch);
        self.cases.clear();
        // A cast may print as what is in it.
        let plain = a.children(body).all(|c| a.token(c) == DEFAULT_CASE || a.token(a.first(c)) != CAST);
        let mut c = a.first(body);
        while !c.is_null() {
            if a.token(c) == CASE {
                let x = a.first(c);
                let key = match a.token(x) {
                    STRINGLIT if plain => (0, a.string(x).0 as u64),
                    NUMBER if plain => (1, a.number(x).to_bits()),
                    NAME if plain => (2, a.string(x).0 as u64),
                    _ => {
                        self.text.clear();
                        print_to(a, x, &Options::default(), &mut self.text);
                        (2, a.names.add(&self.text).0 as u64)
                    }
                };
                self.cases.push((key, c));
            }
            c = a.next(c);
        }
        // Stable: of the same ones, the first stays in front.
        self.cases.sort_by_key(|c| c.0);
        for i in 1..self.cases.len() {
            if self.cases[i].0 == self.cases[i - 1].0 {
                let c = self.cases[i].1;
                self.warn(SUSPICIOUS, "JSC_DUPLICATE_CASE", c, "Duplicate case in a switch statement.");
            }
        }
    }

    fn check_empty(&mut self, a: &Ast, block: Node) {
        if a.token(block) == BLOCK && a.first(block).is_null() && a.has(block, flag::ADDED_BLOCK) {
            let text = "If this if/for/while really shouldn't have a body, use {}";
            self.warn(SUSPICIOUS, "JSC_SUSPICIOUS_SEMICOLON", block, text);
        }
    }
    fn check_object(&mut self, a: &Ast, n: Node, of: Node, code: &'static str, text: &str) {
        if a.token(of) == ADD || !matches!(a.known_value(of), Value::Object | Value::Undetermined) {
            self.warn(SUSPICIOUS, code, n, text);
        }
    }
}

fn depth(a: &Ast, mut n: Node) -> u32 {
    let mut d = 0;
    while !n.is_null() {
        (n, d) = (a.parent(n), d + 1);
    }
    d
}

/// Whether one of the nodes is above n.
fn is_inside(a: &Ast, mut n: Node, nodes: &[Node]) -> bool {
    if nodes.is_empty() {
        return false;
    }
    loop {
        n = a.parent(n);
        if n.is_null() || nodes.contains(&n) {
            return !n.is_null();
        }
    }
}

/// Whether a condition that is always the same lets control take this branch.
fn can_go(a: &Ast, n: Node, branch: Branch) -> bool {
    if !matches!(branch, Branch::True | Branch::False) {
        return true;
    }
    let c = a.condition(n);
    c.is_null() || a.boolean_value(c).known().is_none_or(|v| v == (branch == Branch::True))
}

/// isFunctionCallThatAlwaysThrows.
fn always_throws(a: &Ast, n: Node, fail: [Str; 3]) -> bool {
    let call = if a.token(n) == EXPR_RESULT { a.first(n) } else { n };
    a.token(call) == CALL && a.is_qualified_as(a.first(call), &fail)
}

/// NodeUtil.isStraightLineFunction.
fn is_straight(a: &Ast, f: Node) -> bool {
    let body = a.last(f);
    if a.token(body) != BLOCK || a.has(body, flag::SYNTHETIC) {
        return false;
    }
    let mut ended = false;
    a.children(a.second(f)).all(|p| a.token(p) == NAME)
        && a.children(body).all(|s| match a.token(s) {
            FUNCTION => true,
            EXPR_RESULT | VAR | LET | CONST | EMPTY => !ended,
            RETURN | THROW => !std::mem::replace(&mut ended, true),
            _ => false,
        })
}

fn ends_with_return(a: &Ast, f: Node) -> bool {
    a.children(a.last(f)).filter(|&s| a.token(s) != FUNCTION).last().is_some_and(|s| a.token(s) == RETURN)
}

/// CheckGlobalThis for a `this`: it goes up instead of down.
fn is_global_this(a: &Ast, this: Node) -> bool {
    let mut n = this;
    let mut assigned = false;
    loop {
        let p = a.parent(n);
        let t = a.token(n);
        if t == FUNCTION && a.has(n, flag::ARROW_FN) {
            n = p;
            continue;
        }
        if t == ROOT || p.is_null() {
            break;
        }
        if (t == FUNCTION && has_own_this(a, n, p))
            || a.is_static_block(n)
            || (matches!(t, MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF) && a.token(p) == CLASS_MEMBERS)
        {
            return false;
        }
        if a.token(p) == ASSIGN {
            let lhs = a.first(p);
            if n == lhs {
                assigned = true;
            } else if a.is_normal_get(lhs) {
                let is_prototype = |x| a.token(x) == GETPROP && a.names.get(a.string(x)) == b"prototype";
                if is_prototype(lhs) || is_prototype(a.first(lhs)) {
                    return false;
                }
            }
        }
        n = p;
    }
    assigned || a.is_normal_get(a.parent(this))
}

/// Whether CheckGlobalThis passes by this function.
fn has_own_this(a: &Ast, f: Node, p: Node) -> bool {
    if let Some(d) = a.best_doc(f) {
        let ty = a.docs.ty(d, prop::TYPE);
        if a.docs.has(d, bit::CONSTRUCTOR | bit::INTERFACE | bit::OVERRIDE)
            || a.docs.get(d, prop::THIS_TYPE).is_some()
            || (a.token(ty) == FUNCTION && a.token(a.first(ty)) == THIS)
        {
            return true;
        }
    }
    if !matches!(a.token(p), BLOCK | SCRIPT | NAME | ASSIGN | STRING_KEY) {
        return true;
    }
    a.may_be_object_key(p)
        && a.doc(a.parent(p)).is_some_and(|d| {
            let lends = a.docs.ty(d, prop::LENDS_NAME);
            !lends.is_null() && a.names.get(a.string(lends)).ends_with(b".prototype")
        })
}

/// ConstCheck.
struct Consts {
    externs_end: u32,
    /// By variable: whether it is a constant, and whether it has its value.
    known: Vec<Option<(bool, bool)>>,
    suppress: Str,
    /// An assignment to a name without a variable. Java stops there; VarCheck declares them all.
    undeclared: bool,
    out: Vec<Warning>,
}

impl Consts {
    /// A variable that is inferred to be constant is never assigned again: only declared ones matter.
    fn constant(&mut self, w: &Walk, v: u32) -> &mut (bool, bool) {
        let v = v as usize;
        if self.known.len() < w.vars.len() {
            self.known.resize(w.vars.len(), None);
        }
        self.known[v].get_or_insert_with(|| {
            let (a, x) = (&*w.ast, w.vars[v]);
            let is = x.kind == VarKind::Declared
                && (a.token(a.declaring_parent(x.node)) == CONST
                    || a.best_doc(x.node).is_some_and(|d| {
                        a.docs.has(d, bit::CONST | bit::DEFINE | bit::FINAL)
                            || a.docs.get(d, prop::DESCRIPTION).is_some()
                    }));
            (is, false)
        })
    }
    fn report(&mut self, n: Node, name: &str, at: String) {
        let text = format!("constant {name} assigned a value more than once.\nOriginal definition at {at}");
        self.out.push(Warning { pass: CONSTS, code: "JSC_CONSTANT_REASSIGNED_VALUE_ERROR", node: n, text });
    }
    fn reassigned(&mut self, w: &Walk, n: Node, v: u32) {
        let a = &*w.ast;
        if a.best_doc(n).is_some_and(|d| a.docs.suppressions(d).any(|s| s == self.suppress)) {
            return;
        }
        let x = w.vars[v as usize];
        let at = a.place(x.node)[0];
        let f = a.file_of(at);
        let at = format!("{}:{}", f.name, f.line_column(at - f.base).0);
        self.report(n, &a.names.text(x.name), at);
    }
}

impl Visitor for Consts {
    fn visit(&mut self, w: &mut Walk, n: Node) {
        let t = w.ast.token(n);
        let (name, assigns) = match t {
            NAME if w.ast.is_name_declaration(w.ast.parent(n)) => (n, false),
            INC | DEC | ASSIGN | ASSIGN_BITOR | ASSIGN_BITXOR | ASSIGN_BITAND | ASSIGN_LSH | ASSIGN_RSH
            | ASSIGN_URSH | ASSIGN_ADD | ASSIGN_SUB | ASSIGN_MUL | ASSIGN_DIV | ASSIGN_MOD | ASSIGN_EXPONENT
                if w.ast.token(w.ast.first(n)) == NAME =>
            {
                (w.ast.first(n), true)
            }
            _ => return,
        };
        let v = match w.var(w.ast.string(name)) {
            Found::Var(v) => v,
            Found::Arguments(_) => return,
            Found::Nothing => {
                self.undeclared = true;
                return;
            }
        };
        if assigns && w.vars[v as usize].kind == VarKind::Exports {
            let c = self.constant(w, v);
            if std::mem::replace(&mut c.1, true) {
                let file = w.ast.file_of(w.ast.place(n)[0]).name.clone();
                self.report(n, "exports", file);
            }
            return;
        }
        let end = self.externs_end;
        let c = self.constant(w, v);
        if !c.0 {
            return;
        }
        if !assigns {
            if w.ast.place(n)[0] < end {
                c.1 = true;
                return;
            }
            if w.ast.first(n).is_null() {
                return;
            }
        }
        if matches!(t, INC | DEC) || std::mem::replace(&mut c.1, true) {
            self.reassigned(w, n, v);
        }
    }
}

impl Typed {
    /// The checks after TypeCheck.
    pub fn check_after(&mut self) -> Vec<Warning> {
        let mut s = Scratch::default();
        let root = self.t.scope_root(self.global);
        let js = self.t.ast.last(root);
        let end = self.t.externs_end;
        let names = &mut self.t.ast.names;
        let fail = [names.add(b"fail"), names.add(b"asserts"), names.add(b"goog")];
        let suppress = names.add(b"const");
        let by_reference = BY_REFERENCE.iter().any(|(_, f)| self.t.ast.files.iter().any(|x| x.name.ends_with(f)));

        for n in (1..self.t.ast.len() as u32).map(Node) {
            let a = &self.t.ast;
            let t = a.token(n);
            let is_one = match t {
                IF | WHILE | FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | EQ | GE | GT | LE | LT | NE | SHEQ | SHNE
                | IN | INSTANCEOF | OR | AND | OPTCHAIN_CALL | OPTCHAIN_GETELEM | OPTCHAIN_GETPROP | SWITCH
                | THIS | FUNCTION | MODULE_BODY => true,
                BLOCK => a.is_static_block(n),
                _ => false,
            };
            // The types in comments are nodes too, but not under the root.
            if !is_one || a.place(n)[0] < end {
                continue;
            }
            self.check_one(&mut s, n, t, by_reference, fail);
        }
        s.cfg.build(&self.t.ast, js);
        s.reached.clear();
        s.check_reachable(&self.t.ast);

        let a = &self.t.ast;
        // What is in code that is reported is not looked at.
        for i in 0..s.unreachable.len() {
            let n = s.unreachable[i];
            if !is_inside(a, n, &s.unreachable) {
                s.warn(FLOW, "JSC_UNREACHABLE_CODE", n, "unreachable code");
            }
        }
        s.out.retain(|w| a.is_in_program(w.node));
        let mut c = Consts { externs_end: end, known: vec![], suppress, undeclared: false, out: s.out };
        Walk::new(&mut self.t.ast).run(root, &mut c);
        if c.undeclared {
            c.out.retain(|w| w.pass != CONSTS);
        }
        c.out
    }

    fn check_one(&mut self, s: &mut Scratch, n: Node, t: Token, by_reference: bool, fail: [Str; 3]) {
        let a = &self.t.ast;
        let (first, last) = (a.first(n), a.last(n));
        match t {
            IF => {
                let then = a.next(first);
                s.check_empty(a, then);
                s.check_empty(a, a.next(then));
            }
            WHILE | FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF => s.check_empty(a, last),
            EQ | GE | GT | LE | LT | NE | SHEQ | SHNE => {
                for x in [first, last] {
                    if a.is_nan(x) {
                        let text = "Comparison against NaN is always false. Did you mean isNaN()?";
                        s.warn(SUSPICIOUS, "JSC_SUSPICIOUS_NAN", n, text);
                    }
                }
                if by_reference && matches!(t, EQ | NE | SHEQ | SHNE) {
                    self.check_reference(s, n, first, last);
                }
            }
            IN => {
                let text = "Use of the \"in\" keyword on non-object types throws an exception.";
                s.check_object(a, n, last, "JSC_SUSPICIOUS_IN", text);
                if a.token(first) == NOT {
                    let text = "Suspicious negated left operand of in operator.";
                    s.warn(SUSPICIOUS, "JSC_SUSPICIOUS_NEGATED_LEFT_OPERAND_OF_IN_OPERATOR", first, text);
                }
            }
            INSTANCEOF => {
                let text = "\"instanceof\" with left non-object operand is always false.";
                s.check_object(a, n, first, "JSC_SUSPICIOUS_INSTANCEOF_LEFT", text);
            }
            OR | AND => {
                if let Some(v) = self.boolean_with_types(first).known() {
                    let text = format!(
                        "Left operand of {} operator is always {}.",
                        if t == OR { "||" } else { "&&" },
                        if v { "truthy" } else { "falsy" }
                    );
                    s.warn(SUSPICIOUS, "JSC_SUSPICIOUS_LEFT_OPERAND_OF_LOGICAL_OPERATOR", n, text);
                }
            }
            OPTCHAIN_CALL | OPTCHAIN_GETELEM | OPTCHAIN_GETPROP => {
                let p = a.parent(n);
                if a.first(p) == n && matches!(a.token(p), GETPROP | GETELEM | CALL) {
                    let text = "Suspicious breaking out of optional chain. May result in TypeError if optional chain is undefined.";
                    s.warn(SUSPICIOUS, "SUSPICIOUS_BREAKING_OUT_OF_OPTIONAL_CHAIN", n, text);
                }
            }
            SWITCH => s.check_cases(&mut self.t.ast, n),
            THIS => {
                if is_global_this(a, n) {
                    let text = "dangerous use of the global this object";
                    s.warn(SUSPICIOUS, "JSC_USED_GLOBAL_THIS", n, text);
                }
            }
            _ => self.check_flow(s, n, t == FUNCTION, fail),
        }
    }

    /// The two checks that need a control flow graph make one only if there is something to find.
    fn check_flow(&mut self, s: &mut Scratch, n: Node, is_function: bool, fail: [Str; 3]) {
        let a = &self.t.ast;
        if is_function && a.token(a.first(n)) != NAME {
            return; // the type of one
        }
        let straight = is_function && is_straight(a, n);
        let returns = is_function
            && a.token(a.last(n)) == BLOCK
            && !a.first(a.last(n)).is_null()
            && !(straight && ends_with_return(a, n));
        let expected = if returns { self.expected_return(n) } else { Type::NULL };
        let a = &self.t.ast;
        if (straight && expected.is_null()) || !a.is_in_program(n) {
            return;
        }
        s.cfg.build(a, n);
        s.reached.clear();
        if !straight {
            s.check_reachable(a);
        }
        if !expected.is_null() && s.can_reach_end(a, fail) {
            let text = self.t.text(expected);
            let text = format!("Missing return statement. Function expected to return {text}.");
            s.warn(FLOW, "JSC_MISSING_RETURN_STATEMENT", n, text);
        }
    }

    /// getExplicitReturnTypeIfExpected, or null.
    fn expected_return(&mut self, n: Node) -> Type {
        let f = self.t.node_type(n);
        let f = if f.is_null() { f } else { self.t.function(f) };
        if f.is_null() || self.t.is_constructor(f) {
            return Type::NULL;
        }
        let mut ty = self.t.return_type(f);
        if ty.is_null() {
            return ty;
        }
        if self.t.ast.has(n, flag::ASYNC_FN) {
            let of = self.t.restrict_not_null_or_undefined(ty);
            let key = self.t.keys().thenable;
            ty = self.t.resolved_template(of, key);
        } else if self.t.ast.has(n, flag::GENERATOR_FN) {
            ty = self.returned_by(ty);
        }
        if self.t.is_subtype(self.t.native(Native::Void), ty) { Type::NULL } else { ty }
    }

    /// getBooleanValueWithTypes.
    fn boolean_with_types(&mut self, n: Node) -> Tri {
        let a = &self.t.ast;
        let last = a.last(n);
        match a.token(n) {
            ASSIGN | COMMA => return self.boolean_with_types(last),
            NOT => return self.boolean_with_types(last).not(),
            AND => return self.boolean_with_types(last).min(Tri::Unknown),
            OR => return self.boolean_with_types(last).max(Tri::Unknown),
            HOOK => {
                let (x, y) = (self.boolean_with_types(a.second(n)), self.boolean_with_types(last));
                return if x == y { x } else { Tri::Unknown };
            }
            FUNCTION | CLASS | NEW | ARRAYLIT | OBJECTLIT => return Tri::True,
            VOID => return Tri::False,
            GETPROP | GETELEM | OPTCHAIN_GETELEM | OPTCHAIN_GETPROP => return Tri::Unknown,
            _ => {}
        }
        let v = a.boolean_value(n);
        if v != Tri::Unknown || a.token(n) == NAME {
            return v;
        }
        let ty = self.t.node_type(n);
        // A type never says that something is true.
        if !ty.is_null() && self.t.to_boolean(ty) == 2 { Tri::False } else { Tri::Unknown }
    }

    /// J2clChecksPass.
    fn check_reference(&mut self, s: &mut Scratch, n: Node, first: Node, last: Node) {
        let types = [first, last].map(|x| self.t.node_type(x));
        if types.iter().any(|&x| !x.is_null() && matches!(self.t.class(x), Class::Null | Class::Void)) {
            return;
        }
        let files = types.map(|x| {
            if x.is_null() {
                return usize::MAX;
            }
            let x = self.t.restrict_not_null_or_undefined(x);
            let o = self.t.to_object(x);
            let c = if o.is_null() { o } else { self.t.constructor(o) };
            let source = if c.is_null() { Node::NULL } else { self.t.source(c) };
            if source.is_null() || self.t.ast.place(source)[0] == NOWHERE {
                return usize::MAX;
            }
            let at = self.t.ast.place(source)[0];
            self.t.ast.files.partition_point(|f| f.base <= at) - 1
        });
        for (name, file) in BY_REFERENCE {
            if files.iter().any(|&f| f != usize::MAX && self.t.ast.files[f].name.ends_with(file)) {
                let text = format!("Reference equality may not be used with the specified type: {name}");
                s.warn(J2CL, "JSC_J2CL_REFERENCE_EQUALITY", n, text);
            }
        }
    }
}
