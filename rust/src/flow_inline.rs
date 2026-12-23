//! FlowSensitiveInlineVariables: a value that is used once goes to its use, if the assignment surely
//! comes before the use and nothing in between changes what the value is made of.
//!
//! Java keeps two maps from variables to objects for each node of the control flow graph. Here only
//! variables count that have a value which could move. Those of a function have numbers, and a state
//! is a row with one u32 for each. What a node does to the states is a list, made once.
use crate::cfg::{Branch, Cfg, NONE, RETURN_ROW};
use crate::globals::is_within_loop;
use crate::names::Str;
use crate::node::{Ast, Node};
use crate::program::Program;
use crate::token::Token::*;
use crate::uses::is_declaration;
use crate::util::is_assignment;

/// LiveVariablesAnalysis.MAX_VARIABLES_TO_ANALYZE.
const MOST_VARIABLES: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Function,
    Parameter,
    Body,
    Catch,
}

struct Variable {
    name: Str,
    kind: Kind,
    escaped: bool,
    /// Whether some value depends on it.
    needed: bool,
    /// Its place in a state, or NONE.
    slot: u32,
}

/// Which definition surely comes to a point: 0 if there is no way to it, or
const UNKNOWN: u32 = 1;
const AT_ENTRY: u32 = 2;
/// plus the number of the definition.
const DEFINED: u32 = 3;

/// The uses that may see a value: 0 if there are none, or
const MANY: u32 = 1;
/// plus the row of the only one.
const ONE: u32 = 2;

struct Definition {
    /// A row of the graph.
    at: u32,
    depends: [u32; 2],
    /// It depends on something outside of the function or on a caught value.
    is_outside: bool,
}

#[derive(Clone, Copy)]
enum Step {
    /// The variable, the new state.
    Set(u32, u32),
    /// `arguments` can change the parameters.
    Parameters,
    /// These two are for the uses, which go backwards.
    Use(u32),
    Forget(u32),
}

struct Candidate {
    variable: u32,
    definition: u32,
    node: Node,
    row: u32,
}

#[derive(Default)]
struct Flow {
    cfg: Cfg,
    /// By name, its number in `variables` plus one.
    number: Vec<u32>,
    /// By name: it has a value that could move.
    movable: Vec<bool>,
    names: Vec<Str>,
    variables: Vec<Variable>,
    slots: u32,
    definitions: Vec<Definition>,
    depends: Vec<u32>,
    steps: Vec<Step>,
    /// By row, the ranges in `steps`: forwards and backwards.
    of_row: Vec<[u32; 4]>,
    /// The states after each row for the definitions and before it for the uses.
    defined: Vec<u32>,
    used: Vec<u32>,
    state: Vec<u32>,
    /// By name: whether any part of the program declares it. Made when it is first needed.
    declared: Vec<bool>,
    functions: Vec<Node>,
    mark: Vec<u32>,
    back: Vec<bool>,
}

pub fn inline(p: &mut Program) {
    let count = p.ast.names.len();
    let mut f = Flow { number: vec![0; count], movable: vec![false; count], cfg: std::mem::take(&mut p.cfg), ..Flow::default() };
    f.collect(p, p.js, false);
    f.names.drain(..).for_each(|s| f.movable[s.0 as usize] = false);
    while let Some(n) = f.functions.pop() {
        f.function(p, n);
    }
    p.cfg = f.cfg;
}

fn is_safe(a: &Ast, n: Node) -> bool {
    match a.token(n) {
        GETELEM | GETPROP | OPTCHAIN_GETPROP | OPTCHAIN_GETELEM | CLASS | ARRAYLIT | OBJECTLIT | REGEXP | NEW => false,
        FUNCTION => true,
        _ => a.children(n).all(|c| is_safe(a, c)),
    }
}

fn is_top_assign_target(a: &Ast, n: Node) -> bool {
    let mut p = a.parent(n);
    while a.token(p) == ASSIGN {
        p = a.parent(p);
    }
    a.token(p) == EXPR_RESULT
}

