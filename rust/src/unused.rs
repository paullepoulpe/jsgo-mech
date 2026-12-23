//! RemoveUnusedCode: variables, properties, parameters and polyfills that nothing uses. The walk
//! starts at the code that always runs. What could go is a `Part`: the code in it is only walked once
//! something needs the variable or property that it belongs to.
use crate::effects::Effects;
use crate::globals::{adds_singleton_getter, defines_class, global_variables};
use crate::jsdoc::bit;
use crate::names::{Names, Str};
use crate::node::{Ast, Node, flag};
use crate::polyfills::guarded_uses;
use crate::program::Program;
use crate::token::Token::*;
use rustc_hash::FxHashSet;
use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// `this.x`, `a.prototype.x` that nobody reads.
    Read,
    InstanceOf,
    WeakUsage,
    IncDec,
    Polyfill,
    Function,
    Declaration,
    AssignVariable,
    AssignProperty,
    AssignElement,
    /// `f().prototype.x = …`
    AssignOfExpression,
    /// goog.inherits and the like, Object.defineProperties.
    Setup,
    LoopVariable,
    /// In `a.prototype = {…}`, or in the second argument of Object.defineProperties.
    Key,
}

mod part {
    /// The property `name` is what is defined or used.
    pub const NAMED: u8 = 1;
    /// Can go when nobody uses the name, whatever happens to the variable.
    pub const INDEPENDENT: u8 = 2;
    /// The same, if the variable holds a function.
    pub const OF_FUNCTION: u8 = 4;
    /// Only the owner of the property has to stay.
    pub const KEEP_OWNER: u8 = 8;
    /// The call makes a class.
    pub const DEFINES_CLASS: u8 = 16;
    pub const IS_WALKED: u8 = 32;
}

struct Part {
    node: Node,
    name: Str,
    var: u32,
    next: u32,
    /// What to walk if the part stays.
    code: [Node; 2],
    kind: Kind,
    flags: u8,
}

/// The parts of a variable or a property, linked by `next`.
#[derive(Clone, Copy)]
struct List {
    first: u32,
    last: u32,
}
const NONE: u32 = u32::MAX;
const EMPTY_LIST: List = List { first: NONE, last: NONE };

mod var {
    pub const STAYS: u8 = 1;
    /// It can be the same object as something else.
    pub const NOT_LOCAL: u8 = 2;
    pub const HOLDS_FUNCTION: u8 = 4;
    /// One of its parts changes the value.
    pub const IS_CHANGED: u8 = 8;
}
struct Var {
    parts: List,
    /// The function expression with this name.
    function: Node,
    flags: u8,
}
/// Of the externs, `arguments` and the like.
const FIXED: u32 = 0;

mod word {
    pub const PINNED: u8 = 1;
    pub const POLYFILL: u8 = 2;
    pub const HAS_SETTER: u8 = 4;
}

struct Polyfill {
    /// The last word of the name.
    key: Str,
    part: u32,
    is_global: bool,
    is_method: bool,
    of_iterator: bool,
    is_patch: bool,
    is_used: bool,
}

struct Finder<'a> {
    a: &'a Ast,
    e: Effects<'a>,
    p: &'a Program,
    worklist: VecDeque<Node>,
    /// By name: the number of the variable and 1, or 0.
    var_of: Vec<u32>,
    vars: Vec<Var>,
    /// By name.
    words: Vec<u8>,
    properties: Vec<List>,
    /// The names with parts, in order.
    named: Vec<Str>,
    parts: Vec<Part>,
    polyfills: Vec<Polyfill>,
    guarded: FxHashSet<Node>,
    functions: Vec<Node>,
    globals: Option<FxHashSet<Str>>,
}

fn is_get_prop(a: &Ast, n: Node) -> bool {
    matches!(a.token(n), GETPROP | OPTCHAIN_GETPROP)
}
fn is_prototype(a: &Ast, n: Node) -> bool {
    is_get_prop(a, n) && a.string(n) == Names::PROTOTYPE
}
fn is_prototype_of_name(a: &Ast, n: Node) -> bool {
    a.token(n) == GETPROP && a.string(n) == Names::PROTOTYPE && a.token(a.first(n)) == NAME
}

impl<'a> Finder<'a> {
    fn may_do(&self, n: Node) -> bool {
        may_do(self.a, self.e, n)
    }
    fn is_name(&self, n: Node, names: &[&[u8]]) -> bool {
        self.a.token(n) == NAME && names.contains(&self.a.names.get(self.a.string(n)))
    }
    fn is_property_of(&self, n: Node, owner: &[u8], property: &[u8]) -> bool {
        let a = self.a;
        a.token(n) == GETPROP && a.names.get(a.string(n)) == property && self.is_name(a.first(n), &[owner])
    }

