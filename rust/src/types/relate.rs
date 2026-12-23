//! How types relate: equality, subtypes, joins (getLeastSupertype), meets (getGreatestSubtype),
//! casts, and what a comparison says of both sides.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tri {
    False,
    True,
    Unknown,
}

/// A function stands for its ArrowType with this bit.
const ARROW: u32 = 1 << 31;

/// From this depth on, a check remembers what it has compared: the types can be cyclic.
const DEEP: u32 = 20;

fn arrow(f: Type) -> Type {
    Type(f.0 | ARROW)
}
fn as_arrow(t: Type) -> Option<Type> {
    (t.0 & ARROW != 0).then_some(Type(t.0 & !ARROW))
}

/// EqualityChecker.
struct Equality {
    /// EqMethod.DATA_FLOW, else IDENTITY.
    flow: bool,
    depth: u32,
    cache: Option<FxHashMap<(u32, u32), Option<bool>>>,
}

/// SubtypeChecker.
struct Subtyping {
    structural: bool,
    ignore_null: bool,
    depth: u32,
    cache: Option<SubCache>,
}

/// The pairs by hash. Java takes pairs that are equal, not only the same: a property of a
/// templatized type gives a new type each time it is asked for.
#[derive(Default)]
struct SubCache {
    table: HashTable<u32>,
    entries: Vec<(u64, Type, Type, Option<bool>)>,
}

/// UnionType.Builder. The parts are on `Types::stack` from `base` on.
struct UnionBuilder {
    base: usize,
    all: bool,
    unknown: bool,
    checked: bool,
    void: bool,
    done: bool,
    function: Option<usize>,
}

const MAX_UNION: usize = 30;

fn mix(h: u64, x: u64) -> u64 {
    (h.rotate_left(5) ^ x).wrapping_mul(0x517C_C1B7_2722_0A95)
}

impl Types {
    /// JSType.equals.
    pub fn equal(&mut self, a: Type, b: Type) -> bool {
        a == b || self.equal_by(a, b, false)
    }
    /// hasEqualCallType.
    pub fn equal_signatures(&mut self, f: Type, g: Type) -> bool {
        self.equal(arrow(f), arrow(g))
    }
    /// !differsFrom.
    pub fn similar(&mut self, a: Type, b: Type) -> bool {
        a == b || self.equal_by(a, b, true)
    }
    fn equal_by(&mut self, a: Type, b: Type, flow: bool) -> bool {
        self.eq_deep(&mut Equality { flow, depth: 0, cache: None }, a, b)
    }
    fn equal_params(&mut self, a: Type, b: Type) -> bool {
        a == b || self.eq_params(&mut Equality { flow: false, depth: 0, cache: None }, a, b)
    }
    /// hasEqualCallType.
    pub fn equal_calls(&mut self, a: Type, b: Type) -> bool {
        self.equal_by(arrow(a), arrow(b), false)
    }

    fn eq_deep(&mut self, e: &mut Equality, a: Type, b: Type) -> bool {
        if a == b {
            return true;
        }
        if e.depth > DEEP && e.cache.is_none() {
            e.cache = Some(FxHashMap::default());
        }
        let Some(cache) = &mut e.cache else {
            e.depth += 1;
            let r = self.eq_now(e, a, b);
            e.depth -= 1;
            return r;
        };
        let key = (a.0.min(b.0), a.0.max(b.0));
        match cache.get(&key).copied() {
            None => {
                cache.insert(key, None);
                let r = self.eq_now(e, a, b);
                e.cache.as_mut().unwrap().insert(key, Some(r));
                r
            }
            Some(None) => {
                cache.insert(key, Some(true));
                true
            }
            Some(Some(r)) => r,
        }
    }
    fn eq_now(&mut self, e: &mut Equality, a: Type, b: Type) -> bool {
        if a == b {
            return true;
        }
        if a.is_null() || b.is_null() {
            return false;
        }
        if let (Some(f), Some(g)) = (as_arrow(a), as_arrow(b)) {
            return self.eq_deep(e, self.fun(f).ret, self.fun(g).ret) && self.eq_params(e, f, g);
        }
        if (self.is_value(a) && self.is_neither_union_nor_proxy(b))
            || (self.is_value(b) && self.is_neither_union_nor_proxy(a))
        {
            return false;
        }
        if self.is_no_resolved(a) && self.is_no_resolved(b) {
            return self.reference_name(a) == self.reference_name(b);
        }
        let (ua, ub) = (self.is_unknown(a), self.is_unknown(b));
        if ua || ub {
            if e.flow {
                return ua && ub;
            }
            if ua && ub && self.is_nominal(a) != self.is_nominal(b) {
                return false;
            }
        }
        let (x, y) = (self.union(a), self.union(b));
        match (x.is_null(), y.is_null()) {
            (false, false) => return self.eq_unions(e, x, y),
            (false, true) => {
                let l = self.alternates(x);
                if l.len() == 1 {
                    return self.eq_now(e, self.at(l, 0), b);
                }
            }
            (true, false) => {
                let l = self.alternates(y);
                if l.len() == 1 {
                    return self.eq_now(e, a, self.at(l, 0));
                }
            }
            _ => {}
        }
        let (f, g) = (self.function(a), self.function(b));
        if !f.is_null() && !g.is_null() {
            return f == g
                || (self.fun(f).kind == Kind::Ordinary
                    && self.fun(g).kind == Kind::Ordinary
                    && {
                        let (x, y) = (self.type_of_this(f), self.type_of_this(g));
                        self.eq_deep(e, x, y)
                    }
                    && self.eq_deep(e, arrow(f), arrow(g))
                    && self.fun(f).primitive == self.fun(g).primitive);
        }
        if !self.eq_maps(e, self.map_of(a), self.map_of(b)) {
            return false;
        }
        let (r, s) = (self.record(a), self.record(b));
        if !r.is_null() && !s.is_null() {
            return self.eq_records(e, r, s);
        }
        if self.is_nominal(a) && self.is_nominal(b) {
            let (x, y) = (self.unwrap_nominal(a), self.unwrap_nominal(b));
            if self.is_resolved(a) && self.is_resolved(b) {
                return x == y;
            }
            return self.reference_name(x) == self.reference_name(y)
                && self.module_of(x) == self.module_of(y);
        }
        if self.is_proxy(a) && self.class(a) != Class::Template {
            return self.eq_deep(e, self.link(a), b);
        }
        if self.is_proxy(b) && self.class(b) != Class::Template {
            return self.eq_deep(e, a, self.link(b));
        }
        false
    }
    fn eq_unions(&mut self, e: &mut Equality, a: Type, b: Type) -> bool {
        let (l, m) = (self.alternates(a), self.alternates(b));
        if !e.flow && l.len() != m.len() {
            return false;
        }
        (0..m.len()).all(|i| {
            let y = self.at(m, i);
            self.slice(l).contains(&y.0) || (0..l.len()).any(|k| self.eq_deep(e, self.at(l, k), y))
        })
    }
    fn eq_params(&mut self, e: &mut Equality, f: Type, g: Type) -> bool {
        let (l, m) = (self.fun(f).params, self.fun(g).params);
        l == m
            || l.len() == m.len()
                && (0..l.len()).all(|i| {
                    let (p, q) = (self.param(l, i), self.param(m, i));
                    self.eq_deep(e, p.ty, q.ty) && p.optional == q.optional && p.variadic == q.variadic
                })
    }
    fn eq_records(&mut self, e: &mut Equality, a: Type, b: Type) -> bool {
        let base = self.stack.len();
        self.push_own_keys(a);
        let mid = self.stack.len();
        self.push_own_keys(b);
        let strings = |s: &[u32]| s.iter().take_while(|&&k| k & SYMBOL == 0).count();
        let (n, m) = (strings(&self.stack[base..mid]), strings(&self.stack[mid..]));
        let mut r = self.stack[base..base + n] == self.stack[mid..mid + m];
        for i in base..base + n {
            r = r && {
                let k = Key(self.stack[i]);
                let (x, y) = (self.property_type(a, k), self.property_type(b, k));
                self.eq_deep(e, x, y)
            };
        }
        self.stack.truncate(base);
        r
    }
    fn eq_maps(&mut self, e: &mut Equality, a: u32, b: u32) -> bool {
        // Not for a == b: a key that is there twice is compared with both its values, but one
        // of them is its own.
        if a == b {
            return true;
        }
        let (x, y) = (self.maps[a as usize], self.maps[b as usize]);
        (0..x.keys.len()).all(|i| {
            let k = self.key(x.keys, i);
            (0..y.keys.len()).any(|j| {
                self.key(y.keys, j) == k && {
                    let v = if i < x.values.len() { self.at(x.values, i) } else { self.default_value(k) };
                    let w = if j < y.values.len() { self.at(y.values, j) } else { self.default_value(k) };
                    self.eq_deep(e, v, w)
                }
            })
        })
    }
    fn unwrap_nominal(&self, mut t: Type) -> Type {
        loop {
            if !self.is_resolved(t) || (!self.is_named(t) && !self.is_templatized(t)) {
                return t;
            }
            t = self.link(if self.is_named(t) { t } else { self.templatized(t) });
        }
    }
    fn module_of(&self, t: Type) -> Str {
        if self.is_function_class(t) {
            return self.fun(t).module;
        }
        let c = self.constructor(t);
        if c.is_null() { Str(0) } else { self.fun(c).module }
    }

