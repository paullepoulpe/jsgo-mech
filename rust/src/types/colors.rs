//! JSTypeReconserializer: gives every node a color for its type. The types are gone after it.
use super::function_type::{ASSERTS_MATCHES_RETURN, ASSERTS_TRUTHY};
use super::*;
use crate::colors::{CLOSURE_ASSERT, CONSTRUCTOR, Color, Colors, ColorsBuilder, INVALIDATING, KEEP_NAMES, union_id};
use crate::farm;
use crate::names::Names;
use crate::node::flag;
use crate::token::Token::*;
use rustc_hash::FxHashSet;

const NONE_YET: u32 = u32::MAX;

struct Collector<'a> {
    t: &'a mut Types,
    b: ColorsBuilder,
    /// SeenTypeRecord: its color, and for a union its members. The first are the ones that always are.
    records: Vec<(Color, Vec<u32>)>,
    /// The number of its record, by type.
    of: Vec<u32>,
    by_color: FxHashMap<Color, u32>,
    /// All types of a record.
    types: Vec<(u32, Type)>,
    edges: Vec<(u32, u32)>,
    standard: FxHashMap<Type, u64>,
    bytes: Vec<u8>,
}

pub struct Converted {
    pub ast: Ast,
    pub colors: Colors,
    /// The colors by node.
    pub nodes: Vec<Color>,
    /// The colors of the libraries, by their numbers there.
    pub libraries: Vec<Vec<Color>>,
}

impl Collector<'_> {
    fn is_of_color(&mut self, t: Type, c: Color) -> u32 {
        let next = self.records.len() as u32;
        let r = *self.by_color.entry(c).or_insert(next);
        if r == next {
            self.records.push((c, vec![]));
        }
        self.remember(t, r);
        self.types.push((r, t));
        r
    }
    fn remember(&mut self, t: Type, r: u32) {
        let i = t.0 as usize;
        if i >= self.of.len() {
            self.of.resize((i + 1).max(self.t.len()), NONE_YET);
        }
        self.of[i] = r;
    }

    /// recordType. The number of a record is the pointer of the color in Java's file.
    fn record(&mut self, ty: Type) -> u32 {
        if let Some(&r) = self.of.get(ty.0 as usize)
            && r != NONE_YET
        {
            return r;
        }
        let t = &mut *self.t;
        let forwarded = match t.class(ty) {
            Class::Named | Class::Templatized | Class::EnumElement => t.link(ty),
            Class::KnownSymbol => t.native(Native::Symbol),
            Class::Function => t.fun(ty).canonical,
            _ => Type::NULL,
        };
        let r = if !forwarded.is_null() {
            self.record(forwarded)
        } else if t.is_unknown(ty) || t.is_no_resolved(ty) || t.is_template(ty) {
            Color::UNKNOWN.0 - 1
        } else if t.is_function(ty) && !t.has_instance_type(ty) && t.closure_primitive(ty) == 0 {
            Color::TOP_FUNCTION.0 - 1
        } else if t.is_union(ty) {
            return self.record_union(ty);
        } else {
            return self.record_object(ty);
        };
        self.remember(ty, r);
        r
    }

    fn record_union(&mut self, ty: Type) -> u32 {
        let list = self.t.unions[self.t.rec(ty).data as usize].list;
        let mut members = vec![];
        for i in 0..list.len() {
            let r = self.record(self.t.at(list, i));
            let of_union = std::mem::take(&mut self.records[r as usize].1);
            let one = [r];
            for &m in if of_union.is_empty() { &one[..] } else { &of_union } {
                if !members.contains(&m) {
                    members.push(m);
                }
            }
            self.records[r as usize].1 = of_union;
        }
        if let [one] = members[..] {
            self.remember(ty, one);
            return one;
        }
        let mut ids: Vec<u64> = members.iter().map(|&m| self.b.id(self.records[m as usize].0)).collect();
        let c = self.b.color(union_id(&mut ids));
        let r = self.is_of_color(ty, c);
        if self.records[r as usize].1.is_empty() {
            members.sort_unstable();
            self.records[r as usize].1 = members;
        }
        r
    }

    fn record_object(&mut self, ty: Type) -> u32 {
        let id = self.id(ty);
        let c = self.b.color(id);
        let r = self.is_of_color(ty, c);
        let ctor = self.t.constructor(ty);
        if !ctor.is_null() {
            let mut above = vec![];
            for l in [self.t.extended_interfaces(ctor), self.t.own_implemented(ctor)] {
                for i in 0..l.len() {
                    above.push((r, self.record(self.t.at(l, i))));
                }
            }
            self.edges.extend(above);
        }
        let proto = self.t.implicit_prototype(ty);
        if !proto.is_null() {
            let s = self.record(proto);
            self.edges.push((r, s));
        }
        if self.t.is_function(ty) && self.t.has_instance_type(ty) {
            let (instance, prototype) = (self.t.instance_type(ty), self.t.prototype(ty));
            if !instance.is_null() {
                self.record(instance);
                self.record(prototype);
            }
        }
        r
    }

    /// JSTypeColorIdHasher.
    fn id(&mut self, ty: Type) -> u64 {
        if let Some(&id) = self.standard.get(&ty) {
            return id;
        }
        let t = &mut *self.t;
        let mut b = std::mem::take(&mut self.bytes);
        b.clear();
        let is_function = t.is_function(ty);
        if is_function && t.has_instance_type(ty) {
            b.extend(0x8c8b_70dbu32.to_le_bytes());
        }
        if t.has_reference_name(ty) {
            let name = t.reference_name(ty).expect("a name");
            b.extend(t.ast.names.get(name));
            let source = match t.class(ty) {
                Class::Enum => Type::NULL,
                _ if is_function => ty,
                Class::Prototype if t.is_function_prototype(ty) => t.owner_function(ty),
                _ => t.constructor(ty),
            };
            let module = if t.class(ty) == Class::Enum {
                Some(t.enum_module(ty))
            } else {
                (!source.is_null()).then(|| t.fun(source).module)
            };
            match module {
                None => b.extend(0x660b_e782u32.to_le_bytes()),
                Some(Str(0)) => b.extend(0x2593_c5ffu32.to_le_bytes()),
                Some(m) => b.extend(t.ast.names.get(m)),
            }
        } else {
            for s in t.own_names(ty) {
                b.extend(t.ast.names.get(s));
            }
        }
        let id = farm::hash(&b);
        self.bytes = b;
        id
    }
}