    fn is_global(&mut self, s: Str) -> bool {
        let globals = self.globals.get_or_insert_with(|| {
            let mut all = vec![];
            global_variables(self.a, self.p.js, &mut all);
            all.into_iter().collect()
        });
        globals.contains(&s) || self.var_of[s.0 as usize] == FIXED + 1
    }

    // --- variables

    /// traverseNameNode: n is a name in the function that uses it.
    fn variable(&mut self, n: Node) -> u32 {
        let s = self.a.string(n);
        if self.words[s.0 as usize] & word::POLYFILL != 0 {
            self.use_polyfills(n);
        }
        let v = self.variable_of(s);
        if v == FIXED && self.a.names.get(s) == b"arguments" {
            let mut f = self.a.parent(n);
            while !f.is_null() && self.a.token(f) != FUNCTION {
                f = self.a.parent(f);
            }
            if !f.is_null() {
                for c in self.a.children(self.a.second(f)) {
                    let v = self.variable_of(self.a.string(c));
                    self.keep(v);
                }
            }
        }
        v
    }
    /// getVarInfo.
    fn variable_of(&mut self, s: Str) -> u32 {
        if let Some(v) = self.var_of[s.0 as usize].checked_sub(1) {
            return v;
        }
        let v = if self.a.names.get(s).starts_with(b"$super") && !self.is_global(s) {
            FIXED
        } else {
            self.vars.push(Var { parts: EMPTY_LIST, function: Node::NULL, flags: 0 });
            self.vars.len() as u32 - 1
        };
        self.var_of[s.0 as usize] = v + 1;
        v
    }
    fn set(&mut self, v: u32, flags: u8) {
        if v != FIXED {
            self.vars[v as usize].flags |= flags;
        }
    }
    /// setIsExplicitlyNotRemovable.
    fn keep(&mut self, v: u32) {
        let x = &mut self.vars[v as usize];
        if x.flags & var::STAYS != 0 {
            return;
        }
        x.flags |= var::STAYS;
        let mut i = std::mem::replace(&mut x.parts, EMPTY_LIST).first;
        while i != NONE {
            let next = std::mem::replace(&mut self.parts[i as usize].next, NONE);
            self.consider(i);
            i = next;
        }
    }

    // --- parts

    fn push(&mut self, list: List, i: u32) -> List {
        if list.last == NONE {
            return List { first: i, last: i };
        }
        self.parts[list.last as usize].next = i;
        List { last: i, ..list }
    }
    fn part(&mut self, kind: Kind, node: Node, name: Option<Str>, flags: u8, code: [Node; 2]) -> u32 {
        self.parts.push(Part {
            node,
            name: name.unwrap_or(Str(0)),
            var: FIXED,
            next: NONE,
            code,
            kind,
            flags: flags | if name.is_some() { part::NAMED } else { 0 },
        });
        self.parts.len() as u32 - 1
    }

    /// addRemovable.
    fn add(&mut self, v: u32, i: u32) {
        self.parts[i as usize].var = v;
        if v != FIXED {
            let (new, x) = (self.meaning(i), &mut self.vars[v as usize]);
            x.flags |= new;
            const BOTH: u8 = var::NOT_LOCAL | var::IS_CHANGED;
            if x.flags & BOTH == BOTH {
                self.keep(v);
            }
        }
        let x = &self.vars[v as usize];
        if x.flags & var::STAYS != 0 {
            self.consider(i);
        } else {
            let list = self.push(x.parts, i);
            self.vars[v as usize].parts = list;
        }
    }
    /// What the part says about the value of its variable.
    fn meaning(&self, i: u32) -> u8 {
        let (a, x) = (self.a, &self.parts[i as usize]);
        let of_value = |target: Node, mut value: Node| {
            if a.token(value) == OR && a.is_qualified_name(target) && a.is_same_qualified_name(a.first(value), target) {
                value = a.last(value);
            }
            match a.token(value) {
                FUNCTION => var::HOLDS_FUNCTION,
                _ if a.is_local_value(value) => 0,
                _ => var::NOT_LOCAL,
            }
        };
        let of_assignment = || {
            if a.is_result_used(x.node) { var::NOT_LOCAL } else { of_value(a.first(x.node), a.last(x.node)) }
        };
        match x.kind {
            Kind::Function => var::HOLDS_FUNCTION,
            Kind::Declaration | Kind::LoopVariable => {
                let name = if x.kind == Kind::Declaration { a.first(x.node) } else { x.node };
                let value = a.first(name);
                if value.is_null() { 0 } else { of_value(name, value) }
            }
            Kind::AssignVariable => of_assignment(),
            Kind::AssignProperty if x.name == Names::PROTOTYPE => var::IS_CHANGED | of_assignment() & var::NOT_LOCAL,
            Kind::AssignProperty | Kind::AssignElement | Kind::InstanceOf | Kind::Setup => var::IS_CHANGED,
            _ => 0,
        }
    }

