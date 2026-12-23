//! GlobalNamespace: the names a.b.c that start in the global scope, how often each is set and read
//! and where, and whether its properties can become variables of their own.
//!
//! A name is the one it is a property of and one word, so that no strings a.b.c are made. A name has
//! 64 bytes and a use 16; the uses of a name are a ring in one array. After Normalize a name says what variable it
//! is, so `of_normalized` needs no scopes. Not in it: names of modules, which are gone when this is needed; files
//! that are only type summaries.
use crate::chunks::{Chunk, Chunks};
use crate::jsdoc::{Doc, bit, prop};
use crate::names::{Names, Str};
use crate::node::{Ast, Node, flag};
use crate::token::Token::{self, *};
use crate::util::{is_assignment, is_js_identifier};
use crate::walk::{Found, Visitor, Walk};
use hashbrown::HashTable;
use rustc_hash::FxHashMap;

/// NameProp.
pub mod kind {
    pub const IS_DECLARED: u16 = 1 << 0;
    pub const IS_PROVIDED: u16 = 1 << 2;
    pub const HAS_OWN_PROPERTY: u16 = 1 << 3;
    pub const IS_EXTERN: u16 = 1 << 4;
    pub const CONSTRUCTOR_TYPE: u16 = 1 << 5;
    pub const INTERFACE_TYPE: u16 = 1 << 6;
    pub const ENUM_TYPE: u16 = 1 << 7;
    pub const NOT_A_TYPE: u16 = 1 << 8;
    pub const CLASS: u16 = 1 << 9;
    pub const OBJECTLIT: u16 = 1 << 10;
    pub const FUNCTION: u16 = 1 << 11;
    pub const GET_SET: u16 = 1 << 12;
    pub const OTHER_OBJECT: u16 = 1 << 13;
    pub const TYPES: u16 = CONSTRUCTOR_TYPE | INTERFACE_TYPE | ENUM_TYPE | NOT_A_TYPE;
    pub const VALUES: u16 = CLASS | OBJECTLIT | FUNCTION | GET_SET | OTHER_OBJECT;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Use {
    #[default]
    SetFromGlobal,
    SetFromLocal,
    GetAndSetFromGlobal,
    GetAndSetFromLocal,
    PrototypeGet,
    AliasingGet,
    DirectGet,
    CallGet,
    DeleteProp,
    SubclassingGet,
}

impl Use {
    pub fn is_set(self) -> bool {
        self.is_set_from_global() || matches!(self, Use::SetFromLocal | Use::GetAndSetFromLocal)
    }
    pub fn is_set_from_global(self) -> bool {
        matches!(self, Use::SetFromGlobal | Use::GetAndSetFromGlobal)
    }
    pub fn is_twin(self) -> bool {
        matches!(self, Use::GetAndSetFromGlobal | Use::GetAndSetFromLocal)
    }
}

#[derive(Clone, Copy, Default)]
pub struct Ref {
    /// Null for a use that is gone.
    pub node: Node,
    /// The next use of the name; of the last one, the first.
    next: u32,
    pub place: Place,
    pub what: Use,
}

/// The chunk, and what matters of the scope.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Place(u32);
impl Place {
    const IN_BLOCK: u32 = 1;
    const IN_FUNCTION: u32 = 2;
    pub fn chunk(self) -> Chunk {
        Chunk(self.0 >> 2)
    }
    /// Whether it is outside of functions.
    pub fn is_hoisted_to_global(self) -> bool {
        self.0 & Self::IN_FUNCTION == 0
    }
    /// Whether it is not in a block either.
    pub fn is_global(self) -> bool {
        self.0 & 3 == 0
    }
}

/// 0 is no name, no use and no comment.
#[derive(Clone, Copy, Default)]
pub struct Name {
    /// The last word.
    pub base: Str,
    pub parent: u32,
    last_ref: u32,
    last_property: u32,
    next_property: u32,
    pub declaration: u32,
    pub initialization: u32,
    doc: u32,
    stub_doc: u32,
    pub global_sets: u32,
    pub local_sets: u32,
    pub aliasing_gets: u32,
    pub total_gets: u32,
    pub call_gets: u32,
    pub subclassing_gets: u16,
    pub deletes: u16,
    local_no_collapse: u16,
    pub kind: u16,
}
impl Name {
    pub fn has_no_properties(&self) -> bool {
        self.last_property == 0
    }
}
const _: () = assert!(size_of::<Name>() == 64 && size_of::<Ref>() == 16);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Inline {
    Completely,
    ButKeepDeclaration,
    /// Some uses are in a chunk that does not come after the one of the declaration.
    UnlessChunkMissing,
    DoNot,
}

#[derive(Default)]
pub struct Globals {
    pub names: Vec<Name>,
    pub refs: Vec<Ref>,
    /// By parent and last word: these two and the number.
    table: HashTable<[u32; 3]>,
    /// Classes and constructors may be asked for the static properties of their superclass.
    pub static_inheritance: bool,
    spreads: FxHashMap<Node, bool>,
}

impl Globals {
    /// `root` is the root of the program with its externs.
    pub fn new(a: &mut Ast, root: Node, static_inheritance: bool) -> Globals {
        let k = Known {
            goog: a.names.add(b"goog"),
            provide: a.names.add(b"provide"),
            has_own: a.names.add(b"hasOwnProperty"),
            is_enumerable: a.names.add(b"propertyIsEnumerable"),
        };
        let mut g = Globals { static_inheritance, ..Globals::default() };
        g.names.push(Name::default());
        g.refs.push(Ref::default());
        let js = a.last(root);
        let mut b = Build { g, k, js, is_extern: true, owner: (Node::NULL, Owner::None) };
        Walk::new(a).run(root, &mut b);
        b.g
    }