    /// JSType.hashCode: equal types have equal numbers.
    pub(super) fn hash(&mut self, t: Type) -> u64 {
        if let Some(f) = as_arrow(t) {
            let mut h = self.hash(self.fun(f).ret);
            let l = self.fun(f).params;
            for i in 0..l.len() {
                h = mix(h, self.hash(self.param(l, i).ty));
            }
            return h;
        }
        if self.has(t, bit::HASHING) {
            return u64::MAX;
        }
        self.set(t, bit::HASHING, true);
        let own = mix(1, t.0 as u64);
        let name = |n: Option<Str>| mix(2, n.map_or(u64::MAX, |n| n.0 as u64));
        let h = match self.class(t) {
            Class::Union => {
                let l = self.unions[self.rec(t).data as usize].list;
                (0..l.len()).fold(l.len() as u64, |h, i| h.wrapping_mul(self.hash(self.at(l, i)) | 1))
            }
            Class::EnumElement => name(self.obj_name(t)),
            Class::Instance => {
                let n = self.reference_name(t);
                if n.is_some() { name(n) } else { own }
            }
            Class::Function => match self.fun(t).kind {
                Kind::Ordinary => {
                    let h = self.hash(self.fun(t).this);
                    mix(mix(h, self.hash(arrow(t))), self.fun(t).primitive as u64)
                }
                _ => own,
            },
            Class::Record => {
                let o = self.obj(t);
                let (mut h, mut p) = (o.name as u64, o.first);
                while p != 0 {
                    h = h.wrapping_add(mix(3, self.props[p as usize].key.0 as u64));
                    p = self.props[p as usize].next & !INFERRED;
                }
                h
            }
            Class::Named if !self.is_successfully_resolved(t) => name(self.reference_name(t)),
            Class::Named => self.hash(self.link(t)),
            Class::Templatized => {
                let row = &self.named[self.rec(t).data as usize];
                let (l, plain) = (row.templates, row.only_unknown);
                let h = self.hash(self.link(t));
                if plain { h } else { (0..l.len()).fold(h, |h, i| mix(h, self.hash(self.at(l, i)))) }
            }
            _ => own,
        };
        self.set(t, bit::HASHING, false);
        h
    }

    // --- subtypes

    /// Whether a type that is not unknown is a subtype of null|undefined. Its class mostly says so.
    pub fn is_null_or_undefined(&mut self, t: Type) -> bool {
        if self.is_more_than_null(t) {
            return false;
        }
        if self.class(t) == Class::Union {
            let l = self.alternates(t);
            if (0..l.len()).any(|i| self.is_more_than_null(self.at(l, i))) {
                return false;
            }
        }
        self.is_subtype(t, self.native(Native::NullVoid))
    }
    fn is_more_than_null(&self, t: Type) -> bool {
        use Class::*;
        matches!(
            self.class(t),
            Instance | Prototype | Function | Record | Enum | Number | String | Boolean | BigInt | Symbol | KnownSymbol
        )
    }
    /// Equal to the unknown type.
    pub fn is_plain_unknown(&mut self, t: Type) -> bool {
        let unknown = self.native(Native::Unknown);
        t == unknown || (!self.is_more_than_null(t) && self.equal(t, unknown))
    }
    pub fn is_subtype(&mut self, a: Type, b: Type) -> bool {
        self.subtype_by(a, b, true, false)
    }
    pub fn is_subtype_ignoring_null(&mut self, a: Type, b: Type) -> bool {
        self.subtype_by(a, b, true, true)
    }
    pub fn is_nominal_subtype(&mut self, a: Type, b: Type) -> bool {
        self.subtype_by(a, b, false, false)
    }
    fn subtype_by(&mut self, a: Type, b: Type, structural: bool, ignore_null: bool) -> bool {
        self.sub(&mut Subtyping { structural, ignore_null, depth: 0, cache: None }, a, b)
    }