impl Types {
    /// getOwnPropertyNames, which for a function has the prototype first, if there is one by now.
    fn own_names(&mut self, t: Type) -> Vec<Str> {
        let has_prototype = self.class(t) == Class::Function && self.fun(t).prototype != 0;
        let keys = self.own_keys(t);
        has_prototype.then_some(Names::PROTOTYPE).into_iter().chain(keys.iter().filter_map(|k| k.as_str())).collect()
    }
    fn is_nominal_constructor(&self, t: Type) -> bool {
        let f = self.function(t);
        !f.is_null() && self.has_instance_type(f) && (!self.source(f).is_null() || self.is_native_object(f))
    }
    /// InvalidatingTypes.isAmbiguousOrStructuralType.
    /// FunctionType.isAmbiguousConstructor. The functions come in any order, but the answer is the
    /// same: it depends on the classes above and on nothing that changes by now.
    fn is_ambiguous(&mut self, f: Type) -> bool {
        if self.fun(f).ambiguous || self.is_unknown(f) {
            return true;
        }
        if self.is_native_object(f) {
            return false;
        }
        let above = self.super_constructor(f);
        if above.is_null() || self.is_ambiguous(above) {
            return true;
        }
        self.fun(f).source.is_null()
            && !self.reference_name(f).is_some_and(|s| self.ast.names.get(s).ends_with(b"(Proxy)"))
    }
    fn is_ambiguous_or_structural(&mut self, t: Type) -> bool {
        match self.class(t) {
            Class::Enum => false,
            Class::EnumElement => {
                let p = self.to_object(self.primitive(t));
                p.is_null() || self.is_ambiguous_or_structural(p)
            }
            _ if self.is_function(t) => !self.is_nominal_constructor(t) || self.is_ambiguous(t),
            _ if self.is_function_prototype(t) => {
                let f = self.owner_function(t);
                f.is_null()
                    || !self.is_nominal_constructor(f)
                    || self.is_ambiguous(f)
                    || self.is_structural_interface(f)
            }
            _ if self.is_instance(t) => {
                let f = self.constructor(t);
                f.is_null() || self.is_ambiguous(f) || self.is_structural_interface(f)
            }
            _ => true,
        }
    }
    /// InvalidatingTypes.Builder.addTypeWithReason.
    fn add_mismatch(&mut self, t: Type, out: &mut Vec<Type>) {
        let t = self.restrict_not_null_or_undefined(t);
        let u = self.union(t);
        if !u.is_null() {
            let l = self.unions[self.rec(u).data as usize].list;
            return (0..l.len()).for_each(|i| self.add_mismatch(self.at(l, i), out));
        }
        let e = self.enum_element(t);
        if !e.is_null() {
            return self.add_mismatch(self.primitive(e), out);
        }
        let o = self.to_object(t);
        if o.is_null() {
            return;
        }
        let proto = self.implicit_prototype(o);
        let third = if self.is_constructor(o) {
            self.instance_type(self.function(o))
        } else if self.is_instance(o) {
            self.constructor(o)
        } else {
            Type::NULL
        };
        for mut t in [o, proto, third] {
            if t.is_null() {
                continue;
            }
            let of = self.templatized(t);
            if !of.is_null() {
                t = self.link(of);
            }
            if !self.is_ambiguous_or_structural(t) {
                out.push(self.strip(t));
            }
        }
    }

