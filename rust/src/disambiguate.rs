//! DisambiguateProperties: properties with one name on types that have nothing to do with each other
//! get different names.
//!
//! The types that own a property and those below them in the graph are united, for each property. The
//! new names have the number of a type in them, so types are numbered, connected and united in the
//! order in which Java does it.
use crate::accessors::{self, By, defined_by};
use crate::colors::{Color, INVALIDATING, KEEP_NAMES, standard};
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::program::Program;
use crate::token::Token::*;
use hashbrown::HashTable;
use rustc_hash::FxHashMap;
use std::collections::VecDeque;

const NONE: u32 = u32::MAX;

/// ColorGraphNode: a color without null and undefined, or a union of such.
struct Type {
    /// The color, or the first of a union.
    color: Color,
    /// Where the colors of a union are in `members`.
    members: (u32, u32),
    is_invalidating: bool,
    is_in_graph: bool,
    /// Of `edges`: the first and last that start here, and that end here.
    outgoing: (u32, u32),
    incoming: (u32, u32),
    /// Of `owned`: the properties that were used with it, or that it gets from those above.
    first: u32,
    last: u32,
    count: u32,
}

struct Edge {
    from: u32,
    to: u32,
    next_outgoing: u32,
    next_incoming: u32,
    /// The last property of `from` that `to` has got.
    done: u32,
}

/// That a type has a property, and an element of the union-find of that property.
struct Owned {
    ty: u32,
    property: u32,
    /// The next property of the type.
    next: u32,
    parent: u32,
    /// The type that stands for the set, if this is the root.
    element: u32,
    rank: u32,
}

struct Property {
    name: Str,
    /// The first type that must keep the name.
    original: u32,
    sets: u32,
    is_invalid: bool,
}

struct Graph<'a> {
    p: &'a Program,
    types: Vec<Type>,
    of_color: Vec<u32>,
    of_union: FxHashMap<Vec<Color>, u32>,
    members: Vec<Color>,
    /// The types of the graph, in order.
    order: Vec<u32>,
    edges: Vec<Edge>,
    owned: Vec<Owned>,
    /// Of `owned`, by type and property.
    index: HashTable<u32>,
    properties: Vec<Property>,
    of_name: Vec<u32>,
    /// The nodes with names of properties.
    uses: Vec<(Node, u32)>,
}

fn chain(first: u32, next: impl Fn(u32) -> u32) -> impl Iterator<Item = u32> {
    let mut e = first;
    std::iter::from_fn(move || {
        let this = e;
        (this != NONE).then(|| {
            e = next(this);
            this
        })
    })
}