    fn sub(&mut self, s: &mut Subtyping, a: Type, b: Type) -> bool {
        if s.depth > DEEP && s.cache.is_none() {
            s.cache = Some(SubCache::default());
        }
        if s.cache.is_none() {
            s.depth += 1;
            let r = self.sub_by_class(s, a, b);
            s.depth -= 1;
            return r;
        }
        let h = mix(self.hash(a), self.hash(b));
        let c = s.cache.as_mut().unwrap();
        let mut found = None;
        let mut candidates: Vec<u32> = c.table.iter_hash(h).copied().collect();
        candidates.retain(|&i| c.entries[i as usize].0 == h);
        for i in candidates {
            let (_, x, y, _) = c.entries[i as usize];
            if (x == a && y == b) || (self.same_or_equal(x, a) && self.same_or_equal(y, b)) {
                found = Some(i as usize);
                break;
            }
        }
        if let Some(i) = found {
            let r = &mut c.entries[i].3;
            return *r.get_or_insert(true);
        }
        let i = c.entries.len();
        c.entries.push((h, a, b, None));
        let entries = &c.entries;
        c.table.insert_unique(h, i as u32, |&i| entries[i as usize].0);
        let r = self.sub_by_class(s, a, b);
        s.cache.as_mut().unwrap().entries[i].3 = Some(r);
        r
    }
    fn same_or_equal(&mut self, a: Type, b: Type) -> bool {
        a == b || (as_arrow(a).is_some() == as_arrow(b).is_some() && self.equal_by(a, b, false))
    }

    fn sub_by_class(&mut self, s: &mut Subtyping, a: Type, b: Type) -> bool {
        if let Some(f) = as_arrow(a) {
            return as_arrow(b).is_some_and(|g| self.sub_arrow(s, f, g));
        }
        if a == b {
            return true;
        }
        match self.class(a) {
            Class::EnumElement => {
                let e = self.enum_element(b);
                if !e.is_null() && self.enum_of(a) == self.enum_of(e) {
                    return self.sub(s, self.link(a), self.link(e));
                }
                self.sub_plain(s, a, b) || self.sub(s, self.link(a), b)
            }
            Class::Enum => {
                let o = self.native(Native::Object);
                self.equal(b, o) || self.sub_plain(s, a, b)
            }
            Class::No | Class::NoObject => {
                self.sub_plain(s, a, b) || (self.is_object(b) && !self.is_no_type(b))
            }
            Class::Function => {
                if self.sub_plain(s, a, b) {
                    return true;
                }
                let g = self.function(b);
                if g.is_null() {
                    return self.sub(s, self.native(Native::FunctionPrototype), b);
                }
                if self.is_interface(g) {
                    return true;
                }
                if self.is_interface(a) {
                    return false;
                }
                self.sub_this(s, a, g) && self.sub(s, arrow(a), arrow(g))
            }
            Class::Template => {
                let t = self.template(b);
                if !t.is_null() && !self.is_unknown(self.bound(a)) && !self.is_unknown(self.bound(t)) {
                    return self.bounds_contain(a, b, &mut Vec::new()) == Some(true);
                }
                self.sub_by_class(s, self.link(a), b)
            }
            Class::KnownSymbol => {
                self.class(b) == Class::Symbol || self.sub_plain(s, a, b)
            }
            _ => self.sub_plain(s, a, b),
        }
    }
    /// isSubtypeHelper.
    fn sub_plain(&mut self, s: &mut Subtyping, a: Type, b: Type) -> bool {
        if a == b
            || self.is_unknown(b)
            || self.is_all(b)
            || self.is_unknown(a)
            || self.is_no_type(a)
            || (s.ignore_null && self.is_null_or_void(a))
        {
            return true;
        }
        let (pa, pb) = (self.is_neither_union_nor_proxy(a), self.is_neither_union_nor_proxy(b));
        if pa && pb && (self.is_value(a) || self.is_value(b)) {
            return false;
        }
        let union_and_plain =
            (pa && self.class(b) == Class::Union) || (pb && self.class(a) == Class::Union);
        if !union_and_plain && self.equal(a, b) {
            return true;
        }
        if self.is_named(a) {
            return self.sub_by_class(s, self.link(a), b);
        }
        if self.is_named(b) {
            return self.sub_by_class(s, a, self.link(b));
        }
        let u = self.union(a);
        if !u.is_null() {
            let l = self.alternates(u);
            return (0..l.len()).all(|i| self.sub(s, self.at(l, i), b));
        }
        let u = self.union(b);
        if !u.is_null() {
            let l = self.alternates(u);
            return self.slice(l).contains(&a.0) || (0..l.len()).any(|i| self.sub(s, a, self.at(l, i)));
        }
        self.is_object(a) && self.is_object(b) && self.sub_object(s, a, b)
    }
    fn sub_object(&mut self, s: &mut Subtyping, a: Type, b: Type) -> bool {
        let (ta, tb) = (self.templatized(a), self.templatized(b));
        let same_base = !ta.is_null() && !tb.is_null() && self.equal(self.link(ta), self.link(tb));
        let native = self.native_name(b);
        let bivariant = native.is_some_and(|n| {
            let k = self.reg.known;
            [k.object, k.i_array_like, k.array].contains(&n)
        });
        let mut covariant = Type::NULL;
        if bivariant {
            let key = self.reg.keys.object_element;
            let (x, y) = (self.resolved_template(a, key), self.resolved_template(b, key));
            if !(self.sub(s, y, x) || self.sub(s, x, y)) {
                return false;
            }
        } else {
            covariant = self.covariant_key(b, native);
        }
        if !same_base && s.structural && self.is_structural(b) {
            if !covariant.is_null()
                && covariant == self.reg.keys.readonly_array
                && self.is_native_array(a)
            {
                return self.sub_template(s, a, b, covariant);
            }
            return self.sub_structural(s, a, b);
        }
        if !covariant.is_null() {
            if !self.sub_template(s, a, b, covariant) {
                return false;
            }
        } else if !bivariant && !self.sub_map(s, a, b) {
            return false;
        }
        let (f, g) = (self.constructor(a), self.constructor(b));
        let base = self.stack.len();
        if !f.is_null() && self.is_interface(f) {
            self.push_ctor_extended(a);
        } else if !g.is_null() && self.is_interface(g) {
            self.push_ctor_implemented(a);
        }
        let end = self.stack.len();
        let any = (base..end).any(|i| self.sub(s, Type(self.stack[i]), b));
        self.stack.truncate(base);
        any || self.is_prototype_of(b, a)
    }
    fn sub_template(&mut self, s: &mut Subtyping, a: Type, b: Type, key: Type) -> bool {
        let (x, y) = (self.resolved_template(a, key), self.resolved_template(b, key));
        self.sub(s, x, y)
    }
    fn sub_structural(&mut self, s: &mut Subtyping, a: Type, b: Type) -> bool {
        let l = if self.is_record(b) {
            let base = self.stack.len();
            self.push_own_keys(b);
            self.pop_list(base)
        } else {
            self.keys_with_inherited(self.holder(b))
        };
        (0..l.len()).all(|i| {
            let k = Key(self.lists[l.start as usize + i]);
            let y = self.property_type(b, k);
            if self.has_property(a, k) {
                let x = self.property_type(a, k);
                return self.sub(s, x, y);
            }
            self.is_explicitly_voidable(y)
        })
    }
    /// isTypeMapSubmap.
    fn sub_map(&mut self, s: &mut Subtyping, a: Type, b: Type) -> bool {
        if self.is_function_prototype(a) {
            return true;
        }
        let (keys, mine) = (self.maps[self.map_of(b) as usize].keys, self.maps[self.map_of(a) as usize].keys);
        (0..keys.len()).all(|i| {
            let k = self.key(keys, i);
            match (0..mine.len()).filter(|&j| self.key(mine, j) == k).count() {
                0 => self.is_loose(a),
                1 => {
                    let (x, y) = (self.resolved_template(a, k), self.resolved_template(b, k));
                    self.sub(s, y, x) && self.sub(s, x, y)
                }
                _ => true,
            }
        })
    }
    /// shouldTreatThisTypesAsCovariant.
    fn sub_this(&mut self, s: &mut Subtyping, f: Type, g: Type) -> bool {
        let (x, y) = (self.type_of_this(f), self.type_of_this(g));
        if self.is_object_class(y) {
            let c = self.constructor(y);
            if !c.is_null() && self.is_interface(c) {
                return true;
            }
        }
        let mode = std::mem::replace(&mut s.ignore_null, false);
        let r = self.sub(s, y, x) || self.sub(s, x, y);
        s.ignore_null = mode;
        r
    }
    fn sub_arrow(&mut self, s: &mut Subtyping, f: Type, g: Type) -> bool {
        if !self.sub(s, self.fun(f).ret, self.fun(g).ret) {
            return false;
        }
        let (l, m) = (self.fun(f).params, self.fun(g).params);
        let (mut i, mut j) = (0, 0);
        while i < l.len() && j < m.len() {
            let (p, q) = (self.param(l, i), self.param(m, j));
            if !self.sub(s, q.ty, p.ty) {
                return false;
            }
            if !(p.variadic || p.optional) && (q.variadic || q.optional) {
                let top = q.variadic && (self.is_unknown(q.ty) || self.is_no_type(q.ty));
                if !top {
                    return false;
                }
            }
            i += !p.variadic as usize;
            j += !q.variadic as usize;
            if p.variadic && q.variadic {
                break;
            }
        }
        i >= l.len() || self.param(l, i).optional || self.param(l, i).variadic || j < m.len()
    }
    /// ContainsUpperBoundSuperTypeVisitor: None is a cycle.
    fn bounds_contain(&mut self, t: Type, target: Type, seen: &mut Vec<Type>) -> Option<bool> {
        if t == target {
            return Some(true);
        }
        if self.is_proxy(t) {
            if seen.contains(&t) {
                return None;
            }
            seen.push(t);
            return self.bounds_contain(self.link(t), target, seen);
        }
        if self.class(t) == Class::Union {
            let l = self.alternates(t);
            for i in 0..l.len() {
                let r = self.bounds_contain(self.at(l, i), target, seen);
                if r != Some(false) {
                    return r;
                }
            }
        }
        Some(false)
    }
    /// containsReferenceAncestor.
    pub fn has_bound_above(&mut self, t: Type, template: Type) -> bool {
        self.bounds_contain(t, template, &mut Vec::new()) == Some(true)
    }
    /// TemplateType.containsCycle.
    pub fn is_bound_cyclic(&mut self, t: Type) -> bool {
        self.bounds_contain(t, Type::NULL, &mut Vec::new()).is_none()
    }