    /// considerForIndependentRemoval: the variable stays, maybe the part does not.
    fn consider(&mut self, i: u32) {
        let x = &self.parts[i as usize];
        if x.flags & part::NAMED == 0 {
            return self.walk_part(i);
        }
        let name = x.name;
        let n = name.0 as usize;
        if self.words[n] & word::PINNED != 0 {
            return self.walk_part(i);
        }
        let of_function = x.flags & part::OF_FUNCTION != 0 && self.vars[x.var as usize].flags & var::HOLDS_FUNCTION != 0;
        if of_function || x.flags & part::INDEPENDENT != 0 {
            if self.properties[n].first == NONE {
                self.named.push(name);
            }
            self.properties[n] = self.push(self.properties[n], i);
        } else {
            self.walk_part(i);
            self.pin(name);
        }
    }
    /// markPropertyNameAsPinned.
    fn pin(&mut self, s: Str) {
        let n = s.0 as usize;
        if self.words[n] & word::PINNED != 0 {
            return;
        }
        self.words[n] |= word::PINNED;
        let mut i = std::mem::replace(&mut self.properties[n], EMPTY_LIST).first;
        while i != NONE {
            self.walk_part(i);
            i = self.parts[i as usize].next;
        }
    }
    /// applyContinuations.
    fn walk_part(&mut self, i: u32) {
        let x = &mut self.parts[i as usize];
        if x.flags & part::IS_WALKED != 0 {
            return;
        }
        x.flags |= part::IS_WALKED;
        let a = self.a;
        match x.kind {
            Kind::Setup if x.code[0].is_null() => self.worklist.extend(a.children(x.node)),
            Kind::Polyfill => self.worklist.extend(a.children(a.first(x.node)).skip(1)),
            _ => self.worklist.extend(x.code.iter().filter(|n| !n.is_null())),
        }
    }

    // --- polyfills

    fn use_polyfills(&mut self, n: Node) {
        let (a, s) = (self.a, self.a.string(n));
        let is_name = a.token(n) == NAME;
        for i in 0..self.polyfills.len() {
            let x = &self.polyfills[i];
            if x.key != s || x.is_used || !x.is_patch && self.guarded.contains(&n) || is_name && !x.is_global {
                continue;
            }
            if x.is_method && x.of_iterator && self.p.is_no_iterator(self.p.color(a.first(n))) {
                continue;
            }
            self.polyfills[i].is_used = true;
            self.walk_part(self.polyfills[i].part);
        }
    }
    fn add_polyfill(&mut self, call: Node) {
        let a = self.a;
        let (key, name, is_patch) = polyfill(a, call).expect("a polyfill");
        let owner = name.iter().rposition(|&c| c == b'.').map(|i| &name[..i]);
        let part = self.part(Kind::Polyfill, a.parent(call), None, 0, [Node::NULL; 2]);
        let is_method = owner.is_some_and(|o| o.ends_with(b".prototype"));
        // A name comes once for each key.
        self.polyfills.push(Polyfill {
            key,
            part,
            is_global: owner.is_none(),
            is_method,
            of_iterator: owner == Some(b"Iterator.prototype"),
            is_patch,
            is_used: false,
        });
        self.words[key.0 as usize] |= word::POLYFILL;
    }

    // --- the walk

    fn run(&mut self) {
        while let Some(n) = self.worklist.pop_front() {
            if self.a.token(n) == FUNCTION { self.function(n) } else { self.walk(n) }
        }
    }
    fn walk_children(&mut self, n: Node) {
        let mut c = self.a.first(n);
        while !c.is_null() {
            self.walk(c);
            c = self.a.next(c);
        }
    }

