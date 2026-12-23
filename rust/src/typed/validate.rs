//! TypeValidator: what is expected of types, and what is said where it does not hold.
//!
//! A message is only written for a warning that somebody can see; a mismatch is always kept.
use super::check::{bit_of, put_bit};
use super::*;
use crate::types::{Class, Context, Key};

/// Whose property is assigned, for the message.
#[derive(Clone, Copy)]
pub(super) enum Owner {
    Of(Node),
    Name(Str),
    Class(Type),
}

/// The types that a message says are missing or do not match.
#[derive(Default)]
struct Differences {
    missing: Vec<Str>,
    mismatch: Vec<Str>,
}

impl Typed {
    // --- mismatches

    /// TypeMismatch.Accumulator.
    fn register(&mut self, n: Node, found: Type, required: Type) {
        let bare = |x: &mut Typed, t: Type| {
            let t = x.t.restrict_not_null_or_undefined(t);
            x.raw(t)
        };
        let (found, required) = (bare(self, found), bare(self, required));
        if self.t.is_subtype(found, required) || self.t.is_subtype(required, found) {
            return;
        }
        let u = self.t.union(required);
        if !u.is_null() {
            let l = self.t.alternates(u);
            if (0..l.len()).any(|i| self.t.is_subtype(self.t.at(l, i), found)) {
                return;
            }
        }
        if !self.t.is_template(found) && !self.t.is_template(required) {
            self.checked.mismatches.push((n, found, required));
        }
        let (f, g) = (self.t.function(found), self.t.function(required));
        if f.is_null() || g.is_null() {
            return;
        }
        let (l, m) = (self.t.params(f), self.t.params(g));
        for i in 0..l.len().min(m.len()) {
            self.register_if_mismatch(n, self.t.param(l, i).ty, self.t.param(m, i).ty);
        }
        self.register_if_mismatch(n, self.t.return_type(f), self.t.return_type(g));
    }
    fn register_if_mismatch(&mut self, n: Node, found: Type, required: Type) {
        if !self.t.is_subtype(found, required) {
            self.register(n, found, required);
        }
    }
    fn report(&mut self, code: &'static str, n: Node, text: String, found: Type, required: Type) {
        self.t.warn(code, n, text);
        self.register(n, found, required);
    }
    pub(super) fn fits(&mut self, a: Type, b: Type) -> bool {
        if self.checked.ignore_null { self.t.is_subtype_ignoring_null(a, b) } else { self.t.is_subtype(a, b) }
    }
    pub(super) fn mismatch(&mut self, n: Node, msg: &str, found: Type, required: Type) {
        if !self.fits(found, required) {
            let d = self.differences(found, required);
            self.differ("JSC_TYPE_MISMATCH", n, msg, found, required, &d);
        }
    }
    fn mismatch_with(&mut self, n: Node, msg: &str, found: Type, required: Native) {
        self.mismatch(n, msg, found, self.t.native(required));
    }
    /// For JSC_INVALID_OPERAND_TYPE, which is off if no option asks for it.
    pub(super) fn bad_operand(&mut self, n: Node, msg: &str, found: Type, required: Type) {
        if self.checked.all_warnings {
            self.differ("JSC_INVALID_OPERAND_TYPE", n, msg, found, required, &Differences::default());
        } else {
            self.register(n, found, required);
        }
    }
    fn differences(&mut self, found: Type, required: Type) -> Differences {
        let mut d = Differences::default();
        let of = if self.t.is_structural(required) {
            required
        } else if self.t.is_union(required) {
            self.t.restrict_not_null_or_undefined(required)
        } else {
            return d;
        };
        if !self.t.is_structural(of) {
            return d;
        }
        let (of, o) = (self.t.to_object(of), self.t.to_object(found));
        if of.is_null() || o.is_null() {
            return d;
        }
        for k in self.t.all_names(of) {
            let Some(name) = k.as_str() else { continue };
            let to = self.t.property_type(of, k);
            if self.t.has_property(o, k) {
                let ty = self.t.property_type(o, k);
                if !self.fits(ty, to) {
                    d.mismatch.push(name);
                }
            } else if !self.t.is_explicitly_voidable(to) {
                d.missing.push(name);
            }
        }
        let names = &self.t.ast.names;
        for l in [&mut d.missing, &mut d.mismatch] {
            l.sort_by(|&a, &b| crate::types::compare_strings(names.get(a), names.get(b)));
        }
        d
    }
    /// formatFoundRequired.
    fn differ(&mut self, code: &'static str, n: Node, msg: &str, found: Type, required: Type, d: &Differences) {
        let (mut f, mut r) = (self.t.text(found), self.t.text(required));
        if f == r {
            let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
            f = text(self.t.annotation(found, false));
            r = text(self.t.annotation(required, false));
            if f == r {
                for (s, t) in [(&mut f, found), (&mut r, required)] {
                    if self.t.is_enum_element(t) {
                        s.push_str(&self.enum_place(t));
                    }
                }
            }
        }
        let list = |l: &[Str]| l.iter().map(|&s| self.t.ast.names.text(s)).collect::<Vec<_>>().join(",");
        let mut text = format!("{msg}\nfound   : {f}\nrequired: {r}");
        if !d.missing.is_empty() || !d.mismatch.is_empty() {
            text += &format!("\nmissing : [{}]\nmismatch: [{}]", list(&d.missing), list(&d.mismatch));
        }
        self.report(code, n, text, found, required);
    }
    fn enum_place(&self, element: Type) -> String {
        let e = self.t.enum_element(element);
        let [at, _] = self.t.ast.place(self.t.enum_source(e));
        let f = self.t.ast.file_of(at);
        let (line, column) = f.line_column(at - f.base);
        format!(" (enum definition: {}:{line}:{column})", f.name)
    }

