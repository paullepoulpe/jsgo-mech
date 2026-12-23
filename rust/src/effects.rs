//! AstAnalyzer: whether it matters that an expression runs.
use crate::colors::Color;
use crate::node::{Ast, Node, flag};
use crate::purity::has_only_local_arguments;
use crate::token::Token::{self, *};
use crate::util::is_assignment;

pub fn is_simple_operator(t: Token) -> bool {
    matches!(
        t,
        ADD | BITAND | BITNOT | BITOR | BITXOR | COMMA | DIV | EQ | EXPONENT | GE | GT | IN | INSTANCEOF | LE | LSH
            | LT | MOD | MUL | NE | NOT | RSH | SHEQ | SHNE | SUB | TYPEOF | VOID | POS | NEG | URSH
    )
}

/// The global functions and constructors of the language, `Math` and `toString` do nothing else.
/// Regular expressions can: `regexps` says that nobody looks at the global properties of RegExp.
#[derive(Clone, Copy)]
pub struct Effects<'a> {
    pub ast: &'a Ast,
    pub regexps: bool,
    /// By node; empty before there are colors.
    pub colors: &'a [Color],
}

impl Effects<'_> {
    /// nodeTypeMayHaveSideEffects: the node alone, without its children.
    pub fn may_have_itself(self, n: Node) -> bool {
        let a = self.ast;
        match a.token(n) {
            DELPROP | DEC | INC | YIELD | THROW | AWAIT | DYNAMIC_IMPORT | FOR_IN | FOR_OF | FOR_AWAIT_OF
            | DESTRUCTURING_LHS => true,
            OPTCHAIN_CALL | CALL | TAGGED_TEMPLATELIT => self.call(n),
            NEW => self.construct(n),
            NAME => !a.first(n).is_null(),
            ITER_REST => a.token(a.parent(n)) != PARAM_LIST,
            ITER_SPREAD => !matches!(a.token(a.first(n)), ARRAYLIT | STRINGLIT | TEMPLATELIT),
            t => is_assignment(t),
        }
    }

    /// mayHaveSideEffects.
    pub fn may_have(self, n: Node) -> bool {
        let a = self.ast;
        match a.token(n) {
            THROW | YIELD | AWAIT | FOR_AWAIT_OF | FOR_OF | FOR_IN | VAR | LET | CONST | EXPORT | DYNAMIC_IMPORT => true,
            SUPER | GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF => false,
            ITER_REST => a.token(a.parent(n)) != PARAM_LIST || self.children(n),
            ITER_SPREAD => {
                !matches!(a.token(a.first(n)), ARRAYLIT | STRINGLIT | TEMPLATELIT) || self.children(n)
            }
            NAME => !a.first(n).is_null(),
            FUNCTION => a.is_declaration(n),
            COMPUTED_PROP => match a.token(a.parent(n)) {
                CLASS_MEMBERS => self.may_have(a.first(n)),
                OBJECT_PATTERN if a.token(a.last(a.parent(n))) == OBJECT_REST => true,
                _ => self.children(n),
            },
            MEMBER_FIELD_DEF => a.has(n, flag::STATIC_MEMBER) && self.children(n),
            COMPUTED_FIELD_DEF => {
                let (name, value) = (a.first(n), a.second(n));
                self.may_have(name)
                    || (a.has(n, flag::STATIC_MEMBER) && !value.is_null() && self.may_have(value))
            }
            CLASS => a.is_declaration(n) || self.may_have(a.second(n)) || self.may_have(a.last(n)),
            NEW => self.construct(n) || self.children(n),
            CALL | OPTCHAIN_CALL | TAGGED_TEMPLATELIT => self.call(n) || self.children(n),
            STRING_KEY => {
                let p = a.parent(n);
                (a.token(p) == OBJECT_PATTERN && a.token(a.last(p)) == OBJECT_REST) || self.children(n)
            }
            OBJECTLIT | ARRAYLIT | REGEXP | OBJECT_REST | OBJECT_SPREAD | CAST | AND | BLOCK | ROOT | EXPR_RESULT
            | HOOK | IF | CLASS_MEMBERS | PARAM_LIST | DEFAULT_VALUE | NUMBER | BIGINT | OR | COALESCE | THIS | TRUE
            | FALSE | NULL | STRINGLIT | SWITCH | TEMPLATELIT_SUB | TRY | EMPTY | TEMPLATELIT | TEMPLATELIT_STRING
            | GETELEM | OPTCHAIN_GETELEM | GETPROP | OPTCHAIN_GETPROP => self.children(n),
            t if is_simple_operator(t) => self.children(n),
            t if is_assignment(t) => self.assignment(n),
            _ => true,
        }
    }
    /// mayEffectMutableState: making an object counts as well.
    pub fn may_change_state(self, n: Node) -> bool {
        let a = self.ast;
        let makes = |n| matches!(a.token(n), OBJECTLIT | ARRAYLIT | REGEXP | FUNCTION | CLASS | NEW);
        self.may_have(n) || a.any(n, &makes, &|_| true)
    }
    fn children(self, n: Node) -> bool {
        self.ast.children(n).any(|c| self.may_have(c))
    }

    /// checkAssignmentForChangeState.
    fn assignment(self, n: Node) -> bool {
        let a = self.ast;
        let target = a.first(n);
        if a.token(target) == NAME || self.may_have(target) || self.may_have(a.last(n)) {
            return true;
        }
        if !a.is_normal_get(target) {
            return !a.is_literal(target);
        }
        let mut owner = a.first(target);
        if a.is_local_value(owner) {
            return false;
        }
        while a.is_normal_get(owner) {
            owner = a.first(owner);
        }
        !a.is_literal(owner)
    }

    /// functionCallHasSideEffects.
    pub fn call(self, n: Node) -> bool {
        let a = self.ast;
        let callee = a.first(n);
        let param = a.next(callee);
        let name = |n| a.names.get(a.string(n));
        let one = param.is_null();
        if self.changes_only_arguments(n) {
            return false;
        }
        match a.token(callee) {
            NAME => !matches!(
                name(callee),
                b"Object" | b"Array" | b"String" | b"Number" | b"BigInt" | b"Boolean" | b"RegExp" | b"Error" | b"Symbol"
            ),
            GETPROP | OPTCHAIN_GETPROP => {
                let method = name(callee);
                let owner = a.first(callee);
                match method {
                    b"valueOf" if one => return false,
                    b"toString" if one || a.next(param).is_null() => return false,
                    _ => {}
                }
                if a.flags(n) | flag::NO_THIS_CHANGE == a.flags(n) | flag::NO_EFFECTS && a.is_local_value(owner) {
                    return false;
                }
                if a.token(callee) == GETPROP && a.token(owner) == NAME && name(owner) == b"Math" {
                    match method {
                        b"abs" | b"acos" | b"acosh" | b"asin" | b"asinh" | b"atan" | b"atanh" | b"atan2" | b"cbrt"
                        | b"ceil" | b"cos" | b"cosh" | b"exp" | b"expm1" | b"floor" | b"hypot" | b"log" | b"log10"
                        | b"log1p" | b"log2" | b"max" | b"min" | b"pow" | b"round" | b"sign" | b"sin" | b"sinh"
                        | b"sqrt" | b"tan" | b"tanh" | b"trunc" => return false,
                        b"random" => return !one,
                        _ => {}
                    }
                }
                if self.regexps {
                    let of_string = matches!(method, b"match" | b"replace" | b"search" | b"split");
                    if a.token(owner) == REGEXP && matches!(method, b"test" | b"exec") {
                        return false;
                    }
                    let is_string = a.token(owner) == STRINGLIT || self.colors.get(owner.0 as usize) == Some(&Color::STRING);
                    if is_string && of_string && !one {
                        return match a.token(param) {
                            STRINGLIT => false,
                            REGEXP if method == b"replace" => a.token(a.next(param)) != STRINGLIT,
                            REGEXP => false,
                            _ => true,
                        };
                    }
                }
                true
            }
            _ => true,
        }
    }

    /// Nothing at all, or arguments that nobody else knows of.
    fn changes_only_arguments(self, n: Node) -> bool {
        let f = self.ast.flags(n);
        let all = f & flag::NO_EFFECTS == flag::NO_EFFECTS;
        all || f | flag::NO_ARGUMENT_CHANGE == f | flag::NO_EFFECTS && has_only_local_arguments(self.ast, n)
    }

    /// constructorCallHasSideEffects.
    pub fn construct(self, n: Node) -> bool {
        if self.changes_only_arguments(n) {
            return false;
        }
        let f = self.ast.first(n);
        self.ast.token(f) != NAME
            || !matches!(
                self.ast.names.get(self.ast.string(f)),
                b"Array" | b"Date" | b"Error" | b"Object" | b"RegExp" | b"XMLHttpRequest"
            )
    }
}