    /// ObjectType.deeplyUnwrap: a name that was not found stays.
    fn unwrap(&self, mut t: Type) -> Type {
        while self.is_proxy(t) {
            if !self.is_templatized(t) && self.is_named(t) && !self.is_successfully_resolved(t) {
                break;
            }
            let of = self.templatized(t);
            t = self.to_object(self.link(if of.is_null() { t } else { of }));
        }
        t
    }
    fn is_prototype_of(&mut self, a: Type, b: Type) -> bool {
        let a = self.unwrap(a);
        let mut b = self.unwrap(b);
        while !b.is_null() {
            if a == b {
                return true;
            }
            b = self.implicit_prototype(b);
            b = self.unwrap(b);
        }
        false
    }
    /// The name of a native object type.
    fn native_name(&mut self, t: Type) -> Option<Str> {
        let t = self.unwrap(t);
        if self.is_native_object(t) { self.reference_name(t) } else { None }
    }
    fn is_native_array(&mut self, t: Type) -> bool {
        let t = self.unwrap(t);
        self.is_native_object(t) && self.equal(t, self.native(Native::Array))
    }
    fn covariant_key(&mut self, t: Type, native: Option<Str>) -> Type {
        let of = self.templatized(t);
        let thenable = self.reg.keys.thenable;
        if !of.is_null() && self.map_has_key(self.map_of(of), thenable, 0) {
            return thenable;
        }
        let Some(n) = native else { return Type::NULL };
        self.reg.covariant.iter().find(|x| x.0 == n).map_or(Type::NULL, |x| x.1)
    }

    pub fn is_string(&mut self, t: Type) -> bool {
        self.is_value_or_object(t, Native::String, Native::StringObject)
    }
    pub fn is_number(&mut self, t: Type) -> bool {
        self.is_value_or_object(t, Native::Number, Native::NumberObject)
    }
    pub fn is_only_bigint(&self, t: Type) -> bool {
        self.class(t) == Class::BigInt || self.is_native_instance(t, self.reg.known.big_int)
    }
    pub fn is_symbol(&mut self, t: Type) -> bool {
        self.is_value_or_object(t, Native::Symbol, Native::SymbolObject)
    }
    pub fn is_bigint_or_number(&mut self, t: Type) -> bool {
        self.is_value_or_object(t, Native::BigIntNumber, Native::BigIntNumberObject)
    }
    fn is_value_or_object(&mut self, t: Type, v: Native, o: Native) -> bool {
        self.is_subtype(t, self.native(v)) || self.is_subtype(t, self.native(o))
    }

    // --- unions