    /// Of the program without the externs.
    pub fn of_normalized(a: &mut Ast, js: Node, chunks: &Chunks, static_inheritance: bool) -> Normalized {
        let k = Known {
            goog: Str(0),
            provide: Str(0),
            has_own: a.names.add(b"hasOwnProperty"),
            is_enumerable: a.names.add(b"propertyIsEnumerable"),
        };
        let mut g = Globals { static_inheritance, ..Globals::default() };
        g.names.push(Name::default());
        g.refs.push(Ref::default());
        let mut variables = vec![];
        global_variables(a, js, &mut variables);
        let mut is_variable = vec![false; a.names.len()];
        variables.iter().for_each(|s| is_variable[s.0 as usize] = true);
        let b = Build { g, k, js, is_extern: false, owner: (Node::NULL, Owner::None) };
        let mut n = Normalized { b, is_variable };
        let mut script = a.first(js);
        while !script.is_null() {
            let file = a.files.partition_point(|f| f.base <= a.place(script)[0]) - 1;
            n.scan(a, script, Place(chunks.of_file(file).0 << 2));
            script = a.next(script);
        }
        n
    }

    /// The property `base` of a name, or with 0 for the name the global one.
    pub fn child(&self, parent: u32, base: Str) -> u32 {
        self.table.find(hash(parent, base), |x| x[0] == parent && x[1] == base.0).map_or(0, |x| x[2])
    }
    pub fn find(&self, names: &mut Names, name: Str) -> u32 {
        let Some(p) = names.parts(name) else { return self.child(0, name) };
        let owner = self.find(names, p.owner);
        if owner == 0 { 0 } else { self.child(owner, p.last) }
    }
    /// getFullName.
    pub fn full_name(&self, names: &mut Names, n: u32) -> Str {
        let x = self.name(n);
        if x.parent == 0 {
            return x.base;
        }
        let owner = self.full_name(names, x.parent);
        names.join(owner, x.base)
    }
    pub fn name(&self, n: u32) -> &Name {
        &self.names[n as usize]
    }
    pub fn at(&self, r: u32) -> Ref {
        self.refs[r as usize]
    }
    pub fn refs_of(&self, n: u32) -> impl Iterator<Item = u32> {
        ring(self.names[n as usize].last_ref, |r| self.refs[r as usize].next)
            .filter(|&r| !self.refs[r as usize].node.is_null())
    }
    pub fn properties(&self, n: u32) -> impl Iterator<Item = u32> {
        ring(self.names[n as usize].last_property, |p| self.names[p as usize].next_property)
    }

    fn get_or_create(&mut self, parent: u32, base: Str, is_extern: bool) -> u32 {
        let old = self.child(parent, base);
        if old != 0 {
            return old;
        }
        let n = self.names.len() as u32;
        let mut new = Name { base, parent, kind: kind::NOT_A_TYPE | kind::OTHER_OBJECT, ..Name::default() };
        if is_extern {
            new.kind |= kind::IS_EXTERN;
        }
        if parent != 0 {
            let last = std::mem::replace(&mut self.names[parent as usize].last_property, n);
            new.next_property = n;
            if last != 0 {
                new.next_property = std::mem::replace(&mut self.names[last as usize].next_property, n);
            }
        }
        self.names.push(new);
        self.table.insert_unique(hash(parent, base), [parent, base.0, n], |x| hash(x[0], Str(x[1])));
        n
    }

    fn add_ref(&mut self, a: &Ast, n: u32, node: Node, place: Place, what: Use) {
        let r = self.refs.len() as u32;
        let last = std::mem::replace(&mut self.names[n as usize].last_ref, r);
        let next = if last == 0 { r } else { std::mem::replace(&mut self.refs[last as usize].next, r) };
        self.refs.push(Ref { node, next, place, what });
        let x = &mut self.names[n as usize];
        match what {
            Use::GetAndSetFromGlobal | Use::SetFromGlobal => {
                if x.declaration == 0 {
                    x.declaration = r;
                }
                if x.initialization == 0 && !is_uninitialized(a, node) {
                    x.initialization = r;
                }
                if x.doc == 0 {
                    x.doc = declaration_doc(a, node).map_or(0, |d| d.0 + 1);
                }
                x.global_sets += 1;
            }
            Use::GetAndSetFromLocal | Use::SetFromLocal => {
                x.local_sets += 1;
                if a.best_doc(node).is_some_and(|d| a.docs.has(d, bit::NOCOLLAPSE)) {
                    x.local_no_collapse = x.local_no_collapse.saturating_add(1);
                }
            }
            Use::PrototypeGet | Use::DirectGet => {
                if x.stub_doc == 0 && a.token(node) == GETPROP && a.token(a.parent(node)) == EXPR_RESULT {
                    x.stub_doc = a.doc(node).map_or(0, |d| d.0 + 1);
                }
                x.total_gets += 1;
            }
            Use::AliasingGet => {}
            Use::CallGet => {
                x.call_gets += 1;
                x.total_gets += 1;
            }
            Use::DeleteProp => x.deletes = x.deletes.saturating_add(1),
            Use::SubclassingGet => {
                x.subclassing_gets = x.subclassing_gets.saturating_add(1);
                x.total_gets += 1;
            }
        }
        if what.is_twin() || what == Use::AliasingGet {
            x.aliasing_gets += 1;
            x.total_gets += 1;
        }
    }