    // --- values

    pub(super) fn expect_object(&mut self, n: Node, ty: Type, msg: &str) {
        if !self.t.matches(ty, Context::Object) {
            self.mismatch_with(n, msg, ty, Native::Object);
        }
    }
    pub(super) fn expect_actual_object(&mut self, n: Node, ty: Type, msg: &str) {
        if !self.t.is_object(ty) {
            self.mismatch_with(n, msg, ty, Native::Object);
        }
    }
    pub(super) fn expect_any_object(&mut self, n: Node, ty: Type, msg: &str) {
        let any = self.t.native(Native::NoObject);
        if !self.t.is_subtype(any, ty) && !self.t.is_empty_type(ty) {
            self.mismatch(n, msg, ty, any);
        }
    }
    /// expectAutoboxesToIterable.
    pub(super) fn expect_iterable(&mut self, n: Node, ty: Type, msg: &str) -> bool {
        let iterable = self.t.native(Native::Iterable);
        let u = self.t.union(ty);
        let l = if u.is_null() { Default::default() } else { self.t.alternates(u) };
        let fits = |x: &mut Typed, t: Type| {
            let b = x.t.autoboxes_to(t);
            x.t.is_subtype(if b.is_null() { t } else { b }, iterable)
        };
        let ok = if u.is_null() { fits(self, ty) } else { (0..l.len()).all(|i| fits(self, self.t.at(l, i))) };
        if !ok {
            self.mismatch(n, msg, ty, iterable);
        }
        ok
    }
    /// expectAutoboxesToIterableOrAsyncIterable: the type of the elements.
    pub(super) fn expect_iterable_or_async(&mut self, n: Node, ty: Type, msg: &str) -> Option<Type> {
        let r = self.elements_if_iterable(ty);
        if r.is_none() {
            let to = [self.t.native(Native::Iterator), self.t.native(Native::AsyncIterator)];
            let to = self.t.join_all(&to);
            self.mismatch(n, msg, ty, to);
        }
        r
    }
    pub(super) fn expect_async_return(&mut self, n: Node, ty: Type) {
        let (promise, unknown) = (self.t.native(Native::Promise), self.t.native(Native::Unknown));
        let promise = self.t.templatized_with(promise, &[unknown]);
        if !self.t.is_subtype(promise, ty) {
            let text = format!(
                "The return type of an async function must be a supertype of Promise\nfound: {}",
                self.t.text(ty)
            );
            self.report("JSC_INVALID_ASYNC_RETURN_TYPE", n, text, ty, promise);
        }
    }
    pub(super) fn expect_string(&mut self, n: Node, ty: Type, msg: &str) {
        if !self.t.matches(ty, Context::String) {
            self.mismatch_with(n, msg, ty, Native::String);
        }
    }
    pub(super) fn expect_number(&mut self, n: Node, ty: Type, msg: &str) {
        if !self.t.matches(ty, Context::Number) {
            self.mismatch_with(n, msg, ty, Native::Number);
        } else {
            self.expect_number_strict(n, ty, msg);
        }
    }
    fn expect_strict(&mut self, n: Node, ty: Type, msg: &str, to: Native) {
        let to = self.t.native(to);
        if ty != to && !self.t.is_subtype(ty, to) {
            self.bad_operand(n, msg, ty, to);
        }
    }
    pub(super) fn expect_number_strict(&mut self, n: Node, ty: Type, msg: &str) {
        self.expect_strict(n, ty, msg, Native::Number);
    }
    pub(super) fn expect_bits(&mut self, n: Node, ty: Type, msg: &str) {
        let any = self.checked.bitwisable;
        if !self.t.matches(ty, Context::Number) && !self.t.is_subtype(ty, any) {
            self.mismatch(n, msg, ty, any);
        } else {
            self.expect_number_strict(n, ty, msg);
        }
    }
    pub(super) fn expect_string_or_symbol(&mut self, n: Node, ty: Type, msg: &str) {
        if !self.t.matches(ty, Context::String) && !self.t.matches(ty, Context::Symbol) {
            self.mismatch_with(n, msg, ty, Native::StringSymbol);
        }
    }
    pub(super) fn expect_comparable(&mut self, n: Node, ty: Type, msg: &str) {
        let (to, objects) =
            (self.t.native(Native::BigIntNumberString), self.t.native(Native::BigIntNumberStringObject));
        if self.t.is_subtype(ty, to) || self.t.is_subtype(ty, objects) {
            return;
        }
        if self.t.matches(ty, Context::Number) || self.t.matches(ty, Context::String) {
            self.bad_operand(n, msg, ty, to);
        } else {
            self.mismatch(n, msg, ty, to);
        }
    }
    pub(super) fn expect_bigint_or_number(&mut self, n: Node, ty: Type, msg: &str) {
        let (to, objects) = (self.t.native(Native::BigIntNumber), self.t.native(Native::BigIntNumberObject));
        if self.t.is_subtype(ty, to) || self.t.is_subtype(ty, objects) {
            return;
        }
        if self.t.matches(ty, Context::Number) {
            self.bad_operand(n, msg, ty, to);
        } else {
            self.mismatch(n, msg, ty, to);
        }
    }
    /// expectNotNullOrUndefined.
    pub(super) fn expect_not_null(&mut self, n: Node, ty: Type, msg: &str, required: Native) -> bool {
        if self.t.is_no_type(ty)
            || self.t.is_unknown(ty)
            || !self.t.is_subtype(ty, self.t.native(Native::NullVoid))
            || self.has_unresolved(ty)
            || (self.t.ast.token(n) == GETPROP && self.t.is_null_type(ty) && !self.is_global_here())
        {
            return true;
        }
        self.mismatch_with(n, msg, ty, required);
        false
    }
    fn has_unresolved(&mut self, ty: Type) -> bool {
        let u = self.t.union(ty);
        if !u.is_null() {
            let l = self.t.alternates(u);
            if (0..l.len()).any(|i| self.has_unresolved(self.t.at(l, i))) {
                return true;
            }
        }
        self.t.is_no_resolved(ty)
    }
    /// expectIndexMatch: `at` is the index.
    pub(super) fn expect_index(&mut self, n: Node, at: Node, of: Type, index: Type) {
        if self.is_symbol_value(index) {
            return;
        }
        let access = "property access";
        let is_key = |x: &mut Typed| {
            x.t.matches(index, Context::Number)
                || x.t.matches(index, Context::String)
                || x.t.matches(index, Context::Symbol)
        };
        if self.t.is_unknown(of) {
            if !is_key(self) {
                self.mismatch_with(at, access, index, Native::NumberStringSymbol);
            } else {
                self.expect_strict(at, index, access, Native::NumberStringSymbol);
            }
            return;
        }
        let o = self.t.dereference(of);
        let key = self.t.keys().object_index;
        if !o.is_null() && self.t.has_template_key(o, key) {
            let to = self.t.resolved_template(o, key);
            self.expect_assignable(at, index, to, "restricted index type");
        } else if !o.is_null() && self.t.is_array(o) {
            if !self.t.matches(index, Context::Number) && !self.t.matches(index, Context::Symbol) {
                self.mismatch_with(at, "array access", index, Native::NumberSymbol);
            }
        } else if self.t.is_struct(of) {
            self.t.warn("JSC_ILLEGAL_PROPERTY_ACCESS", at, "Cannot do '[]' access on a struct".into());
        } else if self.t.matches(of, Context::Object) {
            self.expect_string_or_symbol(at, index, access);
        } else {
            let to = [self.t.native(Native::Array), self.t.native(Native::Object)];
            let to = self.t.join_all(&to);
            self.mismatch(n, "only arrays or objects can be accessed", of, to);
        }
    }

