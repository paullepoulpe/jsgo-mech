//! ExpressionDecomposer: makes a part of an expression a statement of its own, and keeps the order
//! in which everything runs.
use crate::colors::Color;
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::program::Program;
use crate::token::Token::{self, *};
use crate::util::is_assignment;
use rustc_hash::FxHashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Undecomposable,
    Movable,
    Decomposable,
}

#[derive(Default)]
pub struct Decomposer {
    /// Names that nothing sets again, besides the ones that are marked.
    pub constants: FxHashSet<Str>,
    /// By name: functions that nothing sets again.
    pub known: Vec<bool>,
    /// By name: where a variable is declared.
    pub variables: Vec<Node>,
}

struct State {
    effects: bool,
    before: Node,
}

fn is_conditional(t: Token) -> bool {
    matches!(t, HOOK | AND | OR | COALESCE | OPTCHAIN_GETELEM | OPTCHAIN_GETPROP | OPTCHAIN_CALL)
}

/// IR.mayBeExpression, for what is inside of an expression.
pub fn may_be_expression(t: Token) -> bool {
    !matches!(
        t,
        EMPTY | BLOCK | VAR | LET | CONST | EXPR_RESULT | RETURN | IF | FOR | FOR_IN | FOR_OF | SWITCH | TRY | DO
            | THROW | LABEL | BREAK | CONTINUE | WITH | DEBUGGER | PARAM_LIST | CLASS_MEMBERS | ARRAY_PATTERN
            | OBJECT_PATTERN | DESTRUCTURING_LHS | DEFAULT_VALUE | ITER_REST | OBJECT_REST | TEMPLATELIT_STRING
            | TEMPLATELIT_SUB | STRING_KEY | GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF | COMPUTED_PROP
    )
}

/// NodeUtil.canBeSideEffected.
pub fn can_change(a: &Ast, n: Node, is_constant: &dyn Fn(Node) -> bool) -> bool {
    match a.token(n) {
        YIELD | CALL | OPTCHAIN_CALL | NEW | TAGGED_TEMPLATELIT | AWAIT | DYNAMIC_IMPORT => true,
        NAME => !a.has(n, flag::IS_CONSTANT_NAME) && !is_constant(n),
        GETPROP => {
            let owner = a.first(n);
            a.token(owner) != NAME || a.names.get(a.string(owner)) != b"Symbol"
        }
        GETELEM | OPTCHAIN_GETPROP | OPTCHAIN_GETELEM => true,
        FUNCTION => false,
        _ => a.children(n).any(|c| can_change(a, c, is_constant)),
    }
}
/// KNOWN_CONSTANTS.
pub fn is_known_constant(a: &Ast, n: Node) -> bool {
    matches!(a.names.get(a.string(n)), b"undefined" | b"Infinity" | b"NaN")
}

fn root_of(a: &Ast, n: Node) -> Node {
    let mut child = n;
    let mut n = a.parent(n);
    loop {
        let p = a.parent(n);
        match a.token(n) {
            EXPR_RESULT | IF | SWITCH | RETURN | THROW => {
                assert!(a.first(n) == child, "the expression of a statement");
                return n;
            }
            VAR | LET | CONST if !matches!(a.token(p), FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF) => return n,
            FOR if a.first(n) == child => return n,
            FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | DO | WHILE | SCRIPT | BLOCK | LABEL | CASE | SWITCH_BODY
            | DEFAULT_CASE | DEFAULT_VALUE | PARAM_LIST | CLASS => return Node::NULL,
            _ => {}
        }
        child = n;
        n = p;
    }
}

/// findInjectionPoint: the statement around, with its labels.
pub fn statement_of(a: &Ast, n: Node) -> Node {
    let mut n = root_of(a, n);
    while a.token(a.parent(n)) == LABEL {
        n = a.parent(n);
    }
    assert!(matches!(a.token(a.parent(n)), ROOT | SCRIPT | BLOCK | MODULE_BODY), "a list of statements");
    n
}

fn is_any_spread(t: Token) -> bool {
    matches!(t, ITER_SPREAD | OBJECT_SPREAD)
}

const TEMP: &str = "JSCompiler_temp$jscomp$";
const TEMP_CONST: &str = "JSCompiler_temp_const$jscomp$";
const RESULT: &str = "JSCompiler_inline_result$jscomp$";