    /// removeRef.
    pub fn remove_ref(&mut self, a: &Ast, n: u32, r: u32) {
        let Ref { node, what, .. } = self.at(r);
        self.refs[r as usize].node = Node::NULL;
        if self.name(n).declaration == r {
            let new = self.refs_of(n).find(|&r| self.at(r).what == Use::SetFromGlobal).unwrap_or(0);
            self.names[n as usize].declaration = new;
        }
        let x = &mut self.names[n as usize];
        match what {
            Use::GetAndSetFromGlobal | Use::SetFromGlobal => x.global_sets -= 1,
            Use::GetAndSetFromLocal | Use::SetFromLocal => {
                x.local_sets -= 1;
                if a.best_doc(node).is_some_and(|d| a.docs.has(d, bit::NOCOLLAPSE)) {
                    x.local_no_collapse -= 1;
                }
            }
            Use::PrototypeGet | Use::DirectGet => x.total_gets -= 1,
            Use::AliasingGet => {}
            Use::CallGet => {
                x.call_gets -= 1;
                x.total_gets -= 1;
            }
            Use::DeleteProp => x.deletes -= 1,
            Use::SubclassingGet => {
                x.subclassing_gets -= 1;
                x.total_gets -= 1;
            }
        }
        if what.is_twin() || what == Use::AliasingGet {
            x.aliasing_gets -= 1;
            x.total_gets -= 1;
        }
    }
    /// updateRefNode; the uses keep their order here, which nothing sees.
    pub fn move_ref(&mut self, r: u32, node: Node) {
        self.refs[r as usize].node = node;
    }
    /// addAliasingGetClonedFromDeclaration.
    pub fn add_aliasing_get(&mut self, a: &Ast, n: u32, node: Node) {
        let place = self.at(self.name(n).declaration).place;
        self.add_ref(a, n, node, place, Use::AliasingGet);
    }

    // --- what can be done with a name

    /// getJSDocInfo.
    pub fn doc(&self, n: u32) -> Option<Doc> {
        let x = self.name(n);
        let d = if x.doc != 0 { x.doc } else { x.stub_doc };
        d.checked_sub(1).map(Doc)
    }
    fn is(&self, n: u32, kinds: u16) -> bool {
        self.name(n).kind & kinds != 0
    }
    pub fn no_collapse(&self, a: &Ast, n: u32) -> bool {
        self.doc(n).is_some_and(|d| a.docs.has(d, bit::NOCOLLAPSE))
    }
    pub fn total_sets(&self, n: u32) -> u32 {
        self.name(n).global_sets + self.name(n).local_sets
    }
    /// calculateInlinability.
    pub fn inlinability(&mut self, a: &Ast, n: u32) -> Inline {
        let x = *self.name(n);
        let one = x.global_sets == 1 || x.global_sets == 2 && is_uninitialized(a, self.at(x.declaration).node);
        if self.is(n, kind::IS_EXTERN) || !one || x.local_sets != 0 {
            return Inline::DoNot;
        }
        let r = self.can_collapse_or_inline(a, n);
        if x.deletes != 0 { Inline::DoNot } else { r }
    }
    /// calculateInlinability in a program with chunks.
    pub fn inlinability_in(&mut self, a: &Ast, chunks: &Chunks, n: u32) -> Inline {
        let r = self.inlinability(a, n);
        if matches!(r, Inline::DoNot | Inline::UnlessChunkMissing) {
            return r;
        }
        let first = self.first_chunk(n);
        let is_missing = |r: Ref| {
            let c = r.place.chunk();
            !r.what.is_set_from_global() && c != first && !chunks.depends_on(c, first)
        };
        if self.refs_of(n).any(|r| is_missing(self.at(r))) { Inline::UnlessChunkMissing } else { r }
    }
    /// The chunk of the first value.
    pub fn first_chunk(&self, n: u32) -> Chunk {
        let x = self.name(n);
        self.at(if x.initialization != 0 { x.initialization } else { x.declaration }).place.chunk()
    }
    /// The name that the node n is, or 0.
    pub fn find_node(&self, a: &Ast, n: Node) -> u32 {
        match a.token(n) {
            NAME => self.child(0, a.string(n)),
            GETPROP => match self.find_node(a, a.first(n)) {
                0 => 0,
                owner => self.child(owner, a.string(n)),
            },
            _ => 0,
        }
    }
    pub fn is_getter(&self, n: u32) -> bool {
        self.is(n, kind::GET_SET)
    }
    pub fn can_collapse(&mut self, a: &Ast, n: u32) -> bool {
        self.can_collapse_or_inline(a, n) != Inline::DoNot
    }
    /// canCollapseUnannotatedChildNames.
    pub fn can_collapse_properties(&mut self, a: &Ast, n: u32) -> bool {
        self.properties_inlinability(a, n) != Inline::DoNot
    }
    pub fn can_eliminate(&mut self, a: &Ast, n: u32) -> bool {
        if !self.can_collapse_properties(a, n) || self.name(n).total_gets > 0 {
            return false;
        }
        let last = self.name(n).last_property;
        let mut p = last;
        while p != 0 {
            p = self.name(p).next_property;
            if !self.can_collapse(a, p) {
                return false;
            }
            if p == last {
                break;
            }
        }
        true
    }
    pub fn needs_stub(&self, a: &Ast, n: u32) -> bool {
        let x = self.name(n);
        x.global_sets == 0 && x.local_sets > 0 && x.local_no_collapse == 0 && !self.no_collapse(a, n)
    }
    pub fn should_keep_keys(&self, a: &Ast, n: u32) -> bool {
        self.is(n, kind::OBJECTLIT) && (self.name(n).aliasing_gets > 0 || self.no_collapse(a, n))
    }
    pub fn is_simple_stub(&self, a: &Ast, n: u32) -> bool {
        let mut all = self.refs_of(n);
        let Some(r) = all.next() else { return false };
        all.next().is_none() && a.token(a.parent(self.at(r).node)) == EXPR_RESULT
    }

