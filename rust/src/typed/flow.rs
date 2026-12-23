//! LinkedFlowScope: what the variables are known to be at a point of the program.
//!
//! In Java it is a persistent map from scopes to persistent maps from names to slots, all of them
//! objects. Here each variable that gets a type in the function at hand has a number, and the
//! types of eight variables are one block of 32 bytes. Blocks are never changed once another state
//! can see them; a state with more than eight variables is a tree of blocks with eight branches.
//! The next function starts with the same memory again.
use crate::names::Str;
use crate::types::{Scope, Type, Types};

/// A state with the scope that names are looked up from. The first number: the block at the top,
/// the height of the tree from bit 28 on, and whether it comes from code that is never reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Flow {
    map: u32,
    pub scope: Scope,
}

const BOTTOM: u32 = 1 << 31;
const HEIGHT: u32 = 28;
const BLOCK: u32 = (1 << HEIGHT) - 1;

impl Flow {
    pub fn is_from_bottom(self) -> bool {
        self.map & BOTTOM != 0
    }
}

#[derive(Clone, Copy)]
struct Slot {
    /// 0: a name without a variable, `scope` and `name` are the key.
    var: u32,
    scope: Scope,
    name: Str,
    /// The next one of the same scope, or `NONE`.
    next: u32,
}

const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Default)]
struct OfScope {
    first: u32,
    run: u32,
}

#[derive(Default)]
pub struct Flows {
    blocks: Vec<[u32; 8]>,
    slots: Vec<Slot>,
    /// The slot of a variable. It counts only if the slot is of the variable.
    of_var: Vec<u32>,
    of_scope: Vec<OfScope>,
    loose: Vec<u32>,
    /// The last run that came to a scope.
    visited: Vec<u32>,
    run: u32,
    /// The scope that Java makes of the root of each function for states that are not reached.
    pub bottom_scope: Scope,
    /// The scope of the function, the static block or the program.
    pub container: Scope,
}

impl Flows {
    pub fn start(&mut self, container: Scope) {
        self.blocks.clear();
        self.blocks.push([0; 8]);
        self.slots.clear();
        self.loose.clear();
        self.run += 1;
        self.container = container;
    }
    /// Whether this is the first time in this function that the scope is asked for.
    pub fn is_new(&mut self, s: Scope) -> bool {
        if self.visited.len() <= s.0 as usize {
            self.visited.resize(s.0 as usize + 1, 0);
        }
        std::mem::replace(&mut self.visited[s.0 as usize], self.run) != self.run
    }
    pub fn bottom(&self) -> Flow {
        Flow { map: BOTTOM, scope: self.bottom_scope }
    }
    pub fn entry(&self) -> Flow {
        Flow { map: 0, scope: self.container }
    }
    fn function_scope(&self, f: Flow) -> Scope {
        if f.is_from_bottom() { self.bottom_scope } else { self.container }
    }
    pub fn memory(&self) -> usize {
        32 * self.blocks.capacity() + 16 * self.slots.capacity() + 4 * self.of_var.capacity()
            + 8 * self.of_scope.capacity()
    }

    // --- blocks

