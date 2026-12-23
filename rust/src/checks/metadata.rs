//! GatherModuleMetadata: what each file is, and which one has a namespace. Java walks through the
//! program for it; here one look at the kinds of all nodes finds the few that matter.
use super::{Known, Warning, pass};
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::token::Token::*;
use crate::util::is_js_identifier;
use crate::walk::{Found, Visitor, Walk};
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Script,
    Provide,
    Module,
    Legacy,
    Es6,
}

impl Kind {
    pub fn is_goog_module(self) -> bool {
        matches!(self, Kind::Module | Kind::Legacy)
    }
    pub fn is_module(self) -> bool {
        self.is_goog_module() || self == Kind::Es6
    }
    fn text(self) -> &'static str {
        match self {
            Kind::Script => "a script file that does not contain a goog.provide",
            Kind::Provide => "a script file that contains at least one goog.provide",
            Kind::Module | Kind::Legacy => "a goog.module",
            Kind::Es6 => "an ES6 module",
        }
    }
}

/// A file or a goog.loadModule in it.
pub struct Module {
    /// The SCRIPT or the CALL.
    pub root: Node,
    pub kind: Kind,
    pub namespaces: Vec<Str>,
}

#[derive(Default)]
pub struct Metadata {
    pub modules: Vec<Module>,
    pub by_script: FxHashMap<Node, u32>,
    pub by_name: FxHashMap<Str, u32>,
}

struct Open {
    module: Module,
    mixed: bool,
    has_body: bool,
    id: Node,
    legacy: Node,
}

/// Whether the name `goog` is a declaration, other than a global `var`.
fn is_local(a: &Ast, n: Node) -> bool {
    let p = a.parent(n);
    match a.token(p) {
        VAR => a.token(a.parent(p)) != SCRIPT,
        NAME | CALL | GETPROP | GETELEM | ASSIGN | OR | TYPEOF => false,
        _ => true,
    }
}

/// The calls whose `goog` is not the one of the library.
struct Shadowed {
    k: Known,
    calls: FxHashSet<Node>,
}
impl Visitor for Shadowed {
    fn visit(&mut self, w: &mut Walk, n: Node) {
        if w.ast.token(n) != CALL {
            return;
        }
        if let Found::Var(v) = w.var(self.k.goog) {
            let v = w.vars[v as usize];
            let p = w.ast.parent(v.node);
            let is_library = v.scope == 0
                || (w.ast.token(v.node) == IMPORT_STAR
                    && w.ast.token(w.ast.first(p)) == EMPTY
                    && w.ast.names.get(w.ast.string(w.ast.last(p))).ends_with(b"/goog.js"));
            if !is_library {
                self.calls.insert(n);
            }
        }
    }
}

struct Gather<'a> {
    a: &'a Ast,
    k: Known,
    open: Vec<Open>,
    out: &'a mut Vec<Warning>,
    found: Metadata,
}

/// The namespace of a call that has one string.
pub fn only_string(a: &Ast, call: Node) -> Option<Str> {
    let s = a.second(call);
    (!s.is_null() && a.token(s) == STRINGLIT && a.next(s).is_null()).then(|| a.string(s))
}

pub fn gather(a: &mut Ast, root: Node, out: &mut Vec<Warning>) -> Metadata {
    let k = Known::new(a);
    let mut nodes = vec![];
    let mut has_local_goog = false;
    for n in (1..a.len() as u32).map(Node) {
        match a.token(n) {
            CALL => {
                let mut f = a.first(n);
                if a.token(f) != GETPROP {
                    continue;
                }
                f = a.first(f);
                if a.token(f) == GETPROP {
                    f = a.first(f);
                }
                if a.is_name_of(f, k.goog) {
                    nodes.push(n);
                }
            }
            IMPORT | EXPORT => nodes.push(n),
            NAME | IMPORT_STAR if a.string(n) == k.goog => has_local_goog |= is_local(a, n),
            _ => {}
        }
    }
    nodes.sort_by_key(|&n| a.place(n)[0]);
    // Scopes are only needed if a file declares a `goog` of its own.
    let mut shadowed = Shadowed { k, calls: Default::default() };
    if has_local_goog {
        Walk::new(a).run(root, &mut shadowed);
    }
    let (a, shadowed) = (&*a, shadowed.calls);
    let mut g = Gather { a, k, open: vec![], out, found: Metadata::default() };
    let mut next = 0;
    for r in a.children(root) {
        for script in a.children(r) {
            g.enter(script);
            g.open[0].has_body = a.token(a.first(script)) == MODULE_BODY;
            let [start, length] = a.place(script);
            let mut last_bundle = Node::NULL;
            while next < nodes.len() && a.place(nodes[next])[0] <= start + length {
                let n = nodes[next];
                next += 1;
                let mut p = n;
                while !p.is_null() && a.token(p) != SCRIPT {
                    if p == last_bundle && p != n {
                        break;
                    }
                    p = a.parent(p);
                }
                if p.is_null() {
                    continue; // not in the program any more
                }
                if !last_bundle.is_null() && p != last_bundle {
                    g.leave();
                    last_bundle = Node::NULL;
                }
                if a.token(n) != CALL {
                    g.become_(Kind::Es6, n);
                } else if a.is_qualified_as(a.first(n), &[k.load_module, k.goog]) {
                    if last_bundle.is_null() {
                        last_bundle = n;
                        g.enter(n);
                    } else {
                        g.warn("JSC_INVALID_NESTED_LOAD_MODULE", n, "goog.loadModule cannot be nested.".into());
                    }
                } else if !shadowed.contains(&n) {
                    g.call(n);
                }
            }
            if !last_bundle.is_null() {
                g.leave();
            }
            g.leave();
        }
    }
    g.found
}