    fn by_type(&self, n: u32) -> Inline {
        if self.is(n, kind::NOT_A_TYPE) { Inline::DoNot } else { Inline::ButKeepDeclaration }
    }

    /// canCollapseOrInline.
    fn can_collapse_or_inline(&mut self, a: &Ast, n: u32) -> Inline {
        let x = *self.name(n);
        if self.is(n, kind::IS_EXTERN | kind::GET_SET)
            || x.deletes > 0
            || self.no_collapse(a, n)
            || self.names_super_or_class(a, n)
            || self.is_conversion(a, n)
            || self.is_unsafe_in_literal(a, n)
        {
            return Inline::DoNot;
        }
        let is_unchanged = x.global_sets + x.local_sets > 0 && x.local_no_collapse == 0;
        let parent = if x.parent == 0 { Inline::Completely } else { self.properties_inlinability(a, x.parent) };
        match parent {
            Inline::Completely if is_unchanged => Inline::Completely,
            Inline::ButKeepDeclaration if self.is(n, kind::NOT_A_TYPE) => {
                if is_unchanged { parent } else { Inline::DoNot }
            }
            _ => self.by_type(n),
        }
    }

    /// canCollapseOrInlineChildNames.
    fn properties_inlinability(&mut self, a: &Ast, n: u32) -> Inline {
        let x = *self.name(n);
        if self.is(n, kind::OTHER_OBJECT | kind::GET_SET | kind::HAS_OWN_PROPERTY)
            || x.global_sets != 1
            || x.local_sets != 0
            || x.deletes != 0
            || self.at(x.declaration).what.is_twin()
            || self.no_collapse(a, n)
            || is_within_loop(a, self.at(x.declaration).node)
            || self.may_be_inherited_from(a, n)
        {
            return Inline::DoNot;
        }
        if x.parent != 0 && self.should_keep_keys(a, x.parent) || x.aliasing_gets > 0 {
            return self.by_type(n);
        }
        if x.parent == 0 {
            return Inline::Completely;
        }
        match self.properties_inlinability(a, x.parent) {
            Inline::DoNot => self.by_type(n),
            r => r,
        }
    }

    /// valueImplicitlySupportsAliasing.
    fn may_be_inherited_from(&self, a: &Ast, n: u32) -> bool {
        self.static_inheritance
            && (self.is(n, kind::CLASS)
                || self.is(n, kind::FUNCTION)
                    && self.doc(n).is_some_and(|d| a.docs.has(d, bit::CONSTRUCTOR | bit::INTERFACE)))
    }

    /// isToStringValueOfInObjectLiteral.
    fn is_conversion(&self, a: &Ast, n: u32) -> bool {
        let p = self.name(n).parent;
        self.is(n, kind::FUNCTION) && p != 0 && self.is(p, kind::OBJECTLIT) && {
            matches!(a.names.get(self.name(n).base), b"toString" | b"valueOf")
        }
    }

    /// referencesSuperOrInnerClassName.
    fn names_super_or_class(&self, a: &Ast, n: u32) -> bool {
        let r = self.name(n).declaration;
        if r == 0 {
            return false;
        }
        let member = self.at(r).node;
        if !a.has(member, flag::STATIC_MEMBER) || a.token(a.parent(member)) != CLASS_MEMBERS {
            return false;
        }
        let value = a.first(member);
        let body = if a.token(member) == MEMBER_FIELD_DEF { value } else { a.last(value) };
        if !body.is_null() && a.children(body).any(|c| uses_super(a, c)) {
            return true;
        }
        let class = a.grandparent(member);
        let name = a.first(class);
        !a.is_declaration(class) && a.token(name) != EMPTY && uses_name(a, member, a.string(name))
    }