    // --- assignments

    /// None: not a type variable, so the types decide.
    fn fits_template(&mut self, ty: Type, to: Type) -> Option<bool> {
        self.t.is_template(to).then(|| {
            let left = self.t.template(to);
            self.t.has_bound_above(ty, left) || self.t.is_unknown(ty) || self.t.is_unknown(left)
        })
    }
    /// expectCanAssignTo.
    pub(super) fn expect_assignable(&mut self, n: Node, ty: Type, to: Type, msg: &str) -> bool {
        match self.fits_template(ty, to) {
            Some(false) => self.differ("JSC_TYPE_MISMATCH", n, msg, ty, to, &Differences::default()),
            None if !self.t.is_subtype(ty, to) => self.mismatch(n, msg, ty, to),
            _ => return true,
        }
        false
    }
    /// expectCanAssignToPropertyOf.
    pub(super) fn expect_property(&mut self, n: Node, ty: Type, to: Type, of: Node, name: Option<Str>) -> bool {
        let a = &self.t.ast;
        let owner = if a.token(n) == MEMBER_FIELD_DEF {
            let class = self.t.function(self.t.node_type(a.grandparent(n)));
            Owner::Class(self.t.instance_type(class))
        } else {
            Owner::Of(of)
        };
        self.expect_property_of(n, ty, to, self.type_of(of), owner, name)
    }
    pub(super) fn expect_property_of(
        &mut self,
        n: Node,
        ty: Type,
        to: Type,
        of: Type,
        owner: Owner,
        name: Option<Str>,
    ) -> bool {
        let fits_template = self.fits_template(ty, to);
        match fits_template {
            Some(true) => return true,
            None if self.t.is_no_type(to) || self.t.is_subtype(ty, to) => return true,
            None if self.t.is_function_prototype(of) => {
                let f = self.t.owner_function(self.t.to_object(of));
                if self.t.is_interface(f) && self.t.is_function(ty) && self.t.is_function(to) {
                    return true;
                }
            }
            _ => {}
        }
        let of = match owner {
            Owner::Of(n) => self.readable(n, true),
            Owner::Name(s) => self.t.ast.names.text(s),
            Owner::Class(t) => self.t.text(t),
        };
        let name = name.map_or("null".into(), |s| self.t.ast.names.text(s));
        let msg = format!("assignment to property {name} of {of}");
        if fits_template.is_some() {
            self.differ("JSC_TYPE_MISMATCH", n, &msg, ty, to, &Differences::default());
        } else {
            self.mismatch(n, &msg, ty, to);
        }
        false
    }
    pub(super) fn expect_can_cast(&mut self, n: Node, to: Type, from: Type) {
        if !self.t.can_cast(from, to) {
            let text = format!(
                "invalid cast - must be a subtype or supertype\nfrom: {}\nto  : {}",
                self.t.text(from),
                self.t.text(to)
            );
            self.report("JSC_INVALID_CAST", n, text, from, to);
        } else if !self.t.is_subtype(from, to) {
            self.register(n, from, to);
        }
    }