impl Gather<'_> {
    fn warn(&mut self, code: &'static str, node: Node, text: String) {
        self.out.push(Warning { pass: pass::METADATA, code, node, text });
    }
    fn enter(&mut self, root: Node) {
        let module = Module { root, kind: Kind::Script, namespaces: vec![] };
        let no = Node::NULL;
        self.open.push(Open { module, mixed: false, has_body: false, id: no, legacy: no });
    }
    fn leave(&mut self) {
        let Open { mut module, mixed, has_body, id, legacy } = self.open.pop().expect("an open module");
        if !mixed {
            if has_body && module.kind == Kind::Script {
                module.kind = Kind::Es6;
            }
            if !id.is_null() && module.kind != Kind::Es6 {
                let text = "goog.declareModuleId can only be called within ES6 modules.";
                self.warn("JSC_DECLARE_MODULE_NAMESPACE_OUTSIDE_ES6_MODULE", id, text.into());
            }
            if !legacy.is_null() {
                if module.kind == Kind::Module {
                    module.kind = Kind::Legacy;
                } else {
                    let text = "goog.module.declareLegacyNamespace may only be called in a goog.module.";
                    self.warn("JSC_DECLARE_LEGACY_NAMESPACE_IN_NON_MODULE", legacy, text.into());
                }
            }
        }
        let i = self.found.modules.len() as u32;
        if self.a.token(module.root) == SCRIPT {
            self.found.by_script.insert(module.root, i);
        }
        for &s in &module.namespaces {
            self.found.by_name.insert(s, i);
        }
        self.found.modules.push(module);
    }
    /// ModuleMetadataBuilder.moduleType.
    fn become_(&mut self, kind: Kind, n: Node) {
        let o = self.open.last_mut().expect("an open module");
        let old = o.module.kind;
        if old == kind {
            return;
        }
        if old == Kind::Script {
            return o.module.kind = kind;
        }
        o.mixed = true;
        let text = format!("A file cannot be both {} and {}.", old.text(), kind.text());
        self.warn("JSC_MIXED_MODULE_TYPE", n, text);
    }

    /// visitGoogCall.
    fn call(&mut self, n: Node) {
        let (a, k) = (self.a, self.k);
        let f = a.first(n);
        let name = a.string(f);
        let string = only_string(a, n);
        if !a.is_name_of(a.first(f), k.goog) {
            if a.string(a.first(f)) != k.module {
                return;
            }
            if name == k.legacy {
                self.open.last_mut().expect("an open module").legacy = n;
            } else if name == k.declare_namespace {
                self.module_id(n, string);
            } else if name == k.get
                && string.is_some_and(|s| a.names.get(s).ends_with(b"$2etoggles"))
            {
                let p = a.parent(n);
                if a.token(p) == GETPROP {
                    self.toggle(p, a.string(p));
                } else {
                    self.toggle_warning(
                        n,
                        "goog.module.get of toggles module must immediately look up a single toggle",
                    );
                }
            }
            return;
        }
        if name == k.provide || name == k.module {
            let kind = if name == k.provide { Kind::Provide } else { Kind::Module };
            self.become_(kind, n);
            match (string, kind) {
                (Some(s), _) => self.namespace(kind, s, n),
                (None, Kind::Provide) => self.warn(
                    "JSC_GOOG_MODULE_INVALID_PROVIDE_NAMESPACE",
                    n,
                    "goog.provide parameter must be a string literal.".into(),
                ),
                _ => self.warn(
                    "JSC_GOOG_MODULE_INVALID_MODULE_ID_ARG",
                    n,
                    "goog.module parameter must be a string literal".into(),
                ),
            }
        } else if name == k.declare_module_id {
            self.module_id(n, string);
        } else if name == k.require {
            match string {
                Some(s) if a.names.get(s).ends_with(b"$2etoggles") => self.require_toggles(n),
                Some(_) => {}
                None => self.warn(
                    "JSC_GOOG_MODULE_INVALID_REQUIRE_NAMESPACE",
                    n,
                    "goog.require parameter must be a string literal.".into(),
                ),
            }
        } else if name == k.set_test_only {
            if string.is_none() && !a.second(n).is_null() {
                let text = "Optional, single argument to goog.setTestOnly must be a string.";
                self.warn("JSC_INVALID_SET_TEST_ONLY", n, text.into());
            }
        } else if string.is_none() {
            let code = if name == k.require_type {
                "JSC_INVALID_REQUIRE_TYPE"
            } else if name == k.require_dynamic {
                "JSC_INVALID_REQUIRE_DYNAMIC"
            } else if name == k.maybe_require {
                "JSC_INVALID_MAYBE_REQUIRE"
            } else {
                return;
            };
            self.warn(code, n, format!("Argument to goog.{} must be a string.", a.names.text(name)));
        }
    }

    fn module_id(&mut self, n: Node, string: Option<Str>) {
        let o = self.open.last_mut().expect("an open module");
        let again = !o.id.is_null();
        if string.is_some() {
            o.id = n;
        }
        if again {
            let text = "goog.declareModuleId can only be called once per ES6 module.";
            self.warn("JSC_MULTIPLE_DECLARE_MODULE_NAMESPACE", n, text.into());
        }
        match string {
            Some(s) => self.namespace(Kind::Module, s, n),
            None => {
                let text = "goog.declareModuleId parameter must be a string literal.";
                self.warn("JSC_INVALID_DECLARE_NAMESPACE_CALL", n, text.into());
            }
        }
    }

    /// addNamespace.
    fn namespace(&mut self, kind: Kind, name: Str, n: Node) {
        let a = self.a;
        let text = a.names.get(name);
        let valid = if kind == Kind::Provide {
            is_valid_qualified_name(text)
        } else {
            !text.first().is_none_or(u8::is_ascii_digit)
                && text.iter().all(|&c| c == b'.' || c == b'_' || c == b'$' || c.is_ascii_alphanumeric())
                && text.split(|&c| c == b'.').all(|s| !s.is_empty())
        };
        let shown = a.names.text(name);
        if !valid {
            let text = format!(
                "Namespace and module ID must be a dot-separated sequence of legal property identifiers and must \
                 only contain ASCII, 0-9, $, ., and _. Found '{shown}'"
            );
            self.warn("JSC_INVALID_NAMESPACE_OR_MODULE_ID", n, text);
        }
        let own = &mut self.open.last_mut().expect("an open module").module;
        let old = if own.namespaces.contains(&name) {
            Some((own.kind, n))
        } else {
            let old = self.found.by_name.get(&name).map(|&m| &self.found.modules[m as usize]);
            own.namespaces.push(name);
            old.map(|m| (m.kind, m.root))
        };
        let Some((old, at)) = old else { return };
        let file = &a.file_of(a.place(at)[0]).name;
        let (code, text) = match (old == Kind::Provide, kind == Kind::Provide) {
            (true, true) => (
                "JSC_DUPLICATE_NAMESPACE",
                format!("Duplicate namespace: {shown}. Namespace already provided in other file {file}"),
            ),
            (false, false) => (
                "JSC_DUPLICATE_MODULE",
                format!("Duplicate module: {shown}. Module already declared in other file {file}"),
            ),
            _ => (
                "JSC_DUPLICATE_NAMESPACE_AND_MODULE",
                format!("Duplicate module: {shown}. Module already goog.provided in other file {file}"),
            ),
        };
        self.warn(code, n, text);
    }

    // --- toggles

    fn toggle_warning(&mut self, n: Node, text: &str) {
        self.warn("JSC_INVALID_TOGGLE_USAGE", n, format!("Invalid toggle usage: {text}"));
    }
    fn toggle(&mut self, n: Node, name: Str) {
        if !self.a.names.get(name).starts_with(b"TOGGLE_") {
            self.toggle_warning(n, "all toggle names must start with `TOGGLE_`");
        }
    }
    fn require_toggles(&mut self, n: Node) {
        let a = self.a;
        let p = a.parent(n);
        match a.token(p) {
            DESTRUCTURING_LHS => {
                for key in a.children(a.first(p)) {
                    if a.token(key) == STRING_KEY {
                        self.toggle(n, a.string(key));
                    } else {
                        self.toggle_warning(n, "must be destructured with string keys");
                    }
                }
            }
            NAME => self.toggle_names(p, a.string(p)),
            _ if self.open.last().is_some_and(|o| o.module.kind != Kind::Provide) => {
                self.toggle_warning(n, "import must be assigned")
            }
            _ => {}
        }
    }
    /// The uses of a module of toggles that is a constant, after its declaration.
    fn toggle_names(&mut self, declared: Node, name: Str) {
        let a = self.a;
        let mut scope = a.parent(declared);
        while !matches!(a.token(scope), MODULE_BODY | SCRIPT) && !a.is_function_block(scope) {
            scope = a.parent(scope);
        }
        let mut stack: Vec<Node> = a.children(scope).collect();
        while let Some(n) = stack.pop() {
            let p = a.parent(n);
            if a.is_name_of(n, name) && a.place(n)[0] > a.place(declared)[0] {
                if a.token(p) == GETPROP {
                    self.toggle(n, a.string(p));
                } else if !a.is_name_declaration(p) {
                    self.toggle_warning(n, "toggle modules may not be used other than looking up properties");
                }
            }
            stack.extend(a.children(n));
        }
    }
}