    /// In an object literal: a later `...x` can replace it, or the literal is not always the value.
    fn is_unsafe_in_literal(&mut self, a: &Ast, n: u32) -> bool {
        let r = self.name(n).declaration;
        if r == 0 {
            return false;
        }
        let at = self.at(r).node;
        let mut literal = a.parent(at);
        if a.token(literal) != OBJECTLIT {
            return false;
        }
        let has_spread =
            *self.spreads.entry(literal).or_insert_with(|| a.children(literal).any(|c| is_spread(a.token(c))));
        if has_spread {
            let mut c = at;
            while !c.is_null() {
                if is_spread(a.token(c)) {
                    return true;
                }
                c = a.next(c);
            }
        }
        while a.token(a.grandparent(literal)) == OBJECTLIT {
            literal = a.grandparent(literal);
        }
        let (mut c, mut p) = (literal, a.parent(literal));
        while !p.is_null() && !a.parent(p).is_null() && !a.is_statement(p) {
            if matches!(a.token(p), OR | HOOK | AND) && a.first(p) != c {
                return true;
            }
            (c, p) = (p, a.parent(p));
        }
        false
    }
}

fn hash(parent: u32, base: Str) -> u64 {
    let x = ((parent as u64) << 32 | base.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^ x >> 32
}

fn is_spread(t: Token) -> bool {
    matches!(t, OBJECT_SPREAD | ITER_SPREAD)
}

fn ring(last: u32, next: impl Fn(u32) -> u32) -> impl Iterator<Item = u32> {
    let mut at = last;
    let mut ends = last == 0;
    std::iter::from_fn(move || {
        if ends {
            return None;
        }
        at = next(at);
        ends = at == last;
        Some(at)
    })
}

/// isUninitializedDeclaration.
pub fn is_uninitialized(a: &Ast, n: Node) -> bool {
    a.token(n) == NAME && a.is_name_declaration(a.parent(n)) && a.first(n).is_null()
}

pub fn is_within_loop(a: &Ast, n: Node) -> bool {
    let mut p = a.parent(n);
    while !p.is_null() {
        match a.token(p) {
            FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | DO | WHILE => return true,
            FUNCTION => return false,
            _ => p = a.parent(p),
        }
    }
    false
}

fn uses_super(a: &Ast, n: Node) -> bool {
    a.token(n) == SUPER || a.token(n) != CLASS && a.children(n).any(|c| uses_super(a, c))
}
fn uses_name(a: &Ast, n: Node, name: Str) -> bool {
    a.token(n) == NAME && a.string(n) == name || a.children(n).any(|c| uses_name(a, c, name))
}

/// getDocInfoForDeclaration.
fn declaration_doc(a: &Ast, n: Node) -> Option<Doc> {
    let p = a.parent(n);
    match a.token(p) {
        FUNCTION | ASSIGN | CLASS => a.doc(p),
        VAR | LET | CONST => a.doc(if a.first(p) == n { p } else { n }),
        OBJECTLIT | CLASS_MEMBERS => a.doc(n),
        _ => None,
    }
}

/// getClassesDefinedByCall is not null.
pub fn defines_class(a: &Ast, n: Node) -> bool {
    let f = a.first(n);
    let first = a.next(f);
    let second = if first.is_null() { first } else { a.next(first) };
    if second.is_null() || !matches!(a.token(f), NAME | GETPROP) {
        return false;
    }
    let s = a.names.get(a.string(f));
    let is_name = a.token(f) == NAME;
    let last = if is_name { s.iter().rposition(|&c| c == b'$').map_or(&[][..], |i| &s[i + 1..]) } else { s };
    let strip = |n: Node| {
        if a.token(n) == GETPROP && a.string(n) == Names::PROTOTYPE { a.first(n) } else { n }
    };
    match last {
        b"inherits" => {
            let by_jscomp = if is_name {
                s == b"$jscomp$inherits"
            } else {
                a.token(a.first(f)) == NAME && a.names.get(a.string(a.first(f))) == b"$jscomp"
            };
            by_jscomp && a.next(second).is_null() && a.is_qualified_name(first) && a.is_qualified_name(second)
                || a.is_unscoped_name(first) && a.is_unscoped_name(second)
        }
        b"mixin" => a.is_unscoped_name(strip(first)) && a.is_unscoped_name(strip(second)),
        _ => false,
    }
}

/// getSingletonGetterClassName is not empty.
pub fn adds_singleton_getter(a: &Ast, n: Node) -> bool {
    let f = a.first(n);
    if !matches!(a.token(f), NAME | GETPROP) || a.child_count(n) != 2 {
        return false;
    }
    let s = a.names.get(a.string(f));
    let is = if a.token(f) == NAME {
        s == b"goog$addSingletonGetter"
    } else {
        s == b"addSingletonGetter" && a.token(a.first(f)) == NAME && a.names.get(a.string(a.first(f))) == b"goog"
    };
    is && a.is_qualified_name(a.next(f))
}

/// getRValueOfLValue.
pub fn value_of_target(a: &Ast, n: Node) -> Node {
    let p = a.parent(n);
    match a.token(p) {
        DESTRUCTURING_LHS => a.next(n),
        VAR | LET | CONST | OBJECTLIT | CLASS_MEMBERS => a.last(n),
        FUNCTION | CLASS => p,
        t if is_assignment(t) => a.next(n),
        _ => Node::NULL,
    }
}

/// The names of the global variables of a program that is normalized.
pub fn global_variables(a: &Ast, n: Node, out: &mut Vec<Str>) {
    global_names(a, n, &mut |n| out.push(a.string(n)));
}
/// The nodes that declare them.
pub fn global_names(a: &Ast, n: Node, out: &mut impl FnMut(Node)) {
    for c in a.children(n) {
        match a.token(c) {
            VAR | LET | CONST => {
                a.children(c).filter(|&x| a.token(x) == NAME).for_each(&mut *out);
            }
            FUNCTION | CLASS if a.token(n) == SCRIPT => out(a.first(c)),
            SCRIPT | BLOCK | FOR | FOR_IN | FOR_OF | DO | WHILE | WITH | IF | LABEL | TRY | CATCH | SWITCH
            | SWITCH_BODY | CASE | DEFAULT_CASE => global_names(a, c, out),
            _ => {}
        }
    }
}

/// What the walk knows about the place it is at.
trait At {
    fn ast(&mut self) -> &mut Ast;
    fn place(&self) -> Place;
    /// Whether the name is a global variable; None if there is no variable.
    fn is_global_variable(&self, name: Str) -> Option<bool>;
}
impl At for Walk<'_> {
    fn ast(&mut self) -> &mut Ast {
        self.ast
    }
    fn place(&self) -> Place {
        let mut s = self.scope;
        while s != 0 {
            let r = self.scopes[s as usize].root;
            if self.ast.token(r) == FUNCTION || self.ast.is_function_block(r) || self.ast.is_static_block(r) {
                return Place(Place::IN_FUNCTION);
            }
            s = self.scopes[s as usize].parent;
        }
        Place(if self.scope == 0 { 0 } else { Place::IN_BLOCK })
    }
    fn is_global_variable(&self, name: Str) -> Option<bool> {
        match self.var(name) {
            Found::Var(v) => Some(self.vars[v as usize].scope == 0),
            Found::Nothing => None,
            _ => Some(false),
        }
    }
}
struct Flat<'a> {
    ast: &'a mut Ast,
    place: Place,
    is_variable: &'a [bool],
}
impl At for Flat<'_> {
    fn ast(&mut self) -> &mut Ast {
        self.ast
    }
    fn place(&self) -> Place {
        self.place
    }
    fn is_global_variable(&self, name: Str) -> Option<bool> {
        Some(self.is_variable.get(name.0 as usize).is_some_and(|&x| x))
    }
}