fn hash(ty: u32, property: u32) -> u64 {
    (((ty as u64) << 32) | property as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(26)
}

impl Graph<'_> {
    // --- types

    /// ColorGraphNodeFactory.simplifyColor of a color that is no union.
    fn boxed(&self, c: Color) -> Color {
        let id = match c {
            Color::NULL | Color::NULL_OR_VOID => return Color::UNKNOWN,
            Color::BIGINT => standard::BIGINT_OBJECT,
            Color::BOOLEAN => standard::BOOLEAN_OBJECT,
            Color::NUMBER => standard::NUMBER_OBJECT,
            Color::STRING => standard::STRING_OBJECT,
            Color::SYMBOL => standard::SYMBOL_OBJECT,
            _ => return c,
        };
        self.p.colors.native(id)
    }
    fn type_of(&mut self, c: Color) -> u32 {
        let known = self.of_color[c.0 as usize];
        if known != NONE {
            return known;
        }
        let t = if c != Color::NULL && self.p.colors.is_union(c) {
            let all: Vec<Color> = self.p.colors.members(c).collect();
            self.union(&all)
        } else {
            let b = self.boxed(c);
            if self.of_color[b.0 as usize] == NONE {
                self.of_color[b.0 as usize] = self.new_type(&[b]);
            }
            self.of_color[b.0 as usize]
        };
        self.of_color[c.0 as usize] = t;
        t
    }
    fn union(&mut self, colors: &[Color]) -> u32 {
        let mut all: Vec<Color> = vec![];
        for &c in colors.iter().filter(|&&c| c != Color::NULL_OR_VOID || colors.len() == 1) {
            let c = self.boxed(c);
            if !all.contains(&c) {
                all.push(c);
            }
        }
        if let [c] = all[..] {
            return self.type_of(c);
        }
        let mut key = all.clone();
        key.sort_unstable();
        if let Some(&t) = self.of_union.get(&key) {
            return t;
        }
        let t = self.new_type(&all);
        self.of_union.insert(key, t);
        t
    }
    fn new_type(&mut self, colors: &[Color]) -> u32 {
        let start = self.members.len() as u32;
        if colors.len() > 1 {
            self.members.extend(colors);
        }
        self.types.push(Type {
            color: colors[0],
            members: (start, self.members.len() as u32),
            is_invalidating: colors.iter().any(|&c| self.p.colors.flags(c) & INVALIDATING != 0),
            is_in_graph: false,
            outgoing: (NONE, NONE),
            incoming: (NONE, NONE),
            first: NONE,
            last: NONE,
            count: 0,
        });
        self.types.len() as u32 - 1
    }
    fn members_of(&self, t: u32) -> &[Color] {
        let (start, end) = self.types[t as usize].members;
        &self.members[start as usize..end as usize]
    }

    // --- ColorFindPropertyReferences

    fn property(&mut self, name: Str) -> u32 {
        let i = &mut self.of_name[name.0 as usize];
        if *i == NONE {
            *i = self.properties.len() as u32;
            self.properties.push(Property { name, original: NONE, sets: 0, is_invalid: false });
        }
        *i
    }
    fn use_of(&mut self, n: Node, owner: Color, is_extern: bool) {
        let t = self.type_of(owner);
        self.use_with(n, t, is_extern || owner != Color::NULL && self.p.colors.flags(owner) & KEEP_NAMES != 0);
    }
    fn use_with(&mut self, n: Node, t: u32, keeps_name: bool) {
        let property = self.property(self.p.ast.string(n));
        let o = self.own(t, property);
        self.uses.push((n, o));
        if keeps_name {
            let x = &mut self.properties[property as usize];
            if x.original == NONE {
                x.original = o;
            }
            let first = x.original;
            self.unite(first, o);
        }
    }
    fn members_in(&mut self, n: Node, owner: Color, is_extern: bool) {
        let a = &self.p.ast;
        for c in a.children(n) {
            if matches!(a.token(c), STRING_KEY | MEMBER_FUNCTION_DEF | GETTER_DEF | SETTER_DEF)
                && !a.has(c, flag::QUOTED)
            {
                self.use_of(c, owner, is_extern);
            }
        }
    }
    fn find(&mut self, root: Node, is_extern: bool) {
        let a = &self.p.ast;
        let mut n = root;
        loop {
            while !a.first(n).is_null() {
                n = a.first(n);
            }
            loop {
                self.visit(a, n, is_extern);
                if n == root {
                    return;
                }
                let next = a.next(n);
                if !next.is_null() {
                    n = next;
                    break;
                }
                n = a.parent(n);
            }
        }
    }
    fn visit(&mut self, a: &Ast, n: Node, is_extern: bool) {
        let p = self.p;
        match a.token(n) {
            GETPROP | OPTCHAIN_GETPROP => self.use_of(n, p.color(a.first(n)), is_extern),
            OBJECTLIT => {
                let up = a.parent(n);
                if a.token(up) != CALL || defined_by(a, up) != Some(By::Properties) {
                    self.members_in(n, p.color(n), is_extern);
                }
            }
            CALL => {
                let f = a.first(n);
                if is_property_reflection(a, f) {
                    let name = a.next(f);
                    if !name.is_null() && a.token(name) == STRINGLIT {
                        let of = a.next(name);
                        self.use_of(name, if of.is_null() { Color::NULL } else { p.color(of) }, is_extern);
                    }
                } else if defined_by(a, n) == Some(By::Properties) {
                    let of = a.next(f);
                    if a.token(a.next(of)) == OBJECTLIT {
                        self.members_in(a.next(of), p.color(of), is_extern);
                    }
                }
            }
            FUNCTION => {
                let c = p.color(n);
                let makes_instances = |c| p.colors.instances(c).next().is_some();
                if c != Color::NULL && (makes_instances(c) || p.colors.members(c).any(makes_instances)) {
                    self.type_of(c);
                }
            }
            CLASS | OBJECT_PATTERN => p.unsupported(n, "after ES5"),
            _ => {}
        }
    }

    // --- the sets of types for each property

    /// The type has the property.
    fn own(&mut self, ty: u32, property: u32) -> u32 {
        let next = self.owned.len() as u32;
        let owned = &self.owned;
        let is = |&o: &u32| owned[o as usize].ty == ty && owned[o as usize].property == property;
        let rehash = |&o: &u32| hash(owned[o as usize].ty, owned[o as usize].property);
        match self.index.entry(hash(ty, property), is, rehash) {
            hashbrown::hash_table::Entry::Occupied(e) => return *e.get(),
            hashbrown::hash_table::Entry::Vacant(e) => e.insert(next),
        };
        self.owned.push(Owned { ty, property, next: NONE, parent: next, element: ty, rank: 0 });
        let t = &mut self.types[ty as usize];
        if t.last == NONE {
            t.first = next;
        } else {
            self.owned[t.last as usize].next = next;
        }
        t.last = next;
        t.count += 1;
        self.properties[property as usize].sets += 1;
        next
    }
    fn root(&mut self, mut o: u32) -> u32 {
        let mut root = o;
        while self.owned[root as usize].parent != root {
            root = self.owned[root as usize].parent;
        }
        while o != root {
            o = std::mem::replace(&mut self.owned[o as usize].parent, root);
        }
        root
    }
    /// StandardUnionFind.union: the type that stands for `a` stands for both.
    fn unite(&mut self, a: u32, b: u32) {
        let (a, b) = (self.root(a) as usize, self.root(b) as usize);
        if a == b {
            return;
        }
        self.properties[self.owned[a].property as usize].sets -= 1;
        let (ra, rb) = (self.owned[a].rank, self.owned[b].rank);
        if ra >= rb {
            self.owned[b].parent = a as u32;
            self.owned[a].rank += (ra == rb) as u32;
        } else {
            self.owned[a].parent = b as u32;
            self.owned[b].element = self.owned[a].element;
        }
    }

    // --- ColorGraphBuilder

    fn outgoing(&self, t: u32) -> impl Iterator<Item = u32> {
        chain(self.types[t as usize].outgoing.0, |e| self.edges[e as usize].next_outgoing)
    }
    fn incoming(&self, t: u32) -> impl Iterator<Item = u32> {
        chain(self.types[t as usize].incoming.0, |e| self.edges[e as usize].next_incoming)
    }
    /// connectSourceToDest.
    fn connect(&mut self, from: u32, to: u32) {
        if from == to {
            return;
        }
        // One of the two has few.
        let mut outgoing = self.outgoing(from);
        let mut incoming = self.incoming(to);
        loop {
            match (outgoing.next(), incoming.next()) {
                (Some(o), Some(i)) => {
                    if self.edges[o as usize].to == to || self.edges[i as usize].from == from {
                        return;
                    }
                }
                _ => break,
            }
        }
        drop((outgoing, incoming));
        let e = self.edges.len() as u32;
        self.edges.push(Edge { from, to, next_outgoing: NONE, next_incoming: NONE, done: NONE });
        let list = &mut self.types[from as usize].outgoing;
        let last = std::mem::replace(&mut list.1, e);
        if last == NONE { list.0 = e } else { self.edges[last as usize].next_outgoing = e }
        let list = &mut self.types[to as usize].incoming;
        let last = std::mem::replace(&mut list.1, e);
        if last == NONE { list.0 = e } else { self.edges[last as usize].next_incoming = e }
    }
    fn add_color(&mut self, c: Color) -> u32 {
        let t = self.type_of(c);
        self.add(t);
        t
    }
    fn add(&mut self, t: u32) {
        if std::mem::replace(&mut self.types[t as usize].is_in_graph, true) {
            return;
        }
        self.order.push(t);
        let members = self.members_of(t).to_vec();
        if !members.is_empty() {
            for c in members {
                let to = self.add_color(c);
                self.connect(t, to);
            }
            return;
        }
        let p = self.p;
        let c = self.types[t as usize].color;
        let mut is_top = true;
        for s in p.colors.supertypes(c) {
            is_top = false;
            let from = self.add_color(s);
            self.connect(from, t);
        }
        if is_top {
            self.connect(0, t);
        }
        for x in p.colors.prototypes(c).chain(p.colors.instances(c)) {
            self.add_color(x);
        }
    }
    /// connectUnionWithAncestors, with LowestCommonAncestorFinder: a type that is above all members of
    /// a union, and above no other such type, is above the union.
    fn connect_unions(&mut self) {
        const NOT_LOWEST: u32 = u32::MAX;
        let mut above = vec![0u32; self.types.len()];
        let mut touched: Vec<u32> = vec![];
        let mut queue = VecDeque::new();
        for i in 0..self.order.len() {
            let union = self.order[i];
            let mut roots: Vec<u32> = vec![];
            for c in self.members_of(union).to_vec() {
                let t = self.type_of(c);
                if !roots.contains(&t) {
                    roots.push(t);
                }
            }
            if roots.is_empty() {
                continue;
            }
            assert!(roots.len() < 32, "a union with too many members");
            let all = (1u32 << roots.len()) - 1;
            let mut paint = |above: &mut [u32], touched: &mut Vec<u32>, root: u32, color: u32| {
                queue.push_back(root);
                while let Some(t) = queue.pop_front() {
                    for e in self.incoming(t) {
                        let from = self.edges[e as usize].from;
                        let old = above[from as usize];
                        if from != root && old & color != color {
                            queue.push_back(from);
                            if old == 0 {
                                touched.push(from);
                            }
                            above[from as usize] = old | color;
                        }
                    }
                }
            };
            for (i, &r) in roots.iter().enumerate() {
                if above[r as usize] == 0 {
                    touched.push(r);
                }
                above[r as usize] |= 1 << i;
                paint(&mut above, &mut touched, r, 1 << i);
            }
            for i in 0..touched.len() {
                if above[touched[i] as usize] == all {
                    let t = touched[i];
                    paint(&mut above, &mut touched, t, NOT_LOWEST);
                }
            }
            for t in touched.drain(..) {
                if std::mem::take(&mut above[t as usize]) == all {
                    self.connect(t, union);
                }
            }
        }
    }

    // --- DisambiguateProperties

    /// registerOwnDeclaredProperties.
    fn own_declared(&mut self, count: usize) {
        let p = self.p;
        for t in 0..count as u32 {
            let x = &self.types[t as usize];
            if x.outgoing.0 == NONE || !self.members_of(t).is_empty() {
                continue;
            }
            for s in p.colors.properties(x.color) {
                let i = self.of_name[s.0 as usize];
                if i != NONE && !self.properties[i as usize].is_invalid {
                    self.own(t, i);
                }
            }
        }
    }

    /// invalidateBasedOnType: what is used with a type that has no such property keeps its name.
    fn invalidate(&mut self, count: usize) {
        fn mark(p: &Program, c: Color, by: u32, seen: &mut [u32], has: &mut [u32]) {
            if std::mem::replace(&mut seen[c.0 as usize], by) == by {
                return;
            }
            p.colors.properties(c).for_each(|s| has[s.0 as usize] = by);
            p.colors.supertypes(c).for_each(|s| mark(p, s, by, seen, has));
        }
        let mut has = vec![NONE; self.of_name.len()];
        let mut seen = vec![NONE; self.p.colors.len() + 1];
        for t in 0..count as u32 {
            let x = &self.types[t as usize];
            if x.first == NONE {
                continue;
            }
            let is_invalidating = x.is_invalidating;
            if !is_invalidating {
                let one = [x.color];
                let members = self.members_of(t);
                for &c in if members.is_empty() { &one[..] } else { members } {
                    mark(self.p, c, t, &mut seen, &mut has);
                }
            }
            let mut o = x.first;
            while o != NONE {
                let x = &mut self.properties[self.owned[o as usize].property as usize];
                x.is_invalid |= is_invalidating || has[x.name.0 as usize] != t;
                o = self.owned[o as usize].next;
            }
        }
    }

    /// ClusterPropagator, with FixedPointGraphTraversal: all types below have the properties too.
    fn propagate(&mut self) {
        let mut waits = vec![true; self.types.len()];
        let mut queue: VecDeque<u32> = self.order.iter().copied().collect();
        while let Some(t) = queue.pop_front() {
            waits[t as usize] = false;
            if self.types[t as usize].color == Color::TOP_OBJECT && self.members_of(t).is_empty() {
                continue;
            }
            let mut e = self.types[t as usize].outgoing.0;
            while e != NONE {
                let edge = &self.edges[e as usize];
                let (to, next) = (edge.to, edge.next_outgoing);
                // What came over this edge before is in one set already.
                let mut o = if edge.done == NONE {
                    self.types[t as usize].first
                } else {
                    self.owned[edge.done as usize].next
                };
                let before = self.types[to as usize].count;
                let mut done = edge.done;
                while o != NONE {
                    let x = &self.owned[o as usize];
                    let (property, next) = (x.property, x.next);
                    if !self.properties[property as usize].is_invalid {
                        let of = self.own(to, property);
                        self.unite(o, of);
                    }
                    done = o;
                    o = next;
                }
                self.edges[e as usize].done = done;
                if self.types[to as usize].count > before && !std::mem::replace(&mut waits[to as usize], true) {
                    queue.push_back(to);
                }
                e = next;
            }
        }
    }
}

