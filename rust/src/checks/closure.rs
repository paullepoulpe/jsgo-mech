//! ClosureCheckModule, CheckClosureImports and Es6CheckModule, for the walk they share.
use super::metadata::{Kind, Metadata, only_string};
use super::{Known, Warning, pass};
use crate::jsdoc::bit;
use crate::names::Str;
use crate::node::{Ast, Node};
use crate::token::Token::*;
use crate::walk::{Found, Visitor, Walk};
use rustc_hash::{FxHashMap, FxHashSet};

pub(super) struct Closure<'a> {
    k: Known,
    meta: &'a Metadata,
    js: Node,
    in_js: bool,
    /// The module of the file, or of the goog.loadModule in it.
    script: u32,
    module: u32,
    in_bundle: bool,
    /// For each function, module, field and static block around: whether it is a module.
    hoists: Vec<bool>,
    namespaces_seen: FxHashSet<Str>,
    /// ModuleInfo: the namespace of the goog.module, if this is one.
    info: Option<Str>,
    last: Option<Str>,
    imports: FxHashMap<Str, Node>,
    /// By name: whether an import starts with it.
    roots: Vec<bool>,
    short_names: FxHashSet<Str>,
    exports: FxHashMap<Str, Node>,
    pub out: Vec<Warning>,
}

#[derive(Clone, Copy, PartialEq)]
enum Import {
    Require,
    ForwardDeclare,
    RequireType,
    RequireDynamic,
}

impl<'a> Closure<'a> {
    pub fn new(k: Known, meta: &'a Metadata, js: Node) -> Self {
        Closure {
            k,
            meta,
            js,
            in_js: false,
            script: 0,
            module: 0,
            in_bundle: false,
            hoists: vec![],
            namespaces_seen: Default::default(),
            info: None,
            last: None,
            imports: Default::default(),
            roots: vec![],
            short_names: Default::default(),
            exports: Default::default(),
            out: vec![],
        }
    }
    fn warn(&mut self, pass: u8, code: &'static str, node: Node, text: impl Into<String>) {
        self.out.push(Warning { pass, code, node, text: text.into() });
    }
    fn check(&mut self, code: &'static str, node: Node, text: impl Into<String>) {
        self.warn(pass::MODULE, code, node, text);
    }
    fn import_warning(&mut self, code: &'static str, node: Node, text: impl Into<String>) {
        self.warn(pass::IMPORTS, code, node, text);
    }
    fn kind(&self) -> Kind {
        self.meta.modules[self.module as usize].kind
    }

    fn enter_module(&mut self, a: &mut Ast, m: u32) {
        let meta = self.meta;
        self.module = m;
        let m = &meta.modules[m as usize];
        self.namespaces_seen.extend(&m.namespaces);
        if self.in_js && m.kind.is_goog_module() {
            self.info = m.namespaces.first().copied();
            self.last = self.info.and_then(|s| a.names.parts(s)).map(|p| p.last);
        }
    }
    fn exit_module(&mut self, a: &mut Ast) {
        self.info = None;
        for (s, _) in self.imports.drain() {
            let root = a.names.parts(s).map_or(s, |p| p.root);
            self.roots[root.0 as usize] = false;
        }
        self.short_names.clear();
        self.exports.clear();
    }

    /// inModuleHoistScope.
    fn hoists_to_module(&self) -> bool {
        self.hoists.last() == Some(&true)
    }
}

