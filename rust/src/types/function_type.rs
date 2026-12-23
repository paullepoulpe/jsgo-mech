//! FunctionTypeBuilder: the type of a function or a class from its JSDoc and its parameters.
use super::*;
use crate::jsdoc::{Doc, bit as doc_bit, prop};
use crate::node::flag;
use crate::token::Token;

/// ClosurePrimitive, as `FunctionBuilder::primitive` has it.
pub const ASSERTS_FAIL: u8 = 1;
pub const ASSERTS_MATCHES_RETURN: u8 = 2;
pub const ASSERTS_TRUTHY: u8 = 3;

/// A parameter as the program has it, or one that only the JSDoc has.
#[derive(Clone, Copy)]
struct Formal {
    /// Without `...` and the default value; null if only the JSDoc has it.
    node: Node,
    name: Option<Str>,
    rest: bool,
    default: bool,
}

pub struct Builder {
    name: Str,
    /// The name in the program, which differs from `name` for the exports of a goog.module.
    syntactic: Str,
    at: Node,
    /// The FUNCTION or CLASS, or null.
    source: Node,
    template_scope: Scope,
    scope: Scope,
    module: Str,
    ret: Type,
    ret_inferred: bool,
    implemented: Option<Vec<Type>>,
    extended: Option<Vec<Type>>,
    base: Type,
    this: Type,
    pub is_class: bool,
    is_constructor: bool,
    is_interface: bool,
    is_record: bool,
    is_abstract: bool,
    structs: bool,
    dicts: bool,
    unrestricted: bool,
    ambiguous: bool,
    params: Option<Vec<Param>>,
    primitive: u8,
    templates: Vec<Type>,
    ctor_templates: Vec<Type>,
}

pub struct Start {
    pub name: Str,
    pub syntactic: Str,
    pub at: Node,
    pub source: Node,
    /// Where the types in the JSDoc are looked up.
    pub scope: Scope,
    /// setDeclarationScope.
    pub declared_in: Scope,
    /// containingGoogModuleIdOf(declared_in).
    pub module: Str,
}

/// isFunctionTypeDeclaration.
pub fn declares_function(a: &Ast, d: Doc) -> bool {
    use doc_bit::*;
    !a.docs.list(d, prop::PARAMETERS).is_empty()
        || a.docs.get(d, prop::RETURN_TYPE).is_some()
        || a.docs.get(d, prop::THIS_TYPE).is_some()
        || a.docs.has(d, CONSTRUCTOR | INTERFACE | RECORD | ABSTRACT)
}

fn formals(a: &Ast, list: Node) -> Vec<Formal> {
    a.children(list)
        .map(|p| {
            let (rest, default) = (a.token(p) == Token::ITER_REST, a.token(p) == Token::DEFAULT_VALUE);
            let node = if rest || default { a.first(p) } else { p };
            Formal { node, name: (a.token(node) == Token::NAME).then(|| a.string(node)), rest, default }
        })
        .collect()
}

/// addParameter: false if the parameter can not come after the others.
fn add(t: &mut Types, to: &mut Vec<Param>, ty: Type, optional: bool, variadic: bool) -> bool {
    let last = to.last().copied();
    let after_variadic = last.is_some_and(|p| p.variadic);
    if optional {
        if after_variadic {
            return false;
        }
        let ty = t.optional(ty);
        to.push(Param::new(ty, true, false));
    } else if variadic {
        if after_variadic {
            return false;
        }
        to.push(Param::new(ty, false, true));
    } else {
        if after_variadic || last.is_some_and(|p| p.optional) {
            return false;
        }
        to.push(Param::new(ty, false, false));
    }
    true
}

