//! CheckJSDoc. Everything but three rules about functions is about nodes with a comment, so this
//! looks at the kinds of all nodes in the order they were made, and does not walk.
//! JSC_JSDOC_IN_BLOCK_COMMENT is not in it: the compiler keeps no comments by default.
use super::{Known, Warning, pass};
use crate::jsdoc::{Doc, bit, prop};
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::token::Token::*;

struct Docs<'a> {
    a: &'a Ast,
    k: Known,
    externs_end: u32,
    renamed: Vec<Node>,
    out: Vec<Warning>,
}

pub fn check_jsdoc(a: &mut Ast, externs_end: u32, out: &mut Vec<Warning>) {
    let k = Known::new(a);
    let mut c = Docs { a, k, externs_end, renamed: vec![], out: vec![] };
    for n in (1..c.a.len() as u32).map(Node) {
        if let Some(d) = c.a.doc(n) {
            c.comment(n, d);
        }
        match c.a.token(n) {
            FUNCTION if c.a.has(n, flag::ARROW_FN) => {
                if c.a.best_doc(n).is_some_and(|d| c.a.docs.has(d, CLASS_KINDS)) {
                    c.warn(
                        "JSC_ARROW_FUNCTION_AS_CONSTRUCTOR",
                        n,
                        "Arrow functions cannot be used as constructors",
                    );
                }
            }
            ITER_REST if c.a.token(c.a.parent(n)) == PARAM_LIST => c.rest(n),
            DEFAULT_VALUE if c.a.token(c.a.parent(n)) == PARAM_LIST => c.default(n),
            _ => {}
        }
    }
    let Docs { renamed, out: found, .. } = c;
    // Nodes that were made but are not in the program have no place in it.
    out.extend(found.into_iter().filter(|w| is_in_type(&w.code) || a.is_in_program(w.node)));
    for n in renamed {
        let s = [b"UnrecognizedType_", a.names.get(a.string(n))].concat();
        let s = a.names.add(&s);
        a.set_string(n, s);
    }
}

fn is_in_type(code: &str) -> bool {
    code == "JSC_DEFAULT_PARAM_MUST_BE_MARKED_OPTIONAL"
}

const CLASS_KINDS: u64 = bit::CONSTRUCTOR | bit::INTERFACE | bit::RECORD;