impl Ast {
    /// isImmutableValue.
    pub fn is_immutable(&self, n: Node) -> bool {
        match self.token(n) {
            STRINGLIT | NUMBER | BIGINT | NULL | TRUE | FALSE => true,
            CAST | NOT | VOID | NEG => self.is_immutable(self.first(n)),
            NAME => matches!(self.names.get(self.string(n)), b"undefined" | b"Infinity" | b"NaN"),
            TEMPLATELIT => {
                self.children(n).all(|c| self.token(c) != TEMPLATELIT_SUB || self.is_immutable(self.first(c)))
            }
            _ => false,
        }
    }
    /// isLiteralValue, with functions.
    pub fn is_literal(&self, n: Node) -> bool {
        self.is_literal_value(n, true)
    }
    /// isLiteralValue. A function counts if `functions`.
    pub fn is_literal_value(&self, n: Node, functions: bool) -> bool {
        match self.token(n) {
            CAST => self.is_literal_value(self.first(n), functions),
            ARRAYLIT => self.children(n).all(|c| self.token(c) == EMPTY || self.is_literal_value(c, functions)),
            REGEXP => self.children(n).all(|c| self.is_literal_value(c, functions)),
            OBJECTLIT => self.children(n).all(|c| match self.token(c) {
                // Java goes on from one kind to the next one here.
                MEMBER_FUNCTION_DEF | GETTER_DEF | SETTER_DEF | COMPUTED_PROP => {
                    self.is_literal_value(self.first(c), functions) && self.is_literal_value(self.last(c), functions)
                }
                _ => self.is_literal_value(self.first(c), functions),
            }),
            FUNCTION => functions && !self.is_declaration(n),
            TEMPLATELIT => {
                self.children(n).all(|c| self.token(c) != TEMPLATELIT_SUB || self.is_literal_value(self.first(c), functions))
            }
            _ => self.is_immutable(n),
        }
    }
    /// evaluatesToLocalValue.
    pub fn is_local_value(&self, n: Node) -> bool {
        match self.token(n) {
            ASSIGN => self.is_immutable(self.last(n)),
            COMMA => self.is_local_value(self.last(n)),
            AND | OR | COALESCE => self.is_local_value(self.first(n)) && self.is_local_value(self.last(n)),
            HOOK => self.is_local_value(self.second(n)) && self.is_local_value(self.last(n)),
            CAST => self.is_local_value(self.first(n)),
            NAME => self.is_immutable(n),
            CALL | OPTCHAIN_CALL => {
                let f = self.first(n);
                let name = match self.token(f) {
                    GETPROP | OPTCHAIN_GETPROP => f,
                    GETELEM | OPTCHAIN_GETELEM if self.token(self.last(f)) == STRINGLIT => self.last(f),
                    _ => return false,
                };
                self.names.get(self.string(name)) == b"toString"
            }
            DYNAMIC_IMPORT | DELPROP | INC | DEC | CLASS | FUNCTION | REGEXP | EMPTY | ARRAYLIT | OBJECTLIT
            | TEMPLATELIT => true,
            NEW => self.flags(n) | flag::NO_THIS_CHANGE == self.flags(n) | flag::NO_EFFECTS,
            THIS | SUPER | GETELEM | GETPROP | OPTCHAIN_GETELEM | OPTCHAIN_GETPROP | TAGGED_TEMPLATELIT
            | ITER_SPREAD | OBJECT_SPREAD | NEW_TARGET | YIELD | AWAIT | ASSIGN_OR | ASSIGN_AND | ASSIGN_COALESCE => {
                false
            }
            _ => true,
        }
    }
}