/// SideEffectPredicate; without names, all properties count.
fn has_effects(p: &Program, n: Node, names: Option<&[Str]>) -> bool {
    let a = &p.ast;
    if n.is_null() {
        return false;
    }
    match a.token(n) {
        NAME if names.is_some_and(|x| x.contains(&a.string(n))) && a.is_lvalue(n) => return !is_top_assign_target(a, n),
        CALL | OPTCHAIN_CALL | TAGGED_TEMPLATELIT if p.effects().call(n) => return true,
        NEW if p.effects().construct(n) => return true,
        DELPROP => return true,
        GETPROP | GETELEM if a.is_lvalue(n) => return names.is_none() || !is_top_assign_target(a, n),
        _ => {}
    }
    a.children(n).any(|c| !a.enters_block(c) && has_effects(p, c, names))
}

/// Calls f with all names of a node of the control flow graph, in the order Java visits them.
fn names_in(a: &Ast, n: Node, f: &mut impl FnMut(Node)) {
    let mut c = a.first(n);
    while !c.is_null() {
        if !a.enters_block(c) {
            names_in(a, c, f);
        }
        c = a.next(c);
    }
    if a.token(n) == NAME {
        f(n);
    }
}

impl Flow {
    /// The names with a value that could move, the functions, and whether such a name is read.
    fn collect(&mut self, p: &Program, n: Node, wants_names: bool) {
        let a = &p.ast;
        let mut c = a.first(n);
        while !c.is_null() {
            if a.token(c) == FUNCTION {
                self.functions.push(c);
            } else if !a.first(c).is_null() {
                let (name, value) = match a.token(c) {
                    NAME => (c, a.first(c)),
                    ASSIGN if a.token(n) == EXPR_RESULT && a.token(a.first(c)) == NAME => (a.first(c), a.last(c)),
                    _ => (Node::NULL, Node::NULL),
                };
                if wants_names && !name.is_null() && is_safe(a, value) && !p.effects().may_have(value) {
                    let s = a.string(name);
                    if !std::mem::replace(&mut self.movable[s.0 as usize], true) {
                        self.names.push(s);
                    }
                }
                self.collect(p, c, wants_names);
            }
            c = a.next(c);
        }
    }
    fn reads_movable(&self, a: &Ast, n: Node) -> bool {
        let is_movable = |n| self.movable[a.string(n).0 as usize];
        a.children(n).any(|c| match a.token(c) {
            FUNCTION => is_movable(a.first(c)),
            NAME => {
                let is_written =
                    a.is_name_declaration(n) || is_assignment(a.token(n)) && a.first(n) == c;
                !is_written && is_movable(c) || self.reads_movable(a, c)
            }
            FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | DO | WHILE => false,
            _ => self.reads_movable(a, c),
        })
    }

    fn function(&mut self, p: &mut Program, f: Node) {
        let body = p.ast.last(f);
        self.collect(p, body, true);
        if !self.names.is_empty() && self.reads_movable(&p.ast, body) {
            self.declare(&p.ast, f);
            self.escape(&p.ast, body, false);
            let count = self.variables.iter().filter(|v| v.kind == Kind::Body).count();
            self.slots = 0;
            for v in &mut self.variables {
                if self.movable[v.name.0 as usize] && !v.escaped {
                    v.slot = self.slots;
                    self.slots += 1;
                }
            }
            if self.slots > 0 && count <= MOST_VARIABLES {
                self.analyze(&p.ast, f);
                self.replace(p, body);
            }
            for v in self.variables.drain(..) {
                self.number[v.name.0 as usize] = 0;
            }
        }
        self.names.drain(..).for_each(|s| self.movable[s.0 as usize] = false);
    }