/// Of a program that is normalized; can be told of new nodes.
pub struct Normalized {
    b: Build,
    /// By name.
    is_variable: Vec<bool>,
}
impl std::ops::Deref for Normalized {
    type Target = Globals;
    fn deref(&self) -> &Globals {
        &self.b.g
    }
}
impl std::ops::DerefMut for Normalized {
    fn deref_mut(&mut self) -> &mut Globals {
        &mut self.b.g
    }
}
impl Normalized {
    pub fn is_global(&self, name: Str) -> bool {
        self.is_variable.get(name.0 as usize).is_some_and(|&x| x)
    }
    fn scan(&mut self, ast: &mut Ast, n: Node, place: Place) {
        self.b.collect(&mut Flat { ast, place, is_variable: &self.is_variable }, n);
        let is_function = ast.token(n) == FUNCTION;
        let inside = match place.0 & 3 {
            _ if is_function => place.0 | Place::IN_FUNCTION,
            0 if ast.creates_block_scope(n) => place.0 | Place::IN_BLOCK,
            _ => place.0,
        };
        let mut c = ast.first(n);
        if is_function && ast.is_declaration(n) {
            self.scan(ast, c, place);
            c = ast.next(c);
        }
        while !c.is_null() {
            self.scan(ast, c, Place(inside));
            c = ast.next(c);
        }
    }
    /// scanNewNodes.
    pub fn add_node(&mut self, ast: &mut Ast, mut n: Node, place: Place) {
        if !ast.is_qualified_name(n) && !ast.may_be_object_key(n) {
            return;
        }
        while matches!(ast.token(n), NAME | GETPROP) && ast.token(ast.parent(n)) == GETPROP {
            n = ast.parent(n);
        }
        self.b.owner.0 = Node::NULL;
        self.b.collect(&mut Flat { ast, place, is_variable: &self.is_variable }, n);
    }
}

struct Known {
    goog: Str,
    provide: Str,
    has_own: Str,
    is_enumerable: Str,
}

struct Build {
    g: Globals,
    k: Known,
    js: Node,
    is_extern: bool,
    /// The object literal or class that was asked for last, and what its keys belong to.
    owner: (Node, Owner),
}

#[derive(Clone, Copy)]
enum Owner {
    /// It has no name.
    None,
    /// A local name, or something of a prototype: the keys do not count.
    Other,
    Name(Str),
    Global(u32),
}

impl Visitor for Build {
    fn should_traverse(&mut self, w: &mut Walk, n: Node) -> bool {
        self.collect(w, n);
        true
    }
    fn visit(&mut self, _: &mut Walk, _: Node) {}
}

fn value_kind(a: &Ast, n: Node) -> u16 {
    match a.token(n) {
        CLASS => kind::CLASS,
        OBJECTLIT => kind::OBJECTLIT,
        FUNCTION => kind::FUNCTION,
        OR => value_kind(a, a.last(n)),
        HOOK => match value_kind(a, a.second(n)) {
            kind::OTHER_OBJECT => value_kind(a, a.last(n)),
            t => t,
        },
        _ => kind::OTHER_OBJECT,
    }
}

impl Build {
    fn collect(&mut self, w: &mut impl At, n: Node) {
        match w.ast().token(n) {
            NAME | GETPROP => self.name_or_property(w, n),
            OPTCHAIN_GETPROP => self.own_property_call(w.ast(), n),
            STRING_KEY | GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF | MEMBER_FIELD_DEF => self.key(w, n),
            CALL if self.k.goog != Str(0) => {
                let p = w.ast().parent(n);
                if w.ast().token(p) == EXPR_RESULT {
                    self.provide(w.ast(), n)
                }
            }
            ROOT if n == self.js => self.is_extern = false,
            _ => {}
        }
    }
    fn create(&mut self, names: &mut Names, name: Str) -> u32 {
        let (parent, base) = match names.parts(name) {
            None => (0, name),
            Some(p) => (self.create(names, p.owner), p.last),
        };
        self.g.get_or_create(parent, base, self.is_extern)
    }

    fn provide(&mut self, a: &mut Ast, n: Node) {
        let name = a.second(n);
        if name.is_null()
            || a.token(name) != STRINGLIT
            || !a.is_qualified_as(a.first(n), &[self.k.provide, self.k.goog])
        {
            return;
        }
        let name = a.string(name);
        let mut x = self.create(&mut a.names, name);
        while x != 0 {
            self.g.names[x as usize].kind |= kind::IS_PROVIDED;
            x = self.g.name(x).parent;
        }
    }

    fn own_property_call(&mut self, a: &mut Ast, n: Node) {
        if a.string(n) != self.k.has_own && a.string(n) != self.k.is_enumerable {
            return;
        }
        let p = a.parent(n);
        if matches!(a.token(p), CALL | OPTCHAIN_CALL)
            && a.first(p) == n
            && a.child_count(p) == 2
            && a.is_qualified_name(a.first(n))
        {
            let name = a.qualified_name(a.first(n));
            let x = self.create(&mut a.names, name);
            self.g.names[x as usize].kind |= kind::HAS_OWN_PROPERTY;
        }
    }