    fn walk(&mut self, n: Node) {
        let a = self.a;
        match a.token(n) {
            NAME => {
                let v = self.variable(n);
                self.keep(v);
            }
            GETPROP | OPTCHAIN_GETPROP => self.get_prop(n),
            FUNCTION if a.is_declaration(n) => {
                let v = self.variable(a.first(n));
                let i = self.part(Kind::Function, n, None, 0, [n, Node::NULL]);
                self.add(v, i);
            }
            FUNCTION => self.function(n),
            CATCH => {
                let v = self.variable(a.first(n));
                self.keep(v);
                self.walk(a.last(n));
            }
            ASSIGN => self.assign(n),
            ASSIGN_BITOR | ASSIGN_BITXOR | ASSIGN_BITAND | ASSIGN_LSH | ASSIGN_RSH | ASSIGN_URSH | ASSIGN_ADD
            | ASSIGN_SUB | ASSIGN_MUL | ASSIGN_EXPONENT | ASSIGN_DIV | ASSIGN_MOD => self.compound_assign(n),
            INC | DEC => self.inc_dec(n),
            CALL | OPTCHAIN_CALL => self.call(n),
            OBJECTLIT => self.object(n),
            FOR => self.vanilla_for(n),
            FOR_IN | FOR_OF => {
                let target = a.first(n);
                let name = if a.is_name_declaration(target) { a.first(target) } else { target };
                if a.token(name) == NAME {
                    let v = self.variable(name);
                    self.keep(v);
                } else {
                    self.walk(target);
                }
                self.walk(a.second(n));
                self.walk(a.last(n));
            }
            VAR | LET | CONST => self.declaration(n),
            INSTANCEOF => {
                let class = a.last(n);
                self.walk(a.first(n));
                if a.token(class) == NAME {
                    let v = self.variable(class);
                    let i = self.part(Kind::InstanceOf, n, None, 0, [Node::NULL; 2]);
                    self.add(v, i);
                } else {
                    self.walk(class);
                }
            }
            CLASS | ARRAY_PATTERN | OBJECT_PATTERN | FOR_AWAIT_OF => self.p.unsupported(n, "after ES5"),
            _ => self.walk_children(n),
        }
    }

    fn function(&mut self, n: Node) {
        let a = self.a;
        let name = a.first(n);
        if a.string(name) != Str(0) {
            let v = self.variable(name);
            if a.is_result_used(n) {
                self.set(v, var::NOT_LOCAL);
            }
            if v != FIXED && !a.is_declaration(n) {
                self.vars[v as usize].function = n;
            }
        }
        for c in a.children(a.second(n)) {
            if a.token(c) != NAME {
                self.p.unsupported(c, "a parameter after ES5");
            }
            let is_new = self.var_of[a.string(c).0 as usize] == 0;
            let v = self.variable(c);
            if is_new {
                self.set(v, var::NOT_LOCAL);
            }
        }
        self.walk_children(a.last(n));
        self.functions.push(n);
    }

    /// Code that the walk needs only if the part stays, or that it has to look at now.
    fn code(&mut self, n: Node) -> Node {
        if self.may_do(n) {
            self.walk(n);
            Node::NULL
        } else {
            n
        }
    }
    /// traverseRemovableAssignValue.
    fn value(&mut self, n: Node) -> Node {
        if self.a.is_result_used(self.a.parent(n)) {
            self.walk(n);
            Node::NULL
        } else {
            self.code(n)
        }
    }
    fn has_setter(&mut self, n: Node) -> bool {
        let s = self.a.string(n);
        let is = self.words[s.0 as usize] & word::HAS_SETTER != 0;
        if is {
            self.pin(s);
        }
        is
    }

    fn get_prop(&mut self, n: Node) {
        let a = self.a;
        let (owner, s) = (a.first(n), a.string(n));
        if self.words[s.0 as usize] & word::POLYFILL != 0 {
            self.use_polyfills(n);
        }
        if a.is_result_used(n) || a.token(owner) != THIS && !is_prototype(a, owner) {
            self.pin(s);
            self.walk(owner);
        } else if a.token(owner) == THIS {
            let i = self.part(Kind::Read, n, Some(s), part::INDEPENDENT, [Node::NULL; 2]);
            self.consider(i);
        } else {
            let of = a.first(owner);
            if a.token(of) == NAME {
                let v = self.variable(of);
                let i = self.part(Kind::Read, n, Some(s), part::INDEPENDENT, [Node::NULL; 2]);
                self.add(v, i);
            } else {
                let code = self.code(of);
                let i = self.part(Kind::Read, n, Some(s), part::INDEPENDENT, [code, Node::NULL]);
                self.consider(i);
            }
        }
    }