impl Builder {
    pub fn new(s: Start) -> Builder {
        Builder {
            name: s.name,
            syntactic: s.syntactic,
            at: s.at,
            source: s.source,
            template_scope: s.scope,
            scope: s.declared_in,
            module: s.module,
            ret: Type::NULL,
            ret_inferred: false,
            implemented: None,
            extended: None,
            base: Type::NULL,
            this: Type::NULL,
            is_class: false,
            is_constructor: false,
            is_interface: false,
            is_record: false,
            is_abstract: false,
            structs: false,
            dicts: false,
            unrestricted: false,
            ambiguous: false,
            params: None,
            primitive: 0,
            templates: vec![],
            ctor_templates: vec![],
        }
    }
    /// formatFnName.
    fn shown(&self, t: &Types) -> String {
        if self.name == Str(0) { "<anonymous>".into() } else { t.ast.names.text(self.name) }
    }
    fn needs_constructor(&self, t: &mut Types, tag: &str) {
        let text = format!("{tag} used without @constructor for {}", self.shown(t));
        t.warn("JSC_CONSTRUCTOR_REQUIRED", self.at, text);
    }
    fn add(&self, t: &mut Types, to: &mut Vec<Param>, ty: Type, optional: bool, variadic: bool, warned: &mut bool) {
        if add(t, to, ty, optional, variadic) || *warned {
            return;
        }
        *warned = true;
        if optional || variadic || to.last().is_some_and(|p| p.variadic) {
            t.warn("JSC_VAR_ARGS_MUST_BE_LAST", self.at, "variable length argument must be last".into());
        } else {
            t.warn("JSC_OPTIONAL_ARG_AT_END", self.at, "optional arguments must be at the end".into());
        }
    }

    /// inferFromOverriddenFunction. `params` is the PARAM_LIST or null.
    pub fn overrides(&mut self, t: &mut Types, old: Type, params: Node) {
        if old.is_null() {
            return;
        }
        self.templates.clear();
        t.template_keys(old, &mut self.templates);
        (self.ret, self.ret_inferred) = (t.return_type(old), t.is_return_inferred(old));
        let l = t.params(old);
        let before: Vec<Param> = (0..l.len()).map(|i| t.param(l, i)).collect();
        if params.is_null() {
            self.params = Some(before);
            return;
        }
        let list = formals(&t.ast, params);
        let mut to = Vec::with_capacity(before.len().max(list.len()));
        let (mut warned, mut optional) = (false, false);
        for (i, f) in list.iter().enumerate() {
            if let Some(&p) = before.get(i) {
                optional |= p.variadic || p.optional;
                let ends = p.variadic && i + 1 == list.len();
                let is_optional = p.optional || (p.variadic && !ends) || f.default;
                to.push(Param::new(p.ty, is_optional, ends));
            } else {
                let ty = t.native(Native::Unknown);
                self.add(t, &mut to, ty, optional || f.default, f.rest, &mut warned);
            }
        }
        for p in before.into_iter().skip(list.len()) {
            to.push(Param::new(p.ty, p.optional || !p.variadic, p.variadic));
        }
        self.params = Some(to);
    }

    /// inferKind.
    pub fn kind(&mut self, t: &mut Types, d: Option<Doc>) {
        use doc_bit::*;
        if let Some(d) = d {
            let has = |b| t.ast.docs.has(d, b);
            if !t.ast.is_method(self.at) {
                self.is_constructor = has(CONSTRUCTOR);
                self.is_interface = has(INTERFACE | RECORD);
                self.is_record = has(RECORD);
                self.structs = has(STRUCT);
                self.unrestricted = has(UNRESTRICTED);
                self.dicts = has(DICT);
            }
            self.is_abstract = has(ABSTRACT);
        }
        if self.is_class {
            self.is_constructor = !self.is_interface;
            self.structs = d.is_none_or(|d| !self.dicts && !t.ast.docs.has(d, UNRESTRICTED));
        }
        if self.structs && !(self.is_constructor || self.is_interface) {
            self.needs_constructor(t, "@struct");
        } else if self.dicts && !self.is_constructor {
            self.needs_constructor(t, "@dict");
        }
    }

    /// inferClosurePrimitive.
    pub fn primitive(&mut self, t: &Types, d: Option<Doc>) {
        if let Some(id) = d.and_then(|d| t.ast.docs.get(d, prop::CLOSURE_PRIMITIVE_ID)) {
            self.primitive = match t.ast.names.get(Str(id)) {
                b"asserts.fail" => ASSERTS_FAIL,
                b"asserts.matchesReturn" => ASSERTS_MATCHES_RETURN,
                b"asserts.truthy" => ASSERTS_TRUTHY,
                _ => panic!("not a ClosurePrimitive: {}", t.ast.names.text(Str(id))),
            };
        }
    }

