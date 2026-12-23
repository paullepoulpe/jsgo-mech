//! Colors: what is left of the types for the optimizations. Two types with one name have one color.
//!
//! JSTypeReconserializer and ColorPool in one step: Java writes the colors as protocol buffers and
//! reads them back. A color is a number; all lists of all colors are in one array. What a union has
//! is asked from its members, not stored.
use crate::farm;
use crate::names::{Names, Str};
use crate::proto::fields;
use hashbrown::{HashMap, HashSet};
use rustc_hash::FxBuildHasher;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord, Default)]
pub struct Color(pub u32);

impl Color {
    pub const NULL: Color = Color(0);
    pub const UNKNOWN: Color = Color(1);
    pub const BOOLEAN: Color = Color(2);
    pub const STRING: Color = Color(3);
    pub const NUMBER: Color = Color(4);
    pub const NULL_OR_VOID: Color = Color(5);
    pub const SYMBOL: Color = Color(6);
    pub const BIGINT: Color = Color(7);
    pub const TOP_OBJECT: Color = Color(8);
    pub const TOP_FUNCTION: Color = Color(9);
    pub const GBIGINT: Color = Color(10);
    pub fn is_null(self) -> bool {
        self.0 == 0
    }
    pub fn is_primitive(self) -> bool {
        (2..=7).contains(&self.0) || self == Color::GBIGINT
    }
}

/// The ids of UNKNOWN to GBIGINT.
const AXIOMATIC: [u64; 10] = [
    0, 0x126812ee, 0x8c4d8f65, 0xd081722c, 0x22b49f69, 0x759f2066, 0x234eb61a, 0x889b6838, 0x283b5838, 0xaaae3678,
];

/// StandardColors.
pub mod standard {
    pub const ARGUMENTS: u64 = 0x1939a66d;
    pub const ARRAY: u64 = 0x79d4a603;
    pub const READONLY_ARRAY: u64 = 0x5627ffb0;
    pub const GENERATOR: u64 = 0x9bb1303f;
    pub const I_TEMPLATE_ARRAY: u64 = 0x46ab3f0e;
    pub const ITERATOR: u64 = 0x417ed2ab;
    pub const ASYNC_ITERATOR_ITERABLE: u64 = 0xcb382e0a;
    pub const PROMISE: u64 = 0x39581abf;
    pub const ARRAY_PROTOTYPE: u64 = 0x64c23e6d334e56f7;
    pub const READONLY_ARRAY_PROTOTYPE: u64 = 0x3589d35cec22a47f;
    pub const I_TEMPLATE_ARRAY_PROTOTYPE: u64 = 0x7a40cd76f33e9198;
    pub const MAP: u64 = 0x33a2e1724e099aa4;
    pub const MAP_PROTOTYPE: u64 = 0x6d01d1a4e84831d6;
    pub const READONLY_MAP: u64 = 0x03a6d92ab09bc918;
    pub const READONLY_MAP_PROTOTYPE: u64 = 0x158c76decaa1fa9e;
    pub const SET: u64 = 0x4e48c8722ab53ebd;
    pub const SET_PROTOTYPE: u64 = 0xfe841a0bed231439;
    pub const READONLY_SET: u64 = 0x30860b55852d1f9d;
    pub const READONLY_SET_PROTOTYPE: u64 = 0x8d0f691546b43933;
    pub const BIGINT_OBJECT: u64 = 0xa9d9ad6d;
    pub const BOOLEAN_OBJECT: u64 = 0x9205dc06;
    pub const NUMBER_OBJECT: u64 = 0x34ba2fb1;
    pub const STRING_OBJECT: u64 = 0x186008a9;
    pub const SYMBOL_OBJECT: u64 = 0x5e514f7e;
    pub const ALL: [u64; 24] = [
        BIGINT_OBJECT,
        BOOLEAN_OBJECT,
        NUMBER_OBJECT,
        STRING_OBJECT,
        SYMBOL_OBJECT,
        ARRAY,
        ARRAY_PROTOTYPE,
        READONLY_ARRAY,
        READONLY_ARRAY_PROTOTYPE,
        ARGUMENTS,
        ASYNC_ITERATOR_ITERABLE,
        GENERATOR,
        I_TEMPLATE_ARRAY,
        I_TEMPLATE_ARRAY_PROTOTYPE,
        ITERATOR,
        MAP,
        MAP_PROTOTYPE,
        READONLY_MAP,
        READONLY_MAP_PROTOTYPE,
        SET,
        SET_PROTOTYPE,
        READONLY_SET,
        READONLY_SET_PROTOTYPE,
        PROMISE,
    ];
}

mod flag {
    pub const INVALIDATING: u32 = 1;
    pub const KEEP_NAMES: u32 = 2;
    pub const CONSTRUCTOR: u32 = 4;
    pub const CLOSURE_ASSERT: u32 = 8;
}
pub use flag::*;

/// The lists of a color, in the order they have in the array.
const INSTANCES: usize = 0;
const PROTOTYPES: usize = 1;
const PROPERTIES: usize = 2;
const MEMBERS: usize = 3;
const SUPERTYPES: usize = 4;

