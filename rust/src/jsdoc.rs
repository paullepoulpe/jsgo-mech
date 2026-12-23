//! JSDoc: com.google.javascript.jscomp.parsing.JsDocInfoParser with its token stream, and
//! com.google.javascript.rhino.JSDocInfo. A type is a tree of nodes in the program's own columns;
//! what else a comment says is bits, and one number for each property it has.
//!
//! Descriptions are not kept (JsDocParsing.TYPES_ONLY, what the compiler asks for when it compiles).
use crate::convert::type_transformation;
use crate::names::{Names, Str};
use crate::node::{Ast, NOWHERE, Node, flag};
use crate::token::Token as T;
use rustc_hash::FxBuildHasher;
use std::borrow::Cow;
use std::sync::LazyLock;

// --- what is kept

/// JSDocInfo.Bit
pub mod bit {
    macro_rules! bits { ($($i:literal $n:ident),*) => { $(pub const $n: u64 = 1 << $i;)* } }
    bits! {
        0 INLINE_TYPE, 1 INCLUDE_DOCUMENTATION, 2 CONST, 3 CONSTRUCTOR, 4 DEFINE, 5 TYPE_SUMMARY,
        6 FINAL, 7 OVERRIDE, 8 DEPRECATED, 9 INTERFACE, 10 EXPORT, 11 ENHANCED_NAMESPACE, 12 NOINLINE,
        13 FILEOVERVIEW, 14 IMPLICITCAST, 15 NOSIDEEFFECTS, 16 EXTERNS, 17 NOCOMPILE, 18 NODTS,
        19 UNRESTRICTED, 20 USED_VIA_DOT_CONSTRUCTOR, 21 STRUCT, 22 DICT, 23 NOCOLLAPSE, 24 RECORD,
        25 ABSTRACT, 26 PURE_OR_BREAK_MY_CODE, 27 COLLAPSIBLE_OR_BREAK_MY_CODE, 28 NOCOVERAGE,
        29 REQUIRE_INLINING, 30 ENCOURAGE_INLINING, 31 NG_INJECT, 32 WIZ_ACTION, 33 POLYMER_BEHAVIOR,
        34 POLYMER, 35 CUSTOM_ELEMENT, 36 MIXIN_CLASS, 37 MIXIN_FUNCTION, 38 SASS_GENERATED_CSS_TS,
        39 CLOSURE_UNAWARE_CODE, 40 PROVIDE_GOOG, 41 PROVIDE_ALREADY_PROVIDED, 42 WIZ_CALLBACK,
        43 LOG_TYPE_IN_COMPILER, 44 CLOSURE_UNAWARE_CONFIG, 45 LEGACY_NAMED_TS_EXPORT
    }
}

/// JSDocInfo.Property, with the numbers Java gives them. The value of a type is a Node, of a
/// string a Str, of an enum its place in it; the others have a list.
pub mod prop {
    macro_rules! props { ($($i:literal $n:ident),*) => { $(pub const $n: usize = $i;)* } }
    props! {
        0 VISIBILITY, 1 TYPE, 2 RETURN_TYPE, 3 ENUM_PARAMETER_TYPE, 4 TYPEDEF_TYPE, 5 THIS_TYPE,
        7 ID_GENERATOR, 8 BASE_TYPE, 9 EXTENDED_INTERFACES, 10 IMPLEMENTED_INTERFACES, 11 PARAMETERS,
        12 THROWS_ANNOTATIONS, 13 TEMPLATE_TYPE_NAMES, 14 TYPE_TRANSFORMATIONS, 15 DESCRIPTION,
        16 MEANING, 17 ALTERNATE_MESSAGE_ID, 18 DEPRECATION_REASON, 19 LICENSE, 20 SUPPRESSIONS,
        21 MODIFIES, 22 LENDS_NAME, 23 CLOSURE_PRIMITIVE_ID, 30 ENHANCED_NAMESPACE, 31 MODS,
        32 TS_TYPES, 33 CLOSURE_UNAWARE_CONFIG_VALUE
    }
    pub const COUNT: usize = 34;
    pub const LISTS: u64 = 1 << EXTENDED_INTERFACES
        | 1 << IMPLEMENTED_INTERFACES
        | 1 << PARAMETERS
        | 1 << TEMPLATE_TYPE_NAMES
        | 1 << TYPE_TRANSFORMATIONS
        | 1 << SUPPRESSIONS
        | 1 << MODIFIES;
}