    // --- templates

    /// maybeUseNativeClassTemplateNames.
    fn use_native_templates(&mut self, t: &mut Types, d: Doc) -> bool {
        let none = |p| t.ast.docs.list(d, p).is_empty();
        if self.templates.is_empty() && none(prop::TEMPLATE_TYPE_NAMES) && none(prop::TYPE_TRANSFORMATIONS) {
            return true; // there are none either way
        }
        let ty = t.type_by_name(self.scope, self.name);
        let ty = if ty.is_null() { ty } else { t.to_object(ty) };
        if ty.is_null() || !t.is_native_object(ty) {
            return false;
        }
        let l = t.type_parameters(ty);
        if t.ast.docs.list(d, prop::TEMPLATE_TYPE_NAMES).len() / 2 != l.len() {
            return false;
        }
        self.templates = (0..l.len()).map(|i| t.key(l, i)).collect();
        true
    }
    /// buildTemplateTypesFromJSDocInfo.
    fn templates_of(&mut self, t: &mut Types, d: Doc, transformations: bool) -> Vec<Type> {
        let pairs = |l: &[u32]| l.chunks_exact(2).map(|e| (Str(e[0]), Node(e[1]))).collect::<Vec<_>>();
        let names = pairs(t.ast.docs.list(d, prop::TEMPLATE_TYPE_NAMES));
        let made = pairs(t.ast.docs.list(d, prop::TYPE_TRANSFORMATIONS));
        if names.is_empty() && made.is_empty() {
            return vec![];
        }
        let mut all: Vec<Type> =
            names.iter().map(|&(name, _)| t.new_template(name, Type::NULL, Node::NULL)).collect();
        self.template_scope = t.with_templates(self.template_scope, &all);
        let mut bounds = Vec::with_capacity(names.len());
        for &(name, bound) in &names {
            if bound.is_null() {
                bounds.push(t.native(Native::Unknown));
                continue;
            }
            let ty = t.evaluate(bound, self.template_scope);
            if t.ast.token(bound) == Token::QMARK && t.ast.first(bound).is_null() {
                let text = format!(
                    "Illegal upper bound '{}' on template type parameter {}",
                    t.text(ty),
                    t.ast.names.text(name)
                );
                t.warn("JSC_TEMPLATE_TYPE_ILLEGAL_BOUND", self.at, text);
            }
            bounds.push(ty);
        }
        for (&k, b) in all.iter().zip(bounds) {
            t.set_bound(k, b);
        }
        for (name, how) in made {
            if transformations {
                all.push(t.new_template(name, Type::NULL, how));
            } else {
                let name = t.ast.names.text(name);
                let text = format!("Template type transformation {name} not allowed on classes or interfaces");
                t.warn("JSC_TEMPLATE_TRANSFORMATION_ON_CLASS", self.at, text);
            }
        }
        for &k in &all {
            if t.is_bound_cyclic(k) {
                let name = t.reference_name(k).map_or("null".into(), |n| t.ast.names.text(n));
                t.warn("", self.at, format!("Cycle detected in inheritance chain of type {name}"));
            }
        }
        all
    }
    /// registerTemplates.
    fn register(&mut self, t: &mut Types, all: &[Type], root: Node) {
        if !all.is_empty() {
            self.template_scope = t.with_templates(self.template_scope, all);
            if !root.is_null() {
                t.name_templates(all, root);
            }
        }
    }
    /// inferTemplateTypeName.
    pub fn template_names(&mut self, t: &mut Types, d: Option<Doc>, owner: Type) {
        if let Some(d) = d
            && !self.use_native_templates(t, d)
        {
            let all = self.templates_of(t, d, !(self.is_constructor || self.is_interface));
            if !all.is_empty() {
                self.templates = all;
            }
        }
        let mut all = self.templates.clone();
        if !owner.is_null() {
            t.template_keys(owner, &mut all);
        }
        self.register(t, &all, self.source);
    }

