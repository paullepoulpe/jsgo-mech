//! InlineSimpleMethods and InlineProperties: calls of methods that only return something, and
//! properties that always have the same value.
use crate::colors::{CONSTRUCTOR, Color, Colors, INVALIDATING};
use crate::decompose::operator_of;
use crate::disambiguate::is_property_reflection;
use crate::jsdoc::bit;
use crate::names::{Names, Str};
use crate::node::{Ast, Node, flag};
use crate::program::Program;
use crate::token::Token::*;
use crate::util::is_assignment;

/// Not a method that can go.
const PINNED: u32 = u32::MAX;

/// Functions by the name of a method, in lists.
struct Methods {
    /// By name: the first and the last of its list plus one, or `PINNED`.
    of: Vec<[u32; 2]>,
    all: Vec<(Node, u32)>,
}

pub fn inline_simple_methods(p: &mut Program) {
    let mut m = Methods { of: vec![[0; 2]; p.ast.names.len()], all: vec![] };
    p.extern_properties.iter().for_each(|s| m.of[s.0 as usize][0] = PINNED);
    m.gather(&p.ast, p.js);
    m.inline(p, p.js);
}

/// getPropName.
fn property_name(a: &Ast, n: Node) -> Option<Str> {
    match a.token(n) {
        GETPROP => Some(a.string(n)),
        GETELEM if a.token(a.last(n)) == STRINGLIT => Some(a.string(a.last(n))),
        _ => None,
    }
}

impl Methods {
    fn pin(&mut self, s: Str) {
        self.of[s.0 as usize][0] = PINNED;
    }
    /// addPossibleSignature.
    fn add(&mut self, a: &Ast, s: Str, f: Node) {
        let of = &mut self.of[s.0 as usize];
        if f.is_null() || a.token(f) != FUNCTION {
            of[0] = PINNED;
        } else if of[0] != PINNED {
            self.all.push((f, 0));
            let i = self.all.len() as u32;
            if of[0] == 0 {
                *of = [i, i];
            } else {
                self.all[of[1] as usize - 1].1 = i;
                of[1] = i;
            }
        }
    }
    fn gather(&mut self, a: &Ast, n: Node) {
        let mut c = a.first(n);
        while !c.is_null() {
            self.gather(a, c);
            c = a.next(c);
        }
        match a.token(n) {
            GETPROP | GETELEM => {
                let Some(s) = property_name(a, n) else { return };
                let p = a.parent(n);
                if s == Names::PROTOTYPE {
                    let around = a.grandparent(p);
                    if let (Some(s), ASSIGN) = (property_name(a, p), a.token(around)) {
                        self.add(a, s, a.second(around));
                    }
                } else if a.token(p) == ASSIGN && a.first(p) == n {
                    self.add(a, s, a.next(n));
                }
            }
            OBJECTLIT => {
                for c in a.children(n) {
                    match a.token(c) {
                        STRING_KEY | MEMBER_FUNCTION_DEF => self.add(a, a.string(c), a.first(c)),
                        GETTER_DEF | SETTER_DEF => self.pin(a.string(c)),
                        _ => {}
                    }
                }
            }
            CALL if is_property_reflection(a, a.first(n)) => self.pin(a.string(a.second(n))),
            CLASS_MEMBERS => panic!("a class after ES5"),
            _ => {}
        }
    }

    /// The first definition, if all are the same and none is special.
    fn definition(&mut self, p: &Program, s: Str) -> Option<Node> {
        let a = &p.ast;
        let mut i = self.of[s.0 as usize][0];
        if i == 0 || i == PINNED {
            return None;
        }
        let first = self.all[i as usize - 1].0;
        while i != 0 {
            let (f, next) = self.all[i as usize - 1];
            i = next;
            let is_special = a.flags(f) & (flag::ASYNC_FN | flag::GENERATOR_FN) != 0
                || a.children(a.second(f)).any(|c| a.token(c) != NAME)
                || a.best_doc(a.parent(f)).is_some_and(|d| a.docs.has(d, bit::NOINLINE));
            if is_special || f != first && !p.is_same_tree(first, f) {
                self.pin(s);
                return None;
            }
        }
        Some(first)
    }