impl Docs<'_> {
    fn warn(&mut self, code: &'static str, node: Node, text: impl Into<String>) {
        self.out.push(Warning { pass: pass::JSDOC, code, node, text: text.into() });
    }
    fn misplaced(&mut self, n: Node, what: &str, note: &str) {
        self.warn("JSC_MISPLACED_ANNOTATION", n, format!("Misplaced {what} annotation. {note}"));
    }

    fn comment(&mut self, n: Node, d: Doc) {
        const FUNCTION_KEYS: u64 = 1 << prop::RETURN_TYPE | 1 << prop::THIS_TYPE | 1 << prop::PARAMETERS;
        const MESSAGE: u64 = 1 << prop::DESCRIPTION | 1 << prop::MEANING | 1 << prop::ALTERNATE_MESSAGE_ID;
        const DECLARES: u64 = FUNCTION_KEYS
            | 1 << prop::ENUM_PARAMETER_TYPE
            | 1 << prop::IMPLEMENTED_INTERFACES
            | 1 << prop::BASE_TYPE
            | 1 << prop::VISIBILITY;
        const DECLARES_BITS: u64 = CLASS_KINDS
            | bit::DEFINE
            | bit::OVERRIDE
            | bit::EXPORT
            | bit::DEPRECATED
            | bit::IMPLICITCAST
            | bit::NOSIDEEFFECTS
            | bit::CONST;
        let a = self.a;
        let t = a.token(n);
        let (bits, keys) = (a.docs.bits(d), a.docs.keys(d));
        let has = |p: usize| keys >> p & 1 != 0;
        let in_externs = a.is_extern(n, self.externs_end);

        if has(prop::TYPE) {
            if !self.may_have_type(n, bits) {
                self.misplaced(n, "type", "Type annotations are not allowed here. Are you missing parentheses?");
            }
        } else if (bits & (bit::CONSTRUCTOR | bit::NOSIDEEFFECTS) != 0 || keys & FUNCTION_KEYS != 0)
            && !self.is_on_function(n, bits)
        {
            let text = "This JSDoc is not attached to a function node. Are you missing parentheses?";
            self.misplaced(n, "function", text);
        }
        if keys & MESSAGE != 0 {
            self.message(n, keys, in_externs);
        }
        if bits & bit::NOCOLLAPSE != 0 {
            self.no_collapse(n, in_externs);
        }
        if t == MEMBER_FUNCTION_DEF
            && (bits & CLASS_KINDS != 0
                || has(prop::BASE_TYPE)
                || !a.docs.list(d, prop::IMPLEMENTED_INTERFACES).is_empty()
                || !a.docs.list(d, prop::EXTENDED_INTERFACES).is_empty())
        {
            let text = "Class level JSDocs (@interface, @extends, etc.) are not allowed on class members";
            self.warn("JSC_DISALLOWED_MEMBER_JSDOC", n, text);
        }
        if !a.docs.list(d, prop::TEMPLATE_TYPE_NAMES).is_empty()
            && bits & (CLASS_KINDS | bit::NOSIDEEFFECTS) == 0
            && keys & FUNCTION_KEYS == 0
            && !(has(prop::TYPE) && a.token(a.docs.ty(d, prop::TYPE)) == FUNCTION)
            && !self.is_class_declaration(n)
            && self.function_of(n).is_null()
        {
            let text = "@template is only allowed in class, constructor, interface, function or method declarations";
            self.misplaced(n, "template", text);
        }
        if has(prop::TYPEDEF_TYPE) {
            self.typedef(n);
        }
        if !in_externs && !a.docs.list(d, prop::MODIFIES).is_empty() {
            self.warn("JSC_INVALID_MODIFIES_ANNOTATION", n, "@modifies may only appear in externs files.");
        }
        if bits & bit::ABSTRACT != 0 {
            self.abstract_(n, bits, has(prop::RETURN_TYPE));
        }
        if bits & bit::DEFINE != 0 && t == LET {
            let text = "variables annotated with @define may only be declared with VARs, ASSIGNs, or CONSTs";
            self.warn("JSC_INVALID_DEFINE_ON_LET", n, text);
        }
        if has(prop::SUPPRESSIONS) {
            self.suppress(n, d);
        }
        if bits & bit::IMPLICITCAST != 0 && !in_externs {
            // Java gives the message no argument.
            let text = "Illegal annotation on {0}. @implicitCast may only be used in externs.";
            self.warn("JSC_ILLEGAL_IMPLICIT_CAST", n, text);
        }
        if has(prop::CLOSURE_PRIMITIVE_ID) && !self.is_on_function(n, bits) {
            self.misplaced(n, "closurePrimitive", "must be on a function node");
        }
        if t == RETURN
            && !has(prop::TYPE)
            && !has(prop::TYPEDEF_TYPE)
            && (bits & DECLARES_BITS != 0 || keys & DECLARES != 0)
        {
            self.warn("JSC_JSDOC_ON_RETURN", n, "JSDoc annotations are not supported on return.");
        }
        if has(prop::TS_TYPES) && !self.is_on_function(n, bits) {
            let text = "Misplaced @tsType annotation. must be on a function node";
            self.warn("JSC_MISPLACED_TS_TYPE_ANNOTATION", n, text);
        }
        for root in a.docs.type_roots(d) {
            self.type_names(root);
        }
        if bits & bit::USED_VIA_DOT_CONSTRUCTOR != 0
            && !(t == FUNCTION && bits & bit::CONSTRUCTOR != 0)
            && !a.is_constructor_member(n, self.k.constructor)
        {
            self.misplaced(n, "usedViaDotConstructor", "must be on a constructor");
        }
        if bits & bit::LEGACY_NAMED_TS_EXPORT != 0 {
            let p = a.parent(n);
            let k = &self.k;
            if t != CALL
                || !(a.is_statement_call(p, &[k.module, k.goog]) || a.is_statement_call(p, &[k.provide, k.goog]))
            {
                self.misplaced(n, "@legacyNamedTsExport", "must be on a goog.module or goog.provide call");
            }
        }
    }

    /// validateTypeAnnotations.
    fn may_have_type(&self, n: Node, bits: u64) -> bool {
        let a = self.a;
        let p = a.parent(n);
        match a.token(n) {
            FUNCTION => a.is_declaration(n),
            NAME => {
                let is_assigned = || {
                    let d = a.declaring_parent(n);
                    a.token(d) == ASSIGN
                };
                a.is_lvalue(n) && !is_assigned()
            }
            ARRAY_PATTERN | OBJECT_PATTERN => a.token(p) == PARAM_LIST,
            CAST | EXPORT | STRING_KEY | GETTER_DEF | SETTER_DEF | MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF => true,
            VAR | LET | CONST => a.children(n).all(|c| a.token(c) != DESTRUCTURING_LHS),
            ASSIGN => {
                let lhs = a.first(n);
                a.token(p) == EXPR_RESULT
                    && (matches!(a.token(lhs), GETPROP | GETELEM) || a.is_name_of(lhs, self.k.exports))
            }
            GETPROP => a.token(p) == EXPR_RESULT && a.is_qualified_name(n),
            CALL => bits & bit::DEFINE != 0,
            _ => false,
        }
    }
    /// isJSDocOnFunctionNode.
    fn is_on_function(&self, n: Node, bits: u64) -> bool {
        let a = self.a;
        match a.token(n) {
            FUNCTION | GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF | STRING_KEY | COMPUTED_PROP | EXPORT
            | MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF => true,
            GETELEM | GETPROP => a.is_qualified_name(a.first(n)),
            VAR | LET | CONST | ASSIGN => {
                let value = super::closure::value_of(a, a.first(n));
                value.is_null() || a.token(value) != CLASS || bits & bit::CONSTRUCTOR != 0
            }
            _ => false,
        }
    }
    fn is_message(&self, n: Node) -> bool {
        let a = self.a;
        (a.token(n) == STRING_KEY || a.is_qualified_name(n))
            && a.has_string(n)
            && a.names.get(a.string(n)).starts_with(b"MSG_")
    }
    fn message(&mut self, n: Node, keys: u64, in_externs: bool) {
        let a = self.a;
        if keys & (1 << prop::MEANING | 1 << prop::ALTERNATE_MESSAGE_ID) == 0 {
            let file = &a.file_of(a.place(n)[0]).name;
            if file.ends_with(".closure.js") || file.ends_with(".tsx.cl.js") {
                return;
            }
        }
        let ok = match a.token(n) {
            ASSIGN | VAR | LET | CONST => self.is_message(a.first(n)),
            STRING_KEY => self.is_message(n),
            GETPROP => in_externs && self.is_message(n),
            _ => false,
        };
        if !ok {
            let text = "Misplaced message annotation. @desc, @meaning, and @alternateMessageId annotations should be \
                        only on message nodes.\nMessage constants must be prefixed with MSG_.";
            self.warn("JSC_MISPLACED_MSG_ANNOTATION", n, text);
        }
    }
    fn is_prototype_property(&self, n: Node) -> bool {
        let a = self.a;
        let of = a.first(n);
        a.token(n) == GETPROP && a.token(of) == GETPROP && a.string(of) == self.k.prototype
    }
    fn no_collapse(&mut self, n: Node, in_externs: bool) {
        let a = self.a;
        let p = a.parent(n);
        if in_externs {
            return self.misplaced(n, "nocollapse", "This JSDoc has no effect in externs.");
        }
        if (a.is_expr_assign(p) && self.is_prototype_property(a.first(a.first(p))))
            || (a.token(p) == CLASS_MEMBERS && !a.is_static(n))
        {
            let text = "This JSDoc has no effect on prototype properties and non-static fields.";
            self.misplaced(n, "nocollapse", text);
        }
        if a.token(n) == ASSIGN {
            let lhs = a.first(n);
            if a.is_qualified_name(lhs) && a.token(self.root_of(lhs)) != NAME {
                self.misplaced(n, "nocollapse", "This JSDoc has no effect.");
            }
        }
    }
    fn root_of(&self, mut n: Node) -> Node {
        while self.a.token(n) == GETPROP {
            n = self.a.first(n);
        }
        n
    }
    fn is_class_declaration(&self, n: Node) -> bool {
        let a = self.a;
        let of_name = |n: Node| !n.is_null() && a.token(n) == NAME && {
            let value = a.first(n);
            !value.is_null() && self.is_class_declaration(value)
        };
        match a.token(n) {
            CLASS => true,
            ASSIGN => a.token(a.last(n)) == CLASS,
            VAR | LET | CONST => of_name(a.first(n)),
            NAME => of_name(n),
            _ => false,
        }
    }
    /// getFunctionDecl, or null.
    fn function_of(&self, n: Node) -> Node {
        let a = self.a;
        let value = match a.token(n) {
            FUNCTION => return n,
            MEMBER_FUNCTION_DEF | GETTER_DEF | SETTER_DEF => return a.first(n),
            VAR | LET | CONST => a.first(a.first(n)),
            ASSIGN if a.is_qualified_name(a.first(n)) => a.last(n),
            COMPUTED_PROP => a.last(n),
            _ => Node::NULL,
        };
        if !value.is_null() && a.token(value) == FUNCTION { value } else { Node::NULL }
    }
    fn typedef(&mut self, n: Node) {
        let a = self.a;
        if self.is_class_declaration(n) {
            return self.misplaced(n, "typedef", "@typedef is not allowed on a class declaration.");
        }
        let lhs = if a.is_name_declaration(n) || a.token(n) == ASSIGN { a.first(n) } else { n };
        // An exported string has a name in Java too.
        if !a.is_qualified_name(lhs) {
            let text = "@typedef is only allowed on qualified name declarations. Did you mean @type?";
            self.misplaced(n, "typedef", text);
        } else if self.is_prototype_property(lhs) || a.token(self.root_of(lhs)) != NAME {
            let text = "@typedef is not allowed on instance or prototype properties. Did you mean @type?";
            self.misplaced(n, "typedef", text);
        }
    }
    /// validateAbstractJsDoc.
    fn abstract_(&mut self, n: Node, bits: u64, returns: bool) {
        const ONLY: &str = "only functions or non-static methods can be abstract";
        let a = self.a;
        let t = a.token(n);
        if self.is_class_declaration(n) {
            return;
        }
        if t == GETPROP {
            let p = a.parent(n);
            let block = a.parent(p);
            if !(a.token(a.first(n)) == THIS && returns) {
                let text = "abstract undeclared methods can only be written as class fields";
                self.misplaced(n, "@abstract", text);
            } else if a.token(p) != EXPR_RESULT || a.token(block) != BLOCK || a.token(a.parent(block)) != FUNCTION {
                let text = "abstract methods without an initializer must be declared in a constructor function.";
                self.misplaced(n, "@abstract", text);
            }
            return;
        }
        let f = self.function_of(n);
        let is_constructor = bits & bit::CONSTRUCTOR != 0;
        let text = if f.is_null() {
            ONLY
        } else if !is_constructor && !a.first(a.last(f)).is_null() {
            "function with a non-empty body cannot be abstract"
        } else if a.is_constructor_member(n, self.k.constructor) {
            "constructors cannot be abstract"
        } else if !is_constructor
            && !matches!(t, MEMBER_FUNCTION_DEF | STRING_KEY | COMPUTED_PROP | GETTER_DEF | SETTER_DEF)
            && !(a.is_expr_assign(a.grandparent(f)) && self.is_prototype_property(a.first(a.parent(f))))
        {
            ONLY
        } else if a.is_static(n) {
            "static methods cannot be abstract"
        } else {
            return;
        };
        self.misplaced(n, "@abstract", text);
    }
    fn suppress(&mut self, n: Node, d: Doc) {
        let a = self.a;
        let mut all = a.docs.suppressions(d);
        let Some(first) = all.next() else { return };
        let only = if all.all(|s| s == first) { first } else { Str(0) };
        let p = a.parent(n);
        let ok = match a.token(n) {
            FUNCTION | CLASS | VAR | LET | CONST | SCRIPT | MEMBER_FUNCTION_DEF | GETTER_DEF | SETTER_DEF
            | MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF => true,
            COMPUTED_PROP => a.token(a.last(n)) == FUNCTION,
            STRING_KEY => a.token(p) == OBJECTLIT,
            WITH => only == self.k.with,
            _ => false,
        };
        if !ok && only != self.k.missing_require && a.token(p) != EXPR_RESULT {
            let text = "@suppress annotation not allowed here. See \
                        https://github.com/google/closure-compiler/wiki/@suppress-annotations";
            self.warn("JSC_MISPLACED_SUPPRESS", n, text);
        }
    }
    /// A type can not have the name that the compiler gives a goog.module.
    fn type_names(&mut self, n: Node) {
        let a = self.a;
        if a.token(n) == STRINGLIT {
            let s = a.names.get(a.string(n));
            if s.starts_with(b"module$exports$") || s.starts_with(b"module$contents$") {
                self.renamed.push(n);
            }
        }
        for c in a.children(n) {
            self.type_names(c);
        }
    }

    fn rest(&mut self, n: Node) {
        let a = self.a;
        let list = a.parent(n);
        let target = a.first(n);
        let root = if let Some(d) = a.doc(target) {
            a.docs.ty(d, prop::TYPE)
        } else if let Some(d) = a.best_doc(a.parent(list)) {
            let params = a.docs.list(d, prop::PARAMETERS);
            let entry = if a.token(target) == NAME {
                params.chunks_exact(2).find(|e| e[0] == a.string(target).0)
            } else {
                let i = a.children(list).take_while(|&c| c != n).count();
                params.chunks_exact(2).nth(i)
            };
            entry.map_or(Node::NULL, |e| Node(e[1]))
        } else {
            return;
        };
        if !root.is_null() && a.token(root) != ITER_REST {
            let text = "Missing \"...\" in type annotation for rest parameter.";
            self.warn("JSC_BAD_REST_PARAMETER_ANNOTATION", n, text);
        }
    }
    fn default(&mut self, n: Node) {
        let a = self.a;
        let root = a.doc(a.first(n)).map_or(Node::NULL, |d| a.docs.ty(d, prop::TYPE));
        if !root.is_null() && a.token(root) != EQUALS {
            let text = "Inline JSDoc on default parameters must be marked as optional";
            self.warn("JSC_DEFAULT_PARAM_MUST_BE_MARKED_OPTIONAL", root, text);
        }
    }
}