    fn get(&self, map: u32, slot: u32) -> Type {
        let mut h = map >> HEIGHT & 7;
        if slot >> (3 * (h + 1)) != 0 {
            return Type::NULL;
        }
        let mut b = map & BLOCK;
        while h > 0 {
            b = self.blocks[b as usize][(slot >> (3 * h) & 7) as usize];
            h -= 1;
        }
        Type(self.blocks[b as usize][(slot & 7) as usize])
    }
    /// The block is not kept if it is empty, and changed in place if it is one of the last
    /// change, which starts at `fresh`.
    fn put(&mut self, of: u32, fresh: u32, b: [u32; 8]) -> u32 {
        if b == [0; 8] {
            return 0;
        }
        if of >= fresh {
            self.blocks[of as usize] = b;
            return of;
        }
        self.blocks.push(b);
        let i = self.blocks.len() as u32 - 1;
        assert!(i < BLOCK, "a function with too many states");
        i
    }
    fn set_in(&mut self, block: u32, h: u32, slot: u32, ty: Type, fresh: u32) -> u32 {
        let mut b = self.blocks[block as usize];
        let i = (slot >> (3 * h) & 7) as usize;
        b[i] = if h == 0 { ty.0 } else { self.set_in(b[i], h - 1, slot, ty, fresh) };
        self.put(block, fresh, b)
    }
    fn set(&mut self, map: u32, slot: u32, ty: Type, fresh: u32) -> u32 {
        let map = self.grow(map, slot);
        let h = map >> HEIGHT & 7;
        self.set_in(map & BLOCK, h, slot, ty, fresh) | map & !BLOCK
    }
    fn grow(&mut self, mut map: u32, slot: u32) -> u32 {
        while slot >> (3 * ((map >> HEIGHT & 7) + 1)) != 0 {
            map = self.raise(map);
        }
        map
    }
    fn raise(&mut self, map: u32) -> u32 {
        let block = map & BLOCK;
        let block = self.put(0, NONE, [block, 0, 0, 0, 0, 0, 0, 0]);
        block | (map & !BLOCK) + (1 << HEIGHT)
    }

    // --- slots

    fn new_slot(&mut self, var: u32, scope: Scope, name: Str) -> u32 {
        let i = self.slots.len() as u32;
        let at = scope.0 as usize;
        if self.of_scope.len() <= at {
            self.of_scope.resize(at + 1, OfScope::default());
        }
        let s = &mut self.of_scope[at];
        let next = if s.run == self.run { s.first } else { NONE };
        *s = OfScope { first: i, run: self.run };
        self.slots.push(Slot { var, scope, name, next });
        i
    }
    fn slot_of_var(&self, v: u32) -> Option<u32> {
        let i = *self.of_var.get(v as usize)?;
        self.slots.get(i as usize).is_some_and(|s| s.var == v).then_some(i)
    }
    fn loose_slot(&self, scope: Scope, name: Str) -> Option<u32> {
        self.loose.iter().copied().find(|&i| {
            let s = &self.slots[i as usize];
            s.scope == scope && s.name == name
        })
    }
    fn make_slot_of_var(&mut self, v: u32, scope: Scope, name: Str) -> u32 {
        if let Some(i) = self.slot_of_var(v) {
            return i;
        }
        let i = self.new_slot(v, scope, name);
        if self.of_var.len() <= v as usize {
            self.of_var.resize(v as usize + 1, 0);
        }
        self.of_var[v as usize] = i;
        i
    }

    /// What the state itself says of the variable, or null.
    pub fn of_var(&self, f: Flow, v: u32) -> Type {
        self.slot_of_var(v).map_or(Type::NULL, |i| self.get(f.map, i))
    }
    fn no_scope_clears(&self, s: Scope) -> bool {
        self.of_scope.get(s.0 as usize).is_none_or(|x| x.run != self.run)
    }
    fn clear_scope(&mut self, map: &mut u32, s: Scope, fresh: u32) {
        if self.no_scope_clears(s) || *map & BLOCK == 0 {
            return;
        }
        let mut i = self.of_scope[s.0 as usize].first;
        while i != NONE {
            if !self.get(*map, i).is_null() {
                *map = self.set(*map, i, Type::NULL, fresh);
            }
            i = self.slots[i as usize].next;
        }
    }
    /// trimScopes: without the variables of the scopes that are left on the way to `to`.
    fn trim(&mut self, t: &Types, f: Flow, to: Scope) -> u32 {
        let mut map = f.map;
        if f.scope == to || map & BLOCK == 0 {
            return map;
        }
        let depth = |mut s: Scope| {
            let mut d = 0;
            while !t.scope_parent(s).is_null() {
                s = t.scope_parent(s);
                d += 1;
            }
            d
        };
        let (mut a, mut b) = (f.scope, to);
        let (mut da, mut db) = (depth(a), depth(b));
        let fresh = self.blocks.len() as u32;
        while db > da {
            b = t.scope_parent(b);
            db -= 1;
        }
        while da > db {
            self.clear_scope(&mut map, a, fresh);
            a = t.scope_parent(a);
            da -= 1;
        }
        while a != b && !a.is_null() && !b.is_null() {
            self.clear_scope(&mut map, a, fresh);
            a = t.scope_parent(a);
            b = t.scope_parent(b);
        }
        map
    }
    pub fn with_scope(&mut self, t: &Types, f: Flow, to: Scope) -> Flow {
        Flow { map: self.trim(t, f, to), scope: to }
    }