    fn inline(&mut self, p: &mut Program, n: Node) {
        let mut c = p.ast.first(n);
        while !c.is_null() {
            let next = p.ast.next(c);
            self.inline(p, c);
            c = next;
        }
        let a = &p.ast;
        let callee = a.first(n);
        if a.token(n) != CALL || a.token(callee) != GETPROP {
            return;
        }
        let Some(f) = self.definition(p, a.string(callee)) else { return };
        if a.children(n).skip(1).any(|c| p.effects().may_have(c)) {
            return;
        }
        let body = a.last(f);
        let statement = a.first(body);
        if statement.is_null() {
            if p.effects().may_have(callee) {
                return;
            }
            let around = a.parent(n);
            if a.token(around) == EXPR_RESULT {
                let empty = p.ast.make(EMPTY);
                p.put(around, empty);
            } else {
                let nothing = p.void_zero(n);
                p.put(n, nothing);
            }
        } else if a.token(statement) == RETURN && a.has_one_child(body) && !a.first(statement).is_null() {
            let value = a.first(statement);
            if is_property_tree(a, value) && !a.has(f, flag::ARROW_FN) {
                let new = p.copy_tree(value);
                let owner = p.ast.first(callee);
                p.ast.detach(owner);
                let mut this = new;
                while p.ast.token(this) != THIS {
                    this = p.ast.first(this);
                }
                p.ast.replace(this, owner);
                p.put(n, new);
            } else if a.is_literal_value(value, false) && !p.effects().may_have(callee) {
                let new = p.copy_tree(value);
                p.put(n, new);
            }
        }
    }
}

fn is_property_tree(a: &Ast, n: Node) -> bool {
    a.token(n) == GETPROP && (a.token(a.first(n)) == THIS || is_property_tree(a, a.first(n)))
}

/// The value of a property by its name.
#[derive(Clone, Copy, PartialEq)]
enum Property {
    Unseen,
    Pinned,
    Is(Color, Node),
}

struct Properties(Vec<Property>);

pub fn inline_properties(p: &mut Program) {
    let mut all = Properties(vec![Property::Unseen; p.ast.names.len()]);
    p.extern_properties.iter().for_each(|s| all.0[s.0 as usize] = Property::Pinned);
    all.gather(p, p.js, Node::NULL);
    if all.0.iter().any(|x| matches!(x, Property::Is(..))) {
        all.replace(p, p.js);
    }
}

fn color_of(p: &Program, n: Node) -> Color {
    match p.color(n) {
        Color::NULL => Color::UNKNOWN,
        c => c,
    }
}

impl Properties {
    fn gather(&mut self, p: &Program, n: Node, function: Node) {
        let a = &p.ast;
        let inside = if a.token(n) == FUNCTION { n } else { function };
        let mut c = a.first(n);
        while !c.is_null() {
            self.gather(p, c, inside);
            c = a.next(c);
        }
        let s = match a.token(n) {
            GETPROP => {
                let around = a.parent(n);
                let pins = match a.token(around) {
                    ASSIGN => !self.candidate(p, n, around, function),
                    DELPROP => true,
                    _ => a.is_lvalue(n),
                };
                if !pins {
                    return;
                }
                a.string(n)
            }
            STRING_KEY | GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF => a.string(n),
            CALL if is_property_reflection(a, a.first(n)) && a.token(a.second(n)) == STRINGLIT => a.string(a.second(n)),
            _ => return,
        };
        self.0[s.0 as usize] = Property::Pinned;
    }
    /// maybeRecordCandidateGetpropDefinition.
    fn candidate(&mut self, p: &Program, n: Node, assign: Node, function: Node) -> bool {
        let a = &p.ast;
        let owner = a.first(n);
        let value = a.last(assign);
        let slot = &mut self.0[a.string(n).0 as usize];
        if *slot != Property::Unseen || !a.is_immutable(value) {
            return false;
        }
        let c = color_of(p, owner);
        let is = |c: Color, f| p.colors.flags(c) & f != 0;
        let is_definition = if a.token(owner) == THIS {
            !function.is_null()
                && (a.best_doc(function).is_some_and(|d| a.docs.has(d, bit::CONSTRUCTOR))
                    || is(color_of(p, function), CONSTRUCTOR))
        } else {
            function.is_null()
                && (a.token(owner) == GETPROP && a.string(owner) == Names::PROTOTYPE || is(c, CONSTRUCTOR))
        };
        if !is_definition || is(c, INVALIDATING) || !runs_once(a, value) {
            return false;
        }
        *slot = Property::Is(c, value);
        true
    }

