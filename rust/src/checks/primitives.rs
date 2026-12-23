//! ProcessClosurePrimitives: goog.inherits and X.base, goog.forwardDeclare, goog.addDependency,
//! goog.setCssNameMapping, goog.weakUsage, and what is wrong with a goog.provide. It finds on the
//! walk it shares, and changes the tree after it.
use super::metadata::{Kind, Metadata, only_string};
use super::{Known, Warning, pass};
use crate::jsdoc::prop;
use crate::names::Str;
use crate::node::{Ast, Node};
use crate::token::Token::*;
use crate::walk::{Visitor, Walk};
use rustc_hash::FxHashSet;

pub(super) struct Primitives<'a> {
    k: Known,
    meta: &'a Metadata,
    externs_end: u32,
    subclasses: FxHashSet<Str>,
    pub forward_declared: Vec<Str>,
    edits: Vec<Edit>,
    pub out: Vec<Warning>,
}

enum Edit {
    /// The call X.base(this, 'name', …): the function to call instead, and what it was.
    Base { call: Node, function: Str },
    Remove(Node),
}

impl<'a> Primitives<'a> {
    pub fn new(k: Known, meta: &'a Metadata, externs_end: u32) -> Self {
        Primitives {
            k,
            meta,
            externs_end,
            subclasses: Default::default(),
            forward_declared: vec![],
            edits: vec![],
            out: vec![],
        }
    }
    fn warn(&mut self, code: &'static str, node: Node, text: impl Into<String>) {
        self.out.push(Warning { pass: pass::PRIMITIVES, code, node, text: text.into() });
    }
    fn is_provided(&self, name: Str) -> bool {
        let m = self.meta.by_name.get(&name);
        m.is_some_and(|&m| self.meta.modules[m as usize].kind == Kind::Provide)
    }

    /// What the walk found to change.
    pub fn apply(&self, a: &mut Ast) {
        for e in &self.edits {
            match *e {
                Edit::Remove(call) => {
                    let zero = a.make_number(0.0);
                    a.set_place(zero, a.place(call));
                    a.replace(call, zero);
                }
                Edit::Base { call, function } => {
                    let callee = a.first(call);
                    let name = a.next(a.next(callee));
                    let new = a.make_qualified_name(function);
                    a.set_place_of_tree(new, a.place(callee));
                    a.replace(callee, new);
                    a.detach(name);
                }
            }
        }
    }
}

fn is_global_hoist(w: &Walk) -> bool {
    let mut s = w.scope;
    while s != 0 {
        let root = w.scopes[s as usize].root;
        if matches!(w.ast.token(root), FUNCTION | MODULE_BODY | MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF)
            || w.ast.is_static_block(root)
        {
            return false;
        }
        s = w.scopes[s as usize].parent;
    }
    true
}

impl Visitor for Primitives<'_> {
    fn visit(&mut self, w: &mut Walk, n: Node) {
        let a = &*w.ast;
        let first = a.first(n);
        match a.token(n) {
            CALL => {
                if a.token(first) == GETPROP {
                    if a.is_name_of(a.first(first), self.k.goog) {
                        self.goog_call(w, n);
                    }
                    if w.ast.string(first) == self.k.base {
                        self.base_call(w.ast, n);
                    }
                }
                self.rename_call(w.ast, n);
            }
            t @ (FUNCTION | CLASS) => {
                if a.token(first) == NAME
                    && self.is_provided(a.string(first))
                    && !a.is_extern(n, self.externs_end)
                    && a.is_declaration(n)
                    && is_global_hoist(w)
                {
                    // Java also prints the ModuleMetadata, with the tree of the file.
                    let name = a.names.text(a.string(first));
                    if t == CLASS {
                        let text = format!(
                            "\"{name}\" cannot be both provided and declared as a class. Try var {name} = class {{...}}"
                        );
                        self.warn("JSC_CLASS_NAMESPACE_ERROR", n, text);
                    } else {
                        let text = format!("\"{name}\" cannot be both provided and declared as a function.");
                        self.warn("JSC_FUNCTION_NAMESPACE_ERROR", n, text);
                    }
                }
            }
            EXPR_RESULT if a.token(first) == ASSIGN && a.doc(first).is_some() && a.is_qualified_name(a.first(first)) => {
                let name = a.first(first);
                self.initialized(w.ast, name, first, n);
            }
            VAR | CONST | LET if a.token(first) == NAME => self.initialized(w.ast, first, n, n),
            _ => {}
        }
    }
}