    /// ConvertTypesToColors, without the comments. The colors are by node.
    pub fn into_colors(mut self, mismatches: &[(Node, Type, Type)], libraries: &[u8]) -> Converted {
        use Native as N;
        let mut invalid = vec![];
        for &(_, found, required) in mismatches {
            self.add_mismatch(found, &mut invalid);
            self.add_mismatch(required, &mut invalid);
        }
        let native = [
            N::FunctionFunction,
            N::Function,
            N::FunctionPrototype,
            N::FunctionInstancePrototype,
            N::Object,
            N::ObjectPrototype,
            N::ObjectFunction,
        ];
        invalid.extend(native.map(|n| self.native(n)));

        let b = ColorsBuilder::new(&mut self.ast.names, libraries);
        use crate::colors::standard as s;
        let standard = [
            (N::Arguments, s::ARGUMENTS),
            (N::Array, s::ARRAY),
            (N::ReadonlyArray, s::READONLY_ARRAY),
            (N::AsyncIteratorIterable, s::ASYNC_ITERATOR_ITERABLE),
            (N::Generator, s::GENERATOR),
            (N::ITemplateArray, s::I_TEMPLATE_ARRAY),
            (N::Iterator, s::ITERATOR),
            (N::Promise, s::PROMISE),
            (N::BigIntObject, s::BIGINT_OBJECT),
            (N::BooleanObject, s::BOOLEAN_OBJECT),
            (N::NumberObject, s::NUMBER_OBJECT),
            (N::StringObject, s::STRING_OBJECT),
            (N::SymbolObject, s::SYMBOL_OBJECT),
        ];
        let mut c = Collector {
            standard: standard.iter().map(|&(n, id)| (self.native(n), id)).collect(),
            t: &mut self,
            b,
            records: (1..=10).map(|i| (Color(i), vec![])).collect(),
            of: vec![],
            by_color: (1..=10).map(|i| (Color(i), i - 1)).collect(),
            types: vec![],
            edges: vec![],
            bytes: vec![],
        };
        for (n, color) in [
            (N::All, Color::UNKNOWN),
            (N::CheckedUnknown, Color::UNKNOWN),
            (N::NoObject, Color::UNKNOWN),
            (N::No, Color::UNKNOWN),
            (N::Unknown, Color::UNKNOWN),
            (N::BigInt, Color::BIGINT),
            (N::Boolean, Color::BOOLEAN),
            (N::Gbigint, Color::GBIGINT),
            (N::Null, Color::NULL_OR_VOID),
            (N::Number, Color::NUMBER),
            (N::String, Color::STRING),
            (N::Symbol, Color::SYMBOL),
            (N::Void, Color::NULL_OR_VOID),
            (N::FunctionFunction, Color::TOP_FUNCTION),
            (N::Function, Color::TOP_FUNCTION),
            (N::FunctionPrototype, Color::TOP_OBJECT),
            (N::FunctionInstancePrototype, Color::TOP_OBJECT),
            (N::ObjectFunction, Color::TOP_OBJECT),
            (N::ObjectPrototype, Color::TOP_OBJECT),
            (N::Object, Color::TOP_OBJECT),
        ] {
            let t = c.t.native(n);
            c.remember(t, color.0 - 1);
        }

        // The types in the order of the walk, and the properties that the program names.
        let mut nodes = vec![Color::NULL; c.t.ast.len()];
        let mut is_named = vec![false; c.t.ast.names.len()];
        let root = Node(1);
        let mut n = root;
        'walk: loop {
            while !c.t.ast.first(n).is_null() {
                n = c.t.ast.first(n);
            }
            loop {
                let a = &c.t.ast;
                match a.token(n) {
                    GETPROP | OPTCHAIN_GETPROP => is_named[a.string(n).0 as usize] = true,
                    STRING_KEY | MEMBER_FUNCTION_DEF | MEMBER_FIELD_DEF | GETTER_DEF | SETTER_DEF
                        if !a.has(n, flag::QUOTED) =>
                    {
                        is_named[a.string(n).0 as usize] = true
                    }
                    _ => {}
                }
                let ty = c.t.node_type(n);
                if !ty.is_null() {
                    let r = c.record(ty);
                    nodes[n.0 as usize] = c.records[r as usize].0;
                }
                if n == root {
                    break 'walk;
                }
                let next = c.t.ast.next(n);
                if !next.is_null() {
                    n = next;
                    break;
                }
                n = c.t.ast.parent(n);
            }
        }
        for &(_, found, required) in mismatches {
            c.record(found);
            c.record(required);
        }