    fn add(&mut self, a: &Ast, name: Node, kind: Kind) {
        let s = a.string(name);
        if s != Str(0) && self.number[s.0 as usize] == 0 {
            let escaped = kind == Kind::Catch || a.names.get(s).starts_with(b"$super");
            self.variables.push(Variable { name: s, kind, escaped, needed: false, slot: NONE });
            self.number[s.0 as usize] = self.variables.len() as u32;
        }
    }
    fn declare(&mut self, a: &Ast, f: Node) {
        if !a.is_declaration(f) {
            self.add(a, a.first(f), Kind::Function);
        }
        a.children(a.second(f)).for_each(|c| self.add(a, c, Kind::Parameter));
        self.declare_in(a, a.last(f));
    }
    fn declare_in(&mut self, a: &Ast, n: Node) {
        match a.token(n) {
            FUNCTION => {
                if a.is_declaration(n) {
                    self.add(a, a.first(n), Kind::Body);
                }
                return;
            }
            VAR | LET | CONST => a.children(n).for_each(|c| self.add(a, c, Kind::Body)),
            CATCH => self.add(a, a.first(n), Kind::Catch),
            _ => {}
        }
        a.children(n).for_each(|c| self.declare_in(a, c));
    }
    /// computeEscaped: an inner function uses it.
    fn escape(&mut self, a: &Ast, n: Node, inner: bool) {
        let mut c = a.first(n);
        let is_function = a.token(n) == FUNCTION;
        while !c.is_null() {
            if inner && a.token(c) == NAME && !is_function {
                let i = self.number[a.string(c).0 as usize];
                if i != 0 {
                    self.variables[i as usize - 1].escaped = true;
                }
            }
            self.escape(a, c, inner || a.token(c) == FUNCTION);
            c = a.next(c);
        }
    }

    fn analyze(&mut self, a: &Ast, f: Node) {
        self.cfg.compute(a, f);
        self.steps.clear();
        self.definitions.clear();
        self.depends.clear();
        self.of_row.clear();
        self.of_row.resize(self.cfg.blocks.len(), [0; 4]);
        for i in 0..self.cfg.rows().len() {
            let row = self.cfg.rows()[i];
            let n = self.cfg.blocks[row as usize].node;
            if row == RETURN_ROW {
                continue;
            }
            let start = self.steps.len() as u32;
            self.definitions_of(a, n, row, false);
            let middle = self.steps.len() as u32;
            let throws = self.cfg.out_edges(row).any(|e| self.cfg.edges[e as usize].branch == Branch::Exception);
            self.uses_of(a, n, throws);
            self.of_row[row as usize] = [start, middle, middle, self.steps.len() as u32];
        }
        let size = self.cfg.blocks.len() * self.slots as usize;
        for v in [&mut self.defined, &mut self.used] {
            v.clear();
            v.resize(size, 0);
        }
        loop {
            let mut changed = false;
            for i in 0..self.cfg.order.len() {
                changed |= self.go_forwards(self.cfg.order[i]);
            }
            if !changed {
                break;
            }
        }
        loop {
            let mut changed = false;
            for i in (0..self.cfg.order.len()).rev() {
                changed |= self.go_backwards(self.cfg.order[i]);
            }
            if !changed {
                break;
            }
        }
    }