/// What one comment says. The values are in the order of the keys: a list has its length and place.
#[derive(Clone, Copy)]
struct Info {
    bits: u64,
    keys: u64,
    values: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Doc(pub u32);

/// A warning of the parser. `form` is what is put around the message.
pub struct Problem {
    pub at: u32,
    pub message: &'static str,
    pub argument: Option<Str>,
    pub form: Form,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Plain,
    Type,
    Transformation,
}

impl Problem {
    pub fn text(&self, names: &Names) -> String {
        let argument = self.argument.map_or("null".into(), |a| String::from_utf8_lossy(names.get(a)));
        let m = self.message.replace("{0}", &argument);
        match self.form {
            Form::Plain => m,
            Form::Transformation => format!("Bad type annotation. {m}"),
            Form::Type => format!(
                "Bad type annotation. {m} See https://github.com/google/closure-compiler/wiki/\
                 Annotating-JavaScript-for-the-Closure-Compiler for more information."
            ),
        }
    }
}

#[derive(Default)]
pub struct Docs {
    infos: Vec<Info>,
    data: Vec<u32>,
    of: hashbrown::HashMap<u32, u32, FxBuildHasher>,
    pub problems: Vec<Problem>,
}

impl Docs {
    pub fn len(&self) -> usize {
        self.infos.len()
    }
    pub fn is_empty(&self) -> bool {
        self.infos.is_empty()
    }
    pub(crate) fn of(&self, n: u32) -> Option<Doc> {
        self.of.get(&n).map(|&d| Doc(d))
    }
    pub(crate) fn put(&mut self, n: u32, d: Doc) {
        self.of.insert(n, d.0);
    }
    pub fn bits(&self, d: Doc) -> u64 {
        self.infos[d.0 as usize].bits
    }
    /// The properties a comment has, a bit each.
    pub fn keys(&self, d: Doc) -> u64 {
        self.infos[d.0 as usize].keys
    }
    pub fn get(&self, d: Doc, p: usize) -> Option<u32> {
        let i = self.infos[d.0 as usize];
        let below = i.keys & ((1 << p) - 1);
        (i.keys >> p & 1 != 0).then(|| self.data[i.values as usize + below.count_ones() as usize])
    }
    pub fn list(&self, d: Doc, p: usize) -> &[u32] {
        self.get(d, p).map_or(&[], |at| {
            let at = at as usize;
            &self.data[at + 1..at + 1 + self.data[at] as usize]
        })
    }
    /// Whether @modifies names `this`, and whether it names something else.
    pub fn modifies(&self, d: Doc, names: &Names) -> Option<(bool, bool)> {
        self.get(d, prop::MODIFIES)?;
        let is_this = |s: &u32| names.get(Str(*s)) == b"this";
        let l = self.list(d, prop::MODIFIES);
        Some((l.iter().any(is_this), !l.iter().all(is_this)))
    }
    pub fn has(&self, d: Doc, bits: u64) -> bool {
        self.bits(d) & bits != 0
    }
    /// JSDocInfo.areEquivalent, for comments that `simplify` made short.
    pub fn is_same(&self, d: Doc, e: Doc) -> bool {
        d == e
            || (self.bits(d) ^ self.bits(e)) & !(bit::INCLUDE_DOCUMENTATION | bit::INLINE_TYPE) == 0
                && self.keys(d) == self.keys(e)
                && (0..64).filter(|p| self.keys(d) >> p & 1 != 0).all(|p| self.get(d, p) == self.get(e, p))
    }
    pub fn is_constant(&self, d: Doc) -> bool {
        self.has(d, bit::CONST | bit::DEFINE | bit::FINAL) || self.get(d, prop::DESCRIPTION).is_some()
    }
    /// The root of a type expression, or null.
    pub fn ty(&self, d: Doc, p: usize) -> crate::node::Node {
        crate::node::Node(self.get(d, p).unwrap_or(0))
    }
    /// JSDocSerializer.convertJSDocInfoForOptimizations for all comments: only what the
    /// optimizations ask for is left, and of a type only that there is one.
    pub fn simplify(&mut self, names: &mut Names) {
        use bit::*;
        use prop::*;
        const BITS: u64 = FILEOVERVIEW
            | SASS_GENERATED_CSS_TS
            | NOCOVERAGE
            | NOINLINE
            | ENCOURAGE_INLINING
            | REQUIRE_INLINING
            | NOCOLLAPSE
            | PROVIDE_GOOG
            | PROVIDE_ALREADY_PROVIDED
            | TYPE_SUMMARY
            | PURE_OR_BREAK_MY_CODE
            | COLLAPSIBLE_OR_BREAK_MY_CODE
            | DEFINE
            | bit::CONST
            | NOSIDEEFFECTS
            | CONSTRUCTOR
            | INTERFACE
            | ABSTRACT
            | USED_VIA_DOT_CONSTRUCTOR;
        const KEYS: u64 = 1 << LICENSE
            | 1 << THIS_TYPE
            | 1 << ENUM_PARAMETER_TYPE
            | 1 << ID_GENERATOR
            | 1 << MODIFIES
            | 1 << THROWS_ANNOTATIONS
            | 1 << DESCRIPTION
            | 1 << ALTERNATE_MESSAGE_ID
            | 1 << MEANING
            | 1 << SUPPRESSIONS
            | 1 << CLOSURE_UNAWARE_CONFIG_VALUE;
        let [this, arguments] = ["this", "arguments"].map(|s| names.add(s.as_bytes()).0);
        let kept = ["messageConventions", "partialAlias", "untranspilableFeatures"].map(|s| names.add(s.as_bytes()).0);
        let mut data = vec![0];
        let mut infos = Vec::with_capacity(self.infos.len());
        for i in 0..self.infos.len() as u32 {
            let d = Doc(i);
            let old = &self.infos[i as usize];
            let mut bits = old.bits & BITS;
            if bits & (INTERFACE | ABSTRACT) == INTERFACE | ABSTRACT {
                bits &= !ABSTRACT;
            }
            let mut keys = old.keys & KEYS | if bits & DEFINE != 0 { 1 << TYPE } else { 0 };
            if old.keys >> CLOSURE_UNAWARE_CONFIG_VALUE & 1 != 0 {
                bits |= old.bits & (CLOSURE_UNAWARE_CODE | CLOSURE_UNAWARE_CONFIG);
            }
            // Lists first, so that the values are together.
            let (mut modifies, mut suppressions) = (0, 0);
            if keys >> MODIFIES & 1 != 0 {
                let l = self.list(d, MODIFIES);
                let set = [(arguments, l.iter().any(|&s| s != this)), (this, l.contains(&this))];
                modifies = data.len() as u32;
                data.push(set.iter().filter(|x| x.1).count() as u32);
                data.extend(set.iter().filter(|x| x.1).map(|x| x.0));
                if l.is_empty() {
                    keys &= !(1 << MODIFIES);
                }
            }
            if keys >> SUPPRESSIONS & 1 != 0 {
                let mut has = [false; 3];
                let mut rest = self.list(d, SUPPRESSIONS);
                while let Some((&n, tail)) = rest.split_first() {
                    let (set, tail) = tail.split_at(n as usize);
                    kept.iter().zip(&mut has).for_each(|(k, h)| *h |= set.contains(k));
                    rest = tail;
                }
                let n = has.iter().filter(|&&h| h).count() as u32;
                if n == 0 {
                    keys &= !(1 << SUPPRESSIONS);
                } else {
                    suppressions = data.len() as u32;
                    data.extend([n + 1, n]);
                    data.extend(kept.iter().zip(has).filter(|x| x.1).map(|x| x.0));
                }
            }
            let values = data.len() as u32;
            for p in (0..COUNT).filter(|&p| keys >> p & 1 != 0) {
                data.push(match p {
                    TYPE | THIS_TYPE | ENUM_PARAMETER_TYPE => 0,
                    MODIFIES => modifies,
                    SUPPRESSIONS => suppressions,
                    _ => self.get(d, p).expect("a value"),
                });
            }
            infos.push(Info { bits, keys, values });
        }
        (self.infos, self.data) = (infos, data);
        self.problems = vec![];
    }
    /// NodeUtil.createConstantJsDoc, after `simplify`.
    pub fn constant(&mut self) -> Doc {
        self.push(bit::CONST, &[])
    }
    /// Whether nothing is in it.
    pub fn is_blank(&self, d: Doc) -> bool {
        self.bits(d) == 0 && self.keys(d) == 0
    }
    /// A comment with these values and lists.
    pub fn of_parts(&mut self, bits: u64, mut values: Vec<(usize, u32)>, modifies: &[u32], suppressions: &[u32]) -> Doc {
        if !modifies.is_empty() {
            values.push((prop::MODIFIES, self.data.len() as u32));
            self.data.push(modifies.len() as u32);
            self.data.extend(modifies);
        }
        if !suppressions.is_empty() {
            values.push((prop::SUPPRESSIONS, self.data.len() as u32));
            self.data.extend([suppressions.len() as u32 + 1, suppressions.len() as u32]);
            self.data.extend(suppressions);
        }
        values.sort_unstable_by_key(|v| v.0);
        self.push(bits, &values)
    }
    fn push(&mut self, bits: u64, values: &[(usize, u32)]) -> Doc {
        let at = self.data.len() as u32;
        self.data.extend(values.iter().map(|v| v.1));
        let keys = values.iter().fold(0, |k, v| k | 1 << v.0);
        self.infos.push(Info { bits, keys, values: at });
        Doc(self.infos.len() as u32 - 1)
    }
    /// The same comment with one more @suppress. The lists of the two are the same ones.
    pub fn with_suppression(&mut self, d: Doc, names: &[u32]) -> Doc {
        let old = self.list(d, prop::SUPPRESSIONS);
        let mut rest = old;
        let mut is_new = true;
        while let Some((&n, tail)) = rest.split_first() {
            let (set, tail) = tail.split_at(n as usize);
            is_new &= !same_set(set, names);
            rest = tail;
        }
        let mut at = self.get(d, prop::SUPPRESSIONS).unwrap_or(0);
        if is_new {
            let mut list = vec![(old.len() + names.len() + 1) as u32];
            list.extend(old);
            list.push(names.len() as u32);
            list.extend(names);
            at = self.data.len() as u32;
            self.data.extend(list);
        }
        let keys = self.keys(d) | 1 << prop::SUPPRESSIONS;
        let values: Vec<_> = (0..prop::COUNT)
            .filter(|&p| keys >> p & 1 != 0)
            .map(|p| (p, if p == prop::SUPPRESSIONS { at } else { self.get(d, p).expect("a value") }))
            .collect();
        // Java's builder forgets that the type was in the code.
        self.push(self.bits(d) & !bit::INLINE_TYPE, &values)
    }
    /// The same comment, or an empty one, with @const (recordConstancy).
    pub fn with_const(&mut self, d: Option<Doc>) -> Doc {
        let Some(d) = d else { return self.push(bit::INCLUDE_DOCUMENTATION | bit::CONST, &[]) };
        let mut i = self.infos[d.0 as usize];
        i.bits = i.bits & !bit::INLINE_TYPE | bit::CONST;
        self.infos.push(i);
        Doc(self.infos.len() as u32 - 1)
    }
    pub fn of_bits(&mut self, bits: u64) -> Doc {
        self.push(bits, &[])
    }
    /// The same comment, or an empty one, with more bits.
    pub fn with_bits(&mut self, d: Option<Doc>, bits: u64) -> Doc {
        let mut i = d.map_or(Info { bits: bit::INCLUDE_DOCUMENTATION, keys: 0, values: 0 }, |d| self.infos[d.0 as usize]);
        i.bits |= bits;
        self.infos.push(i);
        Doc(self.infos.len() as u32 - 1)
    }
    pub fn without_bits(&mut self, d: Doc, bits: u64) -> Doc {
        let mut i = self.infos[d.0 as usize];
        i.bits &= !bits;
        self.infos.push(i);
        Doc(self.infos.len() as u32 - 1)
    }
    /// The same comment with @constructor, unless it is there for an interface.
    pub fn with_constructor(&mut self, d: Option<Doc>) -> Doc {
        let known = d.is_some_and(|d| self.has(d, bit::CONSTRUCTOR | bit::INTERFACE));
        self.with_bits(d, if known { 0 } else { bit::CONSTRUCTOR })
    }
    /// The same comment with @this, of which only that it is there matters by now.
    pub fn with_this(&mut self, d: Option<Doc>) -> Doc {
        let mut values = vec![(prop::THIS_TYPE, 0)];
        if let Some(d) = d {
            if self.get(d, prop::THIS_TYPE).is_some() {
                return d;
            }
            values.extend((0..prop::COUNT).filter_map(|p| Some((p, self.get(d, p)?))));
            values.sort_unstable();
        }
        self.push(d.map_or(bit::INCLUDE_DOCUMENTATION, |d| self.bits(d)), &values)
    }
    /// Only the kind of class or enum that the comment declares.
    pub fn only_kind(&mut self, d: Doc) -> Doc {
        let e = self.get(d, prop::ENUM_PARAMETER_TYPE).map(|t| (prop::ENUM_PARAMETER_TYPE, t));
        // Java's builder takes no @record after an @interface, and a record is both.
        self.push(self.bits(d) & (bit::CONSTRUCTOR | bit::INTERFACE), e.as_slice())
    }
    /// The roots of all types in the comment (getTypeNodes).
    pub fn type_roots(&self, d: Doc) -> impl Iterator<Item = crate::node::Node> {
        const ONE: u64 = 1 << prop::TYPE
            | 1 << prop::RETURN_TYPE
            | 1 << prop::ENUM_PARAMETER_TYPE
            | 1 << prop::TYPEDEF_TYPE
            | 1 << prop::THIS_TYPE
            | 1 << prop::BASE_TYPE
            | 1 << prop::LENDS_NAME;
        const LISTS: u64 = 1 << prop::EXTENDED_INTERFACES | 1 << prop::IMPLEMENTED_INTERFACES;
        const MAPS: u64 = 1 << prop::PARAMETERS | 1 << prop::TEMPLATE_TYPE_NAMES;
        let mut keys = self.keys(d) & (ONE | LISTS | MAPS);
        let mut rest: &[u32] = &[];
        let mut step = 1;
        std::iter::from_fn(move || {
            loop {
                if let Some(&n) = rest.get(step - 1) {
                    rest = &rest[step..];
                    if n != 0 {
                        return Some(crate::node::Node(n));
                    }
                    continue;
                }
                if keys == 0 {
                    return None;
                }
                let p = keys.trailing_zeros() as usize;
                keys &= keys - 1;
                if ONE >> p & 1 != 0 {
                    return Some(self.ty(d, p));
                }
                step = if MAPS >> p & 1 != 0 { 2 } else { 1 };
                rest = self.list(d, p);
            }
        })
    }
    /// The names of all @suppress.
    pub fn suppressions(&self, d: Doc) -> impl Iterator<Item = Str> {
        let mut rest = self.list(d, prop::SUPPRESSIONS);
        let mut left = 0;
        std::iter::from_fn(move || {
            while left == 0 {
                let (&n, tail) = rest.split_first()?;
                (left, rest) = (n, tail);
            }
            let (&s, tail) = rest.split_first()?;
            (left, rest) = (left - 1, tail);
            Some(Str(s))
        })
    }
    pub fn memory(&self) -> usize {
        self.infos.capacity() * size_of::<Info>()
            + self.data.capacity() * 4
            + self.of.allocation_size()
            + self.problems.capacity() * size_of::<Problem>()
    }
}

// --- JSDocInfo.Builder

#[derive(Clone, Copy)]
struct Values([u32; prop::COUNT]);
impl Default for Values {
    fn default() -> Self {
        Values([0; prop::COUNT])
    }
}

#[derive(Default)]
pub(crate) struct Builder {
    pub populated: bool,
    bits: u64,
    keys: u64,
    values: Values,
    params: Vec<u32>, // name, type
    templates: Vec<u32>,
    transformations: Vec<u32>,
    implemented: Vec<u32>,
    extended: Vec<u32>,
    suppressions: Vec<u32>, // of each set the length, then the names
    modifies: Vec<u32>,
}

/// Whether two sets are the same, whatever the order.
fn same_set(a: &[u32], b: &[u32]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.contains(x))
}

impl Builder {
    fn clear(&mut self) {
        (self.populated, self.bits, self.keys) = (false, 0, 0);
        for l in [
            &mut self.params,
            &mut self.templates,
            &mut self.transformations,
            &mut self.implemented,
            &mut self.extended,
            &mut self.suppressions,
            &mut self.modifies,
        ] {
            l.clear();
        }
    }
    fn is(&self, b: u64) -> bool {
        self.bits & b != 0
    }
    fn has(&self, p: usize) -> bool {
        self.keys >> p & 1 != 0
    }
    /// populateBit
    fn on(&mut self, b: u64) -> bool {
        let new = self.bits & b == 0;
        self.bits |= b;
        self.populated |= new;
        new
    }
    fn force(&mut self, p: usize, v: u32) {
        self.values.0[p] = v;
        self.keys |= 1 << p;
        self.populated = true;
    }
    /// populateProp
    fn put(&mut self, p: usize, v: u32) -> bool {
        self.populated = true;
        let new = !self.has(p);
        if new {
            self.force(p, v);
        }
        new
    }
    /// populatePropEntry
    fn entry(&mut self, p: usize, name: Str, v: Node) -> bool {
        let list = match p {
            prop::PARAMETERS => &mut self.params,
            prop::TEMPLATE_TYPE_NAMES => &mut self.templates,
            _ => &mut self.transformations,
        };
        match list.chunks_exact_mut(2).find(|e| e[0] == name.0) {
            // As Map.putIfAbsent, for which a parameter without a type is absent.
            Some(e) if p == prop::PARAMETERS && e[1] == 0 => e[1] = v.0,
            Some(_) => return false,
            None => list.extend([name.0, v.0]),
        }
        self.keys |= 1 << p;
        self.populated = true;
        true
    }
    pub fn is_file_overview(&self) -> bool {
        use bit::*;
        const ANY: u64 = FILEOVERVIEW | EXTERNS | NOCOMPILE | NOCOVERAGE | TYPE_SUMMARY | ENHANCED_NAMESPACE;
        self.populated && (self.is(ANY) || self.has(prop::MODS))
    }
    fn any_singleton_type(&self) -> bool {
        self.keys & (1 << prop::TYPE | 1 << prop::TYPEDEF_TYPE | 1 << prop::ENUM_PARAMETER_TYPE) != 0
    }
    fn any_type_related(&self) -> bool {
        use prop::*;
        self.is(bit::CONSTRUCTOR | bit::INTERFACE | bit::ABSTRACT)
            || !self.params.is_empty()
            || self.keys & (1 << RETURN_TYPE | 1 << BASE_TYPE | 1 << LENDS_NAME | 1 << THIS_TYPE) != 0
            || !self.extended.is_empty()
            || self.any_singleton_type()
    }
    fn any_side_effect(&self) -> bool {
        self.is(bit::NOSIDEEFFECTS) || !self.modifies.is_empty()
    }
    fn has_parameter(&self, name: Str) -> bool {
        self.params.chunks_exact(2).any(|e| e[0] == name.0)
    }
    fn template(&mut self, name: Str, bound: Node) -> bool {
        let taken = self.transformations.chunks_exact(2).any(|e| e[0] == name.0);
        !taken && !self.has(prop::TYPEDEF_TYPE) && self.entry(prop::TEMPLATE_TYPE_NAMES, name, bound)
    }
    fn transformation(&mut self, name: Str, x: Node) -> bool {
        let taken = self.templates.chunks_exact(2).any(|e| e[0] == name.0);
        !taken && self.entry(prop::TYPE_TRANSFORMATIONS, name, x)
    }
    fn type_(&mut self, t: Node) -> bool {
        !t.is_null() && !self.any_type_related() && self.put(prop::TYPE, t.0)
    }
    /// A type that may not be with a `@type`, a `@typedef` or an `@enum`.
    fn type_of(&mut self, p: usize, t: Node) -> bool {
        !t.is_null() && !self.any_singleton_type() && self.put(p, t.0)
    }
    /// A bit that may not be with those, nor with any of `not`.
    fn kind(&mut self, b: u64, not: u64) -> bool {
        !self.any_singleton_type() && !self.is(not) && self.on(b)
    }
    fn suppress(&mut self, names: &[u32]) {
        self.populated = true;
        self.keys |= 1 << prop::SUPPRESSIONS;
        if !self.sets().any(|s| same_set(s, names)) {
            self.suppressions.push(names.len() as u32);
            self.suppressions.extend(names);
        }
    }
    fn sets(&self) -> impl Iterator<Item = &[u32]> {
        let mut rest = &self.suppressions[..];
        std::iter::from_fn(move || {
            let (&n, tail) = rest.split_first()?;
            let (set, tail) = tail.split_at(n as usize);
            rest = tail;
            Some(set)
        })
    }
    /// What IRFactory adds to the first @fileoverview of a file from another.
    pub fn merge(&mut self, other: &Builder) {
        let mut names = Vec::new();
        for &n in other.sets().flatten() {
            if !names.contains(&n) {
                names.push(n);
            }
        }
        if !names.is_empty() {
            self.suppress(&names);
        }
        self.on(other.bits & (bit::EXTERNS | bit::NOCOVERAGE | bit::TYPE_SUMMARY));
    }
    pub fn license(&mut self, text: Str) {
        self.force(prop::LICENSE, text.0);
    }