impl Decomposer {
    fn is_constant(&self, a: &Ast, n: Node) -> bool {
        a.token(n) == NAME && (a.has(n, flag::IS_CONSTANT_NAME) || self.is_set_once(a, a.string(n)))
    }
    fn is_known(&self, s: Str) -> bool {
        self.known.get(s.0 as usize).is_some_and(|&x| x)
    }
    fn is_set_once(&self, a: &Ast, s: Str) -> bool {
        self.is_known(s)
            || self.variables.get(s.0 as usize).is_some_and(|&d| {
                !d.is_null()
                    && (a.flags(d) & (flag::INFERRED_CONST | flag::DECLARED_CONST | flag::IS_CONSTANT_NAME) != 0
                        || a.token(a.parent(d)) == CONST)
            })
            || self.constants.contains(&s)
    }
    fn is_temp(a: &Ast, n: Node) -> bool {
        a.token(n) == NAME && a.names.get(a.string(n)).starts_with(TEMP_CONST.as_bytes())
    }
    fn next(p: &mut Program, prefix: &str) -> Str {
        let s = format!("{prefix}{}", p.next_name);
        p.next_name += 1;
        p.ast.names.add(s.as_bytes())
    }

    /// isExpressionTreeUnsafe.
    fn is_unsafe(&self, p: &Program, n: Node, effects: bool) -> bool {
        let a = &p.ast;
        if is_any_spread(a.token(n)) && Self::is_temp(a, a.first(n)) {
            return false;
        }
        if !effects {
            return p.effects().may_have(n);
        }
        let parent = a.parent(n);
        let is_call = |n| {
            let f = a.first(n);
            matches!(a.token(n), CALL | OPTCHAIN_CALL)
                && match a.token(f) {
                    GETPROP | OPTCHAIN_GETPROP => a.names.get(a.string(f)) == b"call",
                    GETELEM | OPTCHAIN_GETELEM => {
                        a.token(a.last(f)) == STRINGLIT && a.names.get(a.string(a.last(f))) == b"call"
                    }
                    _ => false,
                }
        };
        if is_call(parent) || a.has(parent, flag::FREE_CALL) {
            let is_get = a.token(n) == GETPROP && a.names.get(a.string(n)) == b"call";
            let callee = if is_get { a.first(n) } else { n };
            if a.first(parent) == n
                && (Self::is_temp(a, callee) || a.token(callee) == NAME && self.is_known(a.string(callee)))
            {
                return false;
            }
        }
        // IE11 can't take window.location.assign without calling it.
        let is_get = |n, s: &[u8]| a.token(n) == GETPROP && a.names.get(a.string(n)) == s;
        if is_get(n, b"assign") && is_get(a.first(n), b"location") && p.is_name(a.first(a.first(n)), "window") {
            return false;
        }
        can_change(a, n, &|n| self.is_set_once(a, a.string(n)))
    }

    fn is_safe_assign(&self, p: &Program, n: Node, effects: bool) -> bool {
        let to = p.ast.first(n);
        p.ast.token(n) == ASSIGN
            && match p.ast.token(to) {
                NAME => true,
                GETPROP => !self.is_unsafe(p, p.ast.first(to), effects),
                GETELEM => {
                    !self.is_unsafe(p, p.ast.first(to), effects) && !self.is_unsafe(p, p.ast.last(to), effects)
                }
                _ => false,
            }
    }

    /// canExposeExpression.
    pub fn can_expose(&self, p: &Program, n: Node) -> Kind {
        let a = &p.ast;
        let root = root_of(a, n);
        if root.is_null() {
            return Kind::Undecomposable;
        }
        let mut needed = false;
        let mut effects = p.effects().may_have(n);
        let mut child = n;
        loop {
            let parent = a.parent(child);
            if a.is_name_declaration(parent) && a.first(parent) != child
                || a.token(parent) == TAGGED_TEMPLATELIT && !a.has(parent, flag::FREE_CALL)
            {
                return Kind::Undecomposable;
            }
            if parent == root {
                return if needed { Kind::Decomposable } else { Kind::Movable };
            }
            if is_conditional(a.token(parent)) {
                needed |= a.first(parent) != child;
            } else if !self.is_safe_assign(p, parent, effects) {
                let backwards = matches!(a.token(parent), DESTRUCTURING_LHS | ASSIGN | DEFAULT_VALUE)
                    && a.is_destructuring(a.first(parent));
                let mut c = if backwards { a.last(parent) } else { a.first(parent) };
                while !c.is_null() && c != child {
                    if self.is_unsafe(p, c, effects) {
                        effects = true;
                        needed = true;
                    }
                    c = match backwards {
                        true if c == a.first(parent) => Node::NULL,
                        true => a.previous(c),
                        false => a.next(c),
                    };
                }
                if needed && a.token(parent) == CALL && a.is_normal_get(a.first(parent)) {
                    return Kind::Decomposable;
                }
            }
            child = parent;
        }
    }