impl Primitives<'_> {
    /// checkPossibleGoogProvideInit.
    fn initialized(&mut self, a: &mut Ast, name: Node, with_doc: Node, n: Node) {
        let Some(d) = a.doc(with_doc) else { return };
        let mut t = a.docs.ty(d, prop::TYPE);
        if t.is_null() {
            return;
        }
        if a.token(t) == BANG {
            t = a.first(t);
        }
        if a.token(t) == STRINGLIT
            && a.string(t) == self.k.object
            && a.first(t).is_null()
            && !a.is_extern(n, self.externs_end)
            && {
                let name = a.qualified_name(name);
                self.is_provided(name)
            }
        {
            let text = "Provided symbol declared with type Object. This is rarely useful. For more information see \
                        https://github.com/google/closure-compiler/wiki/A-word-about-the-type-Object";
            self.warn("JSC_WEAK_NAMESPACE_TYPE", n, text);
        }
    }

    /// checkGoogFunctions.
    fn goog_call(&mut self, w: &mut Walk, n: Node) {
        let k = self.k;
        let method = w.ast.string(w.ast.first(n));
        if method == k.inherits {
            let sub = w.ast.second(n);
            if w.ast.child_count(n) == 3
                && w.ast.is_unscoped_name(sub)
                && w.ast.is_unscoped_name(w.ast.next(sub))
            {
                let name = w.ast.qualified_name(sub);
                self.subclasses.insert(name);
            }
        } else if method == k.add_dependency {
            if self.is_alone(w, n, "Closure primitive method goog.addDependency may not be aliased") {
                self.edits.push(Edit::Remove(n));
            }
        } else if method == k.set_css_name_mapping {
            self.css_names(w.ast, n);
        } else if method == k.forward_declare {
            let text = "Closure primitive method goog.forwardDeclare may not be aliased  outside a module (ES module, \
                        CommonJS module, or goog.module)";
            if self.is_alone(w, n, text) && w.ast.token(w.ast.parent(n)) == EXPR_RESULT {
                match only_string(w.ast, n) {
                    Some(s) => self.forward_declared.push(s),
                    None => self.warn("JSC_INVALID_FORWARD_DECLARE", n, "Malformed goog.forwardDeclare"),
                }
            }
        } else if method == k.weak_usage {
            let count = w.ast.child_count(n) - 1;
            const CODE: &str = "JSC_INVALID_GOOG_WEAK_USAGE";
            if count != 1 {
                let text = format!("goog.weakUsage call is invalid: should have exactly one argument, not {count}");
                self.warn(CODE, n, text);
            }
            if count >= 1 && !w.ast.is_qualified_name(w.ast.second(n)) {
                // Java also prints the node.
                let text = "goog.weakUsage call is invalid: argument should be a name or qualified name";
                self.warn(CODE, n, text);
            }
        }
    }
    /// validatePrimitiveCallWithMessage.
    fn is_alone(&mut self, w: &Walk, n: Node, aliased: &str) -> bool {
        let in_module = w.ast.is_module_root(&self.k, w.root());
        if !in_module && !is_global_hoist(w) {
            let text = "Closure primitive methods (goog.provide, goog.require, goog.define, etc) must be called at \
                        file scope.";
            self.warn("JSC_INVALID_CLOSURE_CALL_ERROR", n, text);
            return false;
        }
        if !in_module && w.ast.token(w.ast.parent(n)) != EXPR_RESULT {
            self.warn("JSC_CLOSURE_CALL_CANNOT_BE_ALIASED_ERROR", n, aliased);
            return false;
        }
        true
    }

    /// checkPropertyRenameCall.
    fn rename_call(&mut self, a: &Ast, n: Node) {
        let k = &self.k;
        let f = a.first(n);
        let is_known = match a.token(f) {
            NAME => a.string(f) == k.rename_property || a.string(f) == k.object_property_mangled,
            GETPROP => a.is_qualified_as(f, &[k.object_property, k.reflect, k.goog]),
            _ => false,
        };
        if !is_known {
            return;
        }
        let name = if a.token(f) == NAME { a.names.text(a.string(f)) } else { "goog.reflect.objectProperty".into() };
        const CODE: &str = "JSC_INVALID_RENAME_FUNCTION";
        if !matches!(a.child_count(n), 2 | 3) {
            self.warn(CODE, n, format!("{name} call is invalid: Must be called with 1 or 2 arguments."));
        }
        let arg = a.next(f);
        if arg.is_null() || a.token(arg) != STRINGLIT {
            self.warn(CODE, n, format!("{name} call is invalid: The first argument must be a string literal."));
        } else if a.names.get(a.string(arg)).contains(&b'.') {
            self.warn(CODE, n, format!("{name} call is invalid: The first argument must not be a property path."));
        }
    }

    // --- X.base(this, 'method', …)

    fn bad_base(&mut self, a: &Ast, n: Node, class: Option<Str>, text: &str) {
        let class = class.map_or("null".into(), |c| a.names.text(c));
        self.warn("JSC_BASE_CLASS_ERROR", n, format!("incorrect use of {class}.base: {text}"));
    }

    fn base_call(&mut self, a: &mut Ast, n: Node) {
        const IN_CLASS: &str = "base method is not allowed in ES6 class. Use super instead.";
        let owner = a.first(a.first(n));
        if !a.is_unscoped_name(owner) {
            return;
        }
        let base = a.qualified_name(owner);
        let mut f = n;
        while !f.is_null() && a.token(f) != FUNCTION {
            f = a.parent(f);
        }
        let mut class = n;
        while !class.is_null() && a.token(class) != CLASS_MEMBERS {
            class = a.parent(class);
        }
        if !class.is_null() {
            class = a.parent(class);
        }
        let name = if f.is_null() { Node::NULL } else { name_node(a, f) };
        if name.is_null() || !a.is_unscoped_name(name) {
            if self.subclasses.contains(&base) {
                self.bad_base(a, n, Some(base), "Could not find enclosing method.");
            } else if !class.is_null() {
                let own = a.first(class);
                if a.is_name_of(own, base) || a.is_name_of(a.next(own), base) {
                    let shown = if a.token(own) == NAME { a.string(own) } else { Str(0) };
                    self.bad_base(a, n, Some(shown), IN_CLASS);
                }
            }
            return;
        }
        if !class.is_null() {
            return self.bad_base(a, n, None, IN_CLASS);
        }
        let enclosing = a.qualified_name(name);
        let text = a.names.text(enclosing);
        let base_text = a.names.text(base);
        let within = format!("Must be used within {base_text} methods");
        let is_method = text.contains(".prototype.");
        if !is_method {
            if enclosing != base {
                if self.subclasses.contains(&base) {
                    self.bad_base(a, n, Some(base), &within);
                }
                return;
            }
        } else if !self.subclasses.contains(&base) {
            let text = format!(
                "potentially incorrect use of {base_text}.base: base used outside a known Closure subclass, in: \
                 {base_text}\nIf {base_text} is actually a Closure subclass, the compiler is unable to statically \
                 determine this. This can happen when calling .base off of some import or other alias of the original \
                 Closure subclass, such as from a goog.require in another file. Instead of using .base, rewrite this \
                 call as ParentClass.prototype.method.call(this)\nNote: if this .base method is not on a Closure \
                 subclass, this error is a false positive. Suppress with /** @suppress {{closureClassChecks}} */"
            );
            return self.warn("JSC_POSSIBLE_BASE_CLASS_ERROR", n, text);
        }
        let mut class_name = Str(0);
        if is_method {
            let of = a.first(a.first(name));
            if a.is_unscoped_name(of) {
                class_name = a.qualified_name(of);
            }
            if class_name != base {
                return self.bad_base(a, n, Some(base), &within);
            }
        } else {
            let p = a.parent(name);
            let above = superclass(a, &self.k, if a.token(p) == ASSIGN { a.parent(p) } else { p });
            if above.is_null() {
                return;
            }
            class_name = a.qualified_name(above);
        }
        let this = a.second(n);
        if this.is_null() || a.token(this) != THIS {
            return self.bad_base(a, n, Some(base), "First argument must be 'this'.");
        }
        let arg = a.next(this);
        let arg = (!arg.is_null() && a.token(arg) == STRINGLIT).then(|| a.names.text(a.string(arg)));
        let above = a.names.text(class_name);
        let function = if is_method {
            let Some(method) = arg else {
                return self.bad_base(a, n, Some(base), "Second argument must name a method.");
            };
            if !text.ends_with(&format!(".prototype.{method}")) {
                return self.bad_base(a, n, Some(base), &format!("Enclosing method does not match {method}"));
            }
            format!("{above}.superClass_.{method}.call")
        } else {
            if arg.as_deref() != Some("constructor") {
                return self.bad_base(a, n, Some(base), "Second argument must be 'constructor'.");
            }
            format!("{above}.call")
        };
        let function = a.names.add(function.as_bytes());
        self.edits.push(Edit::Base { call: n, function });
    }

    // --- goog.setCssNameMapping

    fn css_names(&mut self, a: &Ast, n: Node) {
        let f = a.first(n);
        let map = a.next(f);
        const METHOD: &str = "method \"goog.setCssNameMapping\"";
        if map.is_null() {
            return self.warn("JSC_NULL_ARGUMENT_ERROR", f, format!("{METHOD} called without an argument"));
        }
        if a.token(map) != OBJECTLIT {
            let text = format!("{METHOD} expected an object literal argument");
            return self.warn("JSC_EXPECTED_OBJECTLIT_ERROR", f, text);
        }
        let style = a.next(map);
        if !style.is_null() {
            if a.token(style) != STRINGLIT {
                return self.warn("JSC_EXPECTED_STRING_ERROR", f, format!("{METHOD} expected a string argument"));
            }
            if !a.next(style).is_null() {
                let text = format!("{METHOD} called with more than one argument");
                return self.warn("JSC_TOO_MANY_ARGUMENTS_ERROR", f, text);
            }
        }
        let mut names: Vec<(String, String)> = vec![];
        for key in a.children(map) {
            let value = a.first(key);
            if a.token(key) != STRING_KEY || a.token(value) != STRINGLIT {
                let text = "goog.setCssNameMapping only takes an object literal with string values";
                return self.warn("JSC_NON_STRING_PASSED_TO_SET_CSS_NAME_MAPPING_ERROR", n, text);
            }
            let (key, value) = (a.names.text(a.string(key)), a.names.text(a.string(value)));
            match names.iter_mut().find(|e| e.0 == key) {
                Some(e) => e.1 = value,
                None => names.push((key, value)),
            }
        }
        let style = if style.is_null() { "BY_PART".into() } else { a.names.text(a.string(style)) };
        let mut wrong = vec![];
        if style == "BY_PART" {
            wrong.extend(names.iter().map(|e| &e.0).filter(|k| k.contains('-') && !k.starts_with("--")).cloned());
        } else if style == "BY_WHOLE" {
            for (b, new_b) in names.iter().filter(|e| e.0.encode_utf16().count() <= 10) {
                for (c, new_c) in &names {
                    let whole = format!("{c}-{b}");
                    let new = names.iter().find(|e| e.0 == whole).map(|e| &e.1);
                    if new.is_some_and(|new| *new != format!("{new_c}-{new_b}")) {
                        wrong.push(format!("map({whole}) != map({c})-map({b})"));
                    }
                }
            }
        } else {
            let text = format!("Invalid CSS name map style {style}");
            return self.warn("JSC_INVALID_CSS_NAME_MAP_STYLE_ERROR", n, text);
        }
        if !wrong.is_empty() {
            let text = format!("Invalid entries in css renaming map: [{}]", wrong.join(", "));
            self.warn("INVALID_CSS_RENAMING_MAP", n, text);
        }
    }
}

/// getNameNode of a function, or null.
fn name_node(a: &Ast, f: Node) -> Node {
    let p = a.parent(f);
    match a.token(p) {
        NAME => p,
        ASSIGN => {
            let lhs = a.first(p);
            if a.is_qualified_name(lhs) { lhs } else { Node::NULL }
        }
        _ => {
            let name = a.first(f);
            if a.string(name) == Str(0) { Node::NULL } else { name }
        }
    }
}

/// findGoogInheritsCall: the superclass in the call after the constructor, or null.
fn superclass(a: &Ast, k: &Known, constructor: Node) -> Node {
    let mut n = a.next(constructor);
    while !n.is_null() && (a.token(n) == EMPTY || a.is_expr_assign(n)) {
        n = a.next(n);
    }
    if a.is_statement_call(n, &[k.inherits, k.goog]) {
        let last = a.last(a.first(n));
        if a.is_qualified_name(last) {
            return last;
        }
    }
    Node::NULL
}