    /// Keeps what the comment says.
    pub fn build(&self, docs: &mut Docs) -> Doc {
        let mut values = self.values.0;
        for (p, list) in [
            (prop::EXTENDED_INTERFACES, &self.extended),
            (prop::IMPLEMENTED_INTERFACES, &self.implemented),
            (prop::PARAMETERS, &self.params),
            (prop::TEMPLATE_TYPE_NAMES, &self.templates),
            (prop::TYPE_TRANSFORMATIONS, &self.transformations),
            (prop::SUPPRESSIONS, &self.suppressions),
            (prop::MODIFIES, &self.modifies),
        ] {
            if self.has(p) {
                values[p] = docs.data.len() as u32;
                docs.data.push(list.len() as u32);
                docs.data.extend(list);
            }
        }
        let at = docs.data.len() as u32;
        let mut keys = self.keys;
        while keys != 0 {
            docs.data.push(values[keys.trailing_zeros() as usize]);
            keys &= keys - 1;
        }
        docs.infos.push(Info { bits: self.bits, keys: self.keys, values: at });
        Doc(docs.infos.len() as u32 - 1)
    }
}

// --- JsDocTokenStream

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tok {
    Eof,
    Eol,
    LeftAngle,
    RightAngle,
    Word,
    LeftSquare,
    RightSquare,
    LeftCurly,
    RightCurly,
    LeftParen,
    RightParen,
    Comma,
    Colon,
    IterRest,
    Annotation,
    Pipe,
    Star,
    Eoc,
    QMark,
    Bang,
    Equals,
}
use Tok::*;

const EOF: u32 = u32::MAX;
const NL: u32 = '\n' as u32;

/// Character.getType(c) == FORMAT; Java looks at halves of the characters above 0xFFFF.
fn is_format(c: u32) -> bool {
    matches!(c, 0xAD | 0x600..=0x605 | 0x61C | 0x6DD | 0x70F | 0x890 | 0x891 | 0x8E2 | 0x180E
        | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF
        | 0xFFF9..=0xFFFB)
}
fn is_space(c: u32) -> bool {
    matches!(c, 0x20 | 9 | 0xB | 0xC | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x202F | 0x205F | 0x3000)
}
const WORD: [bool; 128] = {
    let mut w = [true; 128];
    let not = b"@*,<>:(){}[]?!|=\n\r \t\x0B\x0C";
    let mut i = 0;
    while i < not.len() {
        w[not[i] as usize] = false;
        i += 1;
    }
    w
};
fn is_word(c: u32) -> bool {
    if c < 128 { WORD[c as usize] } else { c != EOF && !is_space(c) }
}

/// A place in the text of a comment. To put characters back is to go back.
struct Stream<'t> {
    text: &'t [u8],
    first: usize,
    end: usize,
    p: usize,
    /// Where the character `get` gave is; at the end, the last one.
    at: usize,
    /// Where the token starts, and its text.
    start: usize,
    string: (usize, usize),
}

impl<'t> Stream<'t> {
    fn get(&mut self) -> u32 {
        loop {
            if self.p >= self.end {
                self.at = self.end.saturating_sub(1);
                return EOF;
            }
            self.at = self.p;
            let b = self.text[self.p];
            if b < 0x80 {
                self.p += 1;
                if b == b'\r' {
                    self.p += (self.p < self.end && self.text[self.p] == b'\n') as usize;
                    return NL;
                }
                return b as u32;
            }
            let (c, n) = decode(&self.text[self.p..]);
            self.p += n;
            match c {
                0x2028 | 0x2029 => return NL,
                _ if is_format(c) => {}
                _ => return c,
            }
        }
    }

    fn token(&mut self) -> Tok {
        let c = loop {
            let c = self.get();
            if !is_space(c) {
                break c;
            }
        };
        self.start = self.at;
        if c >= 128 {
            return if c == EOF { Eof } else { self.word() };
        }
        match c as u8 {
            b'\n' => Eol,
            b'@' => {
                let from = self.p;
                let mut q = from;
                while matches!(self.get(), 0x41..=0x5A | 0x61..=0x7A) {
                    q = self.p;
                }
                self.p = q;
                self.string = (from, q);
                Annotation
            }
            b'*' => {
                let p = self.p;
                if self.get() == '/' as u32 {
                    Eoc
                } else {
                    self.p = p;
                    Star
                }
            }
            b',' => Comma,
            b'>' => RightAngle,
            b'(' => LeftParen,
            b')' => RightParen,
            b'{' => LeftCurly,
            b'}' => RightCurly,
            b'[' => LeftSquare,
            b']' => RightSquare,
            b'?' => QMark,
            b'!' => Bang,
            b':' => Colon,
            b'=' => Equals,
            b'|' => Pipe,
            b'<' => LeftAngle,
            b'.' => {
                let p = self.p;
                match self.get() {
                    0x3C => return LeftAngle,
                    0x2E => {
                        let p = self.p;
                        if self.get() == 0x2E {
                            return IterRest;
                        }
                        self.p = p;
                    }
                    _ => self.p = p,
                }
                self.word()
            }
            _ => self.word(),
        }
    }

    /// The rest of a string; one ends before a `.<`.
    fn word(&mut self) -> Tok {
        loop {
            while self.p < self.end {
                let b = self.text[self.p];
                if b >= 0x80 || b == b'.' || !WORD[b as usize] {
                    break;
                }
                self.p += 1;
            }
            let q = self.p;
            let c = self.get();
            if is_word(c) {
                if c != '.' as u32 {
                    continue;
                }
                let r = self.p;
                if self.get() != '<' as u32 {
                    self.p = r;
                    continue;
                }
            }
            self.p = q;
            self.string = (self.start, q);
            return Word;
        }
    }

    /// The text up to the end of the line or of the comment.
    fn line(&mut self) -> Cow<'t, [u8]> {
        let from = self.p;
        loop {
            while self.p < self.end {
                let b = self.text[self.p];
                if b >= 0x80 || b == b'*' || b == b'\n' || b == b'\r' {
                    break;
                }
                self.p += 1;
            }
            let q = self.p;
            let c = self.get();
            let stop = c == EOF || c == NL || c == '*' as u32 && {
                let r = self.p;
                let close = self.get() == '/' as u32;
                self.p = r;
                close
            };
            if stop {
                self.p = q;
                return self.clean(from, q);
            }
        }
    }

    /// A piece of the text without the characters Java's stream skips.
    fn clean(&self, from: usize, to: usize) -> Cow<'t, [u8]> {
        let s = &self.text[from..to];
        if s.is_ascii() {
            return Cow::Borrowed(s);
        }
        let mut out = Vec::with_capacity(s.len());
        let mut i = 0;
        while i < s.len() {
            let (c, n) = decode(&s[i..]);
            if !is_format(c) {
                out.extend_from_slice(&s[i..i + n]);
            }
            i += n;
        }
        Cow::Owned(out)
    }
}

fn decode(b: &[u8]) -> (u32, usize) {
    let at = |k: usize| b[k] as u32 & 0x3F;
    match b[0] as u32 {
        c @ 0..0x80 => (c, 1),
        c @ 0..0xE0 => ((c & 0x1F) << 6 | at(1), 2),
        c @ 0..0xF0 => ((c & 0x0F) << 12 | at(1) << 6 | at(2), 3),
        c => ((c & 0x07) << 18 | at(1) << 12 | at(2) << 6 | at(3), 4),
    }
}

// --- the annotations (Annotation.recognizedAnnotations, ParserConfig.properties)