struct Info {
    id: u64,
    flags: u32,
    /// Where the lists start; the next color starts where the last one ends.
    lists: [u32; 5],
}

pub struct Colors {
    infos: Vec<Info>,
    data: Vec<u32>,
    by_id: HashMap<u64, Color, FxBuildHasher>,
}

impl Colors {
    pub fn len(&self) -> usize {
        self.infos.len() - 1
    }
    pub fn is_empty(&self) -> bool {
        false
    }
    pub fn memory(&self) -> usize {
        self.infos.capacity() * size_of::<Info>() + self.data.capacity() * 4 + self.by_id.capacity() * 16
    }
    pub fn id(&self, c: Color) -> u64 {
        self.infos[c.0 as usize].id
    }
    /// One of `standard`.
    pub fn native(&self, id: u64) -> Color {
        self.by_id[&id]
    }
    /// Color.createUnion.
    pub fn union(&mut self, of: &[Color]) -> Color {
        let mut members: Vec<Color> = vec![];
        for &c in of {
            if self.is_union(c) { members.extend(self.members(c)) } else { members.push(c) }
        }
        members.sort_unstable();
        members.dedup();
        if let [c] = members[..] {
            return c;
        }
        let id = union_id(&mut members.iter().map(|&c| self.id(c)).collect::<Vec<_>>());
        let new = Color(self.infos.len() as u32 - 1);
        let c = *self.by_id.entry(id).or_insert(new);
        if c == new {
            let start = self.data.len() as u32;
            self.data.extend(members.iter().map(|c| c.0));
            let end = self.data.len() as u32;
            self.infos.pop();
            self.infos.push(Info { id, flags: 0, lists: [start, start, start, start, end] });
            self.infos.push(Info { id: 0, flags: 0, lists: [end; 5] });
        }
        c
    }
    fn list(&self, c: Color, which: usize) -> &[u32] {
        let i = c.0 as usize;
        let end = if which < SUPERTYPES { self.infos[i].lists[which + 1] } else { self.infos[i + 1].lists[0] };
        &self.data[self.infos[i].lists[which] as usize..end as usize]
    }
    pub fn is_union(&self, c: Color) -> bool {
        !self.list(c, MEMBERS).is_empty()
    }
    pub fn members(&self, c: Color) -> impl Iterator<Item = Color> {
        self.list(c, MEMBERS).iter().map(|&c| Color(c))
    }
    /// Of a color that is no union.
    pub fn instances(&self, c: Color) -> impl Iterator<Item = Color> {
        self.list(c, INSTANCES).iter().map(|&c| Color(c))
    }
    /// Of a color that is no union.
    pub fn prototypes(&self, c: Color) -> impl Iterator<Item = Color> {
        self.list(c, PROTOTYPES).iter().map(|&c| Color(c))
    }
    /// The own properties of a color that is no union.
    pub fn properties(&self, c: Color) -> impl Iterator<Item = Str> {
        self.list(c, PROPERTIES).iter().map(|&s| Str(s))
    }
    /// getDisambiguationSupertypes.
    pub fn supertypes(&self, c: Color) -> impl Iterator<Item = Color> {
        self.list(c, SUPERTYPES).iter().map(|&c| Color(c))
    }
    /// The flags of a color; those of a union come from its members.
    pub fn flags(&self, c: Color) -> u32 {
        if !self.is_union(c) {
            return self.infos[c.0 as usize].flags;
        }
        let (mut any, mut all) = (0, u32::MAX);
        for m in self.members(c) {
            any |= self.infos[m.0 as usize].flags;
            all &= self.infos[m.0 as usize].flags;
        }
        any & (INVALIDATING | KEEP_NAMES) | all & (CONSTRUCTOR | CLOSURE_ASSERT)
    }
    pub fn is_invalidating(&self, c: Color) -> bool {
        self.flags(c) & INVALIDATING != 0
    }
}

/// ColorId.union. The ids get sorted.
pub fn union_id(ids: &mut [u64]) -> u64 {
    // Java compares them as signed numbers.
    ids.sort_unstable_by_key(|&i| i as i64);
    farm::hash(&ids.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<_>>())
}

/// Collects the lists of all colors in any order.
pub struct ColorsBuilder {
    ids: Vec<(u64, u32)>,
    by_id: HashMap<u64, Color, FxBuildHasher>,
    entries: Vec<(u32, u32)>,
    seen: HashSet<(u32, u32), FxBuildHasher>,
    /// The colors of each shard of the libraries, by their numbers there.
    pub shards: Vec<Vec<Color>>,
}