    // --- classes

    pub(super) fn expect_super_type(&mut self, n: Node, above: Type, below: Type) {
        let p = self.t.implicit_prototype(below);
        let mut declared = if p.is_null() { p } else { self.t.implicit_prototype(p) };
        if !declared.is_null() {
            declared = self.raw(declared);
        }
        if declared.is_null() || self.t.class(above) == Class::Unknown || self.t.equal(declared, above) {
            return;
        }
        // Java would also change the prototype of a class that has none, which is never so here.
        if self.t.equal(declared, self.t.native(Native::Object)) {
            let text = format!("Missing @extends tag on type {}", self.t.text(below));
            self.report("JSC_MISSING_EXTENDS_TAG", n, text, above, declared);
        } else {
            self.mismatch(n, "mismatch in declaration of superclass type", above, declared);
        }
    }
    pub(super) fn expect_extends(&mut self, n: Node, class: Type, above: Type) {
        if !self.t.is_constructor(above) || !self.t.is_constructor(class) {
            return;
        }
        let known = self.t.super_constructor(class);
        if known.is_null() {
            return;
        }
        let (above, known) = (self.t.instance_type(above), self.t.instance_type(known));
        if !self.t.equal(above, known) {
            self.mismatch(n, "mismatch in declaration of superclass type", above, known);
        }
    }
    /// expectAllInterfaceProperties.
    pub(super) fn expect_interface_properties(&mut self, n: Node, class: Type) {
        let of = self.t.instance_type(class);
        let start = self.t.push_all_interfaces(class);
        let end = self.t.stack_len();
        for i in start..end {
            self.expect_properties_of(n, of, self.t.stack_at(i));
        }
        self.t.pop_to(start);
        let l = self.t.extended_interfaces(class);
        for i in 0..l.len() {
            self.expect_properties_of(n, of, self.t.at(l, i));
        }
    }
    fn expect_properties_of(&mut self, n: Node, class: Type, of: Type) {
        for t in [of, self.t.implicit_prototype(of)] {
            if t.is_null() {
                continue;
            }
            let start = self.t.stack_len();
            self.t.push_own_keys(t);
            for i in start..self.t.stack_len() {
                self.expect_interface_property(n, class, of, self.t.stack_key(i));
            }
            self.t.pop_to(start);
        }
    }
    fn expect_interface_property(&mut self, n: Node, of: Type, interface: Type, k: Key) {
        let slot = self.t.closest(of, k);
        let class = self.t.constructor(of);
        let is_interface = self.t.is_interface(class);
        let (owner, by_interface) = if slot == 0 { (Type::NULL, false) } else { self.owner_of(slot) };
        if slot == 0 || (!is_interface && by_interface) {
            if is_interface || self.t.is_abstract(class) {
                return;
            }
            let ty = self.t.property_type(interface, k);
            if self.t.is_voidable(ty) {
                return;
            }
            let text = format!(
                "property {} on interface {} is not implemented by type {}",
                self.key_text(k),
                self.reference_text(interface),
                self.t.text(of)
            );
            return self.report("JSC_INTERFACE_METHOD_NOT_IMPLEMENTED", n, text, of, interface);
        }
        if is_interface && !self.t.equal(owner, of) {
            return;
        }
        let p = *self.t.prop(slot);
        self.check_property_type(if p.node.is_null() { n } else { p.node }, of, interface, k, p.ty);
    }
    /// checkPropertyType.
    pub(super) fn check_property_type(&mut self, n: Node, of: Type, above: Type, k: Key, found: Type) {
        let mut required = self.t.property_type(above, k);
        if self.t.has_templates(required) {
            required = self.t.replace_with_map_of(of, required);
        }
        if self.fits(found, required) {
            return;
        }
        let (name, by) = (self.key_text(k), self.reference_text(above));
        let (r, f) = (self.t.text(required), self.t.text(found));
        let (code, text) = if self.t.is_interface(self.t.constructor(above)) {
            let text = format!(
                "mismatch of the {name} property on type {} and the type of the property it overrides from \
                 interface {by}\noriginal: {r}\noverride: {f}",
                self.t.text(of)
            );
            ("JSC_HIDDEN_INTERFACE_PROPERTY_MISMATCH", text)
        } else {
            let text = format!(
                "mismatch of the {name} property type and the type of the property it overrides from superclass \
                 {by}\noriginal: {r}\noverride: {f}"
            );
            ("JSC_HIDDEN_SUPERCLASS_PROPERTY_MISMATCH", text)
        };
        self.report(code, n, text, found, required);
    }
    /// expectAbstractMethodsImplemented.
    pub(super) fn expect_abstract_methods(&mut self, n: Node, class: Type) {
        let mut above = self.t.super_constructor(class);
        let mut all: Vec<(Key, Type)> = Vec::new();
        while !above.is_null() && self.t.is_abstract(above) {
            let of = self.t.instance_type(above);
            let p = self.t.prototype(above);
            let start = self.t.stack_len();
            self.t.push_own_keys(p);
            for i in start..self.t.stack_len() {
                let k = self.t.stack_key(i);
                if self.is_abstract_method(of, k) && !all.iter().any(|x| x.0 == k) {
                    all.push((k, of));
                }
            }
            self.t.pop_to(start);
            above = self.t.super_constructor(above);
        }
        let instance = self.t.instance_type(class);
        for (k, of) in all {
            let ty = self.t.find_property_type(instance, k);
            let f = self.t.function(ty);
            if f.is_null() || self.t.is_abstract(f) {
                let text = format!(
                    "property {} on abstract class {} is not implemented by type {}",
                    self.key_text(k),
                    self.t.text(of),
                    self.t.text(instance)
                );
                self.report("JSC_ABSTRACT_METHOD_NOT_IMPLEMENTED", n, text, instance, of);
            }
        }
    }
    fn is_abstract_method(&mut self, of: Type, k: Key) -> bool {
        let ty = self.t.find_property_type(of, k);
        let f = if ty.is_null() { ty } else { self.t.function(ty) };
        !f.is_null() && self.t.is_abstract(f)
    }