    /// Fills `state` with what comes to a row.
    fn defined_before(&mut self, row: u32) {
        let n = self.slots as usize;
        self.state.clear();
        if row == self.cfg.entry {
            self.state.resize(n, AT_ENTRY);
            return;
        }
        self.state.resize(n, 0);
        let mut e = self.cfg.blocks[row as usize].first_in;
        while e != NONE {
            let edge = self.cfg.edges[e as usize];
            let from = &self.defined[edge.from as usize * n..][..n];
            for (s, &x) in self.state.iter_mut().zip(from) {
                *s = match (*s, x) {
                    (0, x) | (x, 0) => x,
                    (s, x) if s == x => s,
                    _ => UNKNOWN,
                };
            }
            e = edge.next_in;
        }
    }
    fn used_after(&mut self, row: u32) {
        let n = self.slots as usize;
        self.state.clear();
        self.state.resize(n, 0);
        let mut e = self.cfg.blocks[row as usize].first_out;
        while e != NONE {
            let edge = self.cfg.edges[e as usize];
            let to = &self.used[edge.to as usize * n..][..n];
            for (s, &x) in self.state.iter_mut().zip(to) {
                *s = match (*s, x) {
                    (0, x) | (x, 0) => x,
                    (s, x) if s == x => s,
                    _ => MANY,
                };
            }
            e = edge.next_out;
        }
    }
    fn store(to: &mut [u32], state: &[u32], row: u32) -> bool {
        let to = &mut to[row as usize * state.len()..][..state.len()];
        let changed = to != state;
        to.copy_from_slice(state);
        changed
    }
    fn go_forwards(&mut self, row: u32) -> bool {
        self.defined_before(row);
        let [start, end, ..] = self.of_row[row as usize];
        for i in start..end {
            match self.steps[i as usize] {
                Step::Set(v, new) => {
                    if self.variables[v as usize].needed {
                        self.forget_dependent(&|x| x == v);
                    }
                    let slot = self.variables[v as usize].slot;
                    if slot != NONE {
                        self.state[slot as usize] = new;
                    }
                }
                Step::Parameters => {
                    for v in &self.variables {
                        if v.kind == Kind::Parameter && v.slot != NONE {
                            self.state[v.slot as usize] = UNKNOWN;
                        }
                    }
                    let variables = std::mem::take(&mut self.variables);
                    self.forget_dependent(&|x| variables[x as usize].kind == Kind::Parameter);
                    self.variables = variables;
                }
                Step::Use(_) | Step::Forget(_) => unreachable!(),
            }
        }
        Flow::store(&mut self.defined, &self.state, row)
    }
    fn forget_dependent(&mut self, f: &dyn Fn(u32) -> bool) {
        for s in &mut self.state {
            if *s >= DEFINED {
                let [start, end] = self.definitions[(*s - DEFINED) as usize].depends;
                if self.depends[start as usize..end as usize].iter().any(|&x| f(x)) {
                    *s = UNKNOWN;
                }
            }
        }
    }
    fn go_backwards(&mut self, row: u32) -> bool {
        self.used_after(row);
        let [.., start, end] = self.of_row[row as usize];
        for i in start..end {
            match self.steps[i as usize] {
                Step::Use(slot) => {
                    let s = &mut self.state[slot as usize];
                    *s = if *s == 0 || *s == row + ONE { row + ONE } else { MANY };
                }
                Step::Forget(slot) => self.state[slot as usize] = 0,
                Step::Set(..) | Step::Parameters => unreachable!(),
            }
        }
        Flow::store(&mut self.used, &self.state, row)
    }

    /// addToDefIfLocal. A definition at row 0 is one that is not sure.
    fn set(&mut self, a: &Ast, name: Node, row: u32, value: Node) {
        let i = self.number[a.string(name).0 as usize];
        if i == 0 {
            return;
        }
        let slot = self.variables[i as usize - 1].slot;
        let new = if row == RETURN_ROW || slot == NONE {
            UNKNOWN
        } else {
            let start = self.depends.len() as u32;
            let mut is_outside = false;
            if !value.is_null() {
                names_in(a, value, &mut |n| {
                    let i = self.number[a.string(n).0 as usize];
                    if i == 0 {
                        is_outside = true;
                        return;
                    }
                    let v = &mut self.variables[i as usize - 1];
                    v.needed = true;
                    is_outside |= v.kind == Kind::Catch;
                    if !self.depends[start as usize..].contains(&(i - 1)) {
                        self.depends.push(i - 1);
                    }
                });
            }
            self.definitions.push(Definition { at: row, depends: [start, self.depends.len() as u32], is_outside });
            self.definitions.len() as u32 - 1 + DEFINED
        };
        self.steps.push(Step::Set(i - 1, new));
    }
    /// computeMustDef.
    fn definitions_of(&mut self, a: &Ast, n: Node, row: u32, maybe: bool) {
        let sure = if maybe { RETURN_ROW } else { row };
        let t = a.token(n);
        match t {
            BLOCK | ROOT | FUNCTION => {}
            WHILE | DO | IF | FOR => self.definitions_of(a, a.condition(n), row, maybe),
            FOR_IN | FOR_OF | FOR_AWAIT_OF => {
                let mut to = a.first(n);
                if a.is_name_declaration(to) {
                    to = a.last(to);
                }
                if a.token(to) == NAME {
                    self.set(a, to, RETURN_ROW, Node::NULL);
                }
            }
            AND | OR | COALESCE | HOOK => {
                self.definitions_of(a, a.first(n), row, maybe);
                a.children(n).skip(1).for_each(|c| self.definitions_of(a, c, row, true));
            }
            VAR | LET | CONST => {
                for c in a.children(n) {
                    let value = a.first(c);
                    if !value.is_null() {
                        self.definitions_of(a, value, row, maybe);
                        self.set(a, c, sure, value);
                    }
                }
            }
            NAME => {
                if a.names.get(a.string(n)) == b"arguments" {
                    self.steps.push(Step::Parameters);
                }
            }
            INC | DEC if a.token(a.first(n)) == NAME => self.set(a, a.first(n), sure, Node::NULL),
            _ if is_assignment(t) && a.token(a.first(n)) == NAME => {
                self.definitions_of(a, a.last(n), row, maybe);
                self.set(a, a.first(n), sure, a.last(n));
            }
            // The object of a property that gets a value is one of the children, `arguments` too.
            _ => a.children(n).for_each(|c| self.definitions_of(a, c, row, maybe)),
        }
    }