    /// Whether the name is one of the global scope, or of a goog.provide.
    fn is_global(&self, w: &impl At, name: Str) -> bool {
        w.is_global_variable(name).unwrap_or_else(|| {
            let x = self.g.child(0, name);
            x != 0 && self.g.is(x, kind::IS_PROVIDED)
        })
    }

    fn name_or_property(&mut self, w: &mut impl At, n: Node) {
        let a = w.ast();
        let p = a.parent(n);
        let pt = a.token(p);
        if pt == GETPROP {
            return;
        }
        if a.token(n) == GETPROP {
            self.own_property_call(a, n);
        }
        let mut root = n;
        // Where the first `.prototype` is, but if the name ends with one, that.
        let mut before = Node::NULL;
        while a.token(root) == GETPROP {
            if a.string(root) == Names::PROTOTYPE && (before.is_null() || a.first(n) != before) {
                before = a.first(root);
            }
            root = a.first(root);
        }
        let root = if a.token(root) == NAME { a.string(root) } else { Str(0) };
        // Most names are local ones.
        if root == Str(0) || !self.is_global(w, root) {
            return;
        }
        let place = w.place();
        let a = &*w.ast();
        let mut set = None;
        match pt {
            VAR | LET | CONST => {
                let value = a.first(n);
                set = Some(if value.is_null() { kind::OTHER_OBJECT } else { value_kind(a, value) });
            }
            ASSIGN if a.first(p) == n => set = Some(value_kind(a, a.next(n))),
            FUNCTION => {
                if a.is_function_expression(p) {
                    return;
                }
                set = Some(kind::FUNCTION);
            }
            CATCH | INC | DEC => set = Some(kind::OTHER_OBJECT),
            FOR_IN | FOR_OF | FOR_AWAIT_OF if a.first(p) == n => set = Some(kind::OTHER_OBJECT),
            CLASS if a.first(p) == n => set = Some(kind::CLASS),
            STRING_KEY | ARRAY_PATTERN | DEFAULT_VALUE | COMPUTED_PROP | ITER_REST | OBJECT_REST => {
                if a.token(n) == NAME && a.is_lhs_by_destructuring(n) {
                    set = Some(kind::OTHER_OBJECT);
                }
            }
            t if is_assignment(t) && a.first(p) == n => set = Some(kind::OTHER_OBJECT),
            _ => {}
        }
        if !before.is_null() {
            let x = self.name_of(a, before);
            return self.g.add_ref(a, x, before, place, Use::PrototypeGet);
        }
        let x = self.name_of(a, n);
        self.add(w, n, x, set);
    }

    fn name_of(&mut self, a: &Ast, n: Node) -> u32 {
        let owner = if a.token(n) == GETPROP { self.name_of(a, a.first(n)) } else { 0 };
        self.g.get_or_create(owner, a.string(n), self.is_extern)
    }

    fn key(&mut self, w: &mut impl At, n: Node) {
        let a = w.ast();
        let p = a.parent(n);
        let pt = a.token(p);
        let t = a.token(n);
        if t == STRING_KEY && pt == OBJECT_PATTERN {
            let up = a.parent(p);
            let value = if matches!(a.token(up), ASSIGN | DESTRUCTURING_LHS) { a.second(up) } else { Node::NULL };
            if value.is_null() || !a.is_qualified_name(value) {
                return;
            }
            let owner = a.qualified_name(value);
            let name = a.names.join(owner, a.string(n));
            return self.key_of(w, n, name, None);
        }
        let set = match t {
            STRING_KEY if pt != OBJECTLIT => return,
            STRING_KEY => value_kind(a, a.first(n)),
            _ if pt == CLASS_MEMBERS && !a.has(n, flag::STATIC_MEMBER) => return,
            MEMBER_FUNCTION_DEF => kind::FUNCTION,
            MEMBER_FIELD_DEF => kind::OTHER_OBJECT,
            _ => kind::GET_SET,
        };
        // All keys of a literal have one owner.
        if self.owner.0 != p {
            let name = if pt == CLASS_MEMBERS {
                a.name_of(a.parent(p))
            } else {
                let owner = a.best_lvalue(p);
                a.best_lvalue_name(owner)
            };
            let root = w.ast().names.parts(name).map_or(name, |p| p.root);
            let owner = if name == Str(0) {
                Owner::None
            } else if !self.is_global(w, root) || has_prototype(&mut w.ast().names, name) {
                Owner::Other
            } else {
                Owner::Name(name)
            };
            self.owner = (p, owner);
        }
        let a = w.ast();
        let base = a.string(n);
        if !matches!(self.owner.1, Owner::None) && (pt == CLASS_MEMBERS || is_js_identifier(a.names.get(base))) {
            if base == Names::PROTOTYPE {
                return;
            }
            if let Owner::Name(name) = self.owner.1 {
                self.owner.1 = Owner::Global(self.create(&mut a.names, name));
            }
            if let Owner::Global(owner) = self.owner.1 {
                let x = self.g.get_or_create(owner, base, self.is_extern);
                self.add(w, n, x, Some(set));
            }
            return;
        }
        let call = a.parent(p);
        if t == STRING_KEY && is_define_properties(a, call) {
            let of = a.second(call);
            if a.is_qualified_name(of) {
                let owner = a.qualified_name(of);
                let name = a.names.join(owner, base);
                self.key_of(w, n, name, Some(kind::GET_SET));
            }
        }
    }

    /// A STRING_KEY whose name does not come from the literal around it.
    fn key_of(&mut self, w: &mut impl At, n: Node, name: Str, set: Option<u16>) {
        let root = w.ast().names.parts(name).map_or(name, |p| p.root);
        if self.is_global(w, root) && !has_prototype(&mut w.ast().names, name) {
            let x = self.create(&mut w.ast().names, name);
            self.add(w, n, x, set);
        }
    }

