//! SemanticReverseAbstractInterpreter and ClosureReverseAbstractInterpreter: what the state is
//! where a condition is known to be true or false.
use super::flow::Flow;
use super::*;
use crate::types::Class;

/// Outcome.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    True,
    False,
    Nullish,
}
use Outcome::{False, True};

impl Outcome {
    pub fn of(b: bool) -> Outcome {
        if b { True } else { False }
    }
    fn not(self) -> Outcome {
        Outcome::of(self != True)
    }
}

/// RefinementTrackingFlowScope: a state, and the names that get another type in it are noted in
/// `Refined::names`. `by` is a row of `Refined::by`, 0: nobody wants to know.
#[derive(Clone, Copy)]
struct Seen {
    flow: Flow,
    by: u32,
}

#[derive(Default)]
pub struct Refined {
    /// Of a list of names all that counts is whether there is just one.
    names: Vec<(Str, bool)>,
    /// A list, and who else wants to know.
    by: Vec<(u32, u32)>,
}

impl Refined {
    fn clear(&mut self) {
        self.names.clear();
        self.by.clear();
        self.by.push((0, 0));
    }
    fn note(&mut self, mut by: u32, name: Str) {
        while by != 0 {
            let (list, next) = self.by[by as usize];
            let x = &mut self.names[list as usize];
            if x.0 == Str(0) {
                x.0 = name;
            } else if x.0 != name {
                x.1 = true;
            }
            by = next;
        }
    }
    fn watch(&mut self, s: Seen, list: u32) -> Seen {
        self.by.push((list, s.by));
        Seen { flow: s.flow, by: self.by.len() as u32 - 1 }
    }
    fn only(&self, list: u32) -> Option<Str> {
        let (name, more) = self.names[list as usize];
        (name != Str(0) && !more).then_some(name)
    }
}

#[derive(Clone, Copy)]
enum Merge {
    Equal,
    Unequal,
    Same,
    Different,
    Ordered,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Typeof {
    Number,
    Boolean,
    String,
    Symbol,
    Undefined,
    Object,
    Function,
    BigInt,
    Other,
}

/// The visitors that restrict a type.
#[derive(Clone, Copy)]
enum Restrict {
    /// typeof x == value, or not.
    Typeof(Typeof, bool),
    /// x instanceof the function; null for an unknown one.
    Instance(Type, bool),
    Array(bool),
    Object(bool),
}

impl Typed {
    /// getPreciserScopeKnowingConditionOutcome.
    pub(super) fn given(&mut self, condition: Node, flow: Flow, outcome: Outcome) -> Flow {
        self.refined.clear();
        self.precise(condition, Seen { flow, by: 0 }, outcome).flow
    }