/// NodeUtil.isValidQualifiedName, for a language in which keywords can be properties.
pub(crate) fn is_valid_qualified_name(name: &[u8]) -> bool {
    let mut parts = name.split(|&c| c == b'.');
    let first = parts.next().unwrap_or(b"");
    let valid = |s: &[u8]| s.is_ascii() && is_js_identifier(s);
    valid(first) && !is_keyword(first) && parts.all(valid)
}

/// TokenStream.isKeyword.
pub fn is_keyword(s: &[u8]) -> bool {
    matches!(
        s,
        b"abstract" | b"boolean" | b"break" | b"byte" | b"case" | b"catch" | b"char" | b"class" | b"const"
            | b"continue" | b"debugger" | b"default" | b"delete" | b"do" | b"double" | b"else" | b"enum" | b"export"
            | b"extends" | b"false" | b"final" | b"finally" | b"float" | b"for" | b"function" | b"goto" | b"if"
            | b"implements" | b"import" | b"in" | b"instanceof" | b"int" | b"interface" | b"long" | b"native" | b"new"
            | b"null" | b"package" | b"private" | b"protected" | b"public" | b"return" | b"short" | b"static"
            | b"super" | b"switch" | b"synchronized" | b"this" | b"throw" | b"throws" | b"transient" | b"true"
            | b"try" | b"typeof" | b"var" | b"void" | b"volatile" | b"while" | b"with"
    )
}