    /// UnionType.getAlternates. As long as the union is not resolved it is made again when more
    /// of its parts are.
    pub fn alternates(&mut self, t: Type) -> List {
        let row = self.rec(t).data as usize;
        let u = &self.unions[row];
        if u.done || self.is_resolved(t) {
            return u.list;
        }
        let n = self.count_resolved(u.list);
        if n != u.count {
            self.unions[row].count = n;
            self.rebuild_union(t);
            self.unions[row].count = self.count_resolved(self.unions[row].list);
        }
        self.unions[row].list
    }
    fn count_resolved(&self, l: List) -> i32 {
        (0..l.len()).filter(|&i| self.is_resolved(self.at(l, i))).count() as i32
    }
    pub(super) fn rebuild_union(&mut self, t: Type) -> Type {
        let mut b = self.new_union();
        let row = self.rec(t).data as usize;
        self.add_all(&mut b, self.unions[row].list);
        let done = b.done;
        let list = self.finish_union(b);
        let u = &mut self.unions[row];
        (u.list, u.done) = (list, done);
        if list.len() == 1 { self.at(list, 0) } else { t }
    }
    fn new_union(&self) -> UnionBuilder {
        UnionBuilder {
            base: self.stack.len(),
            all: false,
            unknown: false,
            checked: true,
            void: false,
            done: true,
            function: None,
        }
    }
    fn add_all(&mut self, b: &mut UnionBuilder, l: List) {
        for i in 0..l.len() {
            self.add_part(b, self.at(l, i));
        }
    }
    fn add_part(&mut self, b: &mut UnionBuilder, mut t: Type) {
        let u = self.union(t);
        if !u.is_null() {
            let l = self.alternates(u);
            return self.add_all(b, l);
        }
        if self.stack.len() - b.base > MAX_UNION {
            return;
        }
        if !self.is_resolved(t) {
            b.done = false;
            if !self.stack[b.base..].contains(&t.0) {
                self.stack.push(t.0);
            }
            return;
        }
        match self.class(self.strip(t)) {
            Class::No => return,
            Class::All => b.all = true,
            _ => {}
        }
        b.void |= self.is_void(t);
        if self.class(t) == Class::Unknown {
            b.unknown = true;
            b.checked &= self.has(t, bit::CHECKED);
        }
        if b.all || b.unknown {
            return;
        }
        let f = self.function(t);
        if let (false, Some(at)) = (f.is_null(), b.function) {
            let g = self.function(Type(self.stack[at]));
            let sup = self.merge_functions(f, g, true);
            self.stack[at] = sup.0;
            return;
        }
        let (unknown, templated) = (self.is_unknown(t), self.has_templates(t));
        let mut i = b.base;
        while i < self.stack.len() {
            let c = Type(self.stack[i]);
            // The same type again: none of the cases below adds it.
            if c == t {
                return;
            }
            if !self.is_resolved(c) {
                i += 1;
                continue;
            }
            let mut remove = false;
            if unknown || templated || self.is_unknown(c) || self.has_templates(c) {
                if self.equal(t, c) {
                    return;
                }
            } else {
                let (x, y) = (self.templatized(t), self.templatized(c));
                match (x.is_null(), y.is_null()) {
                    (false, true) => {
                        if self.is_nominal_subtype(t, c) {
                            return;
                        }
                    }
                    (true, false) => remove = self.is_nominal_subtype(c, t),
                    (false, false) => {
                        if self.equal(self.link(y), self.link(x)) {
                            if self.equal(c, t) {
                                return;
                            }
                            let raw = self.link(y);
                            if !self.is_native_instance(raw, self.reg.known.readonly_array) {
                                t = self.templatize(raw, List::default());
                                remove = true;
                            }
                        }
                    }
                    _ => {
                        if self.is_nominal_subtype(t, c) {
                            self.note_dropped(t, c);
                            return;
                        }
                        if self.is_nominal_subtype(c, t) {
                            self.note_dropped(c, t);
                            remove = true;
                        }
                    }
                }
            }
            if remove {
                self.stack.remove(i);
                match b.function {
                    Some(at) if at == i => b.function = None,
                    Some(at) if at > i => b.function = Some(at - 1),
                    _ => {}
                }
            } else {
                i += 1;
            }
        }
        if !f.is_null() {
            b.function = Some(self.stack.len());
        }
        self.stack.push(t.0);
    }
    /// The parts of the union in the end, one if it is none.
    fn finish_union(&mut self, b: UnionBuilder) -> List {
        let n = self.stack.len() - b.base;
        let one = if b.all {
            Native::All
        } else if b.unknown {
            if b.checked { Native::CheckedUnknown } else { Native::Unknown }
        } else if n == 0 {
            Native::No
        } else if n > MAX_UNION {
            Native::Unknown
        } else {
            return self.pop_list(b.base);
        };
        self.stack.truncate(b.base);
        self.stack.push(self.native(one).0);
        if (b.all || b.unknown) && b.void {
            self.stack.push(self.native(Native::Void).0);
        }
        self.pop_list(b.base)
    }
    fn build_union(&mut self, b: UnionBuilder) -> Type {
        let wild = b.all || b.unknown;
        if !wild && self.stack.len() == b.base + 1 {
            return Type(self.stack.pop().unwrap());
        }
        let done = b.done;
        let list = self.finish_union(b);
        if list.len() == 1 {
            return self.at(list, 0);
        }
        let row = self.unions.len() as u32;
        self.unions.push(Union { list, count: -1, done });
        let t = self.make(Class::Union, Type::NULL, row, 0, 0);
        self.done(t);
        t
    }

    /// createUnionType.
    pub fn join_all(&mut self, types: &[Type]) -> Type {
        let mut b = self.new_union();
        for &t in types {
            self.add_part(&mut b, t);
        }
        self.build_union(b)
    }
    /// The union of what is on the stack from `base` on, which stays there.
    pub(super) fn join_stack(&mut self, base: usize) -> Type {
        let end = self.stack.len();
        let mut b = self.new_union();
        for i in base..end {
            self.add_part(&mut b, Type(self.stack[i]));
        }
        self.build_union(b)
    }
    pub(super) fn map_union(&mut self, u: Type, f: fn(&mut Types, Type) -> Type) -> Type {
        let l = self.alternates(u);
        let base = self.stack.len();
        for i in 0..l.len() {
            let t = f(self, self.at(l, i));
            self.stack.push(t.0);
        }
        let t = self.join_stack(base);
        self.stack.truncate(base);
        t
    }
    pub fn optional(&mut self, t: Type) -> Type {
        if self.class(t) == Class::Unknown || self.is_all(t) {
            return t;
        }
        self.join_all(&[t, self.native(Native::Void)])
    }
    pub fn nullable(&mut self, t: Type) -> Type {
        self.join_all(&[t, self.native(Native::Null)])
    }
    /// getRestrictedUnion: without what is a subtype of `by`.
    pub fn union_without(&mut self, u: Type, by: Type) -> Type {
        let l = self.alternates(u);
        let mut b = self.new_union();
        for i in 0..l.len() {
            let t = self.at(l, i);
            // The parts of the new union are on the stack, and the checks leave it as it was.
            if self.is_unknown(t) || !self.is_subtype(t, by) {
                self.add_part(&mut b, t);
            }
        }
        self.build_union(b)
    }

    /// getLeastSupertype.
    pub fn join(&mut self, a: Type, b: Type) -> Type {
        if a == b {
            return a;
        }
        if self.reg.open {
            return self.join_now(a, b);
        }
        let i = spread(a.0, b.0) as usize % JOINS;
        let j = self.joins[i];
        if (j.a, j.b, j.version) == (a.0, b.0, self.version) {
            return Type(j.result);
        }
        let before = self.len();
        let r = self.join_now(a, b);
        // Not a type that was made for this join, such as that of two functions: it can get
        // properties of its own.
        if self.len() == before + (r.0 as usize >= before) as usize && (self.is_union(r) || (r.0 as usize) < before) {
            self.joins[i] = Joined { a: a.0, b: b.0, result: r.0, version: self.version };
        }
        r
    }
    fn join_now(&mut self, a: Type, b: Type) -> Type {
        if self.class(a) == Class::Union {
            return self.join_with_union(a, b);
        }
        let u = self.union(b);
        if !u.is_null() {
            return self.join_with_union(u, a);
        }
        self.join_plain(a, b)
    }
    fn join_with_union(&mut self, u: Type, t: Type) -> Type {
        if !self.is_unknown(t) && !self.is_union(t) {
            let l = self.unions[self.rec(u).data as usize].list;
            for i in 0..l.len() {
                let a = self.at(l, i);
                if !self.is_unknown(a) && self.is_subtype(t, a) {
                    return u;
                }
            }
        }
        self.join_plain(u, t)
    }
    fn join_plain(&mut self, a: Type, b: Type) -> Type {
        if self.equal(a, b) { a } else { self.join_all(&[a, b]) }
    }