#[derive(Clone, Copy, PartialEq, Eq)]
enum A {
    /// Sets a bit; a second one is a warning, about the type if the last is true.
    Bit(u64, &'static str, bool),
    /// The same for a kind of class: not with a type, nor with the bits of the third.
    Kind(u64, &'static str, u64),
    Constructor,
    Record,
    Interface,
    Inlining(u64, &'static str),
    /// One with a type that may be left out, and what it adds to the type.
    Typed(Typed),
    Visibility(u32),
    Deprecated,
    Desc,
    TsType,
    FileOverview,
    License,
    Enhance,
    Mods,
    Enum,
    Extends,
    Implements,
    Lends,
    Meaning,
    AlternateMessageId,
    ClosurePrimitive,
    ClosureUnaware,
    Throws,
    Param,
    NoSideEffects,
    Modifies,
    Suppress,
    Template,
    IdGenerator,
    /// Known, and of no use here.
    Ignored,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Typed {
    Const,
    Final,
    Define,
    Export,
    Return,
    This,
    Type,
    Typedef,
}

const RECOGNIZED: &[(&str, A)] = {
    use bit::*;
    const INCOMPATIBLE: &str = "type annotation incompatible with other annotations.";
    &[
        ("ngInject", A::Bit(NG_INJECT, "extra @ngInject tag", false)),
        ("abstract", A::Kind(ABSTRACT, INCOMPATIBLE, INTERFACE | FINAL)),
        ("alternateMessageId", A::AlternateMessageId),
        ("argument", A::Param),
        ("author", A::Ignored),
        ("closurePrimitive", A::ClosurePrimitive),
        ("closureUnaware", A::ClosureUnaware),
        ("const", A::Typed(Typed::Const)),
        (
            "collapsibleOrBreakMyCode",
            A::Bit(COLLAPSIBLE_OR_BREAK_MY_CODE, "extra @collapsibleOrBreakMyCode tag", false),
        ),
        ("constant", A::Typed(Typed::Const)),
        ("constructor", A::Constructor),
        ("customElement", A::Bit(CUSTOM_ELEMENT, "extra @customElement tag", false)),
        ("copyright", A::License),
        ("define", A::Typed(Typed::Define)),
        ("deprecated", A::Deprecated),
        ("desc", A::Desc),
        ("dict", A::Kind(DICT, INCOMPATIBLE, STRUCT | UNRESTRICTED)),
        ("requireInlining", A::Inlining(REQUIRE_INLINING, "extra @requireInlining tag")),
        ("encourageInlining", A::Inlining(ENCOURAGE_INLINING, "extra @encourageInlining tag")),
        ("enum", A::Enum),
        ("enhance", A::Enhance),
        ("export", A::Typed(Typed::Export)),
        ("extends", A::Extends),
        ("externs", A::Bit(EXTERNS, "extra @externs tag", false)),
        ("fileoverview", A::FileOverview),
        ("final", A::Typed(Typed::Final)),
        ("idGenerator", A::IdGenerator),
        ("implements", A::Implements),
        ("implicitCast", A::Bit(IMPLICITCAST, "extra @implicitCast tag.", true)),
        ("inheritDoc", A::Bit(OVERRIDE, "extra @override/@inheritDoc tag.", true)),
        ("interface", A::Interface),
        ("record", A::Record),
        ("legacyNamedTsExport", A::Bit(LEGACY_NAMED_TS_EXPORT, "extra @legacyNamedTsExport tag", false)),
        ("lends", A::Lends),
        ("license", A::License),
        ("logTypeInCompiler", A::Bit(LOG_TYPE_IN_COMPILER, "", false)),
        ("mayhaveextraedge", A::Ignored),
        ("meaning", A::Meaning),
        ("mixinClass", A::Bit(MIXIN_CLASS, "extra @mixinClass tag", false)),
        ("mixinFunction", A::Bit(MIXIN_FUNCTION, "extra @mixinFunction tag", false)),
        ("modifies", A::Modifies),
        ("mods", A::Mods),
        ("nocollapse", A::Bit(NOCOLLAPSE, "extra @nocollapse tag", false)),
        ("nocompile", A::Bit(NOCOMPILE, "extra @nocompile tag", false)),
        ("nocoverage", A::Bit(NOCOVERAGE, "extra @nocoverage tag", false)),
        ("nodts", A::Bit(NODTS, "extra @nodts tag", false)),
        ("noinline", A::Inlining(NOINLINE, "extra @noinline tag")),
        ("nosideeffects", A::NoSideEffects),
        ("override", A::Bit(OVERRIDE, "extra @override/@inheritDoc tag.", true)),
        ("owner", A::Ignored),
        ("package", A::Visibility(1)),
        ("param", A::Param),
        ("polymer", A::Bit(POLYMER, "extra @polymer tag", false)),
        ("polymerBehavior", A::Bit(POLYMER_BEHAVIOR, "extra @polymerBehavior tag", false)),
        ("preserve", A::License),
        ("private", A::Visibility(0)),
        ("protected", A::Visibility(2)),
        ("provideGoog", A::Bit(PROVIDE_GOOG, "extra @provideGoog tag", false)),
        (
            "provideAlreadyProvided",
            A::Bit(PROVIDE_ALREADY_PROVIDED, "extra @provideAlreadyProvided tag", false),
        ),
        ("public", A::Visibility(3)),
        ("pureOrBreakMyCode", A::Bit(PURE_OR_BREAK_MY_CODE, "extra @pureOrBreakMyCode tag", false)),
        ("return", A::Typed(Typed::Return)),
        ("returns", A::Typed(Typed::Return)),
        ("sassGeneratedCssTs", A::Bit(SASS_GENERATED_CSS_TS, "extra @sassGeneratedCssTs tag", false)),
        ("see", A::Ignored),
        ("soyModule", A::Ignored),
        ("soyTemplate", A::Ignored),
        ("struct", A::Kind(STRUCT, INCOMPATIBLE, DICT | UNRESTRICTED)),
        ("suppress", A::Suppress),
        ("template", A::Template),
        ("this", A::Typed(Typed::This)),
        ("throws", A::Throws),
        ("type", A::Typed(Typed::Type)),
        ("typedef", A::Typed(Typed::Typedef)),
        ("typeSummary", A::Bit(TYPE_SUMMARY, "extra @typeSummary tag", false)),
        ("unrestricted", A::Kind(UNRESTRICTED, INCOMPATIBLE, INTERFACE | DICT | STRUCT)),
        (
            "usedViaDotConstructor",
            A::Bit(USED_VIA_DOT_CONSTRUCTOR, "extra @usedViaDotConstructor tag", false),
        ),
        ("wizaction", A::Bit(WIZ_ACTION, "extra @wizaction tag", false)),
        ("tsType", A::TsType),
        ("wizAnalyzer", A::Ignored),
        ("wizcallback", A::Bit(WIZ_CALLBACK, "extra @wizcallback tag", false)),
    ]
};

struct Config {
    annotations: hashbrown::HashMap<&'static [u8], A, FxBuildHasher>,
    suppressions: hashbrown::HashSet<&'static [u8], FxBuildHasher>,
    primitives: Vec<&'static [u8]>,
}

static CONFIG: LazyLock<Config> = LazyLock::new(|| {
    let text = include_str!(
        "../../java/src/com/google/javascript/jscomp/parsing/ParserConfig.properties"
    );
    let list = |key: &str| {
        let from = text.find(&format!("\n{key} =")).expect(key) + key.len() + 3;
        let mut names = Vec::new();
        for line in text[from..].lines() {
            let line = line.trim();
            let (line, more) = line.strip_suffix('\\').map_or((line, false), |l| (l, true));
            names.extend(line.split(',').map(|n| n.trim().as_bytes()).filter(|n| !n.is_empty()));
            if !more {
                break;
            }
        }
        names
    };
    let mut annotations: hashbrown::HashMap<_, _, _> =
        list("jsdoc.annotations").into_iter().map(|n| (n, A::Ignored)).collect();
    annotations.extend(RECOGNIZED.iter().map(|&(n, a)| (n.as_bytes(), a)));
    Config {
        annotations,
        suppressions: list("jsdoc.suppressions").into_iter().collect(),
        primitives: list("jsdoc.primitives"),
    }
});

// --- JsDocInfoParser

#[derive(Clone, Copy, PartialEq, Eq)]
enum Space {
    Preserve,
    Trim,
    SingleLine,
}

/// What the parser of one comment leaves for that of the next, so that it is allocated once.
#[derive(Default)]
pub(crate) struct Scratch {
    pub info: Builder,
    /// The comment is about the file (JsDocInfoParser.getFileOverviewJSDocInfo).
    pub is_overview: bool,
    pub license: Option<Str>,
    buffer: Vec<u8>,
    extended: Vec<(Node, usize)>,
    set: Vec<u32>,
}

pub(crate) struct Parser<'a, 't> {
    ast: &'a mut Ast,
    s: Stream<'t>,
    x: &'a mut Scratch,
    base: u32,
    quiet: bool,
    unread: Option<Tok>,
    searching_annotation: bool,
}

fn is_java_identifier(s: &[u8]) -> bool {
    let start = |c: char| c == '$' || c == '_' || c.is_alphabetic() || matches!(c, '¢'..='¥' | '₠'..='₿');
    let mut chars = str::from_utf8(s).unwrap_or("").chars();
    chars.next().is_some_and(|c| c < '\u{10000}' && start(c))
        && chars.all(|c| c < '\u{10000}' && (start(c) || c.is_numeric()))
}
fn is_template_name(s: &[u8]) -> bool {
    let ok = |c: char| c == '$' || c == '_' || c < '\u{10000}' && c.is_alphanumeric();
    !s.is_empty() && str::from_utf8(s).is_ok_and(|s| s.chars().all(ok))
}
/// String.trim
fn trim(s: &[u8]) -> &[u8] {
    let from = s.iter().position(|&b| b > b' ').unwrap_or(s.len());
    let to = s.iter().rposition(|&b| b > b' ').map_or(from, |i| i + 1);
    &s[from..to]
}
/// Without what Character.isWhitespace is true of at the end.
fn trim_end(s: &[u8]) -> &[u8] {
    let mut s = s;
    loop {
        let n = match s {
            [.., 9..=13 | 0x1C..=0x20] => 1,
            [.., a, b, c] if *a >= 0xE0 => match decode(&[*a, *b, *c]).0 {
                0x2007 | 0x202F => return s,
                0x2028 | 0x2029 => 3,
                c if is_space(c) => 3,
                _ => return s,
            },
            _ => return s,
        };
        s = &s[..s.len() - n];
    }
}

const INCOMPATIBLE: &str = "type annotation incompatible with other annotations.";
const MISSING_RC: &str = "expected closing }";

impl<'a, 't> Parser<'a, 't> {
    /// A parser of text[from..to], a comment without its first three characters.
    pub fn new(ast: &'a mut Ast, x: &'a mut Scratch, text: &'t [u8], from: u32, to: u32, base: u32) -> Self {
        x.info.clear();
        x.is_overview = false;
        x.license = None;
        x.extended.clear();
        let p = from as usize;
        let s = Stream { text, first: p, end: to as usize, p, at: p, start: p, string: (p, p) };
        Parser { ast, s, x, base, quiet: false, unread: None, searching_annotation: true }
    }

    fn info(&mut self) -> &mut Builder {
        &mut self.x.info
    }

    // --- warnings

    fn report(&mut self, form: Form, message: &'static str, argument: Option<Str>, at: usize) {
        if !self.quiet {
            let at = self.base + at as u32;
            self.ast.docs.problems.push(Problem { at, message, argument, form });
        }
    }
    fn warn(&mut self, m: &'static str) {
        self.report(Form::Plain, m, None, self.s.start);
    }
    fn warn_name(&mut self, m: &'static str, name: Str) {
        self.report(Form::Plain, m, Some(name), self.s.start);
    }
    fn warn_type(&mut self, m: &'static str) {
        self.report(Form::Type, m, None, self.s.start);
    }
    /// reportTypeSyntaxWarning
    fn bad(&mut self, m: &'static str) -> Node {
        self.warn_type(m);
        Node::NULL
    }
    fn bad_type(&mut self) -> Node {
        self.bad("type not recognized due to syntax error.")
    }

    // --- tokens

    fn next(&mut self) -> Tok {
        self.unread.take().unwrap_or_else(|| self.s.token())
    }
    fn matches(&mut self, t: Tok) -> bool {
        let n = self.next();
        self.unread = Some(n);
        n == t
    }
    fn skip_eols(&mut self) {
        while self.matches(Eol) {
            self.next();
            if self.matches(Star) {
                self.next();
            }
        }
    }
    fn string(&self) -> Cow<'t, [u8]> {
        self.s.clean(self.s.string.0, self.s.string.1)
    }
    fn name(&mut self) -> Str {
        let s = self.string();
        self.ast.names.add(&s)
    }
    fn line(&mut self) -> Cow<'t, [u8]> {
        self.unread = None;
        self.s.line()
    }
    fn eat_unless_annotation(&mut self) -> Tok {
        let t = self.next();
        self.eat_unless_annotation_from(t)
    }
    fn eat_unless_annotation_from(&mut self, t: Tok) -> Tok {
        if t == Annotation {
            self.searching_annotation = true;
            return t;
        }
        self.eat_line(t)
    }
    fn eat_line(&mut self, mut t: Tok) -> Tok {
        let ends = |t| matches!(t, Eol | Eoc | Eof);
        if !ends(t) && self.unread.is_some() {
            t = self.next();
        }
        if !ends(t) {
            self.s.line(); // No token before its end is one of the three.
            t = self.next();
        }
        self.searching_annotation = true;
        t
    }
    fn look_ahead_for(&mut self, c: u8) -> bool {
        let s = &mut self.s;
        if matches!(s.text[s.start], b'\n' | b'\r') && s.p < s.end && matches!(s.text[s.p - 1], b'\n' | b'\r') {
            // The token was the end of a line. Java's stream now goes to the next line, but keeps
            // the column of the token.
            let line = s.text[s.first..s.start].iter().rposition(|b| matches!(b, b'\n' | b'\r'));
            s.start = s.p + s.start - line.map_or(s.first, |i| s.first + i + 1);
        }
        loop {
            let q = self.s.p;
            match self.s.get() {
                0x20 => {}
                x => {
                    self.s.p = q;
                    return x == c as u32;
                }
            }
        }
    }

    // --- nodes

    fn node(&mut self, t: T) -> Node {
        self.node_at(t, self.s.start)
    }
    fn node_at(&mut self, t: T, at: usize) -> Node {
        let n = self.ast.make(t);
        self.ast.set_place(n, [self.base + at as u32, 0]);
        n
    }
    fn string_node(&mut self, t: T, s: &[u8]) -> Node {
        let v = self.ast.names.add(s);
        let n = self.ast.make_string(t, v);
        self.ast.set_place(n, [self.base + self.s.start as u32, s.len() as u32]);
        n
    }
    fn wrap(&mut self, t: T, n: Node) -> Node {
        if n.is_null() {
            return n;
        }
        let [at, _] = self.ast.place(n);
        let w = self.ast.make(t);
        self.ast.set_place(w, [at, 0]);
        self.ast.add_back(w, n);
        w
    }
    fn wrap_at(&mut self, t: T, n: Node, at: usize) -> Node {
        if n.is_null() {
            return n;
        }
        let w = self.node_at(t, at);
        self.ast.add_back(w, n);
        w
    }
    /// Node.isEquivalentTo, for types.
    fn same(&self, a: Node, b: Node) -> bool {
        let (x, y) = (&*self.ast, &*self.ast);
        if x.token(a) != y.token(b) || x.has_string(a) && x.string(a) != y.string(b) {
            return false;
        }
        let (mut c, mut d) = (x.first(a), y.first(b));
        while !c.is_null() && !d.is_null() {
            if !self.same(c, d) {
                return false;
            }
            (c, d) = (x.next(c), y.next(d));
        }
        c == d
    }

    // --- comments

    /// `/** number */ x`: a type and nothing else.
    pub fn parse_inline(&mut self) {
        self.skip_eols();
        let t = self.next();
        let n = self.param_type(t);
        if !n.is_null() {
            self.info().type_(n);
            self.info().on(bit::INLINE_TYPE);
        }
    }

    pub fn parse(&mut self) {
        self.skip_eols();
        let mut t = self.next();
        if t != Annotation && t != Eoc {
            self.info().populated = true; // It has a description.
        }
        loop {
            match t {
                Annotation if self.searching_annotation => {
                    self.searching_annotation = false;
                    t = self.annotation();
                }
                Annotation => t = self.next(),
                Eoc => {
                    self.extended_types();
                    if self.x.info.is_file_overview() {
                        self.x.is_overview = true;
                        if self.x.info.has(prop::VISIBILITY)
                            && let v @ (0 | 2) = self.x.info.values.0[prop::VISIBILITY]
                        {
                            let v = self.ast.names.add(if v == 0 { b"private" } else { b"protected" });
                            self.warn_name("{0} visibility not allowed in @fileoverview block", v);
                        }
                    }
                    return;
                }
                Eof => {
                    self.warn("Unexpected end of file");
                    self.extended_types();
                    self.info().populated = false;
                    return;
                }
                Eol => {
                    self.searching_annotation = true;
                    t = self.next();
                }
                Star if self.searching_annotation => t = self.next(),
                _ => {
                    let n = self.next();
                    t = self.eat_line(n);
                }
            }
        }
    }

    /// `/*! ... */`: a license.
    pub fn parse_important(&mut self) {
        self.skip_eols();
        let t = self.next();
        self.multiline(t, Space::Preserve, false, true);
        self.x.buffer.insert(0, b' ');
        self.x.license = Some(self.ast.names.add(&self.x.buffer));
    }

    fn extended_types(&mut self) {
        for i in 0..self.x.extended.len() {
            let (n, at) = self.x.extended[i];
            if self.x.info.is(bit::INTERFACE) {
                if !self.interface(prop::EXTENDED_INTERFACES, n) {
                    self.report(Form::Plain, "duplicate @extends tag", None, at);
                }
            } else if !self.info().type_of(prop::BASE_TYPE, n) {
                self.report(Form::Type, INCOMPATIBLE, None, at);
            }
        }
    }
    fn interface(&mut self, p: usize, n: Node) -> bool {
        let extended = p == prop::EXTENDED_INTERFACES;
        let list = if extended { &self.x.info.extended } else { &self.x.info.implemented };
        if n.is_null() || list.iter().any(|&m| self.same(n, Node(m))) {
            return false;
        }
        let i = self.info();
        if extended { i.extended.push(n.0) } else { i.implemented.push(n.0) }
        i.keys |= 1 << p;
        i.populated = true;
        true
    }

    fn annotation(&mut self) -> Tok {
        let at = self.s.start;
        let name = self.string();
        let Some(&a) = CONFIG.annotations.get(&name[..]) else {
            let n = self.name();
            self.warn_name(
                "illegal use of unknown JSDoc tag \"{0}\"; ignoring it. Place another character \
                 before the @ to stop JSCompiler from parsing it as an annotation.",
                n,
            );
            return self.next();
        };
        match a {
            A::Bit(b, m, is_type) => {
                if !self.info().on(b) && !m.is_empty() {
                    self.report(if is_type { Form::Type } else { Form::Plain }, m, None, self.s.start);
                }
            }
            A::Kind(b, m, not) => {
                let private = b == bit::ABSTRACT
                    && self.x.info.has(prop::VISIBILITY)
                    && self.x.info.values.0[prop::VISIBILITY] == 0;
                if private || !self.info().kind(b, not) {
                    self.warn_type(m);
                }
            }
            A::Constructor => {
                if !self.info().kind(bit::CONSTRUCTOR, bit::CONSTRUCTOR | bit::INTERFACE) {
                    self.warn_type(if self.x.info.is(bit::INTERFACE) {
                        "cannot be both an interface and a constructor."
                    } else {
                        INCOMPATIBLE
                    });
                }
            }
            A::Interface => {
                if !self.info().kind(bit::INTERFACE, bit::CONSTRUCTOR | bit::ABSTRACT) {
                    self.warn_type(if self.x.info.is(bit::CONSTRUCTOR) {
                        "cannot be both an interface and a constructor."
                    } else {
                        INCOMPATIBLE
                    });
                }
            }
            A::Record => {
                let i = self.info();
                let ok = i.kind(bit::RECORD, bit::CONSTRUCTOR | bit::INTERFACE) && i.on(bit::INTERFACE);
                if !ok {
                    self.warn_type("conflicting @record tag.");
                }
            }
            A::Inlining(b, m) => {
                if !self.info().on(b) {
                    self.warn(m);
                }
                for other in [bit::ENCOURAGE_INLINING, bit::REQUIRE_INLINING, bit::NOINLINE] {
                    if other != b && self.x.info.is(other) {
                        self.warn("@requireInlining, @encourageInlining, and @noinline are mutually exclusive.");
                    }
                }
            }
            A::Ignored => {}
            A::Typed(k) => return self.typed(k),
            A::Visibility(v) => return self.visibility(v),
            A::Deprecated => {
                if !self.info().on(bit::DEPRECATED) {
                    self.warn("extra @deprecated tag");
                }
                let t = self.text_block(Annotation);
                if !self.x.buffer.is_empty() {
                    self.put_text(prop::DEPRECATION_REASON);
                }
                return t;
            }
            A::Desc => {
                if self.x.info.has(prop::DESCRIPTION) {
                    self.warn("extra @desc tag");
                } else {
                    let t = self.text_block(Annotation);
                    self.put_text(prop::DESCRIPTION);
                    return t;
                }
            }
            A::TsType => {
                let t = self.text_block(Annotation);
                let i = self.info();
                let n = if i.has(prop::TS_TYPES) { i.values.0[prop::TS_TYPES] } else { 0 };
                i.force(prop::TS_TYPES, n + 1); // Only how many there are.
                return t;
            }
            A::FileOverview => {
                let t = self.eat_unless_annotation();
                self.info().bits |= bit::FILEOVERVIEW;
                self.info().populated = true;
                return t;
            }
            A::License => {
                let t = self.multiline_block(Annotation, Space::Preserve, true);
                if !self.x.buffer.is_empty() {
                    self.x.license = Some(self.ast.names.add(&self.x.buffer));
                }
                return t;
            }
            A::Enhance => {
                let t = self.single_line();
                self.info().bits |= bit::ENHANCED_NAMESPACE;
                self.put_text(prop::ENHANCED_NAMESPACE);
                return t;
            }
            A::Mods => return self.mods(),
            A::Enum => return self.enumeration(),
            A::Extends | A::Implements => return self.supertype(a == A::Extends),
            A::Lends => return self.lends(),
            A::Meaning => {
                let t = self.text_block(Annotation);
                if !self.put_text(prop::MEANING) {
                    self.warn("extra @meaning tag");
                }
                return t;
            }
            A::AlternateMessageId => {
                let t = self.single_line();
                if !self.put_text(prop::ALTERNATE_MESSAGE_ID) {
                    self.warn("extra @alternateMessageId tag");
                }
                return t;
            }
            A::ClosurePrimitive => return self.closure_primitive(),
            A::ClosureUnaware => return self.closure_unaware(),
            A::Throws => {
                let mut t = Annotation;
                if !self.look_ahead_for(b'@') {
                    t = self.text_block(Annotation);
                }
                if self.x.info.is(bit::NOSIDEEFFECTS) {
                    let m = "@nosideeffects functions cannot have @throws (throwing is a side effect)";
                    self.report(Form::Plain, m, None, at);
                } else {
                    let i = self.info();
                    i.populated = true;
                    if !i.any_singleton_type() {
                        i.force(prop::THROWS_ANNOTATIONS, 1); // A list of one empty string.
                    }
                }
                return t;
            }
            A::Param => return self.param(),
            A::NoSideEffects => {
                let i = self.info();
                if !i.modifies.is_empty() {
                    self.warn(
                        "@nosideeffects functions cannot have @modifies (modifying arguments/this is a side effect)",
                    );
                } else if i.has(prop::THROWS_ANNOTATIONS) {
                    self.warn("@nosideeffects functions cannot have @throws (throwing is a side effect)");
                } else if i.any_side_effect() || !i.on(bit::NOSIDEEFFECTS) {
                    self.warn("conflicting @nosideeffects tag");
                }
            }
            A::Modifies => return self.modifies(),
            A::Suppress => return self.suppress(),
            A::Template => return self.template(),
            A::IdGenerator => return self.id_generator(),
        }
        self.eat_unless_annotation()
    }

    fn put_text(&mut self, p: usize) -> bool {
        let s = self.ast.names.add(&self.x.buffer);
        self.info().put(p, s.0)
    }

    fn typed(&mut self, k: Typed) -> Tok {
        let at = self.s.start;
        let mut t = Annotation;
        let mut n = Node::NULL;
        let has_type = self.look_ahead_for(b'{');
        let alternate = matches!(k, Typed::Const | Typed::Final | Typed::Export);
        let can_skip = alternate || k == Typed::Return;
        if k == Typed::Return && !has_type {
            self.warn("Missing type declaration.");
        }
        if has_type || !can_skip {
            self.skip_eols();
            t = self.next();
            n = self.type_annotation(t);
            if k == Typed::This {
                n = self.wrap(T::BANG, n);
            }
        }
        if n.is_null() && !can_skip {
            return self.eat_unless_annotation();
        }
        if (!n.is_null() && alternate || k == Typed::Type) && !self.info().type_(n) {
            self.report(Form::Type, INCOMPATIBLE, None, at);
        }
        let annotation_next = self.look_ahead_for(b'@');
        match k {
            Typed::Const => {
                if !self.info().on(bit::CONST) {
                    self.warn("conflicting @const tag");
                }
            }
            Typed::Final => {
                if !self.info().on(bit::FINAL) {
                    self.warn_type("extra @final tag.");
                }
            }
            Typed::Define => {
                let i = self.info();
                if i.is(bit::CONST | bit::DEFINE) || !i.type_(n) || !i.on(bit::DEFINE) {
                    self.report(Form::Plain, "conflicting @define tag", None, at);
                }
                if !annotation_next {
                    return self.eat_line(t);
                }
            }
            Typed::Export => {
                if !self.info().on(bit::EXPORT) {
                    self.report(Form::Plain, "extra @export tag", None, at);
                }
                if !annotation_next {
                    return self.eat_line(t);
                }
            }
            Typed::Return => {
                if n.is_null() {
                    n = self.node(T::QMARK);
                }
                if !self.info().type_of(prop::RETURN_TYPE, n) {
                    self.report(Form::Type, INCOMPATIBLE, None, at);
                }
            }
            Typed::This => {
                if !self.info().type_of(prop::THIS_TYPE, n) {
                    self.report(Form::Type, INCOMPATIBLE, None, at);
                }
            }
            Typed::Typedef => {
                let i = self.info();
                let ok = !i.any_type_related()
                    && !i.has(prop::TEMPLATE_TYPE_NAMES)
                    && i.put(prop::TYPEDEF_TYPE, n.0);
                if !ok {
                    self.report(Form::Type, INCOMPATIBLE, None, at);
                }
            }
            Typed::Type => {}
        }
        self.eat_unless_annotation()
    }

    fn visibility(&mut self, v: u32) -> Tok {
        let at = self.s.start;
        let mut t = Annotation;
        if self.look_ahead_for(b'{') {
            self.skip_eols();
            t = self.next();
            let n = self.type_annotation(t);
            if !n.is_null() && !self.info().type_(n) {
                self.report(Form::Type, INCOMPATIBLE, None, at);
            }
        }
        let annotation_next = self.look_ahead_for(b'@');
        if self.x.info.has(prop::VISIBILITY) {
            self.report(Form::Plain, "extra visibility tag", None, at);
        } else {
            self.info().force(prop::VISIBILITY, v);
        }
        if !annotation_next {
            return self.eat_line(t);
        }
        self.eat_unless_annotation()
    }

    fn enumeration(&mut self) -> Tok {
        let t = self.next();
        let at = self.s.start;
        let mut n = Node::NULL;
        if t != Eol && t != Eoc {
            n = self.type_annotation(t);
            if !n.is_null()
                && self.ast.token(n) == T::STRINGLIT
                && !matches!(self.ast.names.get(self.ast.string(n)), b"number" | b"string" | b"boolean" | b"symbol")
            {
                n = self.wrap(T::BANG, n);
            }
        } else {
            self.unread = Some(t);
        }
        if n.is_null() {
            n = self.string_node(T::STRINGLIT, b"number");
        }
        if self.x.info.any_type_related() {
            self.report(Form::Type, INCOMPATIBLE, None, at);
        } else {
            self.info().force(prop::ENUM_PARAMETER_TYPE, n.0);
        }
        self.eat_unless_annotation()
    }

    /// `@extends` and `@implements`
    fn supertype(&mut self, extends: bool) -> Tok {
        self.skip_eols();
        let mut t = self.next();
        let at = self.s.start;
        let curly = t == LeftCurly;
        if curly {
            t = self.next();
        }
        if t == Word {
            let n = self.type_name(t);
            let at = self.s.start;
            let n = self.wrap(T::BANG, n);
            if extends {
                self.x.extended.push((n, at));
            } else if !self.interface(prop::IMPLEMENTED_INTERFACES, n) {
                self.report(Form::Type, "duplicate @implements tag.", None, at);
            }
            t = self.next();
            if curly {
                if t != RightCurly {
                    self.warn_type(MISSING_RC);
                } else {
                    t = self.next();
                }
            } else if !matches!(t, Eol | Eof | Eoc) {
                self.warn_type("expected end of line or comment.");
            }
        } else if t == Bang || t == QMark {
            let m = "@implements/@extends requires a bare interface/record name without ! or ?.";
            self.report(Form::Type, m, None, at);
        } else {
            self.report(Form::Type, "expecting a type name.", None, at);
        }
        self.eat_unless_annotation_from(t)
    }

    fn lends(&mut self) -> Tok {
        self.skip_eols();
        let curly = self.matches(LeftCurly);
        if curly {
            self.next();
        }
        if self.matches(Word) {
            let t = self.next();
            let n = self.name_expression(t);
            if self.x.info.any_type_related() || !self.info().put(prop::LENDS_NAME, n.0) {
                self.warn_type("@lends tag incompatible with other annotations.");
            }
        } else {
            self.warn_type("missing object name in @lends tag.");
        }
        if curly && !self.matches(RightCurly) {
            self.warn_type(MISSING_RC);
        }
        self.eat_unless_annotation()
    }

    fn param(&mut self) -> Tok {
        self.skip_eols();
        let mut t = self.next();
        let mut at = self.s.start;
        let mut n = Node::NULL;
        let has_type = t == LeftCurly;
        if has_type {
            n = self.param_type_annotation();
            if n.is_null() {
                return self.eat_unless_annotation();
            }
            self.skip_eols();
            t = self.next();
            at = self.s.start;
        }
        let mut name = None;
        let bracketed = t == LeftSquare;
        if bracketed {
            t = self.next();
        }
        if t != Word {
            self.report(Form::Type, "expecting a variable name in a @param tag.", None, at);
        } else {
            if !has_type {
                self.warn("Missing type declaration.");
            }
            let v = self.name();
            if bracketed {
                t = self.next();
                if t == Equals {
                    t = self.next();
                    if t == Word {
                        t = self.next();
                    }
                }
                if t != RightSquare {
                    self.warn_type("missing closing ]");
                } else if !n.is_null() && !matches!(self.ast.token(n), T::EQUALS | T::ITER_REST) {
                    // JSTypeExpression.makeOptionalArg: without a position.
                    n = self.wrap(T::EQUALS, n);
                    self.ast.set_place(n, [NOWHERE, 0]);
                }
            }
            if !is_java_identifier(self.ast.names.get(v)) {
                self.report(Form::Plain, "invalid param name \"{0}\"", Some(v), at);
            } else {
                name = Some(v);
                if self.x.info.any_singleton_type() || !self.info().entry(prop::PARAMETERS, v, n) {
                    let m = if self.x.info.has_parameter(v) { "duplicate variable name \"{0}\"" } else { INCOMPATIBLE };
                    self.report(Form::Type, m, Some(v), at);
                }
            }
        }
        if name.is_none() {
            return self.eat_unless_annotation_from(t);
        }
        if t != Eoc && t != Eof { self.eat_unless_annotation() } else { t }
    }

    fn suppress(&mut self) -> Tok {
        const BAD: &str = "malformed @suppress tag";
        let mut t = self.next();
        if t != LeftCurly {
            self.warn(BAD);
            return t;
        }
        self.x.set.clear();
        loop {
            self.skip_eols();
            if !self.matches(Word) {
                self.warn(BAD);
                return t;
            }
            let n = self.name();
            if !CONFIG.suppressions.contains(self.ast.names.get(n)) {
                self.warn_name("unknown @suppress parameter: {0}", n);
            }
            if !self.x.set.contains(&n.0) {
                self.x.set.push(n.0);
            }
            self.next();
            self.skip_eols();
            if self.matches(Pipe) || self.matches(Comma) {
                t = self.next();
            } else {
                break;
            }
        }
        t = self.next();
        if t != RightCurly {
            self.warn(BAD);
            return t;
        }
        t = self.eat_unless_annotation();
        let Scratch { info, set, .. } = &mut *self.x;
        info.suppress(set);
        t
    }

    fn modifies(&mut self) -> Tok {
        const BAD: &str = "malformed @modifies tag";
        let mut t = self.next();
        if t != LeftCurly {
            return t;
        }
        self.x.set.clear();
        loop {
            if !self.matches(Word) {
                self.warn(BAD);
                return t;
            }
            let n = self.name();
            if !matches!(self.ast.names.get(n), b"this" | b"arguments") && !self.x.info.has_parameter(n) {
                self.warn_name("unknown @modifies parameter: {0}", n);
            }
            if !self.x.set.contains(&n.0) {
                self.x.set.push(n.0);
            }
            t = self.next();
            if !self.matches(Pipe) {
                break;
            }
            t = self.next();
        }
        if !self.matches(RightCurly) {
            self.warn(BAD);
            return t;
        }
        t = self.next();
        if self.x.info.is(bit::NOSIDEEFFECTS) {
            self.warn("@nosideeffects functions cannot have @modifies (modifying arguments/this is a side effect)");
        } else if self.x.info.any_side_effect() {
            self.warn("conflicting @modifies tag");
        } else {
            let Scratch { info, set, .. } = &mut *self.x;
            info.modifies.extend(&set[..]);
            info.keys |= 1 << prop::MODIFIES;
            info.populated = true;
        }
        t
    }

    fn mods(&mut self) -> Tok {
        const BAD: &str = "malformed @mods tag";
        let mut t = Annotation;
        if self.x.info.has(prop::MODS) {
            self.warn("extra @mods tag");
        } else {
            t = self.next();
            if t != LeftCurly || !self.matches(Word) {
                self.warn(BAD);
            } else {
                let n = self.name();
                t = self.next();
                if !self.matches(RightCurly) {
                    self.warn(BAD);
                } else {
                    t = self.next();
                    self.info().put(prop::MODS, n.0);
                }
            }
        }
        if t != Eoc && t != Eof { self.eat_unless_annotation() } else { t }
    }

    fn closure_primitive(&mut self) -> Tok {
        self.skip_eols();
        let t = self.next();
        if t != LeftCurly {
            self.warn("missing opening {");
            return t;
        }
        if !self.matches(Word) {
            self.warn("missing id in @closurePrimitive tag.");
            return t;
        }
        let n = self.name();
        if !CONFIG.primitives.contains(&self.ast.names.get(n)) {
            self.warn_name("invalid id in @closurePrimitive tag.", n);
        } else if !self.info().put(prop::CLOSURE_PRIMITIVE_ID, n.0) {
            self.warn("conflicting @closurePrimitive tag");
        }
        self.next();
        if !self.matches(RightCurly) {
            self.warn(MISSING_RC);
        } else {
            self.next();
        }
        self.eat_unless_annotation()
    }

    fn closure_unaware(&mut self) -> Tok {
        const EXTRA: &str = "extra @closureUnaware tag";
        self.warn("@closureUnaware annotation is not allowed in this compilation");
        if !self.matches(LeftCurly) {
            if !self.info().put(prop::CLOSURE_UNAWARE_CONFIG_VALUE, 0) {
                self.warn(EXTRA);
            }
            return self.eat_unless_annotation();
        }
        let t = self.next();
        if self.matches(Word) {
            let n = self.name();
            let mode = match self.ast.names.get(n) {
                b"WHITESPACE" => 1,
                b"SIMPLE" => 2,
                _ => {
                    self.warn_name("invalid value for @closureUnaware: {0}", n);
                    2
                }
            };
            if !self.info().put(prop::CLOSURE_UNAWARE_CONFIG_VALUE, mode) {
                self.warn(EXTRA);
            }
        }
        self.eat_unless_annotation_from(t)
    }

    fn id_generator(&mut self) -> Tok {
        const BAD: &str = "malformed @idGenerator tag";
        let mut t = self.next();
        let mut kind = Some(2); // IdGenerator.UNIQUE
        if t == LeftCurly {
            if !self.matches(Word) {
                self.warn(BAD);
                return t;
            }
            let n = self.name();
            kind = match self.ast.names.get(n) {
                b"xid" => Some(0),
                b"consistent" => Some(1),
                b"unique" => Some(2),
                b"stable" => Some(3),
                b"mapped" => Some(4),
                _ => {
                    if !self.x.info.has_parameter(n) {
                        self.warn_name("unknown @idGenerator parameter: {0}", n);
                    }
                    None
                }
            };
            t = self.next();
            if !self.matches(RightCurly) {
                self.warn(BAD);
            } else {
                t = self.next();
            }
        }
        if let Some(k) = kind
            && !self.info().put(prop::ID_GENERATOR, k)
        {
            self.warn("extra @idGenerator tag");
        }
        t
    }

    fn template(&mut self) -> Tok {
        let at = self.s.start;
        let mut bound = Node::NULL;
        if self.matches(LeftCurly) {
            let m = "Bounded generic semantics are currently still in development";
            self.report(Form::Plain, m, None, at);
            let t = self.next();
            bound = self.type_annotation(t);
        }
        self.x.set.clear();
        if !self.matches(Colon) {
            loop {
                let t = self.next();
                let n = self.name_expression(t);
                if !n.is_null() {
                    let s = self.ast.string(n);
                    if is_template_name(self.ast.names.get(s)) {
                        self.x.set.push(s.0);
                    }
                }
                if !self.matches(Comma) {
                    break;
                }
                self.next();
            }
        }
        let mut transformation = Node::NULL;
        let t;
        if self.matches(Colon) {
            let c = self.next();
            t = self.multiline_block(c, Space::Trim, false);
            transformation = self.transformation(at);
        } else {
            t = self.eat_unless_annotation();
        }
        let names = std::mem::take(&mut self.x.set);
        self.declare_templates(&names, bound, transformation, at);
        self.x.set = names;
        t
    }

    fn declare_templates(&mut self, names: &[u32], bound: Node, transformation: Node, at: usize) {
        let warn = |p: &mut Self, m| p.report(Form::Type, m, None, at);
        if names.is_empty() {
            return warn(self, "@template tag missing type name.");
        }
        if names.len() > 1 && !(bound.is_null() && transformation.is_null()) {
            warn(self, "Multiple template names cannot be declared with bounds or TTL.");
        }
        if !bound.is_null() && !transformation.is_null() {
            return warn(self, "Template types cannot combine bounds and TTL.");
        }
        let one = !bound.is_null() || !transformation.is_null();
        for &n in &names[..if one { 1 } else { names.len() }] {
            let ok = if transformation.is_null() {
                self.info().template(Str(n), bound)
            } else {
                self.info().transformation(Str(n), transformation)
            };
            if !ok {
                warn(self, "Type name(s) for @template annotation declared twice.");
            }
        }
    }

    /// `:= expression =:`, whose text is in the buffer.
    fn transformation(&mut self, at: usize) -> Node {
        let buffer = std::mem::take(&mut self.x.buffer);
        let mut n = Node::NULL;
        if let Some(text) = buffer.strip_prefix(b"=") {
            let end = text.windows(2).position(|w| w == b"=:");
            if end.is_none() {
                self.report(Form::Type, "Expected end delimiter for a type transformation.", None, at);
            }
            let text = trim(&text[..end.unwrap_or(text.len())]);
            if text.is_empty() {
                self.report(Form::Type, "Missing type transformation expression.", None, at);
            } else {
                n = Transformation { ast: self.ast, at: self.base + at as u32 }.parse(text);
            }
        }
        self.x.buffer = buffer;
        n
    }

    // --- texts

    /// extractSingleLineBlock
    fn single_line(&mut self) -> Tok {
        let line = self.line();
        self.x.buffer.clear();
        self.x.buffer.extend_from_slice(trim(&line));
        self.next()
    }
    fn text_block(&mut self, t: Tok) -> Tok {
        self.multiline_block(t, Space::SingleLine, false)
    }
    /// extractMultilineTextualBlock
    fn multiline_block(&mut self, t: Tok, space: Space, annotations: bool) -> Tok {
        if matches!(t, Eoc | Eol | Eof) {
            self.x.buffer.clear();
            return t;
        }
        self.multiline(t, space, true, annotations)
    }
    /// extractMultilineComment: the text is in the buffer.
    fn multiline(&mut self, mut t: Tok, space: Space, first_line: bool, annotations: bool) -> Tok {
        let mut out = std::mem::take(&mut self.x.buffer);
        out.clear();
        if first_line {
            let line = self.line();
            out.extend_from_slice(if space == Space::Preserve { &line } else { trim(&line) });
            self.searching_annotation = true;
            t = self.next();
        }
        let mut ignore_star = false;
        let mut line_start = None;
        loop {
            match t {
                Star => {
                    if ignore_star {
                        line_start = Some(self.s.start + 1);
                        ignore_star = false;
                    } else {
                        self.pad(&mut out, line_start.take(), space);
                        out.push(b'*');
                    }
                    t = self.next();
                    while t == Star {
                        if line_start.is_some() {
                            self.pad(&mut out, line_start.take(), space);
                        }
                        out.push(b'*');
                        t = self.next();
                    }
                }
                Eol => {
                    if space != Space::SingleLine {
                        out.push(b'\n');
                    }
                    ignore_star = true;
                    line_start = Some(self.s.p);
                    t = self.next();
                }
                _ => {
                    ignore_star = false;
                    self.searching_annotation = true;
                    if t != Eoc {
                        self.pad(&mut out, line_start.take(), space);
                    }
                    if t == Eoc || t == Eof || t == Annotation && !annotations {
                        if space != Space::Preserve {
                            let kept = trim(&out);
                            let from = kept.as_ptr() as usize - out.as_ptr() as usize;
                            let len = kept.len();
                            out.truncate(from + len);
                            out.drain(..from);
                        }
                        self.x.buffer = out;
                        return t;
                    }
                    out.extend_from_slice(match t {
                        Annotation => b"@",
                        Bang => b"!",
                        Comma => b",",
                        Colon => b":",
                        RightAngle => b">",
                        LeftSquare => b"[",
                        LeftCurly => b"{",
                        LeftParen => b"(",
                        LeftAngle => b"<",
                        QMark => b"?",
                        Pipe => b"|",
                        RightSquare => b"]",
                        RightCurly => b"}",
                        RightParen => b")",
                        IterRest => b"...",
                        Equals => b"=",
                        _ => b"",
                    });
                    if t == Annotation || t == Word {
                        out.extend_from_slice(&self.string());
                    }
                    let line = self.line();
                    out.extend_from_slice(if space == Space::Preserve { &line } else { trim_end(&line) });
                    t = self.next();
                }
            }
        }
    }
    fn pad(&self, out: &mut Vec<u8>, line_start: Option<usize>, space: Space) {
        match line_start {
            Some(from) if space == Space::Preserve => {
                let to = self.s.start.max(from);
                let n: usize = self.s.text[from..to].iter().map(|&b| units_of(b)).sum();
                out.resize(out.len() + n, b' ');
            }
            _ if out.last().is_some_and(|&b| b != b'\n' || space == Space::Preserve) => out.push(b' '),
            _ => {}
        }
    }

    // --- types

    /// parseTypeExpressionAnnotation
    fn type_annotation(&mut self, t: Tok) -> Node {
        if t != LeftCurly {
            self.warn_type("Type annotations should have curly braces.");
            return self.type_expression(t);
        }
        self.skip_eols();
        let t = self.next();
        let n = self.top_type(t);
        if !n.is_null() {
            self.skip_eols();
            if !self.matches(RightCurly) {
                let import = self.ast.token(n) == T::STRINGLIT
                    && self.ast.names.get(self.ast.string(n)) == b"import";
                self.warn_type(if import { "Import in typedef is not supported." } else { MISSING_RC });
            } else {
                self.next();
            }
        }
        n
    }
    /// parseParamTypeExpression
    fn param_type(&mut self, mut t: Tok) -> Node {
        let rest = t == IterRest;
        if rest {
            t = self.next();
            if t == RightCurly {
                self.unread = Some(t);
                let n = self.node(T::EMPTY);
                return self.wrap(T::ITER_REST, n);
            }
        }
        let n = self.top_type(t);
        if n.is_null() {
            return n;
        }
        self.skip_eols();
        if rest {
            return self.wrap(T::ITER_REST, n);
        }
        if self.matches(Equals) {
            self.next();
            self.skip_eols();
            return self.wrap(T::EQUALS, n);
        }
        n
    }
    /// parseParamTypeExpressionAnnotation, after the brace
    fn param_type_annotation(&mut self) -> Node {
        self.skip_eols();
        let t = self.next();
        let n = self.param_type(t);
        if !n.is_null() {
            if !self.matches(RightCurly) {
                self.warn_type(MISSING_RC);
            } else {
                self.next();
            }
        }
        n
    }
    /// parseTopLevelTypeExpression
    fn top_type(&mut self, t: Tok) -> Node {
        let n = self.type_expression(t);
        if !n.is_null() && self.matches(Pipe) {
            self.next();
            self.skip_eols();
            let t = self.next();
            return self.union(t, n);
        }
        n
    }
    /// parseTypeExpressionList
    fn type_list(&mut self, of: Node, t: Tok) -> Node {
        let first = self.top_type(t);
        if first.is_null() {
            return first;
        }
        let list = self.node(T::BLOCK);
        self.ast.add_back(list, first);
        let mut one = true;
        while self.matches(Comma) {
            one = false;
            self.next();
            self.skip_eols();
            let t = self.next();
            let n = self.top_type(t);
            if n.is_null() {
                return n;
            }
            self.ast.add_back(list, n);
        }
        if one && self.ast.names.get(self.ast.string(of)) == b"Object" {
            let any = self.node(T::QMARK);
            self.ast.detach(first);
            self.ast.add_back(list, any);
            self.ast.add_back(list, first);
        }
        list
    }
    /// parseTypeExpression
    fn type_expression(&mut self, t: Tok) -> Node {
        let at = self.s.start;
        match t {
            QMark => {
                let t = self.next();
                if matches!(
                    t,
                    Comma | Equals | RightSquare | RightCurly | RightParen | Pipe | RightAngle | Eoc | Eol | Eof
                ) {
                    self.unread = Some(t);
                    return self.node(T::QMARK);
                }
                let n = self.basic_type(t);
                self.wrap_at(T::QMARK, n, at)
            }
            Bang => {
                let t = self.next();
                let n = self.basic_type(t);
                self.wrap_at(T::BANG, n, at)
            }
            _ => {
                let n = self.basic_type(t);
                let at = self.s.start;
                if !n.is_null() {
                    for (t, w) in [(QMark, T::QMARK), (Bang, T::BANG)] {
                        if self.matches(t) {
                            self.next();
                            return self.wrap_at(w, n, at);
                        }
                    }
                }
                n
            }
        }
    }
    /// parseBasicTypeExpression
    fn basic_type(&mut self, t: Tok) -> Node {
        match t {
            Star => self.node(T::STAR),
            LeftCurly => {
                self.skip_eols();
                let t = self.next();
                self.record(t)
            }
            LeftParen => {
                self.skip_eols();
                let t = self.next();
                self.union(t, Node::NULL)
            }
            Word => match &*self.string() {
                b"function" => {
                    self.skip_eols();
                    let t = self.next();
                    self.function(t)
                }
                s @ (b"null" | b"undefined") => self.string_node(T::STRINGLIT, s),
                b"typeof" => {
                    self.skip_eols();
                    let t = self.next();
                    self.type_of(t)
                }
                _ => self.type_name(t),
            },
            _ => {
                self.unread = Some(t);
                self.bad_type()
            }
        }
    }
    /// parseNameExpression: a name that ends with a dot goes on in the next line.
    fn name_expression(&mut self, t: Tok) -> Node {
        if t != Word {
            self.warn("name not recognized due to syntax error.");
            return Node::NULL;
        }
        let (from, mut end) = (self.s.start, self.s.string.1);
        let mut name = self.string();
        while self.matches(Eol) && name.ends_with(b".") {
            self.skip_eols();
            if self.matches(Word) {
                self.next();
                end = self.s.string.1;
                let more = self.string();
                name.to_mut().extend_from_slice(&more);
            }
        }
        let v = self.ast.names.add(&name);
        let n = self.ast.make_string(T::STRINGLIT, v);
        self.ast.set_place(n, [self.base + from as u32, (end - from) as u32]);
        n
    }
    /// parseTypeName
    fn type_name(&mut self, t: Tok) -> Node {
        let n = self.name_expression(t);
        if self.matches(LeftAngle) && !n.is_null() {
            self.next();
            self.skip_eols();
            let t = self.next();
            let list = self.type_list(n, t);
            if !list.is_null() {
                self.ast.add_back(n, list);
                self.skip_eols();
                if !self.matches(RightAngle) {
                    return self.bad("missing closing >");
                }
                self.next();
            }
        }
        n
    }
    /// parseTypeofType
    fn type_of(&mut self, t: Tok) -> Node {
        if t == LeftCurly {
            return self.bad("braces are not required here");
        }
        let n = self.node(T::TYPEOF);
        let name = self.name_expression(t);
        if name.is_null() {
            return name;
        }
        self.skip_eols();
        self.ast.add_back(n, name);
        n
    }
    /// parseFunctionType
    fn function(&mut self, mut t: Tok) -> Node {
        if t != LeftParen {
            self.unread = Some(t);
            return self.bad("missing opening (");
        }
        let f = self.node(T::FUNCTION);
        self.skip_eols();
        if !self.matches(RightParen) {
            t = self.next();
            let mut has_params = true;
            let context = match &*self.string() {
                b"this" if t == Word => Some(T::THIS),
                b"new" if t == Word => Some(T::NEW),
                _ => None,
            };
            if let Some(c) = context {
                if !self.matches(Colon) {
                    return self.bad("expecting colon after this");
                }
                self.next();
                self.skip_eols();
                let t2 = self.next();
                let n = if t2 == QMark { self.node(T::QMARK) } else { self.basic_type(t2) };
                let n = self.wrap(c, n);
                if n.is_null() {
                    return n;
                }
                self.ast.add_back(f, n);
                if self.matches(Comma) {
                    self.next();
                    self.skip_eols();
                    t = self.next();
                } else {
                    has_params = false;
                }
            }
            if has_params {
                let p = self.parameters(t);
                if p.is_null() {
                    return p;
                }
                self.ast.add_back(f, p);
            }
        }
        self.skip_eols();
        if !self.matches(RightParen) {
            return self.bad("missing closing )");
        }
        self.skip_eols();
        self.next();
        let r = self.result_type();
        if r.is_null() {
            return r;
        }
        self.ast.add_back(f, r);
        f
    }
    /// parseParametersType
    fn parameters(&mut self, mut t: Tok) -> Node {
        let list = self.node(T::PARAM_LIST);
        let mut rest = false;
        if t != RightParen {
            loop {
                let n;
                if t == IterRest {
                    self.skip_eols();
                    if self.matches(RightParen) {
                        n = self.node(T::ITER_REST);
                    } else {
                        self.skip_eols();
                        let t = self.next();
                        let x = self.type_expression(t);
                        n = self.wrap(T::ITER_REST, x);
                        self.skip_eols();
                    }
                    rest = true;
                } else {
                    let x = self.type_expression(t);
                    if self.matches(Equals) {
                        self.skip_eols();
                        self.next();
                        n = self.wrap(T::EQUALS, x);
                    } else {
                        n = x;
                    }
                }
                if n.is_null() {
                    return n;
                }
                self.ast.add_back(list, n);
                if rest || !self.matches(Comma) {
                    break;
                }
                self.next();
                self.skip_eols();
                t = self.next();
            }
        }
        if rest && self.matches(Comma) {
            return self.bad("variable length argument must be last.");
        }
        list
    }
    /// parseResultType
    fn result_type(&mut self) -> Node {
        self.skip_eols();
        if !self.matches(Colon) {
            return self.node(T::EMPTY);
        }
        self.next();
        self.skip_eols();
        if self.matches(Word) && *self.string() == *b"void" {
            self.next();
            return self.node(T::VOID);
        }
        let t = self.next();
        self.type_expression(t)
    }
    /// parseUnionTypeWithAlternate
    fn union(&mut self, mut t: Tok, first: Node) -> Node {
        let u = self.node(T::PIPE);
        if !first.is_null() {
            self.ast.add_back(u, first);
        }
        loop {
            let n = self.type_expression(t);
            if n.is_null() {
                return n;
            }
            self.ast.add_back(u, n);
            if !self.matches(Pipe) {
                break;
            }
            self.skip_eols();
            self.next();
            self.skip_eols();
            t = self.next();
        }
        if first.is_null() {
            self.skip_eols();
            if !self.matches(RightParen) {
                return self.bad("missing closing )");
            }
            self.next();
        }
        let one = self.ast.first(u);
        if self.ast.next(one).is_null() {
            self.ast.detach(one);
            return one;
        }
        u
    }
    /// parseRecordType
    fn record(&mut self, mut t: Tok) -> Node {
        let r = self.node(T::LC);
        let list = self.node(T::LB);
        loop {
            if t != Word {
                return self.bad_type();
            }
            let s = self.string();
            let key = self.string_node(T::STRING_KEY, &s);
            let name = self.ast.string(key);
            let mut field = key;
            self.skip_eols();
            if self.matches(Colon) {
                self.next();
                self.skip_eols();
                let t = self.next();
                let n = self.type_expression(t);
                if n.is_null() {
                    return self.bad_type();
                }
                field = self.node(T::COLON);
                self.ast.add_back(field, key);
                self.ast.add_back(field, n);
            }
            let mut c = self.ast.first(list);
            while !c.is_null() {
                let k = if self.ast.token(c) == T::STRING_KEY { c } else { self.ast.first(c) };
                if self.ast.string(k) == name {
                    break;
                }
                c = self.ast.next(c);
            }
            if c.is_null() {
                self.ast.add_back(list, field);
            } else {
                self.report(Form::Type, "Duplicate record field {0}.", Some(name), self.s.start);
            }
            self.skip_eols();
            if !self.matches(Comma) {
                break;
            }
            self.next();
            self.skip_eols();
            if self.matches(RightCurly) {
                break;
            }
            t = self.next();
        }
        self.skip_eols();
        if !self.matches(RightCurly) {
            return self.bad(MISSING_RC);
        }
        self.next();
        self.ast.add_back(r, list);
        r
    }
}

/// The UTF-16 units a character has, counted at the first of its bytes.
pub(crate) fn units_of(b: u8) -> usize {
    (b & 0xC0 != 0x80) as usize + (b >= 0xF0) as usize
}

/// JsDocInfoParser.parseTypeString
fn type_string(ast: &mut Ast, text: &[u8]) -> Node {
    let mut x = Scratch::default();
    let mut p = Parser::new(ast, &mut x, text, 0, text.len() as u32, 0);
    p.quiet = true;
    let t = p.next();
    p.top_type(t)
}

// --- TypeTransformationParser

struct Transformation<'a> {
    ast: &'a mut Ast,
    at: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Type,
    Operation,
    StringPredicate,
    TypePredicate,
    VariablePredicate,
}

fn keyword(name: &[u8]) -> Option<(&'static str, usize, usize, Kind)> {
    use Kind::*;
    const ALL: [(&str, usize, usize, Kind); 24] = [
        ("all", 0, 0, Type),
        ("cond", 3, 3, Operation),
        ("eq", 2, 2, TypePredicate),
        ("isCtor", 1, 1, TypePredicate),
        ("isDefined", 1, 1, VariablePredicate),
        ("isRecord", 1, 1, TypePredicate),
        ("isTemplatized", 1, 1, TypePredicate),
        ("isUnknown", 1, 1, TypePredicate),
        ("instanceOf", 1, 1, Operation),
        ("mapunion", 2, 2, Operation),
        ("maprecord", 2, 2, Operation),
        ("none", 0, 0, Type),
        ("printType", 2, 2, Operation),
        ("propType", 2, 2, Operation),
        ("rawTypeOf", 1, 1, Type),
        ("sub", 2, 2, TypePredicate),
        ("streq", 2, 2, StringPredicate),
        ("record", 1, usize::MAX, Type),
        ("templateTypeOf", 2, 2, Type),
        ("type", 2, usize::MAX, Type),
        ("typeExpr", 1, 1, Type),
        ("typeOfVar", 1, 1, Operation),
        ("union", 2, usize::MAX, Type),
        ("unknown", 0, 0, Type),
    ];
    ALL.into_iter().find(|k| k.0.as_bytes() == name)
}

const INVALID: &str = "Invalid {0}";
const INVALID_EXPRESSION: &str = "Invalid {0} expression";
const INSIDE: &str = "Invalid expression inside {0}";
const MISSING: &str = "Missing parameter in {0}";
const EXTRA: &str = "Found extra parameter in {0}";

impl Transformation<'_> {
    fn parse(&mut self, text: &[u8]) -> Node {
        let script = type_transformation(self.ast, text);
        let statement = script.map_or(Node::NULL, |s| self.ast.first(s));
        if statement.is_null() || self.ast.token(statement) != T::EXPR_RESULT {
            self.fail(INVALID_EXPRESSION, "type transformation");
            return Node::NULL;
        }
        let x = self.ast.first(statement);
        if !self.expression(x) {
            return Node::NULL;
        }
        self.ast.detach(x);
        self.place(x);
        x
    }
    /// fixTTLNodeLineNoCharNoAndLength
    fn place(&mut self, n: Node) {
        self.ast.set_place(n, [self.at, "@template".len() as u32]);
        let mut c = self.ast.first(n);
        while !c.is_null() {
            self.place(c);
            c = self.ast.next(c);
        }
    }
    fn fail(&mut self, message: &'static str, what: &str) -> bool {
        let argument = Some(self.ast.names.add(what.as_bytes()));
        let (at, form) = (self.at, Form::Transformation);
        self.ast.docs.problems.push(Problem { at, message, argument, form });
        false
    }
    fn fail2(&mut self, message: &'static str, what: &str, inside: &str) -> bool {
        self.fail(message, what);
        self.fail(INSIDE, inside)
    }
    fn argument(&self, call: Node, i: usize) -> Node {
        (0..=i).fold(self.ast.first(call), |n, _| self.ast.next(n))
    }
    fn count(&self, mut n: Node) -> usize {
        let mut k = 0;
        n = self.ast.first(n);
        while !n.is_null() {
            k += 1;
            n = self.ast.next(n);
        }
        k
    }
    fn is(&self, n: Node, t: T) -> bool {
        self.ast.token(n) == t
    }
    fn keyword_of(&self, call: Node) -> Option<(&'static str, usize, usize, Kind)> {
        let f = self.ast.first(call);
        if self.ast.has_string(f) { keyword(self.ast.names.get(self.ast.string(f))) } else { None }
    }

