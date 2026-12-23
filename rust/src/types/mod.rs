//! com.google.javascript.rhino.jstype. A type is a number; what Java has as objects with maps and
//! lists is here in a few arrays:
//! - `recs`: 20 bytes for each type, with all that most questions need: its class, its flags and
//!   the one type it leads to (`link`: what a proxy stands for, the constructor of an instance, the
//!   implicit prototype of an object).
//! - `objects`, `functions`, `unions`, `named`, …: the rest, for each kind.
//! - `props`: the properties of all objects, with one hash table by object and name.
//! - `lists`: the parts of unions, parameters, template types. A list never changes.
//! - `stack`: where a list is while it is made. Who pushes, truncates.
mod colors;
pub use colors::Converted;
pub mod function_type;
pub mod registry;
mod relate;
mod scope;
mod text;

use crate::names::Str;
use crate::node::{Ast, Node};
use hashbrown::HashTable;
pub use registry::{Defined, Keys, Native, Validator};
use registry::{Named, Registry};
pub use relate::Tri;
pub use scope::{Scope, Var};
use rustc_hash::FxHashMap;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Type(pub u32);

impl Type {
    /// Java's null.
    pub const NULL: Type = Type(0);
    pub fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// The class of the Java object. The order is used: values, objects of all kinds, proxies.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd)]
#[repr(u8)]
pub enum Class {
    None,
    Boolean,
    Null,
    Number,
    BigInt,
    String,
    Symbol,
    KnownSymbol,
    Void,
    All,
    Union,
    Unknown,
    NoResolved,
    EnumElement,
    Prototype,
    Instance,
    Function,
    Enum,
    Record,
    No,
    NoObject,
    Named,
    Template,
    Templatized,
}

pub mod bit {
    /// A supertype was not resolved when this type got it.
    pub const LOOSE: u16 = 1 << 0;
    pub const HASHING: u16 = 1 << 1;
    pub const VISITING: u16 = 1 << 2;
    pub const TEMPLATED_KNOWN: u16 = 1 << 3;
    pub const TEMPLATED: u16 = 1 << 4;
    pub const VISITED: u16 = 1 << 5;
    /// ObjectType.unknown is false: no unknown type is above this one.
    pub const KNOWN: u16 = 1 << 6;
    pub const NATIVE: u16 = 1 << 7;
    pub const ANONYMOUS: u16 = 1 << 8;
    pub const PRETTY: u16 = 1 << 9;
    /// A record that can not get more properties.
    pub const FROZEN: u16 = 1 << 10;
    /// The checked unknown type; a record that a program declares.
    pub const CHECKED: u16 = 1 << 11;
    pub const DECLARED: u16 = 1 << 11;
}

#[derive(Clone, Copy)]
struct Rec {
    link: Type,
    data: u32,
    resolved: Type,
    map: u32,
    bits: u16,
    class: Class,
}

/// A piece of `Types::lists`.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct List {
    start: u32,
    len: u32,
}

impl List {
    pub fn len(self) -> usize {
        self.len as usize
    }
    pub fn is_empty(self) -> bool {
        self.len == 0
    }
    pub fn part(self, from: usize, to: usize) -> List {
        debug_assert!(from <= to && to <= self.len());
        List { start: self.start + from as u32, len: (to - from) as u32 }
    }
}

const NONE: u32 = u32::MAX;

/// PrototypeObjectType's fields.
struct Object {
    name: u32,
    owner: Type,
    doc: u32,
    first: u32,
    last: u32,
    /// Of a function: its row in `functions`.
    extra: u32,
    /// A bit for each name it has a property of: most look-ups end here.
    mask: u64,
    params: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Ordinary,
    Constructor,
    Interface,
    None,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Null,
    Any,
    AnyExplicit,
    Struct,
    Dict,
}

/// FunctionType's fields, and those of its ArrowType.
struct Function {
    params: List,
    ret: Type,
    this: Type,
    /// The property "prototype" in `props`.
    prototype: u32,
    source: Node,
    module: Str,
    implemented: List,
    extended: List,
    canonical: Type,
    primitive: u8,
    kind: Kind,
    access: Access,
    ambiguous: bool,
    ret_inferred: bool,
    structural: bool,
    is_abstract: bool,
    has_arrow: bool,
    arrow_resolved: bool,
}

/// FunctionType.Parameter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Param {
    pub ty: Type,
    pub optional: bool,
    pub variadic: bool,
}

impl Param {
    pub fn new(ty: Type, optional: bool, variadic: bool) -> Param {
        Param { ty, optional, variadic }
    }
    fn pack(self) -> u32 {
        self.ty.0 << 2 | self.optional as u32 | (self.variadic as u32) << 1
    }
    fn unpack(x: u32) -> Param {
        Param { ty: Type(x >> 2), optional: x & 1 != 0, variadic: x & 2 != 0 }
    }
}

struct Union {
    list: List,
    /// How many parts were resolved when it was made last, -1: not known.
    count: i32,
    done: bool,
}

/// The name of a property: a string or a known symbol (Property.Key).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key(u32);

const SYMBOL: u32 = 1 << 31;

impl From<Str> for Key {
    fn from(s: Str) -> Key {
        Key(s.0)
    }
}
impl Key {
    pub fn symbol(t: Type) -> Key {
        Key(t.0 | SYMBOL)
    }
    pub fn as_symbol(self) -> Option<Type> {
        (self.0 & SYMBOL != 0).then_some(Type(self.0 & !SYMBOL))
    }
    pub fn as_str(self) -> Option<Str> {
        (self.0 & SYMBOL == 0).then_some(Str(self.0))
    }
    fn mask(self) -> u64 {
        1 << (self.0.wrapping_mul(0x9E37_79B9) >> 26)
    }
}

/// A property of an object.
#[derive(Clone, Copy)]
pub struct Prop {
    pub owner: Type,
    pub key: Key,
    pub ty: Type,
    pub node: Node,
    pub doc: u32,
    next: u32, // the top bit: the type is inferred
}

const INFERRED: u32 = 1 << 31;

impl Prop {
    pub fn inferred(&self) -> bool {
        self.next & INFERRED != 0
    }
}

/// TemplateTypeMap.
#[derive(Clone, Copy)]
struct Map {
    keys: List,
    values: List,
    resolved: List,
}

/// In `Map::keys`: the first key of one supertype.
const START: u32 = 1 << 31;

/// JSType.HasPropertyKind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Has {
    Absent,
    Present,
    Maybe,
}

/// What a type is in, for `matches`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Context {
    Number,
    String,
    Symbol,
    Object,
}

pub struct Warning {
    /// A position in the files of the program.
    pub at: u32,
    /// The key of its DiagnosticType; empty for what the registry says of a type in JSDoc.
    pub code: &'static str,
    pub text: String,
}

/// A join that was made when `Types::version` was this.
#[derive(Clone, Copy, Default)]
struct Joined {
    a: u32,
    b: u32,
    result: u32,
    version: u32,
}

const JOINS: usize = 1 << 12;

pub struct Types {
    pub ast: Ast,
    pub warnings: Vec<Warning>,
    scopes: scope::Scopes,
    /// Node.getJSType, by node.
    node_types: Vec<Type>,
    /// Where in the positions the externs end.
    pub externs_end: u32,
    recs: Vec<Rec>,
    objects: Vec<Object>,
    functions: Vec<Function>,
    unions: Vec<Union>,
    named: Vec<Named>,
    props: Vec<Prop>,
    by_name: HashTable<u32>,
    lists: Vec<u32>,
    maps: Vec<Map>,
    stack: Vec<u32>,
    /// What the replacers that run at the moment have entered.
    seen: Vec<Type>,
    /// How often an object got a new property, for `all_keys`.
    changes: u32,
    /// Goes up with `changes`, and when a property gets another type.
    version: u32,
    /// What two types were found to join to: one place for each hash.
    joins: Vec<Joined>,
    all_keys: FxHashMap<u32, (u32, List)>,
    reg: Registry,
}