    // --- joins and comparisons

    pub fn same(&self, t: &mut Types, a: Flow, b: Flow) -> bool {
        a.is_from_bottom() == b.is_from_bottom() && {
            let (mut x, mut y) = (a.map, b.map);
            if (x >> HEIGHT & 7) > (y >> HEIGHT & 7) {
                std::mem::swap(&mut x, &mut y);
            }
            let (h, top) = (x >> HEIGHT & 7, y >> HEIGHT & 7);
            let mut y = y & BLOCK;
            for _ in h..top {
                let [first, rest @ ..] = self.blocks[y as usize];
                if rest != [0; 7] {
                    return false;
                }
                y = first;
            }
            self.same_blocks(t, x & BLOCK, y, h)
        }
    }
    fn same_blocks(&self, t: &mut Types, a: u32, b: u32, h: u32) -> bool {
        if a == b {
            return true;
        }
        if a == 0 || b == 0 {
            return false;
        }
        for i in 0..8 {
            let (x, y) = (self.blocks[a as usize][i], self.blocks[b as usize][i]);
            let same = x == y
                || if h > 0 { self.same_blocks(t, x, y, h - 1) } else { x != 0 && y != 0 && t.similar(Type(x), Type(y)) };
            if !same {
                return false;
            }
        }
        true
    }
    pub fn join(&mut self, t: &mut Types, a: Flow, b: Flow) -> Flow {
        if a.map == b.map {
            return a; // Java keeps the scope of the first too.
        }
        let scope = if a.is_from_bottom() {
            b.scope
        } else if b.is_from_bottom() {
            a.scope
        } else {
            common_scope(t, a.scope, b.scope)
        };
        let bottom = a.map & b.map & BOTTOM;
        let (mut x, mut y) = (self.trim(t, a, scope), self.trim(t, b, scope));
        while (x >> HEIGHT & 7) < (y >> HEIGHT & 7) {
            x = self.raise(x);
        }
        while (y >> HEIGHT & 7) < (x >> HEIGHT & 7) {
            y = self.raise(y);
        }
        let h = x >> HEIGHT & 7;
        let known = (!a.is_from_bottom(), !b.is_from_bottom());
        let block = self.join_blocks(t, x & BLOCK, y & BLOCK, h, 0, known);
        Flow { map: block | h << HEIGHT | bottom, scope }
    }
    /// `known`: whether what a side does not have is what the variable was declared with. It is
    /// not for code that is never reached.
    fn join_blocks(&mut self, t: &mut Types, a: u32, b: u32, h: u32, first: u32, known: (bool, bool)) -> u32 {
        if a == b {
            return a;
        }
        let (x, y) = (self.blocks[a as usize], self.blocks[b as usize]);
        let mut r = x;
        for i in 0..8 {
            if x[i] == y[i] {
                continue;
            }
            let at = first << 3 | i as u32;
            r[i] = if h > 0 {
                self.join_blocks(t, x[i], y[i], h - 1, at, known)
            } else if y[i] == 0 {
                if known.1 { self.join_declared(t, Type(x[i]), at).0 } else { x[i] }
            } else if x[i] == 0 {
                if known.0 { self.join_declared(t, Type(y[i]), at).0 } else { y[i] }
            } else {
                t.join(Type(x[i]), Type(y[i])).0
            };
        }
        if r == x {
            a
        } else if r == y {
            b
        } else {
            self.put(0, NONE, r)
        }
    }
    fn join_declared(&self, t: &mut Types, ty: Type, slot: u32) -> Type {
        let s = self.slots[slot as usize];
        let v = if s.var != 0 { s.var } else { t.find(s.scope, s.name) };
        let declared = if v == 0 { Type::NULL } else { t.var(v).ty };
        if declared.is_null() || declared == ty { ty } else { t.join(ty, declared) }
    }

