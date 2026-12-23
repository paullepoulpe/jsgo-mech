//! The checks before the types. Java walks through the program once for each of them; here
//! `names` does all that go from node to node in one walk, and `references` the one that follows
//! the order in which a program runs. `metadata` and `jsdoc` need no walk.
mod closure;
mod jsdoc;
pub mod metadata;
mod names;
mod primitives;
mod references;
mod window;

use crate::jsdoc::prop;
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::token::Token::*;
pub use jsdoc::check_jsdoc;
pub use names::{Options, Outcome, check_names, protect};
pub use references::check_references;
pub use window::declare_on_window;

/// A warning of the pass with this number (`PASSES`).
pub struct Warning {
    pub pass: u8,
    pub code: &'static str,
    pub node: Node,
    pub text: String,
}

pub const PASSES: [&str; 12] = [
    "checkTypeImportCodeReferences",
    "checkVariableReferences",
    "checkVars",
    "checkStrictMode",
    "checkSuper",
    "checkSideEffects",
    "checkRegExp",
    "gatherModuleMetadata",
    "checkJsDocAndEs6Modules",
    "checkGoogRequires",
    "closureCheckModule",
    "closurePrimitives",
];
mod pass {
    pub const TYPE_IMPORT: u8 = 0;
    pub const REFERENCES: u8 = 1;
    pub const VARS: u8 = 2;
    pub const STRICT: u8 = 3;
    pub const SUPER: u8 = 4;
    pub const EFFECTS: u8 = 5;
    pub const REGEXP: u8 = 6;
    pub const METADATA: u8 = 7;
    pub const JSDOC: u8 = 8;
    pub const IMPORTS: u8 = 9;
    pub const MODULE: u8 = 10;
    pub const PRIMITIVES: u8 = 11;
}

macro_rules! known {
    ($($n:ident = $s:literal),* $(,)?) => {
        #[derive(Clone, Copy)]
        #[allow(non_snake_case)]
        pub struct Known { $($n: Str),* }
        impl Known {
            pub fn new(a: &mut Ast) -> Known {
                Known { $($n: a.names.add($s.as_bytes())),* }
            }
        }
    };
}
known! {
    goog = "goog", require = "require", require_type = "requireType", forward_declare = "forwardDeclare",
    scope = "scope", global = "global", object = "Object", jscomp = "$jscomp", jscomp_global = "$jscomp$global",
    arguments = "arguments", eval = "eval", callee = "callee", caller = "caller", regexp = "RegExp",
    constructor = "constructor", define_property = "defineProperty", get = "get", set = "set",
    define_properties = "defineProperties", create = "create",
    preserve = "JSCOMPILER_PRESERVE", unaware = "$jscomp_wrap_closure_unaware_code", duplicate = "duplicate", check_types = "checkTypes",
    missing_sources = "missingSourcesWarnings", with = "with",
    provide = "provide", module = "module", legacy = "declareLegacyNamespace", load_module = "loadModule",
    exports = "exports", declare_namespace = "declareNamespace", declare_module_id = "declareModuleId",
    require_dynamic = "requireDynamic", maybe_require = "maybeRequireFrameworkInternalOnlyDoNotCallOrElse",
    set_test_only = "setTestOnly", prototype = "prototype", missing_require = "missingRequire",
    window = "window", location = "location", const_ = "const", inherits = "inherits", base = "base",
    add_dependency = "addDependency", set_css_name_mapping = "setCssNameMapping", weak_usage = "weakUsage",
    rename_property = "JSCompiler_renameProperty", object_property = "objectProperty", reflect = "reflect",
    object_property_mangled = "goog$reflect$objectProperty",
}

impl Ast {
    /// Node.getLocation.
    fn location(&self, n: Node) -> String {
        if n.is_null() {
            return "<unknown>".into();
        }
        let at = self.place(n)[0];
        let f = self.file_of(at);
        let (line, column) = f.line_column(at - f.base);
        format!("{}:{line}:{column}", f.name)
    }
    /// NodeUtil.isNamespaceDecl of a name in a declaration.
    fn is_namespace_declaration(&self, n: Node, is_extern: bool) -> bool {
        const TYPES: u64 = 1 << prop::TYPE | 1 << prop::RETURN_TYPE | 1 << prop::ENUM_PARAMETER_TYPE
            | 1 << prop::THIS_TYPE | 1 << prop::BASE_TYPE | 1 << prop::EXTENDED_INTERFACES
            | 1 << prop::IMPLEMENTED_INTERFACES | 1 << prop::PARAMETERS | 1 << prop::THROWS_ANNOTATIONS
            | 1 << prop::TEMPLATE_TYPE_NAMES | 1 << prop::LENDS_NAME;
        let p = self.parent(n);
        if self.token(n) != NAME || !self.is_name_declaration(p) {
            return false;
        }
        let d = self.best_doc(n);
        if let Some(d) = d
            && self.docs.keys(d) & (TYPES | 1 << prop::TYPEDEF_TYPE) != 0
            && self.docs.get(d, prop::TYPEDEF_TYPE).is_none()
        {
            return false;
        }
        use crate::jsdoc::bit;
        let says = |d| {
            self.docs.has(d, bit::CONST | bit::DEFINE | bit::FINAL) || self.docs.get(d, prop::DESCRIPTION).is_some()
        };
        if !is_extern && self.token(p) != CONST && !d.is_some_and(says) {
            return false;
        }
        let value = self.first(n);
        match self.token(value) {
            OBJECTLIT => true,
            OR => self.is_name_of(self.first(value), self.string(n)) && self.token(self.last(value)) == OBJECTLIT,
            _ => false,
        }
    }
    /// VarCheck.isExternNamespace.
    fn is_extern_namespace(&self, n: Node, externs_end: u32) -> bool {
        self.token(self.parent(n)) == VAR && self.is_extern(n, externs_end) && self.is_namespace_declaration(n, true)
    }
    fn is_extern(&self, n: Node, externs_end: u32) -> bool {
        self.place(n)[0] < externs_end
    }
    pub(crate) fn is_in_program(&self, mut n: Node) -> bool {
        while !n.is_null() && self.token(n) != ROOT {
            n = self.parent(n);
        }
        !n.is_null()
    }
    fn is_static(&self, n: Node) -> bool {
        self.has(n, flag::STATIC_MEMBER)
    }
}