    // --- type parameters

    /// expectWellFormedTemplatizedType.
    pub(super) fn expect_well_formed(&mut self, n: Node) {
        let ty = self.t.node_type(n);
        if !ty.is_null() {
            self.is_well_formed(n, ty);
        }
    }
    fn is_well_formed(&mut self, n: Node, ty: Type) -> bool {
        if bit_of(&self.checked.well_formed, ty) {
            return true;
        }
        let ok = match self.t.class(ty) {
            Class::EnumElement => {
                let of = self.t.primitive(ty);
                of.is_null() || self.is_well_formed(n, of)
            }
            Class::Function => {
                let l = self.t.params(ty);
                (0..l.len()).all(|i| self.is_well_formed(n, self.t.param(l, i).ty))
                    && self.is_well_formed(n, self.t.return_type(ty))
            }
            Class::Named => self.is_well_formed(n, self.t.referenced(ty)),
            Class::Union => {
                let l = self.t.alternates(ty);
                (0..l.len()).all(|i| self.is_well_formed(n, self.t.at(l, i)))
            }
            Class::Templatized => self.has_types_in_bounds(n, ty),
            Class::Template => !self.t.is_bound_cyclic(ty) && self.is_well_formed(n, self.t.bound(ty)),
            _ => true,
        };
        if ok && self.t.is_resolved(ty) {
            put_bit(&mut self.checked.well_formed, ty);
        }
        ok
    }
    fn has_types_in_bounds(&mut self, n: Node, ty: Type) -> bool {
        let mut keys = Vec::new();
        self.t.template_keys(self.t.referenced(ty), &mut keys);
        let l = self.t.template_types(ty);
        for (i, &key) in keys.iter().enumerate().take(l.len()) {
            let (x, bound) = (self.t.at(l, i), self.t.bound(key));
            if !self.t.is_subtype(x, bound) {
                let text = format!(
                    "Bounded generic type error. {} assigned to template type {} is not a subtype of bound {}",
                    self.t.text(x),
                    self.reference_text(key),
                    self.t.text(bound)
                );
                self.report("JSC_BOUNDED_GENERIC_TYPE_ERROR", n, text, x, bound);
                return false;
            }
        }
        true
    }