/// isPropertyRenameFunction: JSCompiler_renameProperty and goog.reflect.objectProperty.
pub fn is_property_reflection(a: &Ast, f: Node) -> bool {
    let is = |n: Node, t, s: &[u8]| a.token(n) == t && a.names.get(a.string(n)) == s;
    match a.token(f) {
        NAME => is(f, NAME, b"JSCompiler_renameProperty") || is(f, NAME, b"goog$reflect$objectProperty"),
        GETPROP => {
            let of = a.first(f);
            is(f, GETPROP, b"objectProperty") && is(of, GETPROP, b"reflect") && is(a.first(of), NAME, b"goog")
        }
        _ => false,
    }
}

pub fn disambiguate(p: &mut Program) {
    let well_known = ["prototype", "constructor", "then"].map(|s| p.ast.names.add(s.as_bytes()));
    let mut g = Graph {
        p,
        types: vec![],
        of_color: vec![NONE; p.colors.len() + 1],
        of_union: FxHashMap::default(),
        members: vec![],
        order: vec![],
        edges: vec![],
        owned: vec![],
        index: HashTable::new(),
        properties: vec![],
        of_name: vec![NONE; p.ast.names.len()],
        uses: vec![],
    };
    g.type_of(Color::UNKNOWN);
    g.find(p.externs, true);
    g.find(p.js, false);
    for s in well_known {
        let i = g.property(s);
        g.properties[i as usize].is_invalid = true;
    }

    g.types[0].is_in_graph = true;
    g.order.push(0);
    for t in 0..g.types.len() as u32 {
        g.add(t);
    }
    g.connect_unions();
    let count = g.types.len();
    g.own_declared(count);
    g.invalidate(count);
    g.propagate();

    let mut new: Vec<(Node, Vec<u8>)> = vec![];
    let uses = std::mem::take(&mut g.uses);
    for (n, o) in uses {
        let x = &g.properties[g.owned[o as usize].property as usize];
        if x.is_invalid || x.sets <= 1 {
            continue;
        }
        let (name, original) = (x.name, x.original);
        let root = g.root(o);
        if original == NONE || g.root(original) != root {
            let start = format!("JSC${}_", g.owned[root as usize].element);
            new.push((n, [start.as_bytes(), p.ast.names.get(name)].concat()));
        }
    }
    for (n, name) in new {
        let name = p.ast.names.add(&name);
        p.ast.set_string(n, name);
        p.changed(n);
    }
    accessors::gather(p);
}