    /// getGreatestSubtype.
    pub fn meet(&mut self, a: Type, b: Type) -> Type {
        let (f, g) = (self.function(a), self.function(b));
        if !f.is_null() && !g.is_null() {
            return self.merge_functions(f, g, false);
        }
        if self.equal(a, b) {
            return a;
        }
        match (self.is_unknown(a), self.is_unknown(b)) {
            (true, false) => return b,
            (false, true) => return a,
            (true, true) => {
                let checked = self.is_checked_unknown(a) || self.is_checked_unknown(b);
                return self.native(if checked { Native::CheckedUnknown } else { Native::Unknown });
            }
            _ => {}
        }
        for (x, y) in [(a, b), (b, a)] {
            let u = self.union(x);
            if !u.is_null() {
                return self.meet_union(u, y);
            }
        }
        for (x, y) in [(a, b), (b, a)] {
            let t = self.templatized(x);
            if !t.is_null() {
                return self.meet_templatized(t, y);
            }
        }
        if self.is_subtype(a, b) {
            return a;
        }
        if self.is_subtype(b, a) {
            return b;
        }
        for (x, y) in [(a, b), (b, a)] {
            let r = self.record(x);
            if !r.is_null() {
                return self.meet_record(r, y);
            }
        }
        for (x, y) in [(a, b), (b, a)] {
            let e = self.enum_element(x);
            if !e.is_null() {
                let p = self.meet(self.link(e), y);
                if !self.is_empty_type(p) {
                    return self.make_enum_element(self.obj_name(e), p, self.enum_of(e));
                }
                break;
            }
        }
        self.no_common(a, b)
    }
    fn no_common(&mut self, a: Type, b: Type) -> Type {
        let objects = self.is_object(a) && self.is_object(b);
        self.native(if objects { Native::NoObject } else { Native::No })
    }
    fn meet_union(&mut self, u: Type, t: Type) -> Type {
        let l = self.unions[self.rec(u).data as usize].list;
        let mut b = self.new_union();
        for i in 0..l.len() {
            let x = self.at(l, i);
            if self.is_subtype(x, t) {
                self.add_part(&mut b, x);
            }
        }
        let v = self.union(t);
        if !v.is_null() {
            let m = self.alternates(v);
            for i in 0..m.len() {
                let x = self.at(m, i);
                if self.is_subtype(x, u) {
                    self.add_part(&mut b, x);
                }
            }
        } else if self.is_subtype(t, u) {
            self.add_part(&mut b, t);
        }
        let r = self.build_union(b);
        if !self.is_no_type(r) {
            return r;
        }
        let object = self.is_object(u) && self.is_object(t) && !self.is_no_type(t);
        self.native(if object { Native::NoObject } else { Native::No })
    }
    fn meet_templatized(&mut self, a: Type, b: Type) -> Type {
        let t = self.templatized(b);
        if t.is_null() || !self.equal(self.link(a), self.link(t)) {
            return if self.is_subtype(a, b) {
                a
            } else if self.is_subtype(b, a) {
                b
            } else {
                self.no_common(a, b)
            };
        }
        if self.equal(a, t) { a } else { self.link(a) }
    }
    fn meet_record(&mut self, r: Type, t: Type) -> Type {
        let no = self.native(Native::No);
        let mine = self.own_keys(r);
        let q = self.record(t);
        if !q.is_null() {
            let mut fields = Vec::new();
            for &k in &mine {
                let Some(name) = k.as_str() else { continue };
                let mut ty = self.property_type(r, k);
                if self.has_property(q, k) {
                    let other = self.property_type(q, k);
                    ty = self.meet(ty, other);
                    if self.equal(ty, no) {
                        return no;
                    }
                }
                fields.push((name, ty, self.property_node(r, k)));
            }
            for k in self.own_keys(q) {
                let Some(name) = k.as_str() else { continue };
                if !self.has_property(r, k) {
                    fields.push((name, self.property_type(q, k), self.property_node(q, k)));
                }
            }
            return self.make_record(fields, false);
        }
        let mut greatest = self.native(Native::NoObject);
        let object = self.meet(self.native(Native::Object), t);
        if self.is_empty_type(object) {
            return greatest;
        }
        for k in mine {
            let Some(name) = k.as_str() else { continue };
            let ty = self.property_type(r, k);
            let types = self.reg.types_with(name).to_vec();
            let mut b = self.new_union();
            for x in types {
                let y = self.property_type(x, k);
                if !self.equal(x, r) && self.is_subtype(x, t) && self.is_subtype(y, ty) {
                    self.add_part(&mut b, x);
                }
            }
            let u = self.build_union(b);
            greatest = self.join(greatest, u);
        }
        greatest
    }
    pub fn property_node(&mut self, t: Type, k: Key) -> Node {
        let p = self.slot(t, k);
        if p == 0 { Node::NULL } else { self.props[p as usize].node }
    }

    fn has_unknown_call(&mut self, f: Type) -> bool {
        let l = self.fun(f).params;
        (0..l.len()).any(|i| self.is_unknown(self.param(l, i).ty)) || self.is_unknown(self.fun(f).ret)
    }
    /// supAndInfHelper: the join of two functions if `join`, else the meet.
    fn merge_functions(&mut self, f: Type, g: Type, join: bool) -> Type {
        if self.equal(f, g) {
            return f;
        }
        if self.fun(f).kind == Kind::Ordinary
            && self.fun(g).kind == Kind::Ordinary
            && !self.has_unknown_call(f)
            && !self.has_unknown_call(g)
        {
            let (x, y) = (self.is_subtype(f, g), self.is_subtype(g, f));
            if x != y {
                return if x == join { g } else { f };
            }
            if self.equal_params(f, g) {
                let (r, s) = (self.fun(f).ret, self.fun(g).ret);
                let ret = if join { self.join(r, s) } else { self.meet(r, s) };
                let (t, u) = (self.fun(f).this, self.fun(g).this);
                let this = if self.equal(t, u) {
                    t
                } else if join {
                    self.join(t, u)
                } else {
                    self.meet(t, u)
                };
                let mut b = FunctionBuilder::new(self);
                (b.params, b.ret, b.this) = (Some(self.fun(f).params), ret, this);
                b.ret_inferred = self.fun(f).ret_inferred || self.fun(g).ret_inferred;
                return b.build(self);
            }
        }
        let any = self.native(Native::Function);
        if self.equal(any, g) {
            return if join { g } else { f };
        }
        if self.equal(any, f) {
            return if join { f } else { g };
        }
        if join { any } else { self.native(Native::LeastFunction) }
    }