    // --- names

    /// getOverlayScopeForName: the scope a name belongs to.
    fn owner(&self, t: &mut Types, f: Flow, name: Str) -> Scope {
        let root = t.ast.names.parts(name).map_or(name, |p| p.root);
        let v = t.find(f.scope, root);
        if v != 0 { t.var(v).scope } else { self.function_scope(f) }
    }
    /// getSlot: the variable, and its type if this state has one of its own.
    pub fn look_up(&self, t: &mut Types, f: Flow, name: Str) -> (u32, Type) {
        let v = t.find(f.scope, name);
        if v != 0 {
            let own = self.of_var(f, v);
            if own.is_null() && !self.loose.is_empty() {
                let i = self.loose_slot(t.var(v).scope, name);
                return (v, i.map_or(own, |i| self.get(f.map, i)));
            }
            return (v, own);
        }
        if self.loose.is_empty() {
            return (0, Type::NULL);
        }
        let of = self.owner(t, f, name);
        (0, self.loose_slot(of, name).map_or(Type::NULL, |i| self.get(f.map, i)))
    }
    /// inferSlotType. `v` is what the name stands for, or 0.
    pub fn infer(&mut self, t: &mut Types, f: Flow, v: u32, name: Str, ty: Type) -> Flow {
        debug_assert!(!ty.is_null());
        let dotted = v == 0 || t.ast.names.parts(name).is_some();
        let owner = if dotted { self.owner(t, f, name) } else { t.var(v).scope };
        let slot = if v != 0 && t.var(v).scope == owner {
            self.make_slot_of_var(v, owner, name)
        } else if let Some(i) = self.loose_slot(owner, name) {
            i
        } else {
            let i = self.new_slot(0, owner, name);
            self.loose.push(i);
            i
        };
        if self.get(f.map, slot) == ty {
            return f;
        }
        let fresh = NONE;
        Flow { map: self.set(f.map, slot, ty, fresh), scope: f.scope }
    }
    /// inferQualifiedSlot. The name is of a GETPROP or of the key of an object.
    pub fn infer_qualified(
        &mut self,
        t: &mut Types,
        f: Flow,
        node: crate::node::Node,
        name: Str,
        [bottom, ty]: [Type; 2],
        declared: bool,
    ) -> Flow {
        if t.scope_parent(self.function_scope(f)).is_null() {
            return f;
        }
        let mut v = t.find(f.scope, name);
        if v == 0 {
            let root = t.ast.names.parts(name).map_or(name, |p| p.root);
            let r = t.find(f.scope, root);
            let of = if r != 0 { t.var(r).scope } else { t.global_scope(f.scope) };
            v = t.declare(of, name, node, bottom, !declared);
        }
        let known = t.var(v).ty;
        if !t.var(v).inferred {
            if known.is_null() || !t.is_subtype(ty, known) || t.is_subtype(known, ty) || t.equal(ty, known) {
                return f;
            }
        } else if !known.is_null() && !t.is_subtype(ty, known) {
            let ty = t.join(known, ty);
            t.var_mut(v).ty = ty;
        }
        self.infer(t, f, v, name, ty)
    }
}

/// getCommonParent.
fn common_scope(t: &Types, a: Scope, b: Scope) -> Scope {
    if a == b {
        return a;
    }
    let mut x = a;
    while !x.is_null() {
        let mut y = b;
        while !y.is_null() {
            if x == y {
                return x;
            }
            y = t.scope_parent(y);
        }
        x = t.scope_parent(x);
    }
    unreachable!("two scopes of one program")
}