fn spread(a: u32, b: u32) -> u64 {
    let h = ((a as u64) << 32 | b as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^ h >> 32
}

/// String.compareTo: by UTF-16 units. The bytes are WTF-8.
pub fn compare_strings(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    let i = a.iter().zip(b).position(|(x, y)| x != y);
    let Some(i) = i else { return a.len().cmp(&b.len()) };
    // Above U+FFFF a character starts with a surrogate, which is less than U+E000.
    let rank = |x: u8| match x {
        0xEE | 0xEF => x as u32 + 0x100,
        _ => x as u32,
    };
    rank(a[i]).cmp(&rank(b[i]))
}

impl Types {
    pub fn len(&self) -> usize {
        self.recs.len()
    }
    pub fn is_empty(&self) -> bool {
        false
    }
    /// The bytes of the tables.
    pub fn memory(&self) -> usize {
        self.recs.capacity() * size_of::<Rec>()
            + self.objects.capacity() * size_of::<Object>()
            + self.functions.capacity() * size_of::<Function>()
            + self.unions.capacity() * size_of::<Union>()
            + self.named.capacity() * size_of::<Named>()
            + self.props.capacity() * size_of::<Prop>()
            + self.by_name.allocation_size()
            + self.lists.capacity() * 4
            + self.maps.capacity() * size_of::<Map>()
    }

    // --- lists

    pub fn at(&self, l: List, i: usize) -> Type {
        debug_assert!(i < l.len());
        Type(self.lists[l.start as usize + i])
    }
    pub fn param(&self, l: List, i: usize) -> Param {
        debug_assert!(i < l.len());
        Param::unpack(self.lists[l.start as usize + i])
    }
    fn slice(&self, l: List) -> &[u32] {
        &self.lists[l.start as usize..l.start as usize + l.len()]
    }
    pub fn list_of(&mut self, items: &[Type]) -> List {
        let start = self.lists.len() as u32;
        self.lists.extend(items.iter().map(|t| t.0));
        List { start, len: items.len() as u32 }
    }
    pub fn params_of(&mut self, items: &[Param]) -> List {
        let start = self.lists.len() as u32;
        self.lists.extend(items.iter().map(|p| p.pack()));
        List { start, len: items.len() as u32 }
    }
    /// Takes the end of the stack as a list.
    fn pop_list(&mut self, base: usize) -> List {
        let start = self.lists.len() as u32;
        self.lists.extend_from_slice(&self.stack[base..]);
        self.stack.truncate(base);
        List { start, len: self.lists.len() as u32 - start }
    }

    // --- records

    fn rec(&self, t: Type) -> &Rec {
        &self.recs[t.0 as usize]
    }
    fn rec_mut(&mut self, t: Type) -> &mut Rec {
        &mut self.recs[t.0 as usize]
    }
    pub fn class(&self, t: Type) -> Class {
        self.rec(t).class
    }
    fn link(&self, t: Type) -> Type {
        self.rec(t).link
    }
    /// getReferencedType of a name, getRawType of a templatized type.
    pub fn referenced(&self, t: Type) -> Type {
        self.link(t)
    }
    fn has(&self, t: Type, b: u16) -> bool {
        self.rec(t).bits & b != 0
    }
    fn set(&mut self, t: Type, b: u16, on: bool) {
        let bits = &mut self.rec_mut(t).bits;
        *bits = if on { *bits | b } else { *bits & !b };
    }
    fn make(&mut self, class: Class, link: Type, data: u32, map: u32, bits: u16) -> Type {
        let t = Type(self.recs.len() as u32);
        self.recs.push(Rec { link, data, resolved: Type::NULL, map, bits, class });
        t
    }
    fn obj(&self, t: Type) -> &Object {
        debug_assert!(self.is_holder(t));
        &self.objects[self.rec(t).data as usize]
    }
    fn obj_mut(&mut self, t: Type) -> &mut Object {
        debug_assert!(self.is_holder(t));
        let i = self.rec(t).data as usize;
        &mut self.objects[i]
    }
    fn fun(&self, t: Type) -> &Function {
        &self.functions[self.obj(t).extra as usize]
    }
    fn fun_mut(&mut self, t: Type) -> &mut Function {
        let i = self.obj(t).extra as usize;
        &mut self.functions[i]
    }

    // --- classes

    pub fn is_value(&self, t: Type) -> bool {
        let c = self.class(t);
        Class::Boolean <= c && c <= Class::Void
    }
    fn is_proxy(&self, t: Type) -> bool {
        self.class(t) >= Class::Named
    }
    fn is_neither_union_nor_proxy(&self, t: Type) -> bool {
        self.class(t) != Class::Union && !self.is_proxy(t)
    }
    /// instanceof ObjectType, which is also `toObjectType() != null`.
    pub fn is_object_class(&self, t: Type) -> bool {
        self.class(t) >= Class::Unknown
    }
    /// The same type, or null if it is not an object.
    pub fn to_object(&self, t: Type) -> Type {
        if self.is_object_class(t) { t } else { Type::NULL }
    }
    /// instanceof PrototypeObjectType: it has properties of its own.
    fn is_holder(&self, t: Type) -> bool {
        let c = self.class(t);
        Class::Prototype <= c && c <= Class::NoObject
    }
    /// instanceof FunctionType.
    fn is_function_class(&self, t: Type) -> bool {
        matches!(self.class(t), Class::Function | Class::No | Class::NoObject)
    }

    /// What a proxy stands for in the end.
    pub fn strip(&self, mut t: Type) -> Type {
        while self.is_proxy(t) {
            t = self.link(t);
        }
        t
    }
    fn strip_if(&self, t: Type, c: Class) -> Type {
        let t = self.strip(t);
        if self.class(t) == c { t } else { Type::NULL }
    }
    /// toMaybeUnionType. The others are the same for their classes; null if it is none.
    pub fn union(&self, t: Type) -> Type {
        self.strip_if(t, Class::Union)
    }
    pub fn function(&self, t: Type) -> Type {
        self.strip_if(t, Class::Function)
    }
    pub fn enum_element(&self, t: Type) -> Type {
        self.strip_if(t, Class::EnumElement)
    }
    pub fn enum_type(&self, t: Type) -> Type {
        self.strip_if(t, Class::Enum)
    }
    pub fn record(&self, t: Type) -> Type {
        self.strip_if(t, Class::Record)
    }
    fn find_proxy(&self, mut t: Type, c: Class) -> Type {
        while self.is_proxy(t) {
            if self.class(t) == c {
                return t;
            }
            t = self.link(t);
        }
        Type::NULL
    }
    pub fn templatized(&self, t: Type) -> Type {
        self.find_proxy(t, Class::Templatized)
    }
    pub fn template(&self, t: Type) -> Type {
        self.find_proxy(t, Class::Template)
    }
    pub fn is_union(&self, t: Type) -> bool {
        !self.union(t).is_null()
    }
    pub fn is_function(&self, t: Type) -> bool {
        !self.function(t).is_null()
    }
    pub fn is_record(&self, t: Type) -> bool {
        !self.record(t).is_null()
    }
    pub fn is_enum_element(&self, t: Type) -> bool {
        !self.enum_element(t).is_null()
    }
    pub fn is_templatized(&self, t: Type) -> bool {
        !self.templatized(t).is_null()
    }
    pub fn is_template(&self, t: Type) -> bool {
        !self.template(t).is_null()
    }
    pub fn is_named(&self, t: Type) -> bool {
        self.class(t) == Class::Named
    }
    pub fn is_no_type(&self, t: Type) -> bool {
        self.class(self.strip(t)) == Class::No
    }
    pub fn is_no_object(&self, t: Type) -> bool {
        self.class(self.strip(t)) == Class::NoObject
    }
    pub fn is_no_resolved(&self, t: Type) -> bool {
        self.class(self.strip(t)) == Class::NoResolved
    }
    pub fn is_all(&self, t: Type) -> bool {
        self.class(self.strip(t)) == Class::All
    }
    pub fn is_null_type(&self, t: Type) -> bool {
        self.class(t) == Class::Null
    }
    pub fn is_void(&self, t: Type) -> bool {
        self.class(t) == Class::Void
    }
    fn is_null_or_void(&self, t: Type) -> bool {
        matches!(self.class(t), Class::Null | Class::Void)
    }
    pub fn is_checked_unknown(&self, t: Type) -> bool {
        let t = self.strip(t);
        self.class(t) == Class::Unknown && self.has(t, bit::CHECKED)
    }
    pub fn is_empty_type(&self, t: Type) -> bool {
        matches!(self.class(self.strip(t)), Class::No | Class::NoObject | Class::NoResolved)
            || t == self.native(Native::LeastFunction)
    }
    pub fn is_literal_object(&self, t: Type) -> bool {
        self.is_holder(t) && self.has(t, bit::ANONYMOUS)
    }
    pub fn is_resolved(&self, t: Type) -> bool {
        !self.rec(t).resolved.is_null()
    }
    pub fn is_successfully_resolved(&self, t: Type) -> bool {
        self.is_resolved(t) && !self.is_no_resolved(t)
    }
    pub fn is_native_object(&self, t: Type) -> bool {
        let t = self.strip(t);
        self.is_holder(t) && self.has(t, bit::NATIVE)
    }
    fn kind(&self, t: Type) -> Kind {
        let f = self.function(t);
        if f.is_null() { Kind::None } else { self.fun(f).kind }
    }
    pub fn is_constructor(&self, t: Type) -> bool {
        self.kind(t) == Kind::Constructor
    }
    pub fn is_interface(&self, t: Type) -> bool {
        self.kind(t) == Kind::Interface
    }
    pub fn is_ordinary_function(&self, t: Type) -> bool {
        self.kind(t) == Kind::Ordinary
    }
    pub fn has_instance_type(&self, f: Type) -> bool {
        matches!(self.fun(f).kind, Kind::Constructor | Kind::Interface)
    }
    pub fn is_instance(&self, t: Type) -> bool {
        let t = self.strip(t);
        self.class(t) == Class::Instance || t == self.native(Native::Function)
    }
    /// isArrayType, isDateType, …: an instance of the native type of this name. Not for a proxy.
    fn is_native_instance(&self, t: Type, name: Str) -> bool {
        self.class(t) == Class::Instance
            && self.has(self.link(t), bit::NATIVE)
            && self.reference_name_of_instance(t) == Some(name)
    }
    pub fn is_array(&self, t: Type) -> bool {
        self.is_native_instance(t, self.reg.known.array)
    }
    /// Array, Boolean, Date or RegExp: its text says something.
    pub fn is_plain_native(&self, t: Type) -> bool {
        let k = self.reg.known;
        [k.array, k.boolean, k.date, k.reg_exp].iter().any(|&n| self.is_native_instance(t, n))
    }
    fn reference_name_of_instance(&self, t: Type) -> Option<Str> {
        let n = self.obj(self.link(t)).name;
        (n != NONE).then_some(Str(n))
    }

    // --- JSType's questions

    fn any(&mut self, u: Type, f: fn(&mut Types, Type) -> bool) -> bool {
        let l = self.alternates(u);
        (0..l.len()).any(|i| f(self, self.at(l, i)))
    }
    fn every(&mut self, u: Type, f: fn(&mut Types, Type) -> bool) -> bool {
        let l = self.alternates(u);
        (0..l.len()).all(|i| f(self, self.at(l, i)))
    }

    pub fn is_unknown(&mut self, t: Type) -> bool {
        let t = self.strip(t);
        match self.class(t) {
            Class::Unknown => true,
            Class::Union => self.any(t, Types::is_unknown),
            c if c < Class::Unknown => false,
            _ if self.has(t, bit::KNOWN) => false,
            _ => {
                let p = self.implicit_prototype(t);
                let unknown = if p.is_null() || self.is_native_object(p) {
                    let base = self.stack.len();
                    self.push_ctor_extended(t);
                    let end = self.stack.len();
                    let any = (base..end).any(|i| self.is_unknown(Type(self.stack[i])));
                    self.stack.truncate(base);
                    any
                } else {
                    self.is_unknown(p)
                };
                self.set(t, bit::KNOWN, !unknown);
                unknown
            }
        }
    }

    pub fn is_object(&mut self, t: Type) -> bool {
        match self.class(t) {
            Class::EnumElement => self.is_object(self.link(t)),
            Class::Named => {
                let e = self.enum_element(t);
                e.is_null() || self.is_object(e)
            }
            Class::Union => self.every(t, Types::is_object),
            c => c >= Class::Unknown,
        }
    }

    pub fn is_nullable(&mut self, t: Type) -> bool {
        let t = self.strip(t);
        match self.class(t) {
            Class::Null | Class::All | Class::Unknown | Class::No => true,
            Class::EnumElement => self.is_nullable(self.link(t)),
            Class::Union => self.any(t, Types::is_nullable),
            _ => false,
        }
    }
    pub fn is_voidable(&mut self, t: Type) -> bool {
        let t = self.strip(t);
        match self.class(t) {
            Class::Void | Class::All | Class::Unknown | Class::No => true,
            Class::EnumElement => self.is_voidable(self.link(t)),
            Class::Union => self.any(t, Types::is_voidable),
            _ => false,
        }
    }
    pub fn is_explicitly_voidable(&mut self, t: Type) -> bool {
        match self.class(t) {
            Class::Void => true,
            Class::Union => self.any(t, Types::is_explicitly_voidable),
            _ => false,
        }
    }

    pub fn can_be_called(&mut self, t: Type) -> bool {
        let t = self.strip(t);
        match self.class(t) {
            Class::Function | Class::No | Class::NoObject | Class::Unknown => true,
            Class::EnumElement => self.can_be_called(self.link(t)),
            Class::Union => self.every(t, Types::can_be_called),
            _ => false,
        }
    }

    pub fn is_nominal(&mut self, t: Type) -> bool {
        match self.class(t) {
            Class::Instance => self.has_reference_name(t),
            Class::EnumElement => self.obj_name(t).is_some(),
            Class::Named if !self.is_resolved(t) => true,
            _ if self.is_proxy(t) => self.is_nominal(self.link(t)),
            _ => false,
        }
    }

    pub fn is_structural(&mut self, t: Type) -> bool {
        let t = self.strip(t);
        match self.class(t) {
            Class::Record => true,
            _ if !self.is_object_class(t) => false,
            _ => {
                let c = self.constructor(t);
                !c.is_null() && self.is_structural_interface(c)
            }
        }
    }
    pub fn is_structural_interface(&self, f: Type) -> bool {
        let f = self.fun(f);
        f.kind == Kind::Interface && f.structural
    }

    pub fn is_struct(&mut self, t: Type) -> bool {
        self.makes(t, Types::makes_structs, crate::jsdoc::bit::STRUCT)
    }
    pub fn is_dict(&mut self, t: Type) -> bool {
        self.makes(t, Types::makes_dicts, crate::jsdoc::bit::DICT)
    }
    fn makes(&mut self, t: Type, f: fn(&mut Types, Type) -> bool, doc: u64) -> bool {
        let t = self.strip(t);
        if self.class(t) == Class::Union {
            let l = self.alternates(t);
            return (0..l.len()).any(|i| self.makes(self.at(l, i), f, doc));
        }
        if !self.is_object(t) || !self.is_object_class(t) {
            return false;
        }
        let c = self.constructor(t);
        if !c.is_null() {
            return f(self, c);
        }
        self.doc(t).is_some_and(|d| self.ast.docs.bits(d) & doc != 0)
    }

    pub fn matches(&mut self, t: Type, c: Context) -> bool {
        use Class::*;
        let t = self.strip(t);
        match self.class(t) {
            Unknown | No | NoObject => true,
            Union => {
                let l = self.alternates(t);
                (0..l.len()).any(|i| self.matches(self.at(l, i), c))
            }
            EnumElement => self.matches(self.link(t), c),
            Boolean | Number | String => c != Context::Symbol,
            BigInt => matches!(c, Context::String | Context::Object),
            Symbol | KnownSymbol => matches!(c, Context::Symbol | Context::Object),
            Null => matches!(c, Context::Number | Context::String),
            Void => c == Context::String,
            All => matches!(c, Context::String | Context::Object),
            NoResolved | None | Named | Template | Templatized => false,
            Enum => matches!(c, Context::String | Context::Object),
            Prototype | Instance | Function | Record => {
                let k = self.reg.known;
                match c {
                    Context::Object => true,
                    Context::Symbol => self.is_native_instance(t, k.symbol),
                    Context::Number => {
                        [k.number, k.date, k.boolean, k.string].iter().any(|&n| self.is_native_instance(t, n))
                            || self.overrides(t, k.value_of)
                    }
                    Context::String => {
                        [k.object, k.string, k.date, k.reg_exp, k.array, k.number, k.big_int, k.boolean]
                            .iter()
                            .any(|&n| self.is_native_instance(t, n))
                            || self.overrides(t, k.to_string)
                    }
                }
            }
        }
    }
    fn overrides(&mut self, t: Type, name: Str) -> bool {
        if self.has(t, bit::NATIVE) {
            return false;
        }
        let ty = self.property_type(t, name.into());
        let is_function = self.class(t) == Class::Function;
        let n = self.native(if is_function { Native::FunctionPrototype } else { Native::ObjectPrototype });
        ty != self.property_type(n, name.into())
    }

    /// getPossibleToBooleanOutcomes: 1 for true, 2 for false.
    pub fn to_boolean(&mut self, t: Type) -> u8 {
        use Class::*;
        match self.class(t) {
            Null | Void => 2,
            Boolean | Number | BigInt | String | All | Unknown | No | NoResolved => 3,
            Union => {
                let l = self.unions[self.rec(t).data as usize].list;
                (0..l.len()).fold(0, |x, i| if x == 3 { 3 } else { x | self.to_boolean(self.at(l, i)) })
            }
            _ => 1,
        }
    }

    pub fn autoboxes_to(&self, t: Type) -> Type {
        self.native(match self.class(t) {
            Class::Boolean => Native::BooleanObject,
            Class::Number => Native::NumberObject,
            Class::BigInt => Native::BigIntObject,
            Class::String => Native::StringObject,
            Class::Symbol | Class::KnownSymbol => Native::SymbolObject,
            Class::EnumElement => return self.autoboxes_to(self.link(t)),
            _ => return Type::NULL,
        })
    }
    pub fn autobox(&mut self, t: Type) -> Type {
        if self.class(t) == Class::Union {
            return self.map_union(t, Types::autobox);
        }
        let r = self.restrict_not_null_or_undefined(t);
        let b = self.autoboxes_to(r);
        if b.is_null() { r } else { b }
    }
    /// Null if it is no object.
    pub fn dereference(&mut self, t: Type) -> Type {
        let t = self.autobox(t);
        self.to_object(t)
    }

    pub fn restrict_not_null_or_undefined(&mut self, t: Type) -> Type {
        match self.class(t) {
            Class::Null | Class::Void => self.native(Native::No),
            Class::Union => self.map_union(t, Types::restrict_not_null_or_undefined),
            _ => t,
        }
    }
    pub fn restrict_not_undefined(&mut self, t: Type) -> Type {
        match self.class(t) {
            Class::Void => self.native(Native::No),
            Class::Union => self.map_union(t, Types::restrict_not_undefined),
            _ => t,
        }
    }
    pub fn restrict_not_null(&mut self, t: Type) -> Type {
        match self.class(t) {
            Class::Null => self.native(Native::No),
            Class::Union => self.map_union(t, Types::restrict_not_null),
            _ => t,
        }
    }

    // --- objects

    fn obj_name(&self, t: Type) -> Option<Str> {
        let n = match self.class(t) {
            Class::EnumElement => self.rec(t).data,
            _ => self.obj(t).name,
        };
        (n != NONE).then_some(Str(n))
    }
    pub fn reference_name(&mut self, t: Type) -> Option<Str> {
        match self.class(t) {
            Class::Unknown => {
                let k = self.reg.known;
                Some(if self.has(t, bit::CHECKED) { k.checked } else { k.unknown })
            }
            Class::NoResolved | Class::Named => Some(self.named[self.rec(t).data as usize].reference),
            Class::Template => Some(self.named[self.rec(t).data as usize].reference),
            Class::Templatized => {
                let o = self.to_object(self.link(t));
                if o.is_null() { Some(Str(0)) } else { self.reference_name(o) }
            }
            Class::EnumElement => self.obj_name(t),
            Class::Instance => self.reference_name(self.link(t)),
            Class::No | Class::NoObject => None,
            Class::Prototype | Class::Function | Class::Enum | Class::Record => {
                let o = self.obj(t);
                if o.name != NONE {
                    return Some(Str(o.name));
                }
                let owner = o.owner;
                (!owner.is_null()).then(|| self.prototype_name(owner))
            }
            _ => None,
        }
    }
    pub fn has_reference_name(&mut self, t: Type) -> bool {
        match self.class(t) {
            Class::Prototype | Class::Function | Class::Enum | Class::Record => {
                let o = self.obj(t);
                o.name != NONE || !o.owner.is_null()
            }
            _ => self.reference_name(t).is_some(),
        }
    }
    fn prototype_name(&mut self, f: Type) -> Str {
        let mut s = match self.reference_name(f) {
            Some(n) => self.ast.names.get(n).to_vec(),
            None => b"null".to_vec(),
        };
        s.extend_from_slice(b".prototype");
        self.ast.names.add(&s)
    }

    pub fn constructor(&self, t: Type) -> Type {
        match self.class(t) {
            Class::Instance => self.link(t),
            Class::Function => self.native(Native::FunctionFunction),
            Class::EnumElement | Class::Named | Class::Template | Class::Templatized => {
                let o = self.to_object(self.link(t));
                if o.is_null() { o } else { self.constructor(o) }
            }
            _ => Type::NULL,
        }
    }
    pub fn implicit_prototype(&mut self, t: Type) -> Type {
        match self.class(t) {
            Class::Prototype | Class::Function => self.link(t),
            Class::Instance => self.prototype(self.link(t)),
            Class::Enum | Class::Record => self.native(Native::Object),
            Class::Named | Class::Template | Class::Templatized => {
                let o = self.to_object(self.link(t));
                if o.is_null() { o } else { self.implicit_prototype(o) }
            }
            _ => Type::NULL,
        }
    }
    fn set_implicit_prototype(&mut self, t: Type, p: Type) {
        // Of an instance the link is the constructor, and of the rest it is not asked for.
        if matches!(self.class(t), Class::Prototype | Class::Function) {
            self.rec_mut(t).link = p;
        }
        if !p.is_null() {
            self.maybe_loosen(t, p);
        }
    }
    pub fn reset_implicit_prototype(&mut self, t: Type, p: Type) {
        if self.is_holder(t) {
            self.clear_cached(t);
            self.set_implicit_prototype(t, p);
        }
    }
    pub fn is_loose(&self, t: Type) -> bool {
        self.has(self.strip(t), bit::LOOSE)
    }
    fn maybe_loosen(&mut self, t: Type, supertype: Type) {
        if (self.is_named(supertype) && !self.is_resolved(supertype)) || self.is_loose(supertype) {
            self.set(t, bit::LOOSE, true);
        }
    }
    /// clearCachedValues.
    pub fn clear_cached(&mut self, t: Type) {
        self.set(t, bit::KNOWN, false);
        if self.is_function_class(t) && !self.has(t, bit::NATIVE) {
            if self.has_instance_type(t) {
                self.clear_cached(self.fun(t).this);
            }
            let p = self.fun(t).prototype;
            if p != 0 {
                self.clear_cached(self.props[p as usize].ty);
            }
        }
    }

    pub fn owner_function(&self, t: Type) -> Type {
        let t = self.strip(t);
        if self.is_holder(t) { self.obj(t).owner } else { Type::NULL }
    }
    pub fn is_function_prototype(&self, t: Type) -> bool {
        !self.owner_function(t).is_null()
    }

    /// getCtorExtendedInterfaces, on the stack.
    fn push_ctor_extended(&mut self, t: Type) {
        self.push_interfaces(t, false)
    }
    fn push_ctor_implemented(&mut self, t: Type) {
        self.push_interfaces(t, true)
    }
    fn push_interfaces(&mut self, t: Type, implemented: bool) {
        let f = match self.class(t) {
            Class::Instance => self.link(t),
            Class::Named | Class::Template => {
                let o = self.to_object(self.link(t));
                if !o.is_null() {
                    self.push_interfaces(o, implemented);
                }
                return;
            }
            Class::Templatized => {
                let base = self.stack.len();
                self.push_interfaces(self.link(t), implemented);
                let end = self.stack.len();
                let map = self.rec(t).map;
                let mut n = base;
                for i in base..end {
                    let x = self.replace_partially(map, Type(self.stack[i]));
                    // A set, by equals.
                    if !(base..n).any(|j| self.equal(Type(self.stack[j]), x)) {
                        self.stack[n] = x.0;
                        n += 1;
                    }
                }
                self.stack.truncate(n);
                return;
            }
            _ if self.is_holder(t) && !self.obj(t).owner.is_null() => self.obj(t).owner,
            _ => return,
        };
        if implemented {
            self.push_implemented(f);
        } else {
            self.push_items(self.fun(f).extended);
        }
    }
    fn push_items(&mut self, l: List) {
        self.stack.extend_from_slice(&self.lists[l.start as usize..l.start as usize + l.len()]);
    }
    /// FunctionType.getImplementedInterfaces, on the stack: also those of the superclasses.
    fn push_implemented(&mut self, f: Type) {
        self.push_items(self.fun(f).implemented);
        let mut s = if self.is_constructor(f) { self.super_constructor(f) } else { Type::NULL };
        while !s.is_null() {
            self.push_items(self.fun(s).implemented);
            s = self.super_constructor(s);
        }
    }
    /// The same, as a list for the outside.
    /// getExtendedInterfaces.
    pub fn extended_interfaces(&self, f: Type) -> List {
        self.fun(f).extended
    }
    pub fn own_implemented(&self, f: Type) -> List {
        self.fun(f).implemented
    }
    /// getAllImplementedInterfaces, on the stack: where they start.
    pub fn push_all_interfaces(&mut self, f: Type) -> usize {
        let base = self.stack.len();
        let l = self.implemented_interfaces(f);
        for i in 0..l.len() {
            self.push_related(base, self.at(l, i));
        }
        base
    }
    fn push_related(&mut self, base: usize, t: Type) {
        let c = self.constructor(t);
        if c.is_null() || !self.is_interface(c) || (base..self.stack.len()).any(|i| self.equal(Type(self.stack[i]), t)) {
            return;
        }
        self.stack.push(t.0);
        let l = self.ctor_extended_interfaces(t);
        for i in 0..l.len() {
            self.push_related(base, self.at(l, i));
        }
    }
    pub fn stack_len(&self) -> usize {
        self.stack.len()
    }
    pub fn stack_at(&self, i: usize) -> Type {
        Type(self.stack[i])
    }
    pub fn stack_key(&self, i: usize) -> Key {
        Key(self.stack[i])
    }
    pub fn pop_to(&mut self, len: usize) {
        self.stack.truncate(len);
    }
    pub fn implemented_interfaces(&mut self, f: Type) -> List {
        let base = self.stack.len();
        self.push_implemented(f);
        self.pop_list(base)
    }
    pub fn ctor_implemented_interfaces(&mut self, t: Type) -> List {
        let base = self.stack.len();
        self.push_ctor_implemented(t);
        self.pop_list(base)
    }
    pub fn ctor_extended_interfaces(&mut self, t: Type) -> List {
        let base = self.stack.len();
        self.push_ctor_extended(t);
        self.pop_list(base)
    }

    pub fn doc(&self, t: Type) -> Option<crate::jsdoc::Doc> {
        let t = self.strip(t);
        if self.class(t) == Class::EnumElement {
            return self.reg.enum_docs.get(&t.0).copied();
        }
        if !self.is_holder(t) || self.obj(t).doc == NONE {
            return None;
        }
        Some(crate::jsdoc::Doc(self.obj(t).doc))
    }
    pub fn set_doc(&mut self, t: Type, d: Option<crate::jsdoc::Doc>) {
        let t = self.strip(t);
        if self.is_holder(t) {
            self.obj_mut(t).doc = d.map_or(NONE, |d| d.0);
        } else if let (Class::EnumElement, Some(d)) = (self.class(t), d) {
            self.reg.enum_docs.insert(t.0, d);
        }
    }

    // --- properties

    pub fn prop(&self, p: u32) -> &Prop {
        &self.props[p as usize]
    }
    /// Whose properties getPropertyMap gives, or null for the empty map.
    fn holder(&self, mut t: Type) -> Type {
        loop {
            match self.class(t) {
                Class::EnumElement | Class::Named | Class::Template | Class::Templatized => t = self.link(t),
                _ => return if self.is_holder(t) { t } else { Type::NULL },
            }
        }
    }
    fn own_of(&self, h: Type, k: Key) -> u32 {
        if h.is_null() || self.obj(h).mask & k.mask() == 0 {
            return 0;
        }
        let same = |&i: &u32| self.props[i as usize].owner == h && self.props[i as usize].key == k;
        self.by_name.find(spread(h.0, k.0), same).copied().unwrap_or(0)
    }
    /// getOwnSlot: the number of the property, 0 for none.
    pub fn own_slot(&self, t: Type, k: Key) -> u32 {
        self.own_of(self.holder(t), k)
    }
    /// getSlot: also of the types above.
    pub fn slot(&mut self, t: Type, k: Key) -> u32 {
        if k.0 == self.reg.known.prototype.0 && self.is_function_class(t) {
            self.prototype(t);
            return self.fun(t).prototype;
        }
        self.find_closest(self.holder(t), k)
    }
    /// findClosestDefinition: unlike `slot`, no `prototype` of a function.
    pub fn closest(&mut self, t: Type, k: Key) -> u32 {
        self.find_closest(self.holder(t), k)
    }
    pub fn prop_doc(&self, p: u32) -> Option<crate::jsdoc::Doc> {
        let d = self.props[p as usize].doc;
        (d != NONE).then_some(crate::jsdoc::Doc(d))
    }
    /// PropertyMap.findClosest: the prototypes first, then the interfaces of each.
    fn find_closest(&mut self, h: Type, k: Key) -> u32 {
        let mut m = h;
        while !m.is_null() {
            let p = self.own_of(m, k);
            if p != 0 {
                return p;
            }
            m = self.parent_holder(m);
        }
        let mut m = h;
        while !m.is_null() {
            let base = self.stack.len();
            self.push_secondary_parents(m);
            for i in base..self.stack.len() {
                let o = self.holder(Type(self.stack[i]));
                let p = self.find_closest(o, k);
                if p != 0 {
                    self.stack.truncate(base);
                    return p;
                }
            }
            self.stack.truncate(base);
            m = self.parent_holder(m);
        }
        0
    }
    fn parent_holder(&mut self, h: Type) -> Type {
        let p = self.implicit_prototype(h);
        if p.is_null() { p } else { self.holder(p) }
    }
    fn push_secondary_parents(&mut self, h: Type) {
        let c = self.constructor(h);
        if !c.is_null() && self.fun(c).is_abstract {
            self.push_items(self.fun(c).implemented);
        } else {
            self.push_ctor_extended(h);
        }
    }

    pub fn property_kind(&mut self, t: Type, k: Key, autobox: bool) -> Has {
        let t = self.strip(t);
        let of = |b| if b { Has::Present } else { Has::Absent };
        match self.class(t) {
            Class::Union => {
                let l = self.unions[self.rec(t).data as usize].list;
                let (mut found, mut always) = (false, true);
                for i in 0..l.len() {
                    let a = self.at(l, i);
                    if self.is_null_or_void(a) {
                        continue;
                    }
                    match self.property_kind(a, k, autobox) {
                        Has::Present => found = true,
                        Has::Absent => always = false,
                        Has::Maybe => (found, always) = (true, false),
                    }
                    if found && !always {
                        break;
                    }
                }
                if !found { Has::Absent } else if always { Has::Present } else { Has::Maybe }
            }
            Class::EnumElement => self.property_kind(self.link(t), k, autobox),
            _ if self.is_object_class(t) => {
                of(self.is_empty_type(t) || self.is_unknown(t) || self.slot(t, k) != 0)
            }
            _ => {
                let b = if autobox { self.autoboxes_to(t) } else { Type::NULL };
                if b.is_null() { Has::Absent } else { self.property_kind(b, k, autobox) }
            }
        }
    }
    pub fn has_property(&mut self, t: Type, k: Key) -> bool {
        self.property_kind(t, k, false) != Has::Absent
    }
    pub fn has_own_property(&self, t: Type, k: Key) -> bool {
        self.own_slot(t, k) != 0
    }
    pub fn is_property_inferred(&mut self, t: Type, k: Key) -> bool {
        let p = self.slot(t, k);
        p != 0 && self.props[p as usize].inferred()
    }
    pub fn is_property_declared(&mut self, t: Type, k: Key) -> bool {
        let p = self.slot(t, k);
        p != 0 && !self.props[p as usize].inferred()
    }
    pub fn has_own_declared(&mut self, t: Type, k: Key) -> bool {
        self.has_own_property(t, k) && self.is_property_declared(t, k)
    }

    /// ObjectType.getPropertyType.
    pub fn property_type(&mut self, t: Type, k: Key) -> Type {
        if self.is_function_class(t) && !self.has_own_property(t, k) {
            self.add_function_method(t, k);
        }
        let p = self.slot(t, k);
        let ty = if p != 0 {
            self.props[p as usize].ty
        } else {
            self.native(if self.is_no_resolved(t) || self.is_checked_unknown(t) {
                Native::CheckedUnknown
            } else if self.is_empty_type(t) {
                Native::No
            } else {
                Native::Unknown
            })
        };
        if self.class(t) == Class::Templatized {
            return self.replace_partially(self.rec(t).map, ty);
        }
        ty
    }
    pub fn find_property_type(&mut self, t: Type, k: Key) -> Type {
        let ty = self.find_plain_property_type(t, k);
        if ty.is_null() {
            return ty;
        }
        let map = self.map_of(t);
        if self.maps[map as usize].keys.is_empty() || !self.has_templates(ty) {
            return ty;
        }
        self.replace_partially(map, ty)
    }
    fn find_plain_property_type(&mut self, t: Type, k: Key) -> Type {
        match self.class(t) {
            Class::EnumElement | Class::Named | Class::Template | Class::Templatized => {
                self.find_property_type(self.link(t), k)
            }
            Class::Union => {
                let l = self.unions[self.rec(t).data as usize].list;
                let mut all = Type::NULL;
                for i in 0..l.len() {
                    let a = self.at(l, i);
                    if self.is_null_or_void(a) {
                        continue;
                    }
                    let ty = self.find_property_type(a, k);
                    if ty.is_null() {
                        continue;
                    }
                    all = if all.is_null() { ty } else { self.join(all, ty) };
                }
                all
            }
            _ if self.is_object_class(t) => {
                if self.has_property(t, k) { self.property_type(t, k) } else { Type::NULL }
            }
            _ => {
                let b = self.autoboxes_to(t);
                if b.is_null() { b } else { self.find_property_type(b, k) }
            }
        }
    }

    /// The names of its own properties, on the stack: the strings in their order, then the
    /// symbols in the order they came.
    pub fn push_own_keys(&mut self, t: Type) {
        let h = self.holder(t);
        if h.is_null() {
            return;
        }
        let base = self.stack.len();
        let mut p = self.obj(h).first;
        while p != 0 {
            self.stack.push(self.props[p as usize].key.0);
            p = self.props[p as usize].next & !INFERRED;
        }
        self.sort_keys(base);
    }
    fn sort_keys(&mut self, base: usize) {
        let names = &self.ast.names;
        self.stack[base..].sort_by(|&a, &b| match (a & SYMBOL != 0, b & SYMBOL != 0) {
            (false, false) => compare_strings(names.get(Str(a)), names.get(Str(b))),
            (x, y) => x.cmp(&y),
        });
    }
    pub fn own_keys(&mut self, t: Type) -> Vec<Key> {
        let base = self.stack.len();
        self.push_own_keys(t);
        self.stack.drain(base..).map(Key).collect()
    }
    /// PropertyMap.getAllKeys: also those of the types above.
    pub fn all_names(&mut self, t: Type) -> Vec<Key> {
        let l = self.keys_with_inherited(self.holder(t));
        let keys = &self.lists[l.start as usize..][..l.len()];
        keys.iter().map(|&k| Key(k)).filter(|k| k.as_str().is_some()).collect()
    }
    fn keys_with_inherited(&mut self, h: Type) -> List {
        if h.is_null() {
            return List::default();
        }
        if let Some(&(changes, l)) = self.all_keys.get(&h.0)
            && changes == self.changes
        {
            return l;
        }
        let base = self.stack.len();
        self.push_ancestors(h, base);
        let end = self.stack.len();
        for i in base..end {
            let mut p = self.obj(Type(self.stack[i])).first;
            while p != 0 {
                let k = self.props[p as usize].key.0;
                if !(k & SYMBOL != 0 && self.stack[end..].contains(&k)) {
                    self.stack.push(k);
                }
                p = self.props[p as usize].next & !INFERRED;
            }
        }
        self.sort_keys(end);
        let mut n = end;
        for i in end..self.stack.len() {
            if n == end || self.stack[n - 1] != self.stack[i] {
                self.stack[n] = self.stack[i];
                n += 1;
            }
        }
        self.stack.truncate(n);
        let l = self.pop_list(end);
        self.stack.truncate(base);
        self.all_keys.insert(h.0, (self.changes, l));
        l
    }
    fn push_ancestors(&mut self, h: Type, base: usize) {
        if h.is_null() || self.stack[base..].contains(&h.0) {
            return;
        }
        self.stack.push(h.0);
        let p = self.parent_holder(h);
        self.push_ancestors(p, base);
        // The interfaces can not be on the stack with the result: they are read again.
        let mut i = 0;
        loop {
            let top = self.stack.len();
            self.push_secondary_parents(h);
            let o = self.stack.get(top + i).copied();
            self.stack.truncate(top);
            let Some(o) = o else { return };
            let o = self.holder(Type(o));
            self.push_ancestors(o, base);
            i += 1;
        }
    }

    /// PropertyMap.putProperty.
    fn put(&mut self, h: Type, k: Key, ty: Type, inferred: bool, node: Node) {
        debug_assert!(!ty.is_null());
        let mark = if inferred { INFERRED } else { 0 };
        let old = self.own_of(h, k);
        if old != 0 {
            let p = &mut self.props[old as usize];
            self.version += (p.ty != ty) as u32;
            p.next = p.next & !INFERRED | mark;
            (p.ty, p.node) = (ty, node);
            if k.0 & SYMBOL != 0 {
                p.doc = NONE;
            }
            return;
        }
        (self.changes, self.version) = (self.changes + 1, self.version + 1);
        let i = self.props.len() as u32;
        self.props.push(Prop { owner: h, key: k, ty, node, doc: NONE, next: mark });
        let props = &self.props;
        self.by_name.insert_unique(spread(h.0, k.0), i, |&i| {
            spread(props[i as usize].owner.0, props[i as usize].key.0)
        });
        let o = self.obj_mut(h);
        o.mask |= k.mask();
        let last = std::mem::replace(&mut o.last, i);
        if last == 0 {
            o.first = i;
        } else {
            self.props[last as usize].next |= i;
        }
    }

    /// defineProperty.
    pub fn define(&mut self, t: Type, k: Key, ty: Type, inferred: bool, node: Node) -> bool {
        match self.class(t) {
            Class::Unknown | Class::NoResolved | Class::EnumElement | Class::No | Class::NoObject => true,
            Class::Named if !self.is_resolved(t) => {
                self.define_later(t, k, ty, inferred, node);
                true
            }
            Class::Named | Class::Template | Class::Templatized => {
                let o = self.to_object(self.link(t));
                o.is_null() || self.define(o, k, ty, inferred, node)
            }
            Class::Record if self.has(t, bit::FROZEN) => false,
            Class::Function if k.0 == self.reg.known.prototype.0 => {
                let o = self.to_object(ty);
                if o.is_null() {
                    return false;
                }
                let p = self.fun(t).prototype;
                if p == 0 || !self.equal(o, self.props[p as usize].ty) {
                    self.set_prototype_based_on(t, o, node);
                }
                true
            }
            _ => {
                if self.class(t) == Class::Instance {
                    let p = self.implicit_prototype(t);
                    if !p.is_null() && self.has_own_declared(p, k) {
                        return false;
                    }
                }
                if self.has_own_declared(t, k) {
                    return false;
                }
                self.put(t, k, ty, inferred, node);
                true
            }
        }
    }
    pub fn define_declared(&mut self, t: Type, k: Key, ty: Type, node: Node) -> bool {
        let r = self.define(t, k, ty, false, node);
        if let Some(s) = k.as_str() {
            self.register_property(s, t);
        }
        r
    }
    pub fn define_inferred(&mut self, t: Type, name: Str, mut ty: Type, node: Node) -> bool {
        let k = Key::from(name);
        if self.has_property(t, k) {
            if self.is_property_declared(t, k) {
                return true;
            }
            let old = self.property_type(t, k);
            ty = self.join(old, ty);
        }
        let r = self.define(t, k, ty, true, node);
        self.register_property(name, t);
        r
    }
    pub fn set_property_doc(&mut self, t: Type, k: Key, d: crate::jsdoc::Doc) {
        let t = self.strip(t);
        if !self.is_holder(t) || matches!(self.class(t), Class::No | Class::NoObject) {
            return;
        }
        if self.own_of(t, k) == 0 {
            let ty = self.property_type(t, k);
            self.define_inferred(t, k.as_str().expect("a string"), ty, Node::NULL);
        }
        let p = self.own_of(t, k);
        if p != 0 {
            self.props[p as usize].doc = d.0;
        }
    }
    pub fn set_property_node(&mut self, t: Type, k: Key, n: Node) {
        if self.is_holder(t) {
            let p = self.own_of(t, k);
            if p != 0 {
                self.props[p as usize].node = n;
            }
        }
    }

    // --- functions

    pub fn params(&self, f: Type) -> List {
        self.fun(f).params
    }
    pub fn return_type(&self, f: Type) -> Type {
        self.fun(f).ret
    }
    pub fn is_return_inferred(&self, f: Type) -> bool {
        self.fun(f).ret_inferred
    }
    /// getClosurePrimitive: one of `function_type`'s, or 0.
    pub fn closure_primitive(&self, f: Type) -> u8 {
        self.fun(f).primitive
    }
    pub fn source(&self, f: Type) -> Node {
        self.fun(f).source
    }
    pub fn instance_type(&self, f: Type) -> Type {
        debug_assert!(self.has_instance_type(f));
        self.to_object(self.fun(f).this)
    }
    pub fn type_of_this(&self, f: Type) -> Type {
        let t = self.fun(f).this;
        if self.is_empty_type(t) { self.native(Native::Unknown) } else { t }
    }
    pub fn min_arity(&self, f: Type) -> usize {
        let l = self.params(f);
        let required = |&i: &usize| !self.param(l, i).optional && !self.param(l, i).variadic;
        (0..l.len()).rev().find(required).map_or(0, |i| i + 1)
    }
    pub fn max_arity(&self, f: Type) -> usize {
        let l = self.params(f);
        if l.is_empty() || !self.param(l, l.len() - 1).variadic { l.len() } else { usize::MAX }
    }

    /// FunctionType.getPrototype: made when it is asked for first.
    pub fn prototype(&mut self, f: Type) -> Type {
        let p = self.fun(f).prototype;
        if p != 0 {
            return self.props[p as usize].ty;
        }
        if self.has_reference_name(f) {
            let name = self.prototype_name(f);
            let proto = self.make_object(Some(name), self.native(Native::Object), self.has(f, bit::NATIVE));
            self.set_prototype(f, proto, Node::NULL);
        } else {
            self.set_prototype_unchecked(f, self.native(Native::Unknown), Node::NULL);
        }
        self.props[self.fun(f).prototype as usize].ty
    }
    pub fn set_prototype_based_on(&mut self, f: Type, mut base: Type, node: Node) {
        if self.has(f, bit::NATIVE) {
            return;
        }
        let source = self.fun(f).source;
        if !source.is_null() && self.ast.token(source) == crate::token::Token::CLASS {
            let c = self.constructor(base);
            if !c.is_null() {
                self.set_implicit_prototype(f, c);
            }
            self.maybe_loosen(f, base);
        }
        if self.has_reference_name(base) || self.is_function_prototype(base) {
            if self.fun(f).prototype != 0
                && self.has_instance_type(f)
                && self.equal(base, self.instance_type(f))
            {
                return;
            }
            let name = self.prototype_name(f);
            base = self.make_object(Some(name), base, false);
        }
        self.set_prototype(f, base, node);
    }
    fn set_prototype(&mut self, f: Type, p: Type, node: Node) -> bool {
        if p.is_null() || (self.is_constructor(f) && p == self.instance_type(f)) {
            return false;
        }
        self.set_prototype_unchecked(f, p, node);
        true
    }
    fn set_prototype_unchecked(&mut self, f: Type, p: Type, node: Node) {
        let old = self.fun(f).prototype;
        let old = if old == 0 { Type::NULL } else { self.props[old as usize].ty };
        let node = if node.is_null() { self.fun(f).source } else { node };
        let key = self.reg.known.prototype.into();
        self.fun_mut(f).prototype = self.props.len() as u32;
        self.props.push(Prop { owner: f, key, ty: p, node, doc: NONE, next: INFERRED });
        (self.changes, self.version) = (self.changes + 1, self.version + 1);
        self.set_owner(p, f);
        if !old.is_null() {
            self.set_owner(old, Type::NULL);
            self.clear_cached(f);
        }
    }
    /// setOwnerFunction: a proxy does nothing.
    fn set_owner(&mut self, t: Type, f: Type) {
        if self.is_holder(t) {
            self.obj_mut(t).owner = f;
        }
    }

    pub fn super_constructor(&mut self, f: Type) -> Type {
        let p = self.prototype(f);
        let s = self.implicit_prototype(p);
        if s.is_null() { s } else { self.constructor(s) }
    }
    pub fn makes_structs(&mut self, f: Type) -> bool {
        self.has_instance_type(f) && self.has_access(f, Access::Struct)
    }
    pub fn makes_dicts(&mut self, f: Type) -> bool {
        self.fun(f).kind == Kind::Constructor && self.has_access(f, Access::Dict)
    }
    fn has_access(&mut self, f: Type, a: Access) -> bool {
        match self.fun(f).access {
            Access::Any => {
                let s = self.super_constructor(f);
                let r = !s.is_null()
                    && if a == Access::Struct { self.makes_structs(s) } else { self.makes_dicts(s) };
                if r {
                    self.fun_mut(f).access = a;
                }
                r
            }
            x => x == a,
        }
    }
    pub fn set_struct(&mut self, f: Type) {
        self.fun_mut(f).access = Access::Struct;
    }
    pub fn set_dict(&mut self, f: Type) {
        self.fun_mut(f).access = Access::Dict;
    }
    pub fn set_unrestricted(&mut self, f: Type) {
        self.fun_mut(f).access = Access::AnyExplicit;
    }
    pub fn set_structural(&mut self, f: Type, on: bool) {
        self.fun_mut(f).structural = on;
    }
    pub fn set_implemented(&mut self, f: Type, l: List) {
        self.fun_mut(f).implemented = l;
        self.merge_interfaces(f, l);
    }
    pub fn set_extended(&mut self, f: Type, l: List) {
        self.fun_mut(f).extended = l;
        self.merge_interfaces(f, l);
    }
    fn merge_interfaces(&mut self, f: Type, l: List) {
        (self.changes, self.version) = (self.changes + 1, self.version + 1);
        for i in 0..l.len() {
            self.merge_supertype_templates(self.fun(f).this, self.at(l, i));
        }
    }

    /// `call`, `apply` and `bind` get their types when they are asked for.
    fn add_function_method(&mut self, f: Type, k: Key) {
        let names = self.reg.known;
        let (call, bind) = (k.0 == names.call.0, k.0 == names.bind.0);
        if call || bind {
            let ty = self.call_or_bind(f, call);
            self.define_declared(f, k, ty, self.fun(f).source);
        } else if k.0 == names.apply.0 {
            let null = self.native(Native::Null);
            let this = self.join_all(&[self.type_of_this(f), null]);
            let object = self.join_all(&[self.native(Native::Object), null]);
            let (a, b) = (self.optional(this), self.optional(object));
            let params = self.params_of(&[Param::new(a, true, false), Param::new(b, true, false)]);
            let ty = self.with_templates_of(f, params, self.fun(f).ret);
            self.define_declared(f, k, ty, self.fun(f).source);
        }
    }
    /// An ordinary function with the template types of another.
    fn with_templates_of(&mut self, f: Type, params: List, ret: Type) -> Type {
        let keys = self.maps[self.map_of(f) as usize].keys;
        let mut b = FunctionBuilder::new(self);
        (b.params, b.ret) = (Some(params), ret);
        b.templates(self, keys);
        b.build(self)
    }
    pub fn bind_return_type(&mut self, f: Type, args: i32) -> Type {
        let ret = self.fun(f).ret;
        if args < 0 {
            let params = self.varargs(self.native(Native::Unknown));
            return self.with_templates_of(f, params, ret);
        }
        let l = self.params(f);
        let mut from = 0;
        while (from as i32) + 1 < args && from < l.len() && !self.param(l, from).variadic {
            from += 1;
        }
        self.with_templates_of(f, l.part(from, l.len()), ret)
    }
    /// forgetParameterAndReturnTypes: `new (function(new:Foo, ...?))`.
    pub fn forget_params(&mut self, f: Type) -> Type {
        let mut b = FunctionBuilder::new(self);
        b.name = self.reference_name(f);
        (b.source, b.kind) = (self.fun(f).source, self.fun(f).kind);
        (b.this, b.canonical) = (self.instance_type(f), f);
        let instance = b.this;
        let r = b.build(self);
        self.set_prototype_based_on(r, instance, Node::NULL);
        r
    }
    /// setSource.
    pub fn set_source(&mut self, f: Type, n: Node) {
        let p = self.fun(f).prototype;
        if p != 0 && (n.is_null() || self.props[p as usize].node.is_null()) {
            self.props[p as usize].node = n;
        }
        self.fun_mut(f).source = n;
    }
    /// The node of the property "prototype".
    pub fn set_prototype_node(&mut self, f: Type, n: Node) {
        self.prototype(f);
        let p = self.fun(f).prototype;
        self.props[p as usize].node = n;
    }
    pub fn is_abstract(&self, f: Type) -> bool {
        self.fun(f).is_abstract
    }
    fn call_or_bind(&mut self, f: Type, call: bool) -> Type {
        let ret = if call { self.fun(f).ret } else { self.bind_return_type(f, -1) };
        let (void, null) = (self.native(Native::Void), self.native(Native::Null));
        let this = self.join_all(&[self.type_of_this(f), void, null]);
        let l = self.params(f);
        let first = (!l.is_empty()).then(|| self.param(l, 0));
        let optional = call && first.is_none_or(|p| p.optional || p.variadic);
        let base = self.stack.len();
        self.stack.push(Param::new(this, optional, false).pack());
        for i in 0..l.len() {
            let mut p = self.param(l, i);
            p.optional |= !call;
            self.stack.push(p.pack());
        }
        let params = self.pop_list(base);
        self.with_templates_of(f, params, ret)
    }

    // --- template types

    /// getTemplateTypeMap.
    fn map_of(&self, mut t: Type) -> u32 {
        while matches!(self.class(t), Class::Named | Class::Template) {
            t = self.link(t);
        }
        self.rec(t).map
    }
    pub fn template_param_count(&self, t: Type) -> usize {
        let t = self.strip(t);
        if self.is_holder(t) { self.obj(t).params as usize } else { 0 }
    }
    /// getTypeParameters: the last keys of the map are its own. With `START` bits: use `key`.
    fn type_parameters(&self, t: Type) -> List {
        let keys = self.maps[self.map_of(t) as usize].keys;
        keys.part(keys.len() - self.template_param_count(t), keys.len())
    }
    fn key(&self, l: List, i: usize) -> Type {
        Type(self.at(l, i).0 & !START)
    }
    pub fn is_raw_templatized(&self, t: Type) -> bool {
        self.template_param_count(t) > 0 && !self.is_templatized(t)
    }
    /// The keys of the TemplateTypeMap, added to `out`.
    pub fn template_keys(&self, t: Type, out: &mut Vec<Type>) {
        let keys = self.maps[self.map_of(t) as usize].keys;
        out.extend((0..keys.len()).map(|i| self.key(keys, i)));
    }
    /// getTypeParameters.
    pub fn own_template_keys(&self, t: Type) -> Vec<Type> {
        let l = self.type_parameters(t);
        (0..l.len()).map(|i| self.key(l, i)).collect()
    }
    /// The type with what the map of `of` has for the template types.
    pub fn replace_with_map_of(&mut self, of: Type, t: Type) -> Type {
        let m = self.map_of(of);
        if self.maps[m as usize].keys.is_empty() { t } else { self.replace_partially(m, t) }
    }
    pub fn template_types(&self, t: Type) -> List {
        match self.class(t) {
            Class::Templatized | Class::Named | Class::NoResolved => {
                self.named[self.rec(t).data as usize].templates
            }
            Class::Template if self.is_object_class(self.link(t)) => self.template_types(self.link(t)),
            _ => List::default(),
        }
    }
    pub fn bound(&self, t: Type) -> Type {
        self.link(t)
    }

    /// hasAnyTemplateTypes.
    pub fn has_templates(&mut self, t: Type) -> bool {
        if self.has(t, bit::TEMPLATED_KNOWN) {
            return self.has(t, bit::TEMPLATED);
        }
        if self.has(t, bit::VISITING) {
            return false;
        }
        self.set(t, bit::VISITING, true);
        let r = match self.class(t) {
            Class::Template => true,
            Class::Named => self.has_templates(self.link(t)),
            Class::Union => self.any(t, Types::has_templates),
            Class::Function | Class::No | Class::NoObject => {
                self.obj(t).params > 0
                    || self.has_templates(self.fun(t).this)
                    || self.has_templates(self.fun(t).ret)
                    || {
                        let l = self.fun(t).params;
                        (0..l.len()).any(|i| self.has_templates(self.param(l, i).ty))
                    }
            }
            _ => {
                let l = self.maps[self.rec(t).map as usize].resolved;
                (0..l.len()).any(|i| self.has_templates(self.at(l, i)))
            }
        };
        self.set(t, bit::VISITING, false);
        if self.is_resolved(t) {
            self.set(t, bit::TEMPLATED_KNOWN, true);
            self.set(t, bit::TEMPLATED, r);
        }
        r
    }

    /// new TemplateTypeMap. The keys have their `START` bits.
    fn make_map(&mut self, keys: List, values: List) -> u32 {
        debug_assert!(values.len() <= keys.len());
        let m = self.maps.len() as u32;
        self.maps.push(Map { keys, values, resolved: List::default() });
        let base = self.stack.len();
        for i in 0..keys.len() {
            let x = if i < values.len() {
                let next = (i + 1..keys.len()).find(|&j| self.at(keys, j).0 & START != 0);
                let mut r = Replacer::new(self, m);
                r.unknown_values = true;
                (r.key, r.boundary) = (self.key(keys, i), next.unwrap_or(keys.len()));
                self.replace(&mut r, self.at(values, i))
            } else {
                self.bound(self.key(keys, i))
            };
            self.stack.push(x.0);
        }
        let l = self.pop_list(base);
        self.maps[m as usize].resolved = l;
        m
    }
    fn default_value(&mut self, key: Type) -> Type {
        if self.is_unknown(self.bound(key)) { self.native(Native::Unknown) } else { key }
    }
    /// copyFilledWithValues.
    fn fill_map(&mut self, m: u32, values: List) -> u32 {
        let map = self.maps[m as usize];
        let missing = map.keys.len() - map.values.len();
        assert!(values.len() <= missing, "too many template types");
        if missing == 0 {
            return m;
        }
        let mut all = values;
        if !map.values.is_empty() || values.len() < missing {
            let base = self.stack.len();
            self.push_items(map.values);
            self.push_items(values);
            for i in map.values.len() + values.len()..map.keys.len() {
                let d = self.default_value(self.key(map.keys, i));
                self.stack.push(d.0);
            }
            all = self.pop_list(base);
        }
        self.make_map(map.keys, all)
    }
    /// copyWithExtension. The keys have their `START` bits.
    fn extend_map(&mut self, m: u32, keys: List, values: List) -> u32 {
        let map = self.maps[m as usize];
        if map.keys.len() == map.values.len() && keys.is_empty() {
            return m;
        }
        let base = self.stack.len();
        self.push_items(map.keys);
        self.push_items(keys);
        let all_keys = self.pop_list(base);
        self.push_items(map.values);
        for i in map.values.len()..map.keys.len() {
            let d = self.default_value(self.key(map.keys, i));
            self.stack.push(d.0);
        }
        self.push_items(values);
        let all_values = self.pop_list(base);
        self.make_map(all_keys, all_values)
    }
    /// copyWithoutKeys.
    fn map_without(&mut self, m: u32, removed: List) -> u32 {
        let map = self.maps[m as usize];
        let base = self.stack.len();
        self.push_items(map.keys.part(0, map.values.len()));
        let mut start = 0;
        for i in map.values.len()..map.keys.len() {
            let k = self.at(map.keys, i).0;
            start |= k & START;
            if !(0..removed.len()).any(|j| self.key(removed, j).0 == k & !START) {
                self.stack.push(k & !START | start);
                start = 0;
            }
        }
        if self.stack.len() - base == map.keys.len() {
            self.stack.truncate(base);
            return m;
        }
        let keys = self.pop_list(base);
        self.make_map(keys, map.values)
    }
    pub fn merge_supertype_templates(&mut self, t: Type, mut other: Type) {
        self.maybe_loosen(t, other);
        if self.is_raw_templatized(other) {
            other = self.templatize(other, List::default());
        }
        let extension = self.maps[self.map_of(t) as usize];
        let m = self.extend_map(self.map_of(other), extension.keys, extension.values);
        self.rec_mut(t).map = m;
    }
    fn index_of_key(&self, m: u32, key: Type) -> Option<usize> {
        let map = self.maps[m as usize];
        (0..map.values.len()).rev().find(|&i| self.key(map.keys, i) == key)
    }
    fn map_has_key(&self, m: u32, key: Type, from: usize) -> bool {
        let keys = self.maps[m as usize].keys;
        (from..keys.len()).any(|i| self.key(keys, i) == key)
    }
    /// hasTemplateType of the map of t.
    pub fn has_template_key(&self, t: Type, key: Type) -> bool {
        self.index_of_key(self.map_of(t), key).is_some()
    }
    /// getResolvedTemplateType of the map of t.
    pub fn resolved_template(&mut self, t: Type, key: Type) -> Type {
        self.resolved_in(self.map_of(t), key)
    }
    fn resolved_in(&mut self, m: u32, key: Type) -> Type {
        match self.index_of_key(m, key) {
            Some(i) => self.at(self.maps[m as usize].resolved, i),
            None => self.default_value(key),
        }
    }
    fn last_key_by_name(&self, t: Type, name: Str) -> Type {
        let keys = self.maps[self.map_of(t) as usize].keys;
        let same = |&k: &Type| self.named[self.rec(k).data as usize].reference == name;
        (0..keys.len()).rev().map(|i| self.key(keys, i)).find(same).unwrap_or(Type::NULL)
    }

    /// new TemplatizedType.
    pub fn templatize(&mut self, base: Type, types: List) -> Type {
        let map = self.fill_map(self.map_of(base), types);
        let keys = self.type_parameters(base);
        let from = self.stack.len();
        let mut only_unknown = true;
        for i in 0..keys.len() {
            let r = self.resolved_in(map, self.key(keys, i));
            self.stack.push(r.0);
            only_unknown = only_unknown && self.equal(self.native(Native::Unknown), r);
        }
        let same = types.len() >= keys.len() && self.slice(types)[..keys.len()] == self.stack[from..];
        let templates = if same {
            self.stack.truncate(from);
            types.part(0, keys.len())
        } else {
            self.pop_list(from)
        };
        let row = self.named.len() as u32;
        self.named.push(Named { templates, only_unknown, ..Named::default() });
        let t = self.make(Class::Templatized, base, row, map, 0);
        self.done(t);
        t
    }
    pub fn new_template(&mut self, name: Str, bound: Type, transformation: Node) -> Type {
        let bound = if bound.is_null() { self.native(Native::Unknown) } else { bound };
        let row = self.named.len() as u32;
        self.named.push(Named { reference: name, node: transformation, ..Named::default() });
        let t = self.make(Class::Template, bound, row, 0, 0);
        self.done(t);
        t
    }
    pub fn set_bound(&mut self, t: Type, bound: Type) {
        self.rec_mut(t).link = bound;
    }
    pub fn transformation(&self, t: Type) -> Node {
        self.named[self.rec(t).data as usize].node
    }

    fn replace_partially(&mut self, map: u32, t: Type) -> Type {
        let mut r = Replacer::new(self, map);
        self.replace(&mut r, t)
    }
    /// TemplateTypeReplacer.forInference. The second: whether it met a template type.
    pub fn replace_inferred(&mut self, keys: List, values: List, t: Type) -> (Type, bool) {
        let from = self.stack.len();
        self.push_items(keys);
        if !keys.is_empty() {
            self.stack[from] |= START;
        }
        let keys = self.pop_list(from);
        let map = self.extend_map(0, keys, values);
        let mut r = Replacer::new(self, map);
        (r.properties, r.unknown_keys, r.unknown_values) = (true, true, true);
        let t = self.replace(&mut r, t);
        (t, r.replaced)
    }

    /// The visit of a type by TemplateTypeReplacer.
    fn replace(&mut self, r: &mut Replacer, t: Type) -> Type {
        match self.class(t) {
            Class::Unknown => self.native(Native::Unknown),
            Class::Template => self.replace_template(r, t),
            Class::Union | Class::Function | Class::Templatized => self.replace_guarded(r, t),
            _ if r.properties && self.is_object_class(t) && self.is_record(t) => self.replace_guarded(r, t),
            _ => t,
        }
    }
    fn replace_guarded(&mut self, r: &mut Replacer, t: Type) -> Type {
        if self.seen[r.base..].contains(&t) {
            return t;
        }
        self.seen.push(t);
        let to = match self.class(t) {
            Class::Union => self.replace_union(r, t),
            Class::Function => self.replace_function(r, t),
            Class::Templatized => self.replace_templatized(r, t),
            _ => self.replace_record(r, t),
        };
        self.seen.pop();
        to
    }
    fn replace_template(&mut self, r: &mut Replacer, t: Type) -> Type {
        r.replaced = true;
        if t != r.key && !self.map_has_key(r.map, t, r.boundary) {
            return if r.unknown_keys { self.native(Native::Unknown) } else { t };
        }
        if self.seen[r.base..].contains(&t) {
            return t;
        }
        let Some(i) = self.index_of_key(r.map, t) else {
            return if r.unknown_values { self.native(Native::Unknown) } else { t };
        };
        let by = self.at(self.maps[r.map as usize].values, i);
        if by == r.key || self.seen[r.base..].contains(&by) {
            return t;
        }
        self.seen.push(t);
        let to = self.replace(r, by);
        self.seen.pop();
        assert!(r.key.is_null() || to != r.key, "a template type replaced by itself");
        to
    }
    fn replace_union(&mut self, r: &mut Replacer, t: Type) -> Type {
        let l = self.alternates(t);
        let base = self.stack.len();
        let mut changed = false;
        for i in 0..l.len() {
            let a = self.at(l, i);
            let to = self.replace(r, a);
            changed |= to != a;
            self.stack.push(to.0);
        }
        let to = if changed { self.join_stack(base) } else { t };
        self.stack.truncate(base);
        to
    }
    fn replace_templatized(&mut self, r: &mut Replacer, t: Type) -> Type {
        let before = self.link(t);
        let after = self.replace(r, before);
        let after = self.to_object(after);
        let mut changed = before != after;
        let l = self.template_types(t);
        let base = self.stack.len();
        for i in 0..l.len() {
            let a = self.at(l, i);
            let to = self.replace(r, a);
            changed |= to != a;
            self.stack.push(to.0);
        }
        if !changed {
            self.stack.truncate(base);
            return t;
        }
        let l = self.pop_list(base);
        self.templatize(after, l)
    }
    fn replace_function(&mut self, r: &mut Replacer, f: Type) -> Type {
        if self.has(f, bit::NATIVE) || self.fun(f).kind == Kind::Interface {
            return f;
        }
        let before = self.type_of_this(f);
        let this = self.replace(r, before);
        let mut changed = this != before;
        let before = self.fun(f).ret;
        let ret = self.replace(r, before);
        changed |= ret != before;
        let l = self.params(f);
        let base = self.stack.len();
        let mut params_changed = false;
        for i in 0..l.len() {
            let mut p = self.param(l, i);
            let to = self.replace(r, p.ty);
            if to != p.ty {
                params_changed = true;
                p.ty = if p.optional { self.optional(to) } else { to };
                if p.optional {
                    p.variadic = false;
                }
            }
            self.stack.push(p.pack());
        }
        if !changed && !params_changed {
            self.stack.truncate(base);
            return f;
        }
        let params = if params_changed {
            self.pop_list(base)
        } else {
            self.stack.truncate(base);
            l
        };
        let mut b = FunctionBuilder::of(self, f);
        (b.params, b.ret, b.this, b.is_abstract) = (Some(params), ret, this, false);
        b.build(self)
    }
    fn replace_record(&mut self, r: &mut Replacer, t: Type) -> Type {
        if self.is_nominal(t) || self.is_proxy(t) {
            return t;
        }
        if let Some(&(_, to)) = r.records.iter().find(|x| x.0 == t) {
            return to;
        }
        let mut fields = Vec::new();
        let mut changed = false;
        for k in self.own_keys(t) {
            let Some(name) = k.as_str() else { continue };
            let p = self.slot(t, k);
            let node = if p == 0 { Node::NULL } else { self.props[p as usize].node };
            let before = self.property_type(t, k);
            let after = self.replace(r, before);
            changed |= before != after;
            fields.push((name, after, node));
        }
        let to = if changed { self.make_record(fields, true) } else { t };
        r.records.push((t, to));
        to
    }

    // --- making types

    /// PrototypeObjectType with a name.
    pub fn make_object(&mut self, name: Option<Str>, proto: Type, native: bool) -> Type {
        let bits = if native { bit::NATIVE } else { 0 };
        let t = self.make_holder(Class::Prototype, name, bits, 0, 0);
        self.set_implicit_prototype(t, if native || !proto.is_null() { proto } else { self.native(Native::Object) });
        self.done(t);
        t
    }
    pub fn make_anonymous(&mut self, doc: Option<crate::jsdoc::Doc>) -> Type {
        let t = self.make_holder(Class::Prototype, None, bit::ANONYMOUS, 0, 0);
        self.set_implicit_prototype(t, self.native(Native::Object));
        self.done(t);
        self.set(t, bit::PRETTY, true);
        self.set_doc(t, doc);
        t
    }
    fn make_holder(&mut self, c: Class, name: Option<Str>, bits: u16, map: u32, params: u32) -> Type {
        let row = self.objects.len() as u32;
        self.objects.push(Object {
            name: name.map_or(NONE, |n| n.0),
            owner: Type::NULL,
            doc: NONE,
            first: 0,
            last: 0,
            extra: 0,
            mask: 0,
            params,
        });
        self.make(c, Type::NULL, row, map, bits)
    }
    /// RecordTypeBuilder.build. The last of two fields with a name is the one.
    pub fn make_record(&mut self, mut fields: Vec<(Str, Type, Node)>, declared: bool) -> Type {
        if fields.is_empty() {
            return self.native(Native::Object);
        }
        let names = &self.ast.names;
        fields.sort_by(|a, b| compare_strings(names.get(a.0), names.get(b.0)));
        let bits = bit::PRETTY | if declared { bit::DECLARED } else { 0 };
        let t = self.make_holder(Class::Record, None, bits, 0, 0);
        for (i, &(name, ty, node)) in fields.iter().enumerate() {
            if fields.get(i + 1).is_some_and(|f| f.0 == name) {
                continue;
            }
            if declared {
                self.define_declared(t, name.into(), ty, node);
            } else {
                self.define(t, name.into(), ty, false, node);
            }
        }
        self.set(t, bit::FROZEN, true);
        self.done(t);
        t
    }
    pub fn make_enum(&mut self, name: Option<Str>, element: Type) -> Type {
        let mut s = b"enum{".to_vec();
        s.extend_from_slice(name.map_or(b"null", |n| self.ast.names.get(n)));
        s.push(b'}');
        let full = self.ast.names.add(&s);
        let t = self.make_holder(Class::Enum, Some(full), 0, 0, 0);
        let e = self.make_enum_element(name, element, t);
        self.rec_mut(t).link = e;
        self.done(t);
        t
    }
    fn make_enum_element(&mut self, name: Option<Str>, primitive: Type, of: Type) -> Type {
        // The map of an element is always the empty one: its place has the enum.
        let e = self.make(Class::EnumElement, primitive, name.map_or(NONE, |n| n.0), 0, 0);
        self.reg.enum_of.insert(e.0, of);
        self.done(e);
        e
    }
    pub fn enum_module(&self, e: Type) -> Str {
        self.reg.enum_module.get(&e.0).copied().unwrap_or(Str(0))
    }
    pub fn set_enum_module(&mut self, e: Type, module: Str) {
        self.reg.enum_module.insert(e.0, module);
    }
    pub fn enum_source(&self, e: Type) -> Node {
        self.reg.enum_source.get(&e.0).copied().unwrap_or(Node::NULL)
    }
    pub fn set_enum_source(&mut self, e: Type, n: Node) {
        self.reg.enum_source.insert(e.0, n);
    }
    pub fn elements_type(&self, e: Type) -> Type {
        self.link(e)
    }
    pub fn primitive(&self, element: Type) -> Type {
        self.link(element)
    }
    fn enum_of(&self, element: Type) -> Type {
        self.reg.enum_of[&element.0]
    }
    /// toMaybeKnownSymbolType, or null.
    pub fn known_symbol(&self, t: Type) -> Type {
        if t.is_null() { t } else { self.strip_if(t, Class::KnownSymbol) }
    }
    pub fn make_known_symbol(&mut self, name: Str) -> Type {
        let t = self.make(Class::KnownSymbol, Type::NULL, name.0, 0, 0);
        self.done_at_once(t);
        t
    }

    // --- resolving

    /// resolveIfClosed: the type is complete.
    fn done(&mut self, t: Type) {
        if self.reg.open {
            self.reg.queue.push(t.0);
        } else {
            self.resolve(t);
        }
    }
    fn done_at_once(&mut self, t: Type) {
        self.rec_mut(t).resolved = t;
    }
    pub fn resolve(&mut self, t: Type) -> Type {
        debug_assert!(!self.reg.open);
        if self.rec(t).resolved.is_null() {
            self.rec_mut(t).resolved = t;
            let r = self.resolve_now(t);
            self.rec_mut(t).resolved = r;
        }
        self.rec(t).resolved
    }
    fn resolve_arrow(&mut self, f: Type) {
        if !self.fun(f).has_arrow || self.fun(f).arrow_resolved {
            return;
        }
        self.fun_mut(f).arrow_resolved = true;
        let r = self.resolve(self.fun(f).ret);
        self.fun_mut(f).ret = r;
        let l = self.fun(f).params;
        for i in 0..l.len() {
            self.resolve(self.param(l, i).ty);
        }
    }
    fn resolve_now(&mut self, t: Type) -> Type {
        match self.class(t) {
            Class::Union => {
                let u = &self.unions[self.rec(t).data as usize];
                if u.done {
                    return t;
                }
                let l = u.list;
                for i in 0..l.len() {
                    self.resolve(self.at(l, i));
                }
                self.rebuild_union(t)
            }
            Class::EnumElement | Class::Template => {
                let r = self.resolve(self.link(t));
                self.rec_mut(t).link = r;
                t
            }
            Class::Templatized => {
                let before = self.link(t);
                let after = self.resolve(before);
                self.rec_mut(t).link = after;
                let l = self.template_types(t);
                let base = self.stack.len();
                let mut changed = before != after;
                for i in 0..l.len() {
                    let r = self.resolve(self.at(l, i));
                    changed |= r != self.at(l, i);
                    self.stack.push(r.0);
                }
                if !changed {
                    self.stack.truncate(base);
                    return t;
                }
                let l = self.pop_list(base);
                self.templatize(after, l)
            }
            Class::Named => self.resolve_named(t),
            Class::Enum => {
                let e = self.resolve(self.link(t));
                self.rec_mut(t).link = e;
                self.resolve_holder(t);
                t
            }
            Class::Function => {
                self.resolve_function(t);
                self.resolve_holder(t);
                t
            }
            Class::Instance => {
                self.resolve_holder(t);
                self.resolve(self.link(t));
                t
            }
            Class::Prototype | Class::Record => {
                self.resolve_holder(t);
                t
            }
            _ => t,
        }
    }
    fn resolve_holder(&mut self, t: Type) {
        let p = self.implicit_prototype(t);
        if !p.is_null() {
            let r = self.resolve(p);
            if matches!(self.class(t), Class::Prototype | Class::Function) {
                self.rec_mut(t).link = r;
            }
        }
        let base = self.stack.len();
        self.push_own_keys(t);
        for i in base..self.stack.len() {
            // Not of a symbol: Java leaves these out.
            let k = Key(self.stack[i]);
            if k.0 & SYMBOL == 0 {
                let p = self.own_of(t, k) as usize;
                self.props[p].ty = self.resolve(self.props[p].ty);
            }
        }
        self.stack.truncate(base);
    }
    fn resolve_function(&mut self, f: Type) {
        self.resolve_arrow(f);
        let p = self.fun(f).prototype as usize;
        if p != 0 {
            self.props[p].ty = self.resolve(self.props[p].ty);
        }
        let this = self.fun(f).this;
        if !this.is_null() {
            let mut r = self.resolve(this);
            if !self.is_null_or_void(r) {
                r = self.restrict_not_null_or_undefined(r);
                r = self.to_object(r);
            }
            if !r.is_null() {
                self.fun_mut(f).this = r;
            }
        }
        let l = self.resolve_interfaces(f, self.fun(f).implemented);
        self.fun_mut(f).implemented = l;
        let l = self.resolve_interfaces(f, self.fun(f).extended);
        self.fun_mut(f).extended = l;
    }
    fn resolve_interfaces(&mut self, f: Type, l: List) -> List {
        let base = self.stack.len();
        let mut changed = false;
        for i in 0..l.len() {
            let t = self.at(l, i);
            let r = self.resolve(t);
            if !self.is_object(r) {
                let text = format!("not an object type: {} (at {})", self.text(r), self.text(f));
                self.warn_at_node(self.fun(f).source, text);
                continue;
            }
            self.stack.push(r.0);
            changed |= r != t;
        }
        if changed {
            return self.pop_list(base);
        }
        self.stack.truncate(base);
        l
    }

    pub fn warn_at_node(&mut self, n: Node, text: String) {
        self.warn("", n, text);
    }
    pub fn warn(&mut self, code: &'static str, n: Node, text: String) {
        self.warnings.push(Warning { at: self.ast.place(n)[0], code, text });
    }
}

/// TemplateTypeReplacer.
struct Replacer {
    map: u32,
    /// Where its part of `Types::seen` starts.
    base: usize,
    key: Type,
    boundary: usize,
    properties: bool,
    unknown_keys: bool,
    unknown_values: bool,
    replaced: bool,
    records: Vec<(Type, Type)>,
}

impl Replacer {
    fn new(t: &Types, map: u32) -> Replacer {
        Replacer {
            map,
            base: t.seen.len(),
            key: Type::NULL,
            boundary: 0,
            properties: false,
            unknown_keys: false,
            unknown_values: false,
            replaced: false,
            records: Vec::new(),
        }
    }
}

/// FunctionType.Builder.
pub struct FunctionBuilder {
    pub name: Option<Str>,
    pub source: Node,
    pub module: Str,
    pub params: Option<List>,
    pub ret: Type,
    pub ret_inferred: bool,
    pub this: Type,
    pub kind: Kind,
    pub is_abstract: bool,
    pub primitive: u8,
    pub based_on: Type,
    /// Template types of the constructor alone, not of the instances.
    pub ctor_keys: List,
    returns_own: bool,
    native: bool,
    pub ambiguous: bool,
    canonical: Type,
    implicit: Type,
    map: u32,
    param_count: u32,
}

impl FunctionBuilder {
    pub fn new(t: &Types) -> Self {
        FunctionBuilder {
            name: None,
            source: Node::NULL,
            module: Str(0),
            params: None,
            ret: Type::NULL,
            ret_inferred: false,
            this: Type::NULL,
            kind: Kind::Ordinary,
            is_abstract: false,
            primitive: 0,
            based_on: Type::NULL,
            ctor_keys: List::default(),
            returns_own: false,
            native: false,
            ambiguous: false,
            canonical: Type::NULL,
            implicit: t.native(Native::FunctionPrototype),
            map: 0,
            param_count: 0,
        }
    }
    /// toBuilder.
    pub fn of(t: &mut Types, f: Type) -> Self {
        let mut b = FunctionBuilder::new(t);
        b.name = t.reference_name(f);
        let (o, r) = (t.fun(f), t.rec(f));
        (b.source, b.module, b.params) = (o.source, o.module, Some(o.params));
        (b.ret, b.ret_inferred, b.this) = (o.ret, o.ret_inferred, t.type_of_this(f));
        (b.kind, b.is_abstract, b.primitive) = (o.kind, o.is_abstract, o.primitive);
        (b.canonical, b.ambiguous) = (o.canonical, o.ambiguous);
        (b.native, b.map, b.param_count) = (r.bits & bit::NATIVE != 0, r.map, t.obj(f).params);
        if o.kind == Kind::Constructor && !o.source.is_null() {
            let keys = t.maps[r.map as usize].keys;
            let own = b.param_count as usize - t.template_param_count(t.instance_type(f));
            b.ctor_keys = keys.part(keys.len() - own, keys.len());
        }
        b
    }
    /// withTemplateKeys.
    pub fn templates(&mut self, t: &mut Types, keys: List) {
        let base = t.stack.len();
        t.push_items(keys);
        for (i, k) in t.stack[base..].iter_mut().enumerate() {
            *k = *k & !START | if i == 0 { START } else { 0 };
        }
        let keys = t.pop_list(base);
        self.map = t.extend_map(0, keys, List::default());
        self.param_count = keys.len() as u32;
    }

    pub fn build(self, t: &mut Types) -> Type {
        let bits = if self.native { bit::NATIVE } else { 0 };
        self.build_as(t, Class::Function, bits)
    }
    fn build_as(self, t: &mut Types, class: Class, bits: u16) -> Type {
        let f = t.make_holder(class, self.name, bits, self.map, self.param_count);
        let row = t.functions.len() as u32;
        t.functions.push(Function {
            params: List::default(),
            ret: Type::NULL,
            this: Type::NULL,
            prototype: 0,
            source: self.source,
            module: self.module,
            implemented: List::default(),
            extended: List::default(),
            canonical: self.canonical,
            primitive: self.primitive,
            kind: self.kind,
            access: if self.kind == Kind::Constructor { Access::Any } else { Access::Null },
            ambiguous: self.ambiguous,
            ret_inferred: self.ret_inferred,
            structural: false,
            is_abstract: self.is_abstract,
            has_arrow: false,
            arrow_resolved: false,
        });
        t.obj_mut(f).extra = row;
        t.set_implicit_prototype(f, self.implicit);
        t.set(f, bit::PRETTY, true);
        let this = if !self.this.is_null() {
            self.this
        } else {
            match self.kind {
                Kind::Constructor | Kind::Interface => {
                    let (mut map, mut count) = (self.map, self.param_count);
                    if !self.ctor_keys.is_empty() {
                        map = t.map_without(map, self.ctor_keys);
                        count -= self.ctor_keys.len;
                    }
                    let i = t.make_holder(Class::Instance, self.name, bits, map, count);
                    t.rec_mut(i).link = f;
                    if !self.native {
                        t.set_implicit_prototype(i, t.native(Native::Object));
                    }
                    t.done(i);
                    i
                }
                Kind::Ordinary => t.native(Native::Unknown),
                Kind::None => f,
            }
        };
        t.fun_mut(f).this = this;
        let ret = if self.returns_own { this } else { self.ret };
        let params = match self.params {
            Some(p) => p,
            None if self.kind == Kind::Interface => List::default(),
            None => t.varargs(t.native(Native::Unknown)),
        };
        let x = t.fun_mut(f);
        x.params = params;
        x.ret = ret;
        x.has_arrow = true;
        if ret.is_null() {
            t.fun_mut(f).ret = t.native(Native::Unknown);
        }
        // A resolved ArrowType resolves what it has.
        if !t.reg.open {
            t.resolve_arrow(f);
        }
        if !self.based_on.is_null() {
            t.set_prototype_based_on(f, self.based_on, Node::NULL);
        }
        if class == Class::Function {
            t.done(f);
        } else {
            t.done_at_once(f);
        }
        f
    }
}

const _: () = assert!(size_of::<Rec>() == 20 && size_of::<Prop>() == 24);