    /// collapseUnion.
    pub fn collapse_union(&mut self, t: Type) -> Type {
        let t = if self.is_proxy(t) && self.is_union(t) { self.union(t) } else { t };
        if self.class(t) != Class::Union {
            return t;
        }
        let l = self.unions[self.rec(t).data as usize].list;
        let (mut value, mut object) = (Type::NULL, Type::NULL);
        for i in 0..l.len() {
            let a = self.at(l, i);
            if self.is_unknown(a) {
                return self.native(Native::Unknown);
            }
            if !self.is_object_class(a) {
                if !value.is_null() || !object.is_null() {
                    return self.native(Native::All);
                }
                value = a;
            } else if !value.is_null() {
                return self.native(Native::All);
            } else {
                object = if object.is_null() { a } else { self.common_super(object, a) };
            }
        }
        object
    }
    /// findCommonSuperObject.
    fn common_super(&mut self, a: Type, b: Type) -> Type {
        let base = self.stack.len();
        self.push_chain(a);
        let mid = self.stack.len();
        self.push_chain(b);
        let (mut i, mut j) = (mid, self.stack.len());
        let mut r = self.native(Native::Object);
        while i > base && j > mid {
            (i, j) = (i - 1, j - 1);
            let (x, y) = (Type(self.stack[i]), Type(self.stack[j]));
            if !self.equal(x, y) {
                break;
            }
            r = x;
        }
        self.stack.truncate(base);
        r
    }
    fn push_chain(&mut self, mut t: Type) {
        while !t.is_null() {
            self.stack.push(t.0);
            t = self.implicit_prototype(t);
        }
    }

    // --- comparisons

    /// testForEquality: what `a == b` can be.
    pub fn test_equality(&mut self, a: Type, b: Type) -> Tri {
        let n = |x: Native| self.reg.native[x as usize];
        let (object, number, string, boolean, bigint) =
            (n(Native::Object), n(Native::Number), n(Native::String), n(Native::Boolean), n(Native::BigInt));
        let of = |b| if b { Tri::Unknown } else { Tri::False };
        match self.class(a) {
            Class::Unknown | Class::NoResolved | Class::All => return Tri::Unknown,
            Class::Named | Class::Template | Class::Templatized | Class::EnumElement => {
                return self.test_equality(self.link(a), b);
            }
            Class::Union => {
                let l = self.unions[self.rec(a).data as usize].list;
                let first = self.test_equality(self.at(l, 0), b);
                let same = (1..l.len()).all(|i| self.test_equality(self.at(l, i), b) == first);
                return if same { first } else { Tri::Unknown };
            }
            _ => {}
        }
        let known = self.test_plainly(a, b);
        if self.class(a) == Class::Void {
            if known == Some(Tri::Unknown) {
                return Tri::Unknown;
            }
            let yes = self.is_subtype(b, a) || self.is_subtype(b, self.native(Native::Null));
            return if yes { Tri::True } else { Tri::False };
        }
        if let Some(r) = known {
            return r;
        }
        match self.class(a) {
            Class::Null => {
                if self.is_null_or_void(b) {
                    return Tri::True;
                }
                let r = self.is_unknown(b) || self.is_nullable(b);
                of(r)
            }
            Class::Boolean => {
                let r = self.is_unknown(b)
                    || self.is_subtype(b, self.native(Native::NumberStringBoolean))
                    || self.is_subtype(b, bigint)
                    || self.is_object(b);
                of(r)
            }
            Class::Symbol | Class::KnownSymbol => {
                let r = self.casts_to_symbol(b);
                of(r)
            }
            c => {
                let r = self.is_unknown(b)
                    || [object, number, string, boolean, bigint].iter().any(|&x| self.is_subtype(b, x))
                    || (c >= Class::Unknown && self.is_subtype(b, self.native(Native::Symbol)));
                of(r)
            }
        }
    }
    fn casts_to_symbol(&mut self, t: Type) -> bool {
        self.can_cast(t, self.native(Native::Symbol)) || self.can_cast(t, self.native(Native::SymbolObject))
    }
    fn test_plainly(&mut self, a: Type, b: Type) -> Option<Tri> {
        if self.is_all(b) || self.is_unknown(b) || self.is_no_resolved(b) || self.is_unknown(a) {
            return Some(Tri::Unknown);
        }
        match (self.is_empty_type(a), self.is_empty_type(b)) {
            (true, true) => return Some(Tri::True),
            (false, false) => {}
            _ => return Some(Tri::Unknown),
        }
        if self.is_union(b) {
            return Some(self.test_equality(b, a));
        }
        let of = |b| Some(if b { Tri::Unknown } else { Tri::False });
        let function = self.is_function(a);
        if function || self.is_function(b) {
            let other = if function { b } else { a };
            if self.is_symbol(other) {
                return Some(Tri::False);
            }
            let m = self.meet(other, self.native(Native::Object));
            return of(!self.is_no_type(m) && !self.is_no_object(m));
        }
        if self.is_enum_element(b) {
            return Some(self.test_equality(b, a));
        }
        if self.is_symbol(a) {
            return of(self.casts_to_symbol(b));
        }
        if self.is_symbol(b) {
            return of(self.casts_to_symbol(a));
        }
        None
    }
    pub fn can_test_shallow_equality(&mut self, a: Type, b: Type) -> bool {
        if self.is_no_resolved(a) || self.is_no_resolved(b) {
            return true;
        }
        if self.is_empty_type(a) || self.is_empty_type(b) {
            return self.is_subtype(a, b) || self.is_subtype(b, a);
        }
        let m = self.meet(a, b);
        !self.is_empty_type(m) || m == self.native(Native::LeastFunction)
    }

    /// canCastTo.
    pub fn can_cast(&mut self, a: Type, b: Type) -> bool {
        match self.class(a) {
            Class::Unknown | Class::No | Class::NoObject | Class::All | Class::Template => return true,
            Class::NoResolved => return true,
            Class::Named | Class::Templatized | Class::EnumElement => {
                return self.can_cast(self.link(a), b);
            }
            Class::Union => {
                let l = self.alternates(a);
                let mut only_null = true;
                for i in 0..l.len() {
                    let t = self.at(l, i);
                    if !self.is_null_or_void(t) {
                        only_null = false;
                        if self.can_cast(t, b) {
                            return true;
                        }
                    }
                }
                return only_null
                    && (self.can_cast(self.native(Native::Null), b)
                        || self.can_cast(self.native(Native::Void), b));
            }
            _ => {}
        }
        if self.is_unknown(b)
            || matches!(self.class(self.strip(b)), Class::All | Class::NoObject | Class::NoResolved | Class::No)
            || self.is_record(a)
            || self.is_record(b)
            || self.is_of_interface(a)
            || self.is_of_interface(b)
        {
            return true;
        }
        let e = self.enum_element(b);
        if !e.is_null() {
            return self.can_cast(a, self.link(e));
        }
        let u = self.union(b);
        if !u.is_null() {
            let l = self.alternates(u);
            return (0..l.len()).any(|i| self.can_cast(a, self.at(l, i)));
        }
        let f = self.function(b);
        if !f.is_null() {
            return self.is_function(a) || self.is_subtype(a, f) || self.is_subtype(f, a);
        }
        let t = self.templatized(b);
        if !t.is_null() {
            return self.can_cast(a, self.link(t));
        }
        self.is_subtype(a, b) || self.is_subtype(b, a)
    }
    fn is_of_interface(&mut self, t: Type) -> bool {
        self.is_object_class(t) && {
            let c = self.constructor(t);
            !c.is_null() && self.is_interface(c)
        }
    }