    fn inc_dec(&mut self, n: Node) {
        let a = self.a;
        let to = a.first(n);
        if a.is_result_used(n) || a.token(to) != GETPROP {
            return self.walk(to);
        }
        let (owner, s) = (a.first(to), a.string(to));
        if self.has_setter(to) {
            self.walk(owner);
        } else if a.token(owner) == THIS {
            let i = self.part(Kind::IncDec, n, Some(s), part::INDEPENDENT, [Node::NULL; 2]);
            self.consider(i);
        } else if is_prototype(a, owner) {
            let of = a.first(owner);
            if a.token(of) == NAME {
                let v = self.variable(of);
                let i = self.part(Kind::IncDec, n, Some(s), part::INDEPENDENT, [Node::NULL; 2]);
                self.add(v, i);
            } else {
                let code = self.code(of);
                let keep = if code.is_null() { part::KEEP_OWNER } else { 0 };
                let i = self.part(Kind::IncDec, n, Some(s), part::INDEPENDENT | keep, [code, Node::NULL]);
                self.consider(i);
            }
        } else {
            self.walk(to);
        }
    }

    fn compound_assign(&mut self, n: Node) {
        let a = self.a;
        let (to, value) = (a.first(n), a.last(n));
        if a.token(to) == GETPROP {
            if self.has_setter(to) {
                self.walk(a.first(to));
                return self.walk(value);
            }
            if a.token(a.first(to)) == THIS && !a.is_result_used(n) {
                let code = self.value(value);
                let i = self.part(Kind::AssignProperty, n, Some(a.string(to)), part::INDEPENDENT, [code, Node::NULL]);
                return self.consider(i);
            }
        }
        self.walk(to);
        self.walk(value);
    }

    fn assign(&mut self, n: Node) {
        let a = self.a;
        let (to, value) = (a.first(n), a.last(n));
        let owner = a.first(to);
        match a.token(to) {
            NAME => {
                let v = self.variable(to);
                let code = self.value(value);
                let i = self.part(Kind::AssignVariable, n, None, 0, [code, Node::NULL]);
                self.add(v, i);
            }
            GETELEM if a.token(owner) == NAME || is_prototype_of_name(a, owner) => {
                let v = self.variable(if a.token(owner) == NAME { owner } else { a.first(owner) });
                let key = self.code(a.last(to));
                let code = self.value(value);
                let i = self.part(Kind::AssignElement, n, None, 0, [key, code]);
                self.add(v, i);
            }
            GETPROP => {
                let s = Some(a.string(to));
                let is_of_prototype = is_prototype(a, owner);
                if !(is_of_prototype && a.token(value) == FUNCTION) && self.has_setter(to) {
                    self.walk(owner);
                    self.walk(value);
                } else if a.token(owner) == NAME {
                    let v = self.variable(owner);
                    let code = self.value(value);
                    let i = self.part(Kind::AssignProperty, n, s, part::OF_FUNCTION, [code, Node::NULL]);
                    self.add(v, i);
                } else if is_of_prototype {
                    let of = a.first(owner);
                    let code = self.value(value);
                    if a.token(of) == NAME {
                        let v = self.variable(of);
                        let i = self.part(Kind::AssignProperty, n, s, part::INDEPENDENT, [code, Node::NULL]);
                        self.add(v, i);
                    } else {
                        let of = self.code(of);
                        let i = self.part(Kind::AssignOfExpression, n, s, part::INDEPENDENT, [code, of]);
                        self.consider(i);
                    }
                } else if a.token(owner) == THIS {
                    let code = self.value(value);
                    let i = self.part(Kind::AssignProperty, n, s, part::INDEPENDENT, [code, Node::NULL]);
                    self.consider(i);
                } else {
                    self.walk(to);
                    self.walk(value);
                }
            }
            _ => {
                self.walk(to);
                self.walk(value);
            }
        }
    }

    fn declaration(&mut self, n: Node) {
        let a = self.a;
        let name = a.first(n);
        let value = a.first(name);
        let v = self.variable(name);
        let code = if value.is_null() { value } else { self.code(value) };
        let i = self.part(Kind::Declaration, n, None, 0, [code, Node::NULL]);
        self.add(v, i);
    }