    /// maybeExposeExpression.
    pub fn expose(&mut self, p: &mut Program, n: Node) {
        for _ in 0..1000 {
            if self.can_expose(p, n) != Kind::Decomposable {
                return;
            }
            assert!(self.expose_once(p, n), "nothing exposed");
        }
        panic!("no end of exposing an expression");
    }

    fn expose_once(&mut self, p: &mut Program, n: Node) -> bool {
        let root = root_of(&p.ast, n);
        // findNonconditionalParent.
        let (mut top, mut c) = (n, n);
        while p.ast.parent(c) != root {
            let parent = p.ast.parent(c);
            if is_conditional(p.ast.token(parent)) && p.ast.first(parent) != c {
                top = parent;
            }
            c = parent;
        }
        let place = statement_of(&p.ast, top);
        let mut s = State { effects: p.effects().may_have(top), before: place };
        let mut done = false;
        let mut last = Node::NULL;
        let mut child = top;
        let mut parent = p.ast.parent(child);
        while parent != root {
            let first = p.ast.first(parent);
            if p.ast.token(parent) == ASSIGN {
                if !self.is_safe_assign(p, parent, s.effects) && first != child {
                    match p.ast.token(first) {
                        ARRAY_PATTERN | OBJECT_PATTERN => {}
                        GETELEM | GETPROP => done |= self.parts(p, p.ast.first(first), Node::NULL, &mut s),
                        t => panic!("an assignment to {t:?}"),
                    }
                }
            } else if p.ast.token(parent) == CALL && p.ast.is_normal_get(first) {
                if first != child {
                    done |= self.parts(p, p.ast.next(first), child, &mut s);
                }
                if self.is_unsafe(p, first, s.effects) && last != p.ast.first(first) {
                    s.effects = true;
                    self.rewrite_call(p, parent, &mut s);
                    done = true;
                }
            } else {
                done |= self.parts(p, first, child, &mut s);
            }
            last = child;
            child = parent;
            parent = p.ast.parent(child);
        }
        if top != n {
            let used = p.ast.token(p.ast.parent(top)) != EXPR_RESULT;
            Self::conditional(p, top, place, used);
            done = true;
        }
        done
    }

    /// decomposeSubExpressions, the last one first.
    fn parts(&mut self, p: &mut Program, mut n: Node, stop: Node, s: &mut State) -> bool {
        if n.is_null() || n == stop {
            return false;
        }
        let mut done = self.parts(p, p.ast.next(n), stop, s);
        match p.ast.token(n) {
            COMPUTED_PROP => {
                done |= self.parts(p, p.ast.second(n), stop, s);
                n = p.ast.first(n);
            }
            STRING_KEY | GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF | TEMPLATELIT_SUB => n = p.ast.first(n),
            ITER_SPREAD | OBJECT_SPREAD => {}
            t if !may_be_expression(t) => return done,
            _ => {}
        }
        if self.is_unsafe(p, n, s.effects) {
            s.effects = true;
            s.before = self.extract(p, n, s.before);
            done = true;
        }
        done
    }

    fn result(p: &mut Program, n: Node, used: bool, name: Str) -> Node {
        if !used {
            return n;
        }
        let to = p.name(name, p.color(n));
        let e = p.assign(to, n);
        p.at_tree(e, n)
    }

    /// extractConditional: `x ? y : z`, `x && y`, `x || y` as an `if`.
    fn conditional(p: &mut Program, n: Node, place: Node, used: bool) {
        let name = Self::next(p, TEMP);
        let t = p.ast.token(n);
        let parent = p.ast.parent(n);
        let x = p.take_first(n);
        let mut y = p.take_first(n);
        let z = if t == HOOK { p.take_first(n) } else { Node::NULL };
        let condition = if t == HOOK { x } else { Self::result(p, x, used, name) };
        let part = |p: &mut Program, e: Node| {
            let b = p.ast.make(BLOCK);
            p.at(b, n);
            if !e.is_null() {
                let e = Self::result(p, e, used, name);
                let e = p.statement(e);
                p.ast.add_back(b, e);
            }
            b
        };
        let otherwise = match t {
            HOOK => z,
            AND => Node::NULL,
            OR => std::mem::replace(&mut y, Node::NULL),
            _ => p.unsupported(n, "an expression with ?. or ??"),
        };
        let then = part(p, y);
        let new = p.node(IF, &[condition, then]);
        if !otherwise.is_null() {
            let b = part(p, otherwise);
            p.ast.add_back(new, b);
        }
        p.at(new, n);
        if used {
            let to = p.name(name, Color::NULL_OR_VOID);
            let var = p.node(VAR, &[to]);
            p.missing_at(var, n);
            p.ast.insert_before(var, place);
            p.ast.insert_after(new, var);
            let value = p.name(name, p.color(n));
            p.ast.replace(n, value);
        } else {
            p.ast.replace(parent, new);
        }
    }