    fn slot_of(&self, a: &Ast, name: Node) -> Option<u32> {
        let i = self.number[a.string(name).0 as usize].checked_sub(1)?;
        Some(self.variables[i as usize].slot).filter(|&s| s != NONE)
    }
    fn forget(&mut self, a: &Ast, name: Node, maybe: bool) {
        if let Some(s) = self.slot_of(a, name).filter(|_| !maybe) {
            self.steps.push(Step::Forget(s));
        }
    }
    /// computeMayUse: from the last to the first.
    fn uses_of(&mut self, a: &Ast, n: Node, maybe: bool) {
        let t = a.token(n);
        match t {
            BLOCK | ROOT | FUNCTION => {}
            NAME => {
                if let Some(s) = self.slot_of(a, n) {
                    self.steps.push(Step::Use(s));
                }
            }
            WHILE | DO | IF | FOR => self.uses_of(a, a.condition(n), maybe),
            FOR_IN | FOR_OF | FOR_AWAIT_OF => self.uses_of(a, a.second(n), maybe),
            VAR | LET | CONST => {
                let name = a.first(n);
                if !a.first(name).is_null() {
                    self.uses_of(a, a.first(name), maybe);
                    self.forget(a, name, maybe);
                }
            }
            _ if is_assignment(t) && a.token(a.first(n)) == NAME => {
                self.forget(a, a.first(n), maybe);
                if t != ASSIGN {
                    self.uses_of(a, a.first(n), maybe);
                }
                self.uses_of(a, a.last(n), maybe);
            }
            _ => {
                let is_choice = matches!(t, AND | OR | COALESCE | HOOK);
                let first = a.first(n);
                let mut c = a.last(n);
                while !c.is_null() {
                    self.uses_of(a, c, maybe || is_choice && c != first);
                    if c == first {
                        break;
                    }
                    c = a.previous(c);
                }
            }
        }
    }

    fn candidates(&mut self, a: &Ast, n: Node, out: &mut Vec<Candidate>) {
        if a.token(n) == FUNCTION {
            return;
        }
        let mut c = a.first(n);
        while !c.is_null() {
            self.candidates(a, c, out);
            c = a.next(c);
        }
        let Some(row) = self.cfg.find(n) else { return };
        let mut has_state = false;
        names_in(a, n, &mut |x| {
            let Some(slot) = self.slot_of(a, x) else { return };
            let p = a.parent(x);
            let is_written = match a.token(p) {
                VAR | LET | CONST | INC | DEC | PARAM_LIST | CATCH => true,
                t => is_assignment(t) && a.first(p) == x,
            };
            if x == n || is_written {
                return;
            }
            if !std::mem::replace(&mut has_state, true) {
                self.defined_before(row);
            }
            let s = self.state[slot as usize];
            if s >= DEFINED && !self.definitions[(s - DEFINED) as usize].is_outside {
                let variable = self.number[a.string(x).0 as usize] - 1;
                out.push(Candidate { variable, definition: s - DEFINED, node: x, row });
            }
        });
    }