        // Classes and instances are the same if they have one name, and so one color.
        let mut by_identity = FxHashSet::default();
        let mut by_name = FxHashSet::default();
        for t in invalid {
            by_identity.insert(t);
            if c.t.is_function(t) || c.t.is_instance(t) {
                let id = c.id(t);
                by_name.insert(id);
            }
        }
        let mut types = std::mem::take(&mut c.types);
        types.sort_by_key(|x| x.0);
        for (r, ty) in types {
            let color = c.records[r as usize].0;
            if c.t.is_union(ty) {
                continue;
            }
            let mut flags = 0;
            if c.t.is_function(ty) {
                if c.t.has_instance_type(ty) {
                    let (instance, prototype) = (c.t.instance_type(ty), c.t.prototype(ty));
                    if !instance.is_null() {
                        let r = c.record(instance);
                        c.b.instance(color, c.records[r as usize].0);
                        let r = c.record(prototype);
                        c.b.prototype(color, c.records[r as usize].0);
                        flags |= if c.t.is_constructor(ty) { CONSTRUCTOR } else { 0 };
                    }
                }
                if matches!(c.t.closure_primitive(ty), ASSERTS_TRUTHY | ASSERTS_MATCHES_RETURN) {
                    flags |= CLOSURE_ASSERT;
                }
            }
            for s in c.t.own_names(ty) {
                if is_named.get(s.0 as usize) == Some(&true) {
                    c.b.property(color, s);
                }
            }
            if by_identity.contains(&ty) || by_name.contains(&c.b.id(color)) || c.t.is_ambiguous_or_structural(ty) {
                flags |= INVALIDATING;
            }
            if c.t.class(ty) == Class::Enum {
                flags |= KEEP_NAMES;
            }
            c.b.flag(color, flags);
        }
        let color_of = |r: u32| c.records[r as usize].0;
        for r in &c.records {
            r.1.iter().for_each(|&m| c.b.member(r.0, color_of(m)));
        }
        for &(sub, sup) in &c.edges {
            c.b.supertype(color_of(sub), color_of(sup));
        }
        let libraries = std::mem::take(&mut c.b.shards);
        let colors = c.b.build();
        Converted { ast: self.ast, colors, nodes, libraries }
    }
}