    /// extractExpression: a variable for the value. Returns the first new statement.
    fn extract(&mut self, p: &mut Program, n: Node, place: Node) -> Node {
        let parent = p.ast.parent(n);
        let t = p.ast.token(parent);
        let is_target = is_assignment(t) && t != ASSIGN && p.ast.first(parent) == n;
        let mut first = Node::NULL;
        if is_target && p.ast.is_normal_get(n) {
            let parts: Vec<Node> = p.ast.children(n).collect();
            for c in parts {
                if p.ast.token(c) != STRINGLIT && !self.is_constant(&p.ast, c) {
                    let s = self.extract(p, c, place);
                    if first.is_null() {
                        first = s;
                    }
                }
            }
        }
        let name = Self::next(p, TEMP_CONST);
        let new = p.name(name, p.color(n));
        p.at(new, n);
        let value = if is_target {
            let right = p.ast.last(parent);
            let sum = p.colored(operator_of(t), p.color(parent), &[]);
            p.at(sum, parent);
            p.ast.set_token(parent, ASSIGN);
            p.ast.replace(right, sum);
            p.ast.add_back(sum, new);
            p.ast.add_back(sum, right);
            p.copy_tree(n)
        } else if is_any_spread(p.ast.token(n)) {
            let copy = p.copy(n);
            p.ast.add_back(copy, new);
            p.ast.replace(n, copy);
            let list = if t == OBJECTLIT {
                p.colored(OBJECTLIT, Color::TOP_OBJECT, &[n])
            } else {
                let c = p.colors.native(crate::colors::standard::ARRAY);
                p.colored(ARRAYLIT, c, &[n])
            };
            p.at(list, p.ast.first(n))
        } else {
            p.ast.replace(n, new);
            n
        };
        let to = p.name(name, p.color(value));
        p.at(to, value);
        let var = p.node(VAR, &[to]);
        p.at(var, value);
        p.ast.add_back(to, value);
        self.constants.insert(name);
        p.ast.insert_before(var, place);
        if first.is_null() { var } else { first }
    }

    /// rewriteCallExpression: `x.f()` as `f.call(x)`.
    fn rewrite_call(&mut self, p: &mut Program, call: Node, s: &mut State) {
        let first = p.ast.first(call);
        let var = self.extract(p, first, s.before);
        s.before = var;
        let f = p.copy(p.ast.first(var));
        if p.ast.has(call, flag::FREE_CALL) {
            return p.ast.replace(p.ast.first(call), f);
        }
        let this = p.ast.first(p.ast.first(p.ast.first(var)));
        let this = match p.ast.token(this) {
            THIS => p.copy(this),
            SUPER => {
                let n = p.colored(THIS, p.color(this), &[]);
                p.at(n, this)
            }
            _ => {
                let var = self.extract(p, this, s.before);
                s.before = var;
                p.copy(p.ast.first(var))
            }
        };
        p.take_first(call);
        p.add_front(call, this);
        let f = p.get(f, "call", Color::TOP_OBJECT);
        p.missing_at(f, call);
        p.add_front(call, f);
        p.ast.set(call, flag::FREE_CALL, false);
    }

    /// moveExpression.
    pub fn move_out(&mut self, p: &mut Program, n: Node) {
        let name = Self::next(p, RESULT);
        let place = statement_of(&p.ast, n);
        let color = p.color(n);
        let new = p.name(name, color);
        p.ast.replace(n, new);
        let to = p.name(name, color);
        p.at(to, n);
        let var = p.node(VAR, &[to]);
        p.at(var, n);
        p.ast.add_back(to, n);
        p.ast.insert_before(var, place);
        p.changed(var);
    }
}

/// getOpFromAssignmentOp.
pub fn operator_of(t: Token) -> Token {
    match t {
        ASSIGN_BITOR => BITOR,
        ASSIGN_BITXOR => BITXOR,
        ASSIGN_BITAND => BITAND,
        ASSIGN_LSH => LSH,
        ASSIGN_RSH => RSH,
        ASSIGN_URSH => URSH,
        ASSIGN_ADD => ADD,
        ASSIGN_SUB => SUB,
        ASSIGN_MUL => MUL,
        ASSIGN_EXPONENT => EXPONENT,
        ASSIGN_DIV => DIV,
        ASSIGN_MOD => MOD,
        ASSIGN_OR => OR,
        ASSIGN_AND => AND,
        ASSIGN_COALESCE => COALESCE,
        _ => panic!("no operator in {t:?}"),
    }
}