    fn precise(&mut self, c: Node, s: Seen, o: Outcome) -> Seen {
        let a = &self.t.ast;
        let token = a.token(c);
        let (first, last) = (a.first(c), a.last(c));
        match token {
            CALL => {
                if a.next(first) == last && a.token(first) == GETPROP && a.is_qualified_name(last) {
                    let receiver = a.first(first);
                    if a.is_name_of(receiver, self.words.goog) && a.string(first) == self.infer_names.is_object {
                        let ty = self.refinable(last, s.flow);
                        let ty = if ty.is_null() {
                            if o == True { self.t.native(Native::Object) } else { ty }
                        } else {
                            self.restrict(ty, Restrict::Object(o == True))
                        };
                        return if ty.is_null() { s } else { self.narrow(s, last, ty) };
                    }
                }
                let a = &self.t.ast;
                let arg = a.next(first);
                let k = &self.infer_names;
                if !arg.is_null() && a.is_qualified_as(first, &[k.is_array, k.array]) {
                    let ty = self.refinable(arg, s.flow);
                    if !ty.is_null() {
                        let to = self.restrict(ty, Restrict::Array(o == True));
                        return self.maybe_narrow(s, arg, ty, to);
                    }
                }
                s
            }
            EQ | NE | SHEQ | SHNE | CASE => {
                let (left, right) =
                    if token == CASE { (a.first(a.grandparent(c)), first) } else { (first, last) };
                let (x, value) = if a.token(left) == TYPEOF && a.token(right) == STRINGLIT {
                    (a.first(left), right)
                } else if a.token(right) == TYPEOF && a.token(left) == STRINGLIT {
                    (a.first(right), left)
                } else {
                    (Node::NULL, Node::NULL)
                };
                let equals = matches!(token, EQ | SHEQ | CASE) == (o == True);
                if !x.is_null() {
                    let ty = self.refinable(x, s.flow);
                    if !ty.is_null() {
                        let value = self.typeof_value(value);
                        let to = self.restrict(ty, Restrict::Typeof(value, equals));
                        return self.maybe_narrow(s, x, ty, to);
                    }
                }
                let how = match (token, equals) {
                    (EQ | NE, true) => Merge::Equal,
                    (EQ | NE, false) => Merge::Unequal,
                    (_, true) => Merge::Same,
                    (_, false) => Merge::Different,
                };
                self.equality(s, left, right, how)
            }
            LT | LE | GT | GE => {
                if o == True { self.equality(s, first, last, Merge::Ordered) } else { s }
            }
            AND if o == True => self.both(s, first, last, True),
            AND => self.either(s, first, last, True),
            OR if o != True => self.both(s, first, last, False),
            OR => self.either(s, first, last, False),
            NAME | GETPROP => {
                let ty = self.refinable(c, s.flow);
                if ty.is_null() {
                    return s;
                }
                let to = self.given_type(ty, o);
                self.maybe_narrow(s, c, ty, to)
            }
            ASSIGN => {
                let s = self.precise(last, s, o);
                self.precise(first, s, o)
            }
            NOT => self.precise(first, s, o.not()),
            INSTANCEOF => {
                let ty = self.refinable(first, s.flow);
                if ty.is_null() {
                    return s;
                }
                let of = self.t.node_type(last);
                let f = if of.is_null() { of } else { self.t.function(of) };
                let to = self.restrict(ty, Restrict::Instance(f, o == True));
                self.maybe_narrow(s, first, ty, to)
            }
            IN if o == True && a.token(first) == STRINGLIT => {
                let name = a.string(first);
                self.has_property(s, last, name)
            }
            _ => s,
        }
    }

    fn given_type(&mut self, ty: Type, o: Outcome) -> Type {
        match o {
            True | False => self.t.given_outcome(ty, o == True),
            Outcome::Nullish => self.t.given_nullish(ty),
        }
    }

    /// getTypeIfRefinable, or null.
    fn refinable(&mut self, n: Node, f: Flow) -> Type {
        let is_name = self.t.ast.token(n) == NAME;
        if !is_name && self.t.ast.token(n) != GETPROP {
            return Type::NULL;
        }
        let name = self.t.ast.qualified_name(n);
        if name == Str(0) && !is_name {
            return Type::NULL;
        }
        let (v, own) = self.flows.look_up(&mut self.t, f, name);
        if !own.is_null() {
            return own;
        }
        if v == 0 && is_name {
            return own;
        }
        let ty = if v == 0 { own } else { self.t.var(v).ty };
        if !ty.is_null() {
            return ty;
        }
        if is_name { self.t.node_type(n) } else { self.type_of(n) }
    }
    /// declareNameInScope.
    fn narrow(&mut self, s: Seen, n: Node, ty: Type) -> Seen {
        let flow = match self.t.ast.token(n) {
            NAME => {
                let name = self.t.ast.string(n);
                self.refined.note(s.by, name);
                let v = self.t.find(s.flow.scope, name);
                self.flows.infer(&mut self.t, s.flow, v, name, ty)
            }
            GETPROP => {
                let name = self.t.ast.qualified_name(n);
                self.refined.note(s.by, name);
                let from = self.type_of(n);
                self.flows.infer_qualified(&mut self.t, s.flow, n, name, [from, ty], false)
            }
            _ => s.flow,
        };
        Seen { flow, by: s.by }
    }
    /// maybeRestrictName.
    fn maybe_narrow(&mut self, s: Seen, n: Node, from: Type, to: Type) -> Seen {
        if to.is_null() || to == from { s } else { self.narrow(s, n, to) }
    }