impl Visitor for Closure<'_> {
    fn enter_scope(&mut self, w: &mut Walk) {
        let n = w.root();
        match w.ast.token(n) {
            FUNCTION => self.hoists.push(w.ast.is_module_root(&self.k, w.ast.last(n))),
            MODULE_BODY => self.hoists.push(true),
            MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF => self.hoists.push(false),
            BLOCK if w.ast.is_static_block(n) => self.hoists.push(false),
            _ => {}
        }
    }
    fn exit_scope(&mut self, w: &mut Walk) {
        let n = w.root();
        if matches!(w.ast.token(n), FUNCTION | MODULE_BODY | MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF)
            || w.ast.is_static_block(n)
        {
            self.hoists.pop();
        }
    }

    fn should_traverse(&mut self, w: &mut Walk, n: Node) -> bool {
        match w.ast.token(n) {
            ROOT if n == self.js => self.in_js = true,
            SCRIPT => {
                self.script = self.meta.by_script[&n];
                self.enter_module(w.ast, self.script);
            }
            BLOCK if w.ast.is_bundle_body(&self.k, n) => self.in_bundle = true,
            CALL if self.in_bundle && w.ast.is_qualified_as(w.ast.first(n), &[self.k.module, self.k.goog]) => {
                if let Some(&m) = only_string(w.ast, n).and_then(|s| self.meta.by_name.get(&s))
                    && m != self.module
                {
                    self.enter_module(w.ast, m);
                }
            }
            _ => {}
        }
        true
    }

    fn visit(&mut self, w: &mut Walk, n: Node) {
        let t = w.ast.token(n);
        match t {
            SCRIPT => self.exit_module(w.ast),
            BLOCK if self.in_bundle && w.ast.is_bundle_body(&self.k, n) => {
                self.exit_module(w.ast);
                self.in_bundle = false;
                self.module = self.script;
            }
            CALL if w.ast.token(w.ast.first(n)) == GETPROP => {
                if let Some(kind) = self.import_of(w.ast, n) {
                    self.import(w, n, kind);
                } else if w.ast.is_qualified_as(w.ast.first(n), &[self.k.get, self.k.module, self.k.goog]) {
                    self.module_get(w, n);
                }
            }
            _ => {}
        }
        if !self.in_js {
            return;
        }
        match t {
            THIS if self.hoists_to_module() => {
                self.warn(
                    pass::JSDOC,
                    "ES6_MODULE_REFERENCES_THIS",
                    n,
                    "The body of an ES6 module cannot reference this.",
                );
            }
            GETPROP | GETELEM if w.ast.token(w.ast.first(n)) == NAME => {
                let name = w.ast.string(w.ast.first(n));
                if let Found::Var(v) = w.var(name)
                    && w.ast.token(w.vars[v as usize].node) == IMPORT_STAR
                    && w.ast.is_lvalue(n)
                {
                    self.reassigned(w.ast, n, name);
                }
            }
            NAME => {
                let name = w.ast.string(n);
                if name.0 != 0
                    && let Found::Var(v) = w.var(name)
                    && let of = w.vars[v as usize].node
                    && of != n
                    && matches!(w.ast.token(w.ast.parent(of)), IMPORT | IMPORT_SPEC)
                    && w.ast.is_lvalue(n)
                    && !is_declared(w.ast, n)
                {
                    self.reassigned(w.ast, n, name);
                }
            }
            _ => {}
        }
        if self.info.is_none() {
            self.outside(w.ast, n);
        } else {
            self.inside(w, n);
        }
    }
}