    // --- supertypes

    /// inferInheritance. `extends` is what the class extends, or null.
    pub fn inheritance(&mut self, t: &mut Types, d: Option<Doc>, mut extends: Type) {
        let check = |implements| Validator { implements, at: self.at, of: self.name };
        let (as_base, as_interface) = (check(false), check(true));
        let nodes = |t: &Types, p| -> Vec<Node> {
            d.map_or(vec![], |d| t.ast.docs.list(d, p).iter().map(|&n| Node(n)).collect())
        };
        let base = d.map_or(Node::NULL, |d| t.ast.docs.ty(d, prop::BASE_TYPE));
        if !base.is_null() {
            if self.is_constructor || self.is_interface {
                let ty = t.evaluate(base, self.template_scope);
                let object = t.to_object(ty);
                let same = extends.is_null() || object == extends || {
                    let x = if object.is_null() { object } else { t.templatized(object) };
                    !x.is_null() && t.link(x) == extends
                };
                self.ambiguous |= !same;
                if t.set_validator(ty, as_base) {
                    self.base = object;
                } else {
                    self.ambiguous = true;
                }
            } else {
                let text = format!("@extends used without @constructor or @interface for {}", self.shown(t));
                t.warn("JSC_EXTENDS_WITHOUT_TYPEDEF", self.at, text);
                self.ambiguous = true;
            }
        } else if !extends.is_null() && (self.is_constructor || self.is_interface) {
            self.base = extends;
        }
        let implemented = nodes(t, prop::IMPLEMENTED_INTERFACES);
        if !implemented.is_empty() {
            if self.is_constructor {
                let mut all = Vec::with_capacity(implemented.len());
                for n in implemented {
                    let ty = t.evaluate(n, self.template_scope);
                    if t.set_validator(ty, as_interface) {
                        all.push(ty);
                    }
                }
                self.implemented = Some(all);
            } else if self.is_interface {
                let text = format!("{} cannot implement this type; an interface can only extend, but not implement interfaces", self.shown(t));
                t.warn("JSC_CONFLICTING_IMPLEMENTED_TYPE", self.at, text);
            } else {
                self.needs_constructor(t, "@implements");
            }
        }
        if self.is_interface {
            let mut all = vec![];
            for n in nodes(t, prop::EXTENDED_INTERFACES) {
                let ty = t.evaluate(n, self.template_scope);
                let valid = t.set_validator(ty, as_base);
                let object = t.to_object(ty);
                if valid && !object.is_null() {
                    all.push(object);
                }
                if !extends.is_null() && t.is_subtype(ty, extends) {
                    extends = Type::NULL;
                }
            }
            if !extends.is_null() && t.set_validator(extends, as_base) {
                all.push(extends);
            }
            self.extended = Some(all);
        }
    }

    // --- the signature