impl Ast {
    /// Whether the call is goog.loadModule(function(exports) {…}) as a statement of a file.
    pub(super) fn is_bundle_body(&self, k: &Known, n: Node) -> bool {
        let first = self.first(n);
        if !self.is_function_block(n) || !self.is_statement_call(first, &[k.module, k.goog]) {
            return false;
        }
        let f = self.parent(n);
        let (params, call) = (self.second(f), self.parent(f));
        self.has_one_child(params)
            && self.is_name_of(self.first(params), k.exports)
            && self.token(call) == CALL
            && self.child_count(call) == 2
            && self.is_qualified_as(self.first(call), &[k.load_module, k.goog])
            && self.token(self.parent(call)) == EXPR_RESULT
            && self.token(self.grandparent(call)) == SCRIPT
    }
    pub(super) fn is_module_root(&self, k: &Known, n: Node) -> bool {
        self.token(n) == MODULE_BODY || self.is_bundle_body(k, n)
    }
    pub(super) fn is_statement_call(&self, n: Node, backwards: &[Str]) -> bool {
        !n.is_null() && self.is_expr_call(n) && self.is_qualified_as(self.first(self.first(n)), backwards)
    }
    /// isLegacyGoogModuleFile.
    pub(super) fn is_legacy_file(&self, k: &Known, script: Node) -> bool {
        if !self.has(script, flag::GOOG_MODULE) {
            return false;
        }
        let second = self.second(self.first(script));
        self.is_statement_call(second, &[k.legacy, k.module, k.goog])
    }
}