    /// getRestrictedTypeGivenOutcome for true and false (Outcome.TRUE and FALSE).
    pub fn given_outcome(&mut self, t: Type, truthy: bool) -> Type {
        self.given(t, truthy, false)
    }
    /// The same for Outcome.NULLISH.
    pub fn given_nullish(&mut self, t: Type) -> Type {
        self.given(t, false, true)
    }
    fn given(&mut self, t: Type, truthy: bool, nullish: bool) -> Type {
        if self.class(t) == Class::Union {
            let l = self.alternates(t);
            let base = self.stack.len();
            for i in 0..l.len() {
                let x = self.given(self.at(l, i), truthy, nullish);
                self.stack.push(x.0);
            }
            let r = self.join_stack(base);
            self.stack.truncate(base);
            return r;
        }
        if truthy && t == self.native(Native::Unknown) {
            return self.native(Native::CheckedUnknown);
        }
        let keep = if nullish {
            self.is_null_or_void(t)
        } else {
            self.to_boolean(t) & if truthy { 1 } else { 2 } != 0
        };
        if keep { t } else { self.native(Native::No) }
    }

    /// The types of both sides where `a == b` is true. Null: there are none.
    pub fn under_equality(&mut self, a: Type, b: Type) -> (Type, Type) {
        self.under(a, b, |s, a, b| {
            if s.test_equality(a, b) == Tri::False { (Type::NULL, Type::NULL) } else { (a, b) }
        })
    }
    /// … where `a != b` is true.
    pub fn under_inequality(&mut self, a: Type, b: Type) -> (Type, Type) {
        self.under(a, b, |s, a, b| {
            let no = s.native(Native::No);
            if s.is_null_or_void(a) && s.is_null_or_void(b) { (no, no) } else { (a, b) }
        })
    }
    /// … where `a !== b` is true.
    pub fn under_shallow_inequality(&mut self, a: Type, b: Type) -> (Type, Type) {
        self.under(a, b, |s, a, b| {
            if a == b && s.is_null_or_void(a) { (Type::NULL, Type::NULL) } else { (a, b) }
        })
    }
    fn under(&mut self, a: Type, b: Type, f: fn(&mut Types, Type, Type) -> (Type, Type)) -> (Type, Type) {
        if self.class(a) == Class::Union {
            let l = self.alternates(a);
            // Two unions are made at once: the parts for each go to vectors.
            let (mut x, mut y) = (Vec::new(), Vec::new());
            for i in 0..l.len() {
                let (p, q) = self.under(self.at(l, i), b, f);
                x.extend((!p.is_null()).then_some(p));
                y.extend((!q.is_null()).then_some(q));
            }
            return (self.join_all(&x), self.join_all(&y));
        }
        let u = self.union(b);
        if !u.is_null() {
            let (x, y) = self.under(u, a, f);
            return (y, x);
        }
        f(self, a, b)
    }

    /// matchConstraint: an anonymous object gets the properties a record asks for.
    pub fn match_constraint(&mut self, t: Type, constraint: Type) {
        let t = self.strip(t);
        if self.class(t) == Class::Union {
            let l = self.alternates(t);
            for i in 0..l.len() {
                self.match_constraint(self.at(l, i), constraint);
            }
            return;
        }
        if !self.is_holder(t) || self.has_reference_name(t) {
            return;
        }
        if self.is_record(constraint) {
            return self.match_record(t, constraint);
        }
        let u = self.union(constraint);
        if !u.is_null() {
            let l = self.alternates(u);
            for i in 0..l.len() {
                let a = self.at(l, i);
                if self.is_record(a) {
                    self.match_record(t, a);
                }
            }
        }
    }
    fn match_record(&mut self, t: Type, record: Type) {
        for k in self.own_keys(record) {
            let Some(name) = k.as_str() else { continue };
            let mut ty = self.property_type(record, k);
            if !self.is_property_declared(t, k) {
                if !self.has_property(t, k) {
                    ty = self.join(self.native(Native::Void), ty);
                }
                self.define_inferred(t, name, ty, Node::NULL);
            }
        }
    }

    // --- cycles

    /// detectImplicitPrototypeCycle. As in Java the marks stay if there is one.
    pub fn is_prototype_cyclic(&mut self, t: Type) -> bool {
        self.set(t, bit::VISITED, true);
        let mut p = self.implicit_prototype(t);
        while !p.is_null() {
            if self.has(p, bit::VISITED) {
                return true;
            }
            self.set(p, bit::VISITED, true);
            p = self.implicit_prototype(p);
        }
        p = t;
        while !p.is_null() {
            self.set(p, bit::VISITED, false);
            p = self.implicit_prototype(p);
        }
        false
    }
    pub fn is_inheritance_cyclic(&mut self, t: Type) -> bool {
        if self.is_prototype_cyclic(t) {
            return true;
        }
        let base = self.stack.len();
        self.push_ctor_implemented(t);
        let end = self.stack.len();
        let own = (base..end).any(|i| self.equal(t, Type(self.stack[i])));
        self.stack.truncate(base);
        let f = self.constructor(t);
        own || (!f.is_null() && !self.extends_loop(f).is_empty())
    }
    /// checkExtendsLoop: the constructors of the loop, none if there is none.
    pub fn extends_loop(&mut self, f: Type) -> Vec<Type> {
        let mut path = Vec::new();
        if self.find_loop(f, &mut path) { path } else { Vec::new() }
    }
    fn find_loop(&mut self, f: Type, path: &mut Vec<Type>) -> bool {
        let l = self.fun(f).extended;
        for i in 0..l.len() {
            let c = self.constructor(self.at(l, i));
            if c.is_null() {
                continue;
            }
            if let Some(at) = path.iter().position(|&x| x == c) {
                path.push(c);
                path.drain(..at);
                return true;
            }
            path.push(c);
            if self.find_loop(c, path) {
                return true;
            }
            path.pop();
        }
        false
    }

    fn note_dropped(&mut self, sub: Type, sup: Type) {
        let (a, b) = (self.record(sub), self.record(sup));
        if a.is_null() || b.is_null() {
            return;
        }
        let mut any = false;
        for k in self.own_keys(a) {
            let Some(name) = k.as_str() else { continue };
            if !self.has_property(b, k) {
                any = true;
                self.reg.dropped.insert(name.0);
            }
        }
        if any {
            for k in self.own_keys(b) {
                if let Some(name) = k.as_str() {
                    self.reg.of_supertypes.insert(name.0);
                }
            }
        }
    }
}