    /// inferReturnType from @return, or from the type of an inline comment.
    pub fn returns(&mut self, t: &mut Types, d: Option<Doc>, inline: bool) {
        let p = if inline { prop::TYPE } else { prop::RETURN_TYPE };
        let n = d.map_or(Node::NULL, |d| t.ast.docs.ty(d, p));
        if !n.is_null() {
            self.ret = t.evaluate(n, self.template_scope);
            self.ret_inferred = false;
        }
    }
    /// inferThisType, with the type to take if there is no @this.
    pub fn this(&mut self, t: &mut Types, d: Option<Doc>, fallback: Type) {
        let n = d.map_or(Node::NULL, |d| t.ast.docs.ty(d, prop::THIS_TYPE));
        if !n.is_null() {
            let ty = t.evaluate(n, self.template_scope);
            self.this = t.restrict_not_null_or_undefined(ty);
        }
        if self.this.is_null() && !fallback.is_null() && d.is_none_or(|d| t.ast.docs.get(d, prop::TYPE).is_none()) {
            self.this = t.to_object(fallback);
        }
    }
    /// inferParameterTypes. `list` is the PARAM_LIST or null.
    pub fn parameters(&mut self, t: &mut Types, list: Node, d: Option<Doc>) {
        let documented: Vec<(Str, Node)> = d.map_or(vec![], |d| {
            t.ast.docs.list(d, prop::PARAMETERS).chunks_exact(2).map(|e| (Str(e[0]), Node(e[1]))).collect()
        });
        let list = if !list.is_null() {
            formals(&t.ast, list)
        } else if d.is_none() {
            return;
        } else {
            let formal = |&(name, _): &_| Formal { node: Node::NULL, name: Some(name), rest: false, default: false };
            documented.iter().map(formal).collect()
        };
        let before = self.params.take().unwrap_or_default();
        let mut to = Vec::with_capacity(list.len().max(before.len()));
        let mut unknown: Vec<Str> = documented.iter().map(|e| e.0).collect();
        let (mut warned, mut variadic) = (false, false);
        for (i, f) in list.iter().enumerate() {
            let mut optional = f.default;
            if f.rest {
                variadic = true;
            } else if !f.default {
                variadic = false;
            }
            let name = f.name.or_else(|| documented.get(i).map(|e| e.0));
            unknown.retain(|&s| Some(s) != name);
            let named = documented.iter().find(|e| Some(e.0) == name).map_or(Node::NULL, |e| e.1);
            let inline = if f.node.is_null() { None } else { t.ast.doc(f.node) };
            let inline = inline.map_or(Node::NULL, |d| t.ast.docs.ty(d, prop::TYPE));
            let is = |n, k| t.ast.token(n) == k;
            let ty = if !named.is_null() {
                optional |= is(named, Token::EQUALS);
                variadic |= is(named, Token::ITER_REST);
                t.evaluate(named, self.template_scope)
            } else if !inline.is_null() {
                (optional, variadic) = (is(inline, Token::EQUALS), is(inline, Token::ITER_REST));
                t.evaluate(inline, self.template_scope)
            } else if let Some(p) = before.get(i).filter(|p| !p.ty.is_null()) {
                (optional, variadic) = (p.optional, p.variadic);
                p.ty
            } else {
                t.native(Native::Unknown)
            };
            self.add(t, &mut to, ty, optional, variadic, &mut warned);
        }
        if !variadic {
            to.extend(before.iter().skip(list.len()));
        }
        for s in unknown {
            let text = format!(
                "parameter {} does not appear in {}'s parameter list",
                t.ast.names.text(s),
                self.shown(t)
            );
            t.warn("JSC_INEXISTENT_PARAM", self.at, text);
        }
        self.params = Some(to);
    }
    /// inferConstructorParameters.
    pub fn constructor_parameters(&mut self, t: &mut Types, list: Node, d: Option<Doc>) {
        if let Some(d) = d {
            let all = self.templates_of(t, d, true);
            if !all.is_empty() {
                self.templates.extend(&all);
                self.register(t, &all, t.ast.parent(list));
                self.ctor_templates = all;
            }
        }
        self.parameters(t, list, d);
    }
    /// inferImplicitConstructorParameters.
    pub fn implicit_parameters(&mut self, t: &Types, l: List) {
        self.params = Some((0..l.len()).map(|i| t.param(l, i)).collect());
    }

    /// provideDefaultReturnType.
    fn default_return(&mut self, t: &mut Types) {
        let (n, unknown) = (self.source, t.native(Native::Unknown));
        let has = |f| !n.is_null() && t.ast.has(n, f);
        let is_async = has(flag::ASYNC_FN);
        if has(flag::GENERATOR_FN) {
            let g = t.native(if is_async { Native::AsyncGenerator } else { Native::Generator });
            self.ret = t.templatized_with(g, &[unknown]);
            return;
        }
        let mut ty = unknown;
        if !n.is_null() && !has(flag::RETURNS_VALUE) && !t.is_extern(n) {
            let body = t.ast.last(n);
            let throws = t.ast.has_one_child(body) && t.ast.token(t.ast.first(body)) == Token::THROW;
            if !throws {
                ty = t.native(Native::Void);
                self.ret_inferred = true;
            }
        }
        self.ret = if is_async { t.templatized_with(t.native(Native::Promise), &[ty]) } else { ty };
    }