    fn equality(&mut self, s: Seen, left: Node, right: Node, how: Merge) -> Seen {
        let l = self.refinable(left, s.flow);
        let r = self.refinable(right, s.flow);
        let a = if l.is_null() { self.t.node_type(left) } else { l };
        let b = if r.is_null() { self.t.node_type(right) } else { r };
        if (l.is_null() && r.is_null()) || ((a.is_null() || b.is_null()) && !matches!(how, Merge::Ordered)) {
            return s;
        }
        let (x, y) = match how {
            Merge::Equal => self.t.under_equality(a, b),
            Merge::Unequal => self.t.under_inequality(a, b),
            Merge::Different => self.t.under_shallow_inequality(a, b),
            Merge::Same => {
                let m = self.t.meet(a, b);
                (m, m)
            }
            Merge::Ordered => [a, b]
                .map(|x| if x.is_null() { x } else { self.t.restrict_not_undefined(x) })
                .into(),
        };
        let s = if l.is_null() { s } else { self.maybe_narrow(s, left, a, x) };
        if r.is_null() { s } else { self.maybe_narrow(s, right, b, y) }
    }

    /// caseAndOrNotShortCircuiting: both sides have the outcome.
    fn both(&mut self, mut s: Seen, left: Node, right: Node, o: Outcome) -> Seen {
        let l = self.refinable(left, s.flow);
        let mut ty = l;
        if l.is_null() {
            ty = self.t.node_type(left);
            s = self.precise(left, s, o);
        }
        if ty.is_null() {
            return self.precise(right, s, o);
        }
        if !l.is_null() {
            let to = self.given_type(l, o);
            s = self.maybe_narrow(s, left, l, to);
        }
        let r = self.refinable(right, s.flow);
        if r.is_null() {
            return self.precise(right, s, o);
        }
        if o == True {
            let to = self.given_type(r, o);
            return self.maybe_narrow(s, right, r, to);
        }
        s
    }
    /// caseAndOrMaybeShortCircuiting: at least one side has not the outcome.
    fn either(&mut self, s: Seen, left: Node, right: Node, o: Outcome) -> Seen {
        let plain = Seen { flow: s.flow, by: 0 };
        let list = self.refined.names.len() as u32;
        self.refined.names.extend([(Str(0), false); 2]);
        let watched = self.refined.watch(s, list);
        let l = self.precise(left, watched, o.not());
        let Some(name) = self.refined.only(list) else { return plain };
        let Some(x) = self.type_in(l.flow, name) else { return plain };

        // The same state, but the names go to the second list.
        let watched = self.refined.watch(s, list + 1);
        let r = self.precise(left, watched, o);
        let r = self.refined.watch(r, list + 1);
        let r = self.precise(right, r, o.not());
        if self.refined.only(list + 1) != Some(name) {
            return plain;
        }
        let Some(y) = self.type_in(r.flow, name) else { return plain };
        let ty = self.t.join(x, y);
        let v = self.t.find(plain.flow.scope, name);
        Seen { flow: self.flows.infer(&mut self.t, plain.flow, v, name, ty), by: 0 }
    }
    fn type_in(&mut self, f: Flow, name: Str) -> Option<Type> {
        let (v, own) = self.flows.look_up(&mut self.t, f, name);
        let ty = if own.is_null() && v != 0 { self.t.var(v).ty } else { own };
        (!ty.is_null()).then_some(ty)
    }

    /// caseIn.
    fn has_property(&mut self, s: Seen, object: Node, property: Str) -> Seen {
        let ty = self.t.node_type(object);
        if !ty.is_null() {
            let ty = self.t.restrict_not_null_or_undefined(ty);
            let o = self.t.to_object(ty);
            if !o.is_null() && self.t.has_property(o, property.into()) {
                return s;
            }
        }
        let name = self.t.ast.qualified_name(object);
        if name == Str(0) {
            return s;
        }
        let name = self.t.ast.names.join(name, property);
        if self.flows.look_up(&mut self.t, s.flow, name) != (0, Type::NULL) {
            return s;
        }
        self.refined.note(s.by, name);
        let unknown = self.t.native(Native::Unknown);
        let flow = self.flows.infer_qualified(&mut self.t, s.flow, object, name, [unknown; 2], false);
        Seen { flow, by: s.by }
    }

    // --- restricted types