    fn depends(&self, d: u32) -> &[u32] {
        let [start, end] = self.definitions[d as usize].depends;
        &self.depends[start as usize..end as usize]
    }

    fn replace(&mut self, p: &mut Program, body: Node) {
        let mut all = vec![];
        self.candidates(&p.ast, body, &mut all);
        let mut gone = vec![false; all.len()];
        for i in 0..all.len() {
            if gone[i] {
                continue;
            }
            let c = &all[i];
            let Some(definition) = self.can_inline(p, c) else { continue };
            move_value(p, definition, c.node);
            let d = self.depends(c.definition);
            if d.is_empty() {
                continue;
            }
            for (j, other) in all.iter().enumerate().skip(i + 1) {
                let o = self.depends(other.definition);
                gone[j] |= o.contains(&c.variable) && !d.iter().all(|x| o.contains(x));
            }
        }
    }

    /// The NAME or ASSIGN whose value can move to the candidate.
    fn can_inline(&mut self, p: &Program, c: &Candidate) -> Option<Node> {
        let a = &p.ast;
        let v = &self.variables[c.variable as usize];
        let from = self.definitions[c.definition as usize].at;
        let (from_node, to_node) = (self.cfg.blocks[from as usize].node, self.cfg.blocks[c.row as usize].node);
        if a.token(from_node) == FUNCTION {
            return None;
        }
        let mut found = Node::NULL;
        find_definition(a, from_node, v.name, &mut found);
        if found.is_null() || a.token(found) == ASSIGN && a.token(a.parent(found)) != EXPR_RESULT {
            return None;
        }
        let value = a.last(found);
        if is_within_loop(a, c.node) || !is_safe(a, value) || p.effects().may_have(value) {
            return None;
        }
        let mut count = 0;
        names_in(a, to_node, &mut |n| {
            count += (a.string(n) == v.name && !is_chain_target(a, n, to_node)) as u32;
        });
        if count != 1 {
            return None;
        }
        let slot = v.slot;
        self.used_after(from);
        if self.state[slot as usize] < ONE {
            return None;
        }
        let names: Vec<Str> =
            self.depends(c.definition).iter().map(|&x| self.variables[x as usize].name).collect();
        let mut n = found;
        while n != from_node {
            let mut next = a.next(n);
            while !next.is_null() {
                if has_effects(p, next, Some(&names)) {
                    return None;
                }
                next = a.next(next);
            }
            n = a.parent(n);
        }
        let mut n = c.node;
        while n != to_node {
            let mut other = a.first(a.parent(n));
            while other != n {
                if has_effects(p, other, Some(&names)) {
                    return None;
                }
                other = a.next(other);
            }
            n = a.parent(n);
        }
        if !self.can_see_all(a, value, value, c.variable) {
            return None;
        }
        let is_statement = matches!(a.token(a.parent(from_node)), SCRIPT | BLOCK | ROOT | MODULE_BODY);
        if is_statement && a.next(from_node) != to_node && self.has_effects_between(p, from, c.row) {
            return None;
        }
        Some(found)
    }