    /// handleSetFromGlobal, handleSetFromLocal and handleGet.
    fn add(&mut self, w: &mut impl At, n: Node, x: u32, set: Option<u16>) {
        let place = w.place();
        let a = &*w.ast();
        let Some(value) = set else {
            let what = get(a, n, n);
            return self.g.add_ref(a, x, n, place, what);
        };
        let p = a.parent(n);
        let is_nested = a.token(p) == ASSIGN && a.token(a.parent(p)) != EXPR_RESULT;
        if !place.is_hoisted_to_global() {
            let what = if is_nested { Use::GetAndSetFromLocal } else { Use::SetFromLocal };
            return self.g.add_ref(a, x, n, place, what);
        }
        let k = &mut self.g.names[x as usize].kind;
        if *k & kind::GET_SET == 0 {
            *k = *k & !kind::VALUES | value;
        }
        if is_nested {
            return self.g.add_ref(a, x, n, place, Use::GetAndSetFromGlobal);
        }
        self.g.add_ref(a, x, n, place, Use::SetFromGlobal);
        let declared = declared_kind(a, n);
        let x = &mut self.g.names[x as usize];
        x.kind = x.kind & !kind::TYPES | declared;
        if declared != kind::NOT_A_TYPE {
            let mut p = x.parent;
            while p != 0 {
                self.g.names[p as usize].kind |= kind::IS_DECLARED;
                p = self.g.name(p).parent;
            }
        }
    }
}

/// Whether a word of the name after the first is `prototype`.
fn has_prototype(names: &mut Names, mut name: Str) -> bool {
    while let Some(p) = names.parts(name) {
        if p.last == Names::PROTOTYPE {
            return true;
        }
        name = p.owner;
    }
    false
}

/// determineRefTypeForGet. `of` is the use, n what its value goes through.
fn get(a: &Ast, n: Node, of: Node) -> Use {
    let p = a.parent(n);
    match a.token(p) {
        EXPR_RESULT | IF | WHILE | FOR | INSTANCEOF | TYPEOF | VOID | NOT | BITNOT | POS | NEG | SHEQ | EQ | SHNE
        | NE | LT | LE | GT | GE | ADD | SUB | MUL | DIV | MOD | EXPONENT | BITAND | BITOR | BITXOR | LSH | RSH
        | URSH => Use::DirectGet,
        CALL | OPTCHAIN_CALL => {
            if a.first(p) == n {
                Use::CallGet
            } else if defines_class(a, p) || adds_singleton_getter(a, p) {
                Use::DirectGet
            } else {
                Use::AliasingGet
            }
        }
        NEW if a.first(p) == n => Use::DirectGet,
        CAST | OR | AND | COALESCE => get(a, p, of),
        NAME if n != of && a.is_name_of(of, a.string(p)) => Use::DirectGet,
        COMMA | HOOK => {
            if a.first(p) == n { Use::DirectGet } else { get(a, p, of) }
        }
        DELPROP => Use::DeleteProp,
        CLASS => Use::SubclassingGet,
        DESTRUCTURING_LHS | ASSIGN if a.first(p) != n && n != of => {
            let mut target = a.first(p);
            while a.token(target) == CAST {
                target = a.first(target);
            }
            if a.is_same_qualified_name(target, of) { Use::DirectGet } else { Use::AliasingGet }
        }
        _ => Use::AliasingGet,
    }
}

/// matchesQualifiedName, without a new string for the name of n.
fn is_name(a: &Ast, n: Node, name: &[u8]) -> bool {
    match a.token(n) {
        NAME => a.names.get(a.string(n)) == name,
        THIS => name == b"this",
        SUPER => name == b"super",
        GETPROP => name
            .strip_suffix(a.names.get(a.string(n)))
            .and_then(|s| s.strip_suffix(b"."))
            .is_some_and(|s| is_name(a, a.first(n), s)),
        _ => false,
    }
}

pub fn is_define_properties(a: &Ast, n: Node) -> bool {
    let f = a.first(n);
    if a.token(n) != CALL || a.child_count(n) != 3 || a.token(f) != GETPROP {
        return false;
    }
    let of = a.first(f);
    a.names.get(a.string(f)) == b"defineProperties"
        && match a.token(of) {
            NAME => a.names.get(a.string(of)) == b"Object",
            GETPROP => {
                is_name(a, of, b"$jscomp.global.Object") || is_name(a, of, b"$jscomp$global.Object")
            }
            _ => false,
        }
}

/// getDeclaredTypeKind.
fn declared_kind(a: &Ast, n: Node) -> u16 {
    let value = value_of_target(a, n);
    if value.is_null() {
        return kind::NOT_A_TYPE;
    }
    let t = a.token(value);
    if t == CLASS {
        return kind::CONSTRUCTOR_TYPE;
    }
    if !matches!(t, FUNCTION | OBJECTLIT) {
        return kind::NOT_A_TYPE;
    }
    let Some(d) = a.best_doc(n) else { return kind::NOT_A_TYPE };
    if t == FUNCTION && a.docs.has(d, bit::CONSTRUCTOR) {
        kind::CONSTRUCTOR_TYPE
    } else if t == FUNCTION && a.docs.has(d, bit::INTERFACE) {
        kind::INTERFACE_TYPE
    } else if t == OBJECTLIT && a.docs.get(d, prop::ENUM_PARAMETER_TYPE).is_some() {
        kind::ENUM_TYPE
    } else {
        kind::NOT_A_TYPE
    }
}