impl ColorsBuilder {
    /// With the colors that always are, and those of the runtime libraries.
    pub fn new(names: &mut Names, libraries: &[u8]) -> ColorsBuilder {
        let mut b = ColorsBuilder {
            ids: vec![(0, 0)],
            by_id: HashMap::default(),
            entries: vec![],
            seen: HashSet::default(),
            shards: vec![],
        };
        for id in AXIOMATIC {
            b.color(id);
        }
        for c in [Color::UNKNOWN, Color::TOP_OBJECT, Color::TOP_FUNCTION] {
            b.flag(c, INVALIDATING);
        }
        for (_, ast) in fields(libraries).filter(|f| f.0 == 1) {
            let (mut types, mut strings) = (&[][..], &[][..]);
            for (k, v) in fields(ast.bytes()) {
                match k {
                    1 => types = v.bytes(),
                    2 => strings = v.bytes(),
                    _ => {}
                }
            }
            b.shard(names, types, strings);
        }
        b
    }
    pub fn color(&mut self, id: u64) -> Color {
        let next = Color(self.ids.len() as u32);
        let c = *self.by_id.entry(id).or_insert(next);
        if c == next {
            self.ids.push((id, 0));
        }
        c
    }
    pub fn id(&self, c: Color) -> u64 {
        self.ids[c.0 as usize].0
    }
    pub fn flag(&mut self, c: Color, flags: u32) {
        self.ids[c.0 as usize].1 |= flags;
    }
    fn put(&mut self, c: Color, which: usize, value: u32) {
        let e = (c.0 * 5 + which as u32, value);
        if self.seen.insert(e) {
            self.entries.push(e);
        }
    }
    pub fn instance(&mut self, c: Color, x: Color) {
        self.put(c, INSTANCES, x.0);
    }
    pub fn prototype(&mut self, c: Color, x: Color) {
        self.put(c, PROTOTYPES, x.0);
    }
    pub fn property(&mut self, c: Color, x: Str) {
        self.put(c, PROPERTIES, x.0);
    }
    pub fn member(&mut self, c: Color, x: Color) {
        self.put(c, MEMBERS, x.0);
    }
    pub fn supertype(&mut self, c: Color, x: Color) {
        self.put(c, SUPERTYPES, x.0);
    }

    /// One TypePool of a file with a typed tree.
    fn shard(&mut self, names: &mut Names, types: &[u8], strings: &[u8]) {
        let strings: Vec<&[u8]> = fields(strings).filter(|f| f.0 == 1).map(|f| f.1.bytes()).collect();
        let protos: Vec<_> = fields(types)
            .filter(|f| f.0 == 1)
            .map(|f| fields(f.1.bytes()).next().map(|(k, v)| (k, v.bytes())).expect("a kind"))
            .collect();
        let mut ids: Vec<u64> = AXIOMATIC.to_vec();
        for &(kind, p) in &protos {
            let id = fields(p).find(|f| kind == 2 && f.0 == 3).map_or(&[][..], |f| f.1.bytes());
            ids.push(id.iter().fold(0, |n, &b| n << 8 | b as u64));
        }
        for (i, &(kind, p)) in protos.iter().enumerate() {
            if kind == 4 {
                let members = fields(p).flat_map(|f| f.1.numbers());
                ids[i + AXIOMATIC.len()] = union_id(&mut members.map(|m| ids[m as usize]).collect::<Vec<_>>());
            }
        }
        let colors: Vec<Color> = ids.iter().map(|&id| self.color(id)).collect();
        for (i, (kind, p)) in protos.into_iter().enumerate() {
            let c = colors[i + AXIOMATIC.len()];
            for (k, v) in fields(p) {
                if kind == 4 {
                    v.numbers().for_each(|m| self.member(c, colors[m as usize]));
                    continue;
                }
                match k {
                    2 if v.number() != 0 => self.flag(c, INVALIDATING),
                    4 if v.number() != 0 => self.flag(c, KEEP_NAMES),
                    5 => v.numbers().for_each(|x| self.instance(c, colors[x as usize])),
                    6 => v.numbers().for_each(|x| self.prototype(c, colors[x as usize])),
                    7 if v.number() != 0 => self.flag(c, CONSTRUCTOR),
                    8 => v.numbers().for_each(|x| {
                        let name = if x == 0 { &[][..] } else { strings[x as usize - 1] };
                        let name = names.add(name);
                        self.property(c, name);
                    }),
                    9 if v.number() != 0 => self.flag(c, CLOSURE_ASSERT),
                    _ => {}
                }
            }
        }
        for (_, e) in fields(types).filter(|f| f.0 == 2) {
            let mut edge = [0; 2];
            fields(e.bytes()).for_each(|(k, v)| edge[k as usize - 1] = v.number() as usize);
            self.supertype(colors[edge[0]], colors[edge[1]]);
        }
        self.shards.push(colors);
    }

    pub fn build(mut self) -> Colors {
        for id in standard::ALL {
            self.color(id);
        }
        drop(self.seen);
        self.entries.sort_by_key(|e| e.0);
        let mut infos = Vec::with_capacity(self.ids.len() + 1);
        let mut at = 0;
        for (i, &(id, flags)) in self.ids.iter().enumerate() {
            let lists = std::array::from_fn(|which| {
                while self.entries.get(at).is_some_and(|e| e.0 < (i * 5 + which) as u32) {
                    at += 1;
                }
                at as u32
            });
            infos.push(Info { id, flags, lists });
        }
        infos.push(Info { id: 0, flags: 0, lists: [self.entries.len() as u32; 5] });
        Colors { infos, data: self.entries.iter().map(|e| e.1).collect(), by_id: self.by_id }
    }
}