    fn typeof_value(&self, n: Node) -> Typeof {
        match self.t.ast.names.get(self.t.ast.string(n)) {
            b"number" => Typeof::Number,
            b"boolean" => Typeof::Boolean,
            b"string" => Typeof::String,
            b"symbol" => Typeof::Symbol,
            b"undefined" => Typeof::Undefined,
            b"object" => Typeof::Object,
            b"function" => Typeof::Function,
            b"bigint" => Typeof::BigInt,
            _ => Typeof::Other,
        }
    }
    /// Null for a type that has nothing in common with it.
    fn restrict(&mut self, ty: Type, by: Restrict) -> Type {
        let unknown = self.t.native(Native::Unknown);
        let class = self.t.class(ty);
        match class {
            Class::No => return ty,
            Class::EnumElement => {
                let from = self.t.primitive(ty);
                let to = self.restrict(from, by);
                return if !to.is_null() && self.t.equal(from, to) { ty } else { to };
            }
            Class::Named => return self.restrict(self.t.referenced(ty), by),
            Class::Union => {
                if let Restrict::Instance(f, truthy) = by {
                    if f.is_null() {
                        return ty;
                    }
                    if !self.t.has_instance_type(f) {
                        return Type::NULL;
                    }
                    let i = self.t.instance_type(f);
                    return if truthy { self.t.meet(ty, i) } else { self.t.union_without(ty, i) };
                }
                let l = self.t.alternates(ty);
                let mut r = Type::NULL;
                for i in 0..l.len() {
                    let x = self.restrict(self.t.at(l, i), by);
                    if !x.is_null() {
                        r = if r.is_null() { x } else { self.t.join(x, r) };
                    }
                }
                return r;
            }
            _ => {}
        }
        let is_top = matches!(class, Class::All | Class::Unknown);
        let top = if class == Class::Unknown { self.t.native(Native::CheckedUnknown) } else { ty };
        let is_function = class == Class::Function;
        let is_object = !is_function && class > Class::Unknown && class != Class::NoObject;
        let when = |b: bool| if b { ty } else { Type::NULL };
        match by {
            Restrict::Typeof(value, equals) => {
                let is = match class {
                    Class::All | Class::Unknown => {
                        let named = if equals { self.typeof_type(value) } else { Type::NULL };
                        return if named.is_null() { top } else { named };
                    }
                    Class::NoObject => matches!(value, Typeof::Object | Typeof::Function),
                    Class::Boolean => value == Typeof::Boolean,
                    Class::Function => value == Typeof::Function,
                    Class::Null => value == Typeof::Object,
                    Class::Number => value == Typeof::Number,
                    Class::BigInt => value == Typeof::BigInt,
                    Class::String => value == Typeof::String,
                    Class::Symbol | Class::KnownSymbol => value == Typeof::Symbol,
                    Class::Void => value == Typeof::Undefined,
                    _ if value == Typeof::Function => {
                        let f = self.t.native(Native::Function);
                        if equals {
                            return self.t.meet(f, ty);
                        }
                        return when(!self.t.is_subtype(ty, f));
                    }
                    _ => value == Typeof::Object,
                };
                when(is == equals)
            }
            Restrict::Instance(f, truthy) => {
                let makes = !f.is_null() && self.t.has_instance_type(f);
                if truthy && class == Class::Unknown {
                    return if makes { self.t.instance_type(f) } else { unknown };
                }
                if !is_function && !is_object && !(truthy && is_top) {
                    return if truthy { Type::NULL } else { top };
                }
                if f.is_null() {
                    return ty;
                }
                if !makes {
                    return Type::NULL;
                }
                let i = self.t.instance_type(f);
                if truthy { self.t.meet(ty, i) } else { when(!self.t.is_subtype(ty, i)) }
            }
            Restrict::Array(truthy) => {
                let array = self.t.native(Native::Array);
                if !truthy {
                    return if is_object && self.t.is_subtype(ty, array) { Type::NULL } else { top };
                }
                if is_top {
                    return if class == Class::All { array } else { top };
                }
                if is_object && self.t.is_subtype(array, ty) { array } else { Type::NULL }
            }
            Restrict::Object(truthy) => {
                if truthy {
                    if is_top { self.t.native(Native::NoObject) } else { when(is_object || is_function) }
                } else if is_object || is_function {
                    Type::NULL
                } else {
                    top
                }
            }
        }
    }
    /// getNativeTypeForTypeOf.
    fn typeof_type(&mut self, v: Typeof) -> Type {
        self.t.native(match v {
            Typeof::Number => Native::Number,
            Typeof::Boolean => Native::Boolean,
            Typeof::String => Native::String,
            Typeof::Symbol => Native::Symbol,
            Typeof::Undefined => Native::Void,
            Typeof::Function => Native::Function,
            Typeof::Object => {
                if self.object_or_null.is_null() {
                    self.object_or_null = self.t.nullable(self.t.native(Native::Object));
                }
                return self.object_or_null;
            }
            Typeof::BigInt | Typeof::Other => return Type::NULL,
        })
    }
}