impl Closure<'_> {
    fn reassigned(&mut self, a: &Ast, n: Node, name: Str) {
        let text = format!("Assignment to constant variable \"{}\".", a.names.text(name));
        self.warn(pass::JSDOC, "JSC_IMPORT_CANNOT_BE_REASSIGNED", n, text);
    }

    // --- CheckClosureImports

    fn import_of(&self, a: &Ast, call: Node) -> Option<Import> {
        let f = a.first(call);
        if !a.is_name_of(a.first(f), self.k.goog) {
            return None;
        }
        let s = a.string(f);
        let k = &self.k;
        Some(match () {
            _ if s == k.require => Import::Require,
            _ if s == k.forward_declare => Import::ForwardDeclare,
            _ if s == k.require_type => Import::RequireType,
            _ if s == k.require_dynamic => Import::RequireDynamic,
            _ => return None,
        })
    }

    fn module_get(&mut self, w: &mut Walk, n: Node) {
        const TOP: &str = "Its illegal to use a goog.module.get at the module top-level. Did you mean to use \
                           goog.require instead?";
        if self.hoists_to_module() {
            return self.import_warning("JSC_MODULE_USES_GOOG_MODULE_GET", n, TOP);
        }
        let a = &*w.ast;
        if !self.kind().is_module() && w.is_global() {
            let mut p = a.parent(n);
            while matches!(a.token(p), GETPROP | OPTCHAIN_GETPROP) {
                p = a.parent(p);
            }
            let to_global = match a.token(p) {
                NAME | DESTRUCTURING_LHS => true,
                ASSIGN => matches!(a.token(a.first(p)), NAME | OBJECT_PATTERN),
                _ => false,
            };
            if to_global {
                let text = "goog.module.get values should not be assigned to global variables.";
                self.import_warning("JSC_GOOG_MODULE_INVALID_GET_CALL_SCOPE", n, text);
            }
        }
        let Some(name) = only_string(a, n) else {
            let text = "goog.module.get parameter must be a string literal.";
            return self.import_warning("JSC_INVALID_CLOSURE_IMPORT_CALL", n, text);
        };
        if !self.meta.by_name.contains_key(&name) {
            return self.missing("JSC_MISSING_MODULE_OR_PROVIDE", a, n, name);
        }
        let p = a.parent(n);
        if a.token(p) == ASSIGN && a.token(a.first(p)) == NAME && self.kind().is_module() {
            let is_alias = match w.var(a.string(a.first(p))) {
                Found::Var(v) => {
                    let value = value_of(a, w.vars[v as usize].node);
                    !value.is_null()
                        && a.token(value) == CALL
                        && a.is_qualified_as(a.first(value), &[self.k.forward_declare, self.k.goog])
                        && a.token(a.last(value)) == STRINGLIT
                        && a.string(a.last(value)) == name
                }
                _ => false,
            };
            if !is_alias {
                self.import_warning("JSC_GOOG_MODULE_INVALID_GET_ALIAS", n, INVALID_ALIAS);
            }
        }
    }

    fn missing(&mut self, code: &'static str, a: &Ast, n: Node, name: Str) {
        let text = format!("Required namespace \"{}\" never defined.", a.names.text(name));
        self.import_warning(code, n, text);
    }

    /// checkImport.
    fn import(&mut self, w: &mut Walk, n: Node, kind: Import) {
        let at_top = self.hoists.is_empty() || w.ast.is_module_root(&self.k, w.root());
        let a = &*w.ast;
        let p = a.parent(n);
        let own = self.kind();
        let is_module = own.is_module();
        let is_alias = a.is_name_declaration(a.parent(p));
        if (!at_top || !(is_module || a.token(p) == EXPR_RESULT)) && kind != Import::RequireDynamic {
            let text = "Closure primitive methods (goog.provide, goog.require, goog.define, etc) must be called at \
                        file scope.";
            return self.import_warning("JSC_INVALID_CLOSURE_CALL_ERROR", n, text);
        }
        let call = match kind {
            Import::Require => "goog.require",
            Import::ForwardDeclare => "goog.forwardDeclare",
            Import::RequireType => "goog.requireType",
            Import::RequireDynamic => "goog.requireDynamic",
        };
        let Some(name) = only_string(a, n) else {
            let text = format!("{call} parameter must be a string literal.");
            return self.import_warning("JSC_INVALID_CLOSURE_IMPORT_CALL", n, text);
        };
        if is_module && is_alias {
            let d = a.parent(p);
            if !a.has_one_child(d) {
                let text = format!("There may only be one {call} per var/let/const declaration.");
                return self.import_warning("JSC_ONE_CLOSURE_IMPORT_PER_DECLARATION", n, text);
            }
            if kind != Import::ForwardDeclare {
                if a.token(d) == LET {
                    let text = "Module imports must be constant. Please use 'const' instead of 'let'.";
                    self.import_warning("JSC_LET_CLOSURE_IMPORT", n, text);
                } else if a.token(d) != CONST && own == Kind::Es6 {
                    let text =
                        format!("The left side of a {call} must use 'const' (not 'let' or 'var') in an ES module.");
                    self.import_warning("JSC_LHS_OF_CLOUSRE_IMPORT_MUST_BE_CONST_IN_ES_MODULE", n, text);
                }
            }
            let lhs = a.first(d);
            if a.token(lhs) == NAME {
                self.short_name(a, lhs, name, pass::IMPORTS);
            } else if kind == Import::ForwardDeclare {
                let text = format!("Cannot destructure the return value of {call}");
                self.import_warning("JSC_NO_CLOSURE_IMPORT_DESTRUCTURING", d, text);
            } else if !is_simple_pattern(a, lhs) {
                let text = format!("Destructuring {call} must be a simple object pattern.");
                self.import_warning("JSC_INVALID_CLOSURE_IMPORT_DESTRUCTURING", d, text);
            }
        }
        let Some(&other) = self.meta.by_name.get(&name) else {
            if kind != Import::ForwardDeclare {
                self.missing("JSC_MISSING_MODULE_OR_PROVIDE", a, n, name);
            } else if is_alias && is_module {
                self.missing("JSC_MISSING_MODULE_OR_PROVIDE_FOR_FORWARD_DECLARE", a, n, name);
            }
            return;
        };
        if kind == Import::Require {
            if !self.namespaces_seen.contains(&name) {
                let text = format!("Required namespace \"{}\" not provided yet.", a.names.text(name));
                self.import_warning("JSC_LATE_PROVIDE_ERROR", n, text);
            }
            if own == Kind::Es6 && self.meta.modules[other as usize].kind == Kind::Es6 {
                let text = "ES6 modules should import other ES6 modules rather than goog.require them.";
                self.import_warning("JSC_SHOULD_IMPORT_ES6_MODULE", n, text);
            }
        }
    }

    fn short_name(&mut self, a: &Ast, n: Node, namespace: Str, pass: u8) {
        let (short, long) = (a.names.text(a.string(n)), a.names.text(namespace));
        let last = &long[long.rfind('.').map_or(0, |i| i + 1)..];
        let (Some(c), Some(d)) = (short.chars().next(), last.chars().next()) else { return };
        if short == last || c.is_uppercase() == d.is_uppercase() {
            return;
        }
        let start: String = if c.is_uppercase() { c.to_lowercase().collect() } else { c.to_uppercase().collect() };
        let text = format!(
            "The capitalization of short name {short} is incorrect; it should be {start}{}.",
            &short[c.len_utf8()..]
        );
        self.warn(pass, "JSC_INCORRECT_SHORTNAME_CAPITALIZATION", n, text);
    }

    // --- ClosureCheckModule

    fn outside(&mut self, a: &Ast, n: Node) {
        let k = &self.k;
        let f = a.first(n);
        match a.token(n) {
            CALL if a.is_qualified_as(f, &[k.module, k.goog]) => {
                let text = "goog.module() call must be the first statement in a module.";
                self.check("JSC_GOOG_MODULE_IN_NON_MODULE", n, text);
            }
            CALL if a.is_qualified_as(f, &[k.provide, k.goog]) => {
                self.check(
                    "JSC_USE_OF_GOOG_PROVIDE",
                    n,
                    "goog.provide is deprecated in favor of goog.module.",
                );
            }
            EXPR_RESULT if a.is_statement_call(n, &[k.legacy, k.module, k.goog]) => {
                let text = "goog.module.declareLegacyNamespace may only be called in a goog.module.";
                self.check("JSC_DECLARE_LEGACY_NAMESPACE_IN_NON_MODULE", n, text);
            }
            _ => {}
        }
    }

    fn inside(&mut self, w: &mut Walk, n: Node) {
        if w.ast.doc(n).is_some() && !self.imports.is_empty() {
            self.types(w, n);
        }
        match w.ast.token(n) {
            CALL => self.module_call(w, n),
            ASSIGN => self.export(w, n),
            CLASS | FUNCTION if !w.ast.is_statement(n) => {}
            t @ (CLASS | FUNCTION | VAR | LET | CONST) => {
                let a = &*w.ast;
                if self.hoists_to_module()
                    && a.best_doc(n).is_some_and(|d| a.docs.has(d, bit::EXPORT))
                    && (t == CLASS || !is_in(a, n, CLASS))
                    && !is_in(a, n, OBJECTLIT)
                {
                    let text = "@export has no effect on top-level names in a goog.module. Consider using \
                                goog.exportSymbol instead.";
                    self.check("JSC_AT_EXPORT_IN_GOOG_MODULE", n, text);
                }
            }
            THIS if self.hoists_to_module() => {
                let text = "The body of a goog.module cannot reference this.";
                self.check("JSC_GOOG_MODULE_REFERENCES_THIS", n, text);
            }
            THROW if self.hoists_to_module() => {
                self.check("JSC_GOOG_MODULE_USES_THROW", n, "The body of a goog.module cannot use throw.");
            }
            NAME => {
                let s = w.ast.string(n);
                if s.0 != 0 && self.roots.get(s.0 as usize) == Some(&true) {
                    self.long_name(w, n);
                }
            }
            GETPROP => {
                let own = self.info.expect("in a module");
                // The last part of the names first: most are not the same.
                if Some(w.ast.string(n)) == self.last && w.ast.is_qualified_name(n) && w.ast.qualified_name(n) == own {
                    let text = "References to the global name of a module are not allowed. Perhaps you meant exports?";
                    self.check("JSC_REFERENCE_TO_MODULE_GLOBAL_NAME", n, text);
                }
            }
            _ => {}
        }
    }

    fn module_call(&mut self, w: &mut Walk, n: Node) {
        let k = self.k;
        let a = &*w.ast;
        let f = a.first(n);
        if a.token(f) != GETPROP {
            return;
        }
        let p = a.parent(n);
        if a.is_qualified_as(f, &[k.module, k.goog]) {
            let arg = a.second(n);
            let is_own = !arg.is_null() && a.token(arg) == STRINGLIT && Some(a.string(arg)) == self.info;
            if !is_own {
                let text = "There should only be a single goog.module() statement per file.";
                self.check("JSC_MULTIPLE_MODULES_IN_FILE", n, text);
            } else if a.token(p) != EXPR_RESULT || a.first(a.parent(p)) != p || !a.is_module_root(&k, a.parent(p)) {
                let text = "goog.module() call must be the first statement in a file.";
                self.check("JSC_GOOG_MODULE_MISPLACED", n, text);
            }
        } else if let Some(kind) = self.import_of(a, n)
            && kind != Import::RequireDynamic
        {
            self.require(w, n, kind);
        } else if a.is_qualified_as(f, &[k.get, k.module, k.goog]) {
            if self.hoists_to_module() {
                let text = "Its illegal to use a goog.module.get at the module top-level. Did you mean to use \
                            goog.require instead?";
                self.check("JSC_MODULE_USES_GOOG_MODULE_GET", n, text);
            }
        } else if a.is_qualified_as(f, &[k.legacy, k.module, k.goog]) {
            if !a.second(n).is_null() {
                let text = "goog.module.declareLegacyNamespace() takes no arguments";
                self.check("JSC_LEGACY_NAMESPACE_ARGUMENT", n, text);
            }
            if a.token(p) != EXPR_RESULT {
                let text = "goog.module.declareLegacyNamespace() does not return a value";
                return self.check("JSC_LEGACY_NAMESPACE_NOT_AT_TOP_LEVEL", n, text);
            }
            let before = a.children(a.parent(p)).take_while(|&c| c != p).last();
            if !before.is_some_and(|b| a.is_statement_call(b, &[k.module, k.goog])) {
                let text = "goog.module.declareLegacyNamespace() must be immediately after the goog.module(...); call";
                self.check("JSC_LEGACY_NAMESPACE_NOT_AT_TOP_LEVEL", n, text);
            }
        }
    }

    /// checkRequireCall. Java stops with an error if the argument is no string.
    fn require(&mut self, w: &mut Walk, n: Node, kind: Import) {
        let a = &*w.ast;
        let Some(name) = only_string(a, n) else { return };
        let p = a.parent(n);
        let d = match a.token(p) {
            EXPR_RESULT => {
                if !self.imports.contains_key(&name) {
                    self.add_import(w.ast, name, p);
                }
                return;
            }
            NAME | DESTRUCTURING_LHS => a.parent(p),
            AWAIT => {
                if !matches!(a.token(a.parent(p)), NAME | DESTRUCTURING_LHS) {
                    return;
                }
                a.grandparent(p)
            }
            _ => {
                let text = "goog.require() must be called at file scope.";
                return self.check("JSC_REQUIRE_NOT_AT_TOP_LEVEL", n, text);
            }
        };
        if a.token(d) == LET && kind != Import::ForwardDeclare {
            let text = "Module imports must be constant. Please use 'const' instead of 'let'.";
            self.check("JSC_LET_GOOG_REQUIRE", d, text);
        }
        if !a.has_one_child(d) {
            let text = "There may only be one goog.require() per var/let/const declaration.";
            return self.check("JSC_ONE_REQUIRE_PER_DECLARATION", d, text);
        }
        let lhs = a.first(d);
        if a.token(lhs) == DESTRUCTURING_LHS {
            if !is_simple_pattern(a, lhs) {
                let text = "Destructuring goog.require must be a simple object pattern.";
                self.check("JSC_INVALID_DESTRUCTURING_REQUIRE", d, text);
            }
            if kind == Import::ForwardDeclare {
                let text = "Cannot destructure a forward-declared type";
                self.check("JSC_INVALID_DESTRUCTURING_FORWARD_DECLARE", lhs, text);
            }
        } else if a.token(lhs) == NAME && !a.names.get(name).starts_with(b"google3.") {
            self.short_name(a, lhs, name, pass::MODULE);
        }
        self.add_import(w.ast, name, lhs);
        let mut names = vec![];
        w.ast.lhs_names(d, &mut names);
        for n in names {
            let s = w.ast.string(n);
            if !self.short_names.insert(s) {
                let text =
                    format!("Found multiple goog.require statements importing identifier '{}'.", w.ast.names.text(s));
                self.check("JSC_DUPLICATE_NAME_SHORT_REQUIRE", n, text);
            }
        }
    }
    fn add_import(&mut self, a: &mut Ast, name: Str, lhs: Node) {
        self.imports.insert(name, lhs);
        let root = a.names.parts(name).map_or(name, |p| p.root);
        if self.roots.len() <= root.0 as usize {
            self.roots.resize(a.names.len(), false);
        }
        self.roots[root.0 as usize] = true;
    }

    /// checkModuleExport.
    fn export(&mut self, w: &mut Walk, n: Node) {
        let k = self.k;
        let lhs = w.ast.first(n);
        let is_whole = w.ast.is_name_of(lhs, k.exports);
        let is_part = w.ast.token(lhs) == GETPROP && w.ast.is_name_of(w.ast.first(lhs), k.exports);
        if !is_whole && !is_part {
            return;
        }
        let name = w.ast.qualified_name(lhs);
        let at_top = w.ast.is_module_root(&k, w.root());
        let a = &*w.ast;
        if let Some(&old) = self.exports.get(&name) {
            let at = a.place(old)[0];
            let f = a.file_of(at);
            let line = f.line_column(at - f.base).0;
            // MessageFormat gets the number as a text.
            let text = format!("Name cannot be exported multiple times. Previous export on line {line}.");
            self.check("JSC_EXPORT_REPEATED_ERROR", n, text);
        }
        if is_whole || !self.exports.contains_key(&k.exports) {
            self.exports.insert(name, lhs);
            if !at_top {
                self.check("JSC_EXPORT_NOT_AT_MODULE_SCOPE", n, "Exports must be at the top-level of a module");
            } else if a.token(a.parent(n)) != EXPR_RESULT {
                self.check("JSC_EXPORT_NOT_A_STATEMENT", n, "Exports should be a statement.");
            }
        }
        if a.doc(n).is_some_and(|d| a.docs.has(d, bit::EXPORT)) {
            let mut script = n;
            while a.token(script) != SCRIPT {
                script = a.parent(script);
            }
            if !a.is_legacy_file(&k, script) {
                let text = "@export is not allowed here in a non-legacy goog.module. Consider using \
                            goog.exportSymbol instead.";
                self.check("JSC_AT_EXPORT_IN_NON_LEGACY_GOOG_MODULE", n, text);
            }
        }
    }

    /// The name at the start of a.b.c: asks for the whole name, then for the parts before.
    fn long_name(&mut self, w: &mut Walk, name: Node) {
        let mut n = name;
        while w.ast.token(w.ast.parent(n)) == GETPROP {
            n = w.ast.parent(n);
        }
        let own = self.info.expect("in a module");
        // Another part of the visit reports the name of the module itself.
        if w.ast.qualified_name(n) == own {
            return;
        }
        loop {
            let qname = w.ast.qualified_name(n);
            let p = w.ast.parent(n);
            let next = (w.ast.token(p) == GETPROP).then(|| w.ast.string(p));
            if !self.is_proper(w, n, qname, next, if next.is_some() { p } else { n }) || n == name {
                return;
            }
            n = w.ast.first(n);
        }
    }
    /// checkJSDoc.
    fn types(&mut self, w: &mut Walk, n: Node) {
        let d = w.ast.doc(n).expect("a comment");
        let mut stack: Vec<Node> = w.ast.docs.type_roots(d).collect();
        while let Some(n) = stack.pop() {
            stack.extend(w.ast.children(n));
            if w.ast.token(n) != STRINGLIT {
                continue;
            }
            let mut qname = w.ast.string(n);
            let mut next = None;
            loop {
                if !self.is_proper(w, n, qname, next, n) {
                    break;
                }
                let Some(p) = w.ast.names.parts(qname) else { break };
                (qname, next) = (p.owner, Some(p.last));
            }
        }
    }
    /// checkImproperReferenceToImport. `next` is the name after it, and `both` the node with both.
    fn is_proper(&mut self, w: &mut Walk, n: Node, qname: Str, next: Option<Str>, both: Node) -> bool {
        let Some(&lhs) = self.imports.get(&qname) else { return true };
        if w.ast.names.parts(qname).is_none() {
            let local = match w.var(qname) {
                Found::Nothing => false,
                Found::Arguments(_) => true,
                Found::Var(v) => w.vars[v as usize].scope != 0,
            };
            if local {
                return true;
            }
        }
        let a = &*w.ast;
        let mut short = None;
        if a.token(lhs) == NAME {
            short = Some((n, a.names.text(qname), a.string(lhs)));
        } else if a.token(lhs) == DESTRUCTURING_LHS
            && let Some(next) = next
            && a.token(a.first(lhs)) == OBJECT_PATTERN
            && let Some(key) = a.children(a.first(lhs)).find(|&c| {
                a.token(c) == STRING_KEY && a.string(c) == next && a.token(a.first(c)) == NAME
            })
        {
            let long = format!("{}.{}", a.names.text(qname), a.names.text(next));
            short = Some((both, long, a.string(a.first(key))));
        }
        if let Some((at, long, short)) = short {
            let text = format!(
                "Reference to fully qualified import name '{long}'. Please use the short name '{}' instead.",
                a.names.text(short)
            );
            self.check("JSC_REFERENCE_TO_SHORT_IMPORT_BY_LONG_NAME_INCLUDING_SHORT_NAME", at, text);
            return false;
        }
        if a.is_statement_call(lhs, &[self.k.forward_declare, self.k.goog]) {
            return true;
        }
        let text = format!(
            "Reference to fully qualified import name '{}'. Imports in goog.module should use the return value of \
             goog.require / goog.forwardDeclare instead.",
            a.names.text(qname)
        );
        self.check("JSC_REFERENCE_TO_FULLY_QUALIFIED_IMPORT_NAME", n, text);
        false
    }
}