    fn vanilla_for(&mut self, n: Node) {
        let a = self.a;
        let first = a.first(n);
        if a.is_name_declaration(first) {
            for name in a.children(first) {
                let v = self.variable(name);
                let value = a.first(name);
                if !value.is_null() && self.may_do(value) {
                    self.keep(v);
                    self.walk(value);
                } else {
                    let i = self.part(Kind::LoopVariable, name, None, 0, [value, Node::NULL]);
                    self.add(v, i);
                }
            }
        } else {
            self.walk(first);
        }
        let mut c = a.next(first);
        while !c.is_null() {
            self.walk(c);
            c = a.next(c);
        }
    }

    fn call(&mut self, n: Node) {
        let a = self.a;
        let f = a.first(n);
        let first = a.next(f);
        if crate::disambiguate::is_property_reflection(a, f) {
            if !first.is_null() && a.token(first) == STRINGLIT {
                self.pin(a.string(first));
            }
            return self.walk_children(n);
        }
        if defines_properties(a, n) {
            return self.define_properties(n);
        }
        if polyfill(a, n).is_some() {
            self.add_polyfill(n);
            return self.walk(f);
        }
        if (self.is_name(f, &[b"goog$weakUsage"]) || self.is_property_of(f, b"goog", b"weakUsage"))
            && a.child_count(n) == 2
            && a.token(first) == NAME
        {
            let v = self.variable(first);
            let i = self.part(Kind::WeakUsage, n, None, 0, [Node::NULL; 2]);
            self.add(v, i);
            return self.walk(f);
        }
        let p = a.parent(n);
        if a.token(p) == EXPR_RESULT || a.token(p) == COMMA && a.first(p) == n {
            let defines = defines_class(a, n);
            if defines || adds_singleton_getter(a, n) {
                let mut class = first;
                // Of a mixin, the prototype can be there.
                if defines && a.token(class) == GETPROP && a.string(class) == Names::PROTOTYPE {
                    class = a.first(class);
                }
                if a.token(class) == NAME && self.is_global(a.string(class)) {
                    let v = self.variable_of(a.string(class));
                    let flags = if defines { part::DEFINES_CLASS } else { 0 };
                    let i = self.part(Kind::Setup, n, None, flags, [Node::NULL; 2]);
                    return self.add(v, i);
                }
            }
        }
        self.walk_children(n);
    }

    fn define_properties(&mut self, n: Node) {
        let a = self.a;
        let f = a.first(n);
        let target = a.next(f);
        let all = a.next(target);
        if (a.token(target) == NAME || is_prototype_of_name(a, target)) && !a.is_result_used(n) {
            let v = self.variable(if a.token(target) == NAME { target } else { a.first(target) });
            let code = self.code(all);
            let i = self.part(Kind::Setup, n, None, 0, [f, code]);
            self.add(v, i);
        } else {
            self.walk_children(n);
        }
    }

    fn object(&mut self, n: Node) {
        let a = self.a;
        let p = a.parent(n);
        let of_prototype = a.token(p) == ASSIGN && is_prototype(a, a.first(p));
        let of_call = !of_prototype && a.token(p) == CALL && a.last(p) == n && defines_properties(a, p);
        for k in a.children(n) {
            let is_quoted = a.token(k) == STRING_KEY && a.has(k, flag::QUOTED);
            if of_prototype && (is_quoted || a.token(k) == COMPUTED_PROP) {
                self.walk_children(k);
            } else if of_prototype || of_call && a.token(k) == STRING_KEY && !is_quoted {
                let value = a.first(k);
                if self.may_do(value) {
                    self.walk(value);
                } else {
                    let i = self.part(Kind::Key, k, Some(a.string(k)), part::INDEPENDENT, [value, Node::NULL]);
                    self.consider(i);
                }
            } else if a.token(k) == STRING_KEY {
                self.pin(a.string(k));
                self.walk(a.first(k));
            } else {
                self.walk(k);
            }
        }
    }
}

fn may_do(a: &Ast, e: Effects<'_>, n: Node) -> bool {
    let is_pure = || a.doc(n).is_some_and(|d| a.docs.has(d, bit::PURE_OR_BREAK_MY_CODE));
    e.may_have(n) && !(a.token(n) == CALL && is_pure())
}

/// isObjectDefinePropertiesDefinition.
fn defines_properties(a: &Ast, n: Node) -> bool {
    a.token(n) == CALL && crate::accessors::defined_by(a, n) == Some(crate::accessors::By::Properties)
}