    /// isRhsSafeToInline: where the variable is declared, all names of its value have a meaning.
    fn can_see_all(&mut self, a: &Ast, n: Node, value: Node, variable: u32) -> bool {
        if a.token(n) == NAME && a.string(n) != Str(0) && !self.can_see(a, a.string(n), value, variable) {
            return false;
        }
        a.children(n).all(|c| self.can_see_all(a, c, value, variable))
    }
    fn can_see(&mut self, a: &Ast, name: Str, value: Node, variable: u32) -> bool {
        let i = self.number[name.0 as usize];
        if i != 0 {
            return match self.variables[i as usize - 1].kind {
                Kind::Function | Kind::Parameter => true,
                Kind::Body => self.variables[variable as usize].kind == Kind::Body,
                Kind::Catch => false,
            };
        }
        if self.declared.is_empty() {
            self.declared.resize(a.names.len(), false);
            for i in 1..a.len() as u32 {
                let n = Node(i);
                if a.token(n) == NAME && !a.parent(n).is_null() && is_declaration(a, n) {
                    self.declared[a.string(n).0 as usize] = true;
                }
            }
        }
        self.declared[name.0 as usize] && !declares(a, value, name)
    }

    /// CheckPathsBetweenNodes.somePathsSatisfyPredicate, without the first and the last node.
    fn has_effects_between(&mut self, p: &Program, from: u32, to: u32) -> bool {
        self.mark.clear();
        self.mark.resize(self.cfg.blocks.len(), 0);
        self.back.clear();
        self.back.resize(self.cfg.edges.len(), false);
        self.find_back_edges(from);
        self.follow(p, from, from, to)
    }
    fn find_back_edges(&mut self, row: u32) {
        self.mark[row as usize] = 1;
        let mut e = self.cfg.blocks[row as usize].first_out;
        while e != NONE {
            let edge = self.cfg.edges[e as usize];
            match self.mark[edge.to as usize] {
                0 => self.find_back_edges(edge.to),
                1 => self.back[e as usize] = true,
                _ => {}
            }
            e = edge.next_out;
        }
        self.mark[row as usize] = 2;
    }
    fn follow(&mut self, p: &Program, row: u32, from: u32, to: u32) -> bool {
        if row == to {
            return false;
        }
        // A row that has been here has no edges left to go.
        if std::mem::replace(&mut self.mark[row as usize], 3) == 3 {
            return false;
        }
        if row != from && has_effects(p, self.cfg.blocks[row as usize].node, None) {
            return true;
        }
        let mut e = self.cfg.blocks[row as usize].first_out;
        while e != NONE {
            let edge = self.cfg.edges[e as usize];
            if !self.back[e as usize] && self.follow(p, edge.to, from, to) {
                return true;
            }
            e = edge.next_out;
        }
        false
    }
}

fn declares(a: &Ast, n: Node, name: Str) -> bool {
    a.token(n) == NAME && a.string(n) == name && is_declaration(a, n) || a.children(n).any(|c| declares(a, c, name))
}

fn find_definition(a: &Ast, n: Node, name: Str, found: &mut Node) {
    let mut c = a.first(n);
    while !c.is_null() {
        if !a.enters_block(c) {
            find_definition(a, c, name, found);
        }
        c = a.next(c);
    }
    let is = match a.token(n) {
        NAME => a.string(n) == name && !a.first(n).is_null(),
        ASSIGN => a.is_name_of(a.first(n), name),
        _ => false,
    };
    if is {
        *found = n;
    }
}

/// Whether n gets a value that goes on to become all of `to`.
fn is_chain_target(a: &Ast, n: Node, to: Node) -> bool {
    let mut p = a.parent(n);
    if a.token(p) != ASSIGN || a.first(p) != n {
        return false;
    }
    while p != to {
        if a.token(p) != ASSIGN {
            return false;
        }
        p = a.parent(p);
    }
    true
}

fn move_value(p: &mut Program, definition: Node, to: Node) {
    let value = p.ast.last(definition);
    let mut statement = p.ast.parent(definition);
    let around = p.ast.parent(to);
    if p.ast.token(definition) == ASSIGN {
        while p.ast.token(p.ast.parent(statement)) == LABEL {
            statement = p.ast.parent(statement);
        }
        p.changed(statement);
        p.ast.detach(value);
        p.ast.detach(statement);
    } else if p.ast.token(statement) == CONST {
        p.unsupported(statement, "constants after ES5");
    } else {
        p.ast.detach(value);
    }
    p.ast.replace(to, value);
    p.changed(around);
}