    // --- the type

    /// buildAndRegister.
    pub fn build(mut self, t: &mut Types) -> Type {
        if self.ret.is_null() {
            self.default_return(t);
        }
        let f = if self.is_constructor {
            self.constructor(t)
        } else if self.is_interface {
            self.interface(t)
        } else {
            let mut b = self.start(t, Kind::Ordinary);
            (b.ret_inferred, b.this) = (self.ret_inferred, self.this);
            (b.is_abstract, b.primitive) = (self.is_abstract, self.primitive);
            b.build(t)
        };
        if let Some(all) = &self.implemented
            && t.is_constructor(f)
        {
            let l = t.list_of(all);
            t.set_implemented(f, l);
        }
        if let Some(all) = &self.extended {
            let l = t.list_of(all);
            t.set_extended(f, l);
        }
        if self.is_record {
            t.set_structural(f, true);
        }
        f
    }
    /// createDefaultBuilder, with the signature unless it is an interface.
    fn start(&self, t: &mut Types, kind: Kind) -> FunctionBuilder {
        let mut b = FunctionBuilder::new(t);
        (b.name, b.source, b.module) = (Some(self.name), self.source, self.module);
        (b.kind, b.ambiguous) = (kind, self.ambiguous);
        let keys = t.list_of(&self.templates);
        b.templates(t, keys);
        if kind == Kind::Interface {
            b.params = Some(List::default());
        } else {
            let params = self.params.as_ref().expect("a function type needs parameters");
            b.params = Some(t.params_of(params));
            b.ret = self.ret;
        }
        b
    }
    /// maybeSetBaseType.
    fn set_base(&self, t: &mut Types, f: Type) {
        if !self.base.is_null() {
            t.set_prototype_based_on(f, self.base, Node::NULL);
            t.merge_supertype_templates(t.instance_type(f), self.base);
        }
    }
    /// getOrCreateConstructor.
    fn constructor(&self, t: &mut Types) -> Type {
        let mut b = self.start(t, Kind::Constructor);
        b.ctor_keys = t.list_of(&self.ctor_templates);
        b.is_abstract = self.is_abstract;
        let f = b.build(t);
        if self.structs {
            t.set_struct(f);
        } else if self.dicts {
            t.set_dict(f);
        } else if self.unrestricted {
            t.set_unrestricted(f);
        }
        let old = t.type_by_name(self.scope, self.name);
        if !old.is_null() {
            let instance = t.is_instance(old);
            if instance || t.ast.names.get(self.name) == b"Function" {
                let old = if instance {
                    let o = t.to_object(old);
                    t.constructor(o)
                } else {
                    t.native(Native::FunctionFunction)
                };
                if t.source(old).is_null() {
                    t.set_source(old, self.source);
                }
                if !t.equal_signatures(old, f) {
                    let text = format!(
                        "attempted re-definition of type {}\nfound   : {}\nexpected: {}",
                        self.shown(t),
                        t.text(f),
                        t.text(old)
                    );
                    t.warn("JSC_TYPE_REDEFINITION", self.at, text);
                }
                return old;
            }
        }
        self.set_base(t, f);
        if self.syntactic != Str(0) && !t.ast.names.get(self.syntactic).starts_with(b"this.") {
            t.declare_type_here(self.scope, self.syntactic, t.instance_type(f));
        }
        f
    }
    /// getOrCreateInterface.
    fn interface(&self, t: &mut Types) -> Type {
        let old = t.type_by_name(self.scope, self.syntactic);
        if !old.is_null() && t.is_instance(old) {
            let o = t.to_object(old);
            let f = t.constructor(o);
            if t.is_interface(f) {
                t.set_source(f, self.source);
                return f;
            }
        }
        let f = self.start(t, Kind::Interface).build(t);
        if self.structs {
            t.set_struct(f);
        }
        if self.name != Str(0) {
            t.declare_type_here(self.scope, self.syntactic, t.instance_type(f));
        }
        self.set_base(t, f);
        f
    }
}