/// The key, the name and whether it is a patch, if the call adds a polyfill.
fn polyfill(a: &Ast, n: Node) -> Option<(Str, Vec<u8>, bool)> {
    let f = a.first(n);
    let word: &[u8] = match a.token(f) {
        NAME => a.names.get(a.string(f)).strip_prefix(b"$jscomp$")?,
        GETPROP if a.token(a.first(f)) == NAME && a.names.get(a.string(a.first(f))) == b"$jscomp" => {
            a.names.get(a.string(f))
        }
        _ => return None,
    };
    let of_arrays = word == b"polyfillTypedArrayMethod";
    let first = a.next(f);
    if !(of_arrays || word == b"polyfill" || word == b"patch") || first.is_null() || a.token(first) != STRINGLIT {
        return None;
    }
    let name = a.names.get(a.string(first));
    let name = if of_arrays { [b"TypedArray.prototype.", name].concat() } else { name.to_vec() };
    let key = name.rsplit(|&c| c == b'.').next().unwrap();
    // `remove` adds all keys to the names first.
    Some((a.names.find(key)?, name, word == b"patch"))
}

/// Whether anything changed is in `p.changes`.
pub fn remove(p: &mut Program) {
    let mut keys: Vec<Vec<u8>> = vec![];
    for n in (1..p.ast.len() as u32).map(Node) {
        let a = &p.ast;
        if a.token(n) == STRINGLIT && a.token(a.parent(n)) == CALL && a.second(a.parent(n)) == n {
            let f = a.first(a.parent(n));
            if matches!(a.token(f), NAME | GETPROP) {
                let s = a.names.get(a.string(f));
                if s.ends_with(b"polyfill") || s.ends_with(b"patch") || s.ends_with(b"polyfillTypedArrayMethod") {
                    keys.push(a.names.get(a.string(n)).rsplit(|&c| c == b'.').next().unwrap().to_vec());
                }
            }
        }
    }
    let keys: FxHashSet<Str> = keys.iter().map(|k| p.ast.names.add(k)).collect();
    let guarded = guarded_uses(p, &keys);

    let count = p.ast.names.len();
    let mut words = vec![0u8; count];
    p.extern_properties.iter().for_each(|s| words[s.0 as usize] = word::PINNED);
    for s in ["length", "toString", "valueOf", "constructor", "prototype"] {
        if let Some(s) = p.ast.names.find(s.as_bytes()) {
            words[s.0 as usize] = word::PINNED;
        }
    }
    for (s, _) in p.accessors.iter().filter(|x| x.1 & crate::accessors::SETTER != 0) {
        words[s.0 as usize] |= word::HAS_SETTER;
    }
    let mut x = Finder {
        a: &p.ast,
        e: p.effects(),
        p,
        worklist: VecDeque::from([p.js]),
        var_of: vec![0; count],
        vars: vec![Var { parts: EMPTY_LIST, function: Node::NULL, flags: var::STAYS }],
        words,
        properties: vec![EMPTY_LIST; count],
        named: vec![],
        parts: vec![],
        polyfills: vec![],
        guarded,
        functions: vec![],
        globals: None,
    };
    let mut externs = vec![];
    global_variables(&p.ast, p.externs, &mut externs);
    externs.extend(p.ast.names.find(b"arguments"));
    externs.iter().for_each(|s| x.var_of[s.0 as usize] = FIXED + 1);
    x.run();

    let Finder { vars, parts, polyfills, properties, named, var_of, functions, .. } = x;
    let remove_all = |p: &mut Program, list: List| {
        let mut i = list.first;
        while i != NONE {
            remove_part(p, &parts[i as usize]);
            i = parts[i as usize].next;
        }
    };
    for v in vars.iter().filter(|v| v.flags & var::STAYS == 0) {
        remove_all(p, v.parts);
        if !v.function.is_null() && p.ast.is_in_program(v.function) {
            let name = p.ast.first(v.function);
            p.changed(name);
            p.ast.set_string(name, Str(0));
        }
    }
    for x in polyfills.iter().filter(|x| !x.is_used) {
        p.delete(parts[x.part as usize].node);
    }
    for s in named {
        remove_all(p, properties[s.0 as usize]);
    }

    // removeUnreferencedFunctionArgs
    let goes = |s: Str| vars[(var_of[s.0 as usize] - 1) as usize].flags & var::STAYS == 0;
    for f in functions {
        if matches!(p.ast.token(p.ast.parent(f)), GETTER_DEF | SETTER_DEF) {
            continue;
        }
        let list = p.ast.second(f);
        loop {
            let last = p.ast.last(list);
            if last.is_null() || !goes(p.ast.string(last)) {
                break;
            }
            p.delete(last);
        }
        let mut c = p.ast.first(list);
        while !c.is_null() {
            if !p.ast.has(c, flag::UNUSED_PARAMETER) && goes(p.ast.string(c)) {
                p.ast.set(c, flag::UNUSED_PARAMETER, true);
                p.changed(list);
            }
            c = p.ast.next(c);
        }
    }
}