    fn replace(&self, p: &mut Program, n: Node) {
        let mut c = p.ast.first(n);
        while !c.is_null() {
            let next = p.ast.next(c);
            self.replace(p, c);
            c = next;
        }
        if p.ast.token(n) != GETPROP {
            return;
        }
        let Property::Is(color, value) = self.0[p.ast.string(n).0 as usize] else { return };
        let owner = p.ast.first(n);
        if p.ast.is_lvalue(n) || !is_kind_of(&p.colors, color_of(p, owner), color) {
            return;
        }
        let mut new = p.copy_tree(value);
        if p.effects().may_have(owner) {
            p.ast.detach(owner);
            new = p.node(COMMA, &[owner, new]);
            p.at(new, n);
        }
        p.put(n, new);
    }
}

/// isMatchingType.
fn is_kind_of(colors: &Colors, c: Color, of: Color) -> bool {
    /// None: a union, even without null and undefined.
    fn single(colors: &Colors, c: Color) -> Option<Color> {
        if !colors.is_union(c) {
            return Some(c);
        }
        let mut all = colors.members(c).filter(|&m| m != Color::NULL_OR_VOID);
        all.next().filter(|_| all.next().is_none())
    }
    fn is_below(colors: &Colors, c: Color, of: Color, seen: &mut Vec<Color>) -> bool {
        if c == of {
            return true;
        }
        if seen.contains(&c) {
            return false;
        }
        seen.push(c);
        colors.supertypes(c).any(|s| !colors.is_union(s) && is_below(colors, s, of, seen))
    }
    let (Some(c), Some(of)) = (single(colors, c), single(colors, of)) else { return false };
    !colors.is_invalidating(c) && is_below(colors, c, of, &mut vec![])
}

/// isExecutedExactlyOnce: in its function or file.
fn runs_once(a: &Ast, mut n: Node) -> bool {
    loop {
        let p = a.parent(n);
        let is_first = a.first(p) == n;
        let is_fine = match a.token(p) {
            SCRIPT | FUNCTION => return true,
            IF | HOOK | AND | OR | COALESCE | ASSIGN_OR | ASSIGN_AND | ASSIGN_COALESCE | OPTCHAIN_GETELEM
            | OPTCHAIN_CALL | DEFAULT_VALUE | FOR => is_first,
            FOR_IN | FOR_OF | FOR_AWAIT_OF => a.second(p) == n,
            TRY => a.is_finally(n),
            WHILE | DO | CASE | DEFAULT_CASE => false,
            _ => true,
        };
        if !is_fine {
            return false;
        }
        n = p;
    }
}

/// DeadPropertyAssignmentElimination: `a.b = 1; a.b = 2`.
pub fn remove_dead_writes(p: &mut Program) {
    let functions = p.changed_functions("deadPropertyAssignmentElimination");
    let mut pinned = vec![false; p.ast.names.len()];
    p.extern_properties.iter().chain(p.accessors.keys()).for_each(|s| pinned[s.0 as usize] = true);
    let mut w = Writes { of: vec![0; p.ast.names.len()], pinned, ..Writes::default() };
    for f in functions {
        let a = &p.ast;
        if a.token(f) != FUNCTION || a.any(a.last(f), &|n| a.token(n) == FUNCTION, &|_| true) {
            continue;
        }
        w.visit(a, a.last(f), Node::NULL);
        w.names.drain(..).for_each(|x| w.of[x.name.0 as usize] = 0);
        w.children.clear();
        w.open.clear();
        for lhs in std::mem::take(&mut w.dead) {
            let assign = p.ast.parent(lhs);
            let value = p.ast.last(assign);
            if p.ast.token(assign) == ASSIGN {
                p.ast.detach(value);
                p.put(assign, value);
            } else {
                let t = operator_of(p.ast.token(assign));
                p.ast.set_token(assign, t);
                p.changed(assign);
            }
        }
    }
}

struct Named {
    name: Str,
    /// The last node that gives it a value; null if something may have read that.
    write: Node,
    /// The first of the names that are its properties, in `Writes::children` plus one.
    children: u32,
    seen: u32,
}

/// The names in a function: of variables and of properties, whatever they are a property of.
#[derive(Default)]
struct Writes {
    /// By name, its place in `names` plus one.
    of: Vec<u32>,
    pinned: Vec<bool>,
    names: Vec<Named>,
    /// Lists of names, with the next one.
    children: Vec<[u32; 2]>,
    /// Names that may have a write that nothing read.
    open: Vec<u32>,
    dead: Vec<Node>,
    queue: Vec<u32>,
    round: u32,
}