const INVALID_ALIAS: &str = "goog.module.get should not be aliased.";

/// isValidDestructuringImport.
fn is_simple_pattern(a: &Ast, lhs: Node) -> bool {
    let p = a.first(lhs);
    a.token(p) == OBJECT_PATTERN
        && a.children(p).all(|c| a.token(c) == STRING_KEY && a.token(a.first(c)) == NAME)
}

fn is_in(a: &Ast, mut n: Node, t: crate::token::Token) -> bool {
    while !n.is_null() {
        if a.token(n) == t {
            return true;
        }
        n = a.parent(n);
    }
    false
}

/// isDeclarationLValue, for an lvalue.
fn is_declared(a: &Ast, n: Node) -> bool {
    matches!(
        a.token(a.declaring_parent(n)),
        VAR | LET | CONST | PARAM_LIST | IMPORT | CATCH | CLASS | FUNCTION
    )
}

/// getRValueOfLValue, or null.
pub(super) fn value_of(a: &Ast, n: Node) -> Node {
    let p = a.parent(n);
    match a.token(p) {
        DESTRUCTURING_LHS => a.next(n),
        VAR | LET | CONST | OBJECTLIT | CLASS_MEMBERS => a.last(n),
        FUNCTION | CLASS => p,
        _ if a.is_assignment(p) => a.next(n),
        _ => Node::NULL,
    }
}