/// removeExpressionCompletely.
fn remove_expression(p: &mut Program, n: Node) {
    let parent = p.ast.parent(n);
    match p.ast.token(parent) {
        EXPR_RESULT => p.delete(parent),
        COMMA => {
            let other = if p.ast.next(n).is_null() { p.ast.first(parent) } else { p.ast.next(n) };
            p.ast.detach(other);
            p.put(parent, other);
        }
        _ => {
            let zero = p.ast.make_number(0.0);
            p.put(n, zero);
        }
    }
}

/// Leaves of n what does something.
fn keep_only(p: &mut Program, n: Node, first: Option<Node>, second: Option<Node>) {
    first.iter().chain(&second).for_each(|&x| p.ast.detach(x));
    let new = match (first, second) {
        (Some(x), Some(y)) => {
            let new = p.node(COMMA, &[x, y]);
            p.at(new, n)
        }
        (Some(x), None) | (None, Some(x)) => x,
        _ => return remove_expression(p, n),
    };
    p.put(n, new);
}

fn remove_part(p: &mut Program, x: &Part) {
    let (n, a) = (x.node, &p.ast);
    let does = |p: &Program, n: Node| may_do(&p.ast, p.effects(), n).then_some(n);
    match x.kind {
        Kind::Function | Kind::Key => return p.delete(n),
        Kind::Declaration => {
            let value = a.first(a.first(n));
            if !value.is_null() && does(p, value).is_some() {
                p.ast.detach(value);
                let s = p.statement(value);
                p.put(n, s);
            } else {
                p.delete(n);
            }
            return;
        }
        Kind::LoopVariable => {
            let d = a.parent(n);
            p.changed(d);
            if p.ast.has_one_child(d) {
                let empty = p.ast.make(EMPTY);
                p.ast.replace(d, empty);
            } else {
                p.ast.detach(n);
            }
            return;
        }
        Kind::Setup => return remove_setup(p, n, x.flags & part::DEFINES_CLASS != 0),
        Kind::Polyfill => unreachable!(),
        _ => {}
    }
    if !a.is_in_program(n) {
        return;
    }
    let first = a.first(n);
    match x.kind {
        Kind::Read => {
            let owner = if a.token(first) == THIS { None } else { does(p, a.first(first)) };
            keep_only(p, n, owner, None);
        }
        Kind::InstanceOf => {
            let value = p.ast.make(FALSE);
            p.at(value, n);
            keep_only(p, n, does(p, first), Some(value));
        }
        Kind::WeakUsage => {
            let new = p.void_zero(n);
            p.put(n, new);
        }
        Kind::IncDec => {
            let owner = (x.flags & part::KEEP_OWNER != 0).then(|| a.first(a.first(first)));
            keep_only(p, n, owner, None);
        }
        _ => {
            let value = a.last(n);
            let is_used = a.is_result_used(n);
            let other = match x.kind {
                Kind::AssignOfExpression => does(p, a.first(a.first(first))),
                _ if a.token(first) == GETELEM => does(p, a.last(first)),
                _ => None,
            };
            let value = if is_used { Some(value) } else { does(p, value) };
            keep_only(p, n, other, value);
        }
    }
}

/// ClassSetupCall.
fn remove_setup(p: &mut Program, n: Node, defines_class: bool) {
    let mut left = Node::NULL;
    let mut c = p.ast.last(n);
    while c != p.ast.first(n) {
        let previous = p.ast.previous(c);
        if !defines_class && may_do(&p.ast, p.effects(), c) {
            p.ast.detach(c);
            if left.is_null() {
                left = c;
            } else {
                left = p.node(COMMA, &[c, left]);
                p.at(left, n);
            }
        }
        c = previous;
    }
    let parent = p.ast.parent(n);
    if !left.is_null() {
        p.put(n, left);
        return;
    }
    match p.ast.token(parent) {
        EXPR_RESULT => p.delete(parent),
        COMMA | AND | OR => {
            let other = if p.ast.first(parent) == n { p.ast.next(n) } else { p.ast.first(parent) };
            p.ast.detach(other);
            p.put(parent, other);
        }
        _ => {
            let zero = p.ast.make_number(0.0);
            p.put(n, zero);
        }
    }
}