impl Writes {
    /// getOrCreateProperty.
    fn name(&mut self, a: &Ast, n: Node) -> Option<u32> {
        a.is_qualified_name(n).then(|| self.name_of_qualified(a, n))
    }
    fn name_of_qualified(&mut self, a: &Ast, n: Node) -> u32 {
        let s = match a.token(n) {
            THIS => Names::THIS,
            SUPER => Names::SUPER,
            _ => a.string(n),
        };
        if self.of[s.0 as usize] == 0 {
            self.names.push(Named { name: s, write: Node::NULL, children: 0, seen: 0 });
            self.of[s.0 as usize] = self.names.len() as u32;
        }
        let i = self.of[s.0 as usize] - 1;
        if a.token(n) == GETPROP {
            let owner = self.name_of_qualified(a, a.first(n)) as usize;
            let mut c = self.names[owner].children;
            while c != 0 {
                let [child, next] = self.children[c as usize - 1];
                if child == i {
                    return i;
                }
                c = next;
            }
            self.children.push([i, self.names[owner].children]);
            self.names[owner].children = self.children.len() as u32;
        }
        i
    }
    fn read(&mut self, i: u32) {
        self.names[i as usize].write = Node::NULL;
    }
    fn read_children(&mut self, i: u32) {
        self.round += 1;
        self.queue.clear();
        self.queue.push(i);
        let mut at = 0;
        while at < self.queue.len() {
            let mut c = self.names[self.queue[at] as usize].children;
            while c != 0 {
                let [child, next] = self.children[c as usize - 1];
                // The name itself counts only if it is one of its own properties.
                if std::mem::replace(&mut self.names[child as usize].seen, self.round) != self.round
                    && (child != i || at == 0)
                {
                    self.read(child);
                    self.queue.push(child);
                }
                c = next;
            }
            at += 1;
        }
    }
    fn read_all(&mut self) {
        while let Some(i) = self.open.pop() {
            self.read(i);
        }
    }
    fn visit(&mut self, a: &Ast, n: Node, parent: Node) {
        let t = a.token(n);
        match t {
            GETPROP if self.pinned[a.string(n).0 as usize] => self.read_all(),
            GETPROP if is_assignment(a.token(parent)) && a.first(parent) == n => {}
            GETPROP | THIS | NAME => {
                if let Some(i) = self.name(a, n) {
                    self.read(i);
                    if a.token(parent) != GETPROP {
                        self.read_children(i);
                    }
                }
            }
            THROW | FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | ITER_SPREAD | ARRAY_PATTERN | OBJECT_PATTERN | SWITCH | AND
            | OR | HOOK | COALESCE | OPTCHAIN_CALL | OPTCHAIN_GETELEM | OPTCHAIN_GETPROP => return self.read_all(),
            BLOCK if !a.first(n).is_null() => self.read_all(),
            _ => {}
        }
        let mut c = a.first(n);
        while !c.is_null() {
            self.visit(a, c, n);
            c = a.next(c);
        }
        match t {
            CALL | NEW | TAGGED_TEMPLATELIT | YIELD | AWAIT => self.read_all(),
            BLOCK if !a.first(n).is_null() => self.read_all(),
            _ if is_assignment(t) => self.assign(a, a.first(n), t == ASSIGN),
            _ => {}
        }
    }
    /// visitAssignmentLhs.
    fn assign(&mut self, a: &Ast, lhs: Node, is_plain: bool) {
        let Some(i) = self.name(a, lhs) else { return };
        if a.token(lhs) != GETPROP {
            self.read(i);
            return self.read_children(i);
        }
        if !is_plain {
            self.read(i);
        }
        self.read_children(i);
        let old = std::mem::replace(&mut self.names[i as usize].write, lhs);
        if !old.is_null() && is_same_name(a, old, lhs) {
            self.dead.push(old);
        }
        self.open.push(i);
        let mut c = a.first(lhs);
        while !c.is_null() {
            let i = self.name(a, c).expect("a part of a qualified name");
            self.read(i);
            c = a.first(c);
        }
    }
}

fn is_same_name(a: &Ast, mut x: Node, mut y: Node) -> bool {
    while a.token(x) == a.token(y) {
        match a.token(x) {
            GETPROP if a.string(x) == a.string(y) => (x, y) = (a.first(x), a.first(y)),
            NAME => return a.string(x) == a.string(y),
            THIS | SUPER => return true,
            _ => return false,
        }
    }
    false
}