    // --- names of types

    /// getReadableTypeName.
    pub(super) fn readable(&mut self, n: Node, dereference: bool) -> String {
        let mut ty = self.type_of(n);
        if dereference {
            let boxed = self.t.autobox(ty);
            if !self.t.is_no_type(boxed) {
                ty = boxed;
            }
        }
        if let Some(s) = self.simple_name(ty) {
            return s;
        }
        if self.t.ast.token(n) == GETPROP {
            let of = self.t.dereference(self.type_of(self.t.ast.first(n)));
            let slot = if of.is_null() { 0 } else { self.t.closest(of, self.t.ast.string(n).into()) };
            if slot != 0 {
                let owner = self.t.prop(slot).owner;
                if self.is_readable(owner) {
                    return format!("{}.{}", self.t.text(owner), self.t.ast.names.text(self.t.ast.string(n)));
                }
            }
        }
        if self.t.ast.is_qualified_name(n) {
            let name = self.t.ast.qualified_name(n);
            self.t.ast.names.text(name)
        } else if self.t.is_function(ty) {
            "function".into()
        } else {
            self.t.text(ty)
        }
    }
    fn is_readable(&self, t: Type) -> bool {
        self.t.is_instance(t)
            || self.t.is_function_prototype(t)
            || (self.t.is_enum_element(t) && !self.t.constructor(t).is_null())
    }
    fn simple_name(&mut self, ty: Type) -> Option<String> {
        if self.t.class(ty) == Class::All || self.t.is_value(ty) || self.t.is_function_prototype(ty) {
            return Some(self.t.text(ty));
        }
        if self.t.class(ty) == Class::Union {
            let l = self.t.alternates(ty);
            let mut s = String::from("(");
            for i in 0..l.len() {
                if i > 0 {
                    s.push('|');
                }
                s += &self.simple_name(self.t.at(l, i))?;
            }
            return Some(s + ")");
        }
        if !self.t.is_object_class(ty) || !self.is_readable(self.t.to_object(ty)) {
            return None;
        }
        // Java prefers the name the class had before a pass renamed it. None did.
        Some(self.t.text(ty))
    }
}