    /// validTypeTransformationExpression
    fn expression(&mut self, x: Node) -> bool {
        const WHAT: &str = "type transformation";
        match self.ast.token(x) {
            T::NAME | T::STRINGLIT => true,
            T::CALL => match self.keyword_of(x) {
                Some(k) if matches!(k.3, Kind::Type | Kind::Operation) => {
                    let n = self.count(x) - 1;
                    if n < k.1 {
                        return self.fail(MISSING, k.0);
                    }
                    if n > k.2 {
                        return self.fail(EXTRA, k.0);
                    }
                    self.operation(x, k.0, n)
                }
                _ => self.fail(INVALID_EXPRESSION, WHAT),
            },
            _ => self.fail(INVALID_EXPRESSION, WHAT),
        }
    }
    fn operation(&mut self, x: Node, name: &'static str, n: usize) -> bool {
        let a = self.argument(x, 0);
        let b = if n > 1 { self.argument(x, 1) } else { Node::NULL };
        match name {
            "none" | "all" | "unknown" => true,
            "type" => {
                const IN: &str = "template type operation";
                if !self.is(a, T::NAME) && !self.is(a, T::STRINGLIT) {
                    return self.fail2(INVALID, "type name or type variable", IN);
                }
                (1..n).all(|i| self.expression(self.argument(x, i))) || self.fail(INSIDE, IN)
            }
            "union" => (0..n).all(|i| self.expression(self.argument(x, i))) || self.fail(INSIDE, "union type"),
            "rawTypeOf" | "instanceOf" => self.expression(a) || self.fail(INSIDE, name),
            "templateTypeOf" => {
                if !self.expression(a) {
                    return self.fail(INSIDE, name);
                }
                let index = |v: f64| v as i32 as f64 == v;
                (self.is(b, T::NUMBER) && index(self.ast.number(b))) || self.fail2(INVALID, "index", name)
            }
            "record" => (0..n).all(|i| self.record(self.argument(x, i))) || self.fail(INSIDE, name),
            "typeExpr" => {
                if !self.is(a, T::STRINGLIT) {
                    return self.fail2(INVALID_EXPRESSION, "native type", name);
                }
                let text = self.ast.names.get(self.ast.string(a)).to_vec();
                let t = type_string(self.ast, &text);
                self.ast.detach(a);
                if !t.is_null() {
                    self.ast.add_back(x, t);
                }
                true
            }
            "cond" => {
                (self.boolean(a) && self.expression(b) && self.expression(self.argument(x, 2)))
                    || self.fail(INSIDE, "conditional")
            }
            "mapunion" | "maprecord" => {
                if !self.expression(a) {
                    return self.fail(INSIDE, name);
                }
                if !self.is(b, T::FUNCTION) {
                    return self.fail2(INVALID, "map function", name);
                }
                let params = self.ast.next(self.ast.first(b));
                let (have, want) = (self.count(params), if name == "mapunion" { 1 } else { 2 });
                if have != want {
                    return self.fail2(if have < want { MISSING } else { EXTRA }, "map function", name);
                }
                self.expression(self.ast.next(params)) || self.fail(INSIDE, "map function body")
            }
            "typeOfVar" => self.is(a, T::STRINGLIT) || self.fail2(INVALID, "name", name),
            _ => {
                // printType, propType
                if !self.is(a, T::STRINGLIT) {
                    let what = if name == "printType" { "message" } else { "property name" };
                    return self.fail2(INVALID, what, name);
                }
                self.expression(b) || self.fail(INSIDE, name)
            }
        }
    }
    fn record(&mut self, x: Node) -> bool {
        if !self.is(x, T::OBJECTLIT) {
            return self.expression(x);
        }
        let mut p = self.ast.first(x);
        while !p.is_null() {
            if self.ast.has(p, flag::IS_SHORTHAND_PROPERTY) {
                return self.fail(INVALID, "property, missing type");
            }
            if !self.expression(self.ast.first(p)) {
                return false;
            }
            p = self.ast.next(p);
        }
        true
    }
    /// validBooleanExpression
    fn boolean(&mut self, x: Node) -> bool {
        const WHAT: &str = "boolean";
        let a = self.ast.first(x);
        match self.ast.token(x) {
            T::NOT => return self.boolean(a) || self.fail(INSIDE, WHAT),
            T::AND | T::OR => {
                return (self.boolean(a) && self.boolean(self.ast.next(a))) || self.fail(INSIDE, WHAT);
            }
            T::CALL => {}
            _ => return self.fail(INVALID_EXPRESSION, WHAT),
        }
        let k = match self.keyword_of(x) {
            Some(k) if !matches!(k.3, Kind::Type | Kind::Operation) => k,
            _ => return self.fail(INVALID, "boolean predicate"),
        };
        let n = self.count(x) - 1;
        if n < k.1 {
            return self.fail(MISSING, k.0);
        }
        if n > k.2 {
            return self.fail(EXTRA, k.0);
        }
        for i in 0..n {
            let a = self.argument(x, i);
            let ok = match k.3 {
                Kind::TypePredicate => self.expression(a),
                Kind::StringPredicate if !self.is(a, T::NAME) && !self.is(a, T::STRINGLIT) => {
                    self.fail(INVALID, "string")
                }
                Kind::StringPredicate => {
                    self.ast.string(a) != Names::EMPTY || self.fail(INVALID, "string parameter")
                }
                _ => self.is(a, T::NAME) || self.fail(INVALID, "name"),
            };
            if !ok {
                return self.fail(INSIDE, WHAT);
            }
        }
        true
    }
}
