//! PureFunctionIdentifier: what each call can change, for the passes that remove or move calls.
//!
//! A call of `x.f()` can be a call of every function that any `f` was set to. So there is one node
//! in the graph for each name and one for each function, and what a function does goes to all its
//! names and from there to the functions that call it.
use crate::disambiguate::is_property_reflection;
use crate::globals::global_variables;
use crate::jsdoc::{bit, prop};
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::program::Program;
use crate::token::Token::*;
use crate::util::is_assignment;
use rustc_hash::FxHashMap;
use std::collections::VecDeque;

const THROWS: u8 = 1;
const GLOBAL: u8 = 2;
const THIS_: u8 = 4;
const ARGUMENTS: u8 = 8;
const ALL: u8 = 15;

/// AmbiguatedFunctionSummary.
#[derive(Clone, Copy, Default)]
struct Does {
    /// The parameters that it changes; the last one stands for all after it too.
    parameters: u64,
    flags: u8,
}
const ANYTHING: Does = Does { parameters: u64::MAX, flags: ALL };

/// Kinds of edges.
mod edge {
    /// The other name of the same function.
    pub const ALIAS: u8 = 1;
    pub const THROWS: u8 = 2;
    pub const IS_NEW: u8 = 4;
    pub const SAME_THIS: u8 = 8;
    pub const LOCAL_THIS: u8 = 16;
    /// An argument that counts whatever the parameter is.
    pub const ESCAPES: u8 = 32;
}
struct Edge {
    from: u32,
    to: u32,
    /// The arguments that others can know of.
    arguments: u64,
    flags: u8,
}

/// About variables, by name.
mod state {
    /// It can hold what others know of.
    pub const SHARED: u8 = 1;
    pub const PARAMETER: u8 = 2;
    pub const CAUGHT: u8 = 4;
    pub const GLOBAL: u8 = 8;
}

struct Call {
    node: Node,
    function: u32,
    throws: bool,
}

struct Finder<'a> {
    p: &'a Program,
    a: &'a Ast,
    graph: Vec<Does>,
    /// The node of the graph by name, for global variables and for properties.
    variables: Vec<u32>,
    properties: Vec<u32>,
    state: Vec<u8>,
    /// The function that declares the variable, and 1.
    declared: Vec<u32>,
    /// The names of properties that have a getter or a setter.
    is_accessor: Vec<bool>,
    /// What names are set to: the node of the graph, and a function or a name.
    values: Vec<(u32, Node)>,
    /// The names with a value, and those with an unknown one.
    is_set: Vec<bool>,
    is_unknown: Vec<bool>,
    /// The functions and their nodes in the graph. The first one is the program.
    functions: Vec<(Node, u32)>,
    calls: Vec<Call>,
    /// Properties that change, by the variable with the object.
    changed: Vec<(u32, Str)>,
    /// Variables that change, and whether they can hold what others know of then.
    assigned: Vec<(u32, Str, bool)>,
    arguments: Option<Str>,
    leaves: Vec<Node>,
}

/// The function that is walked.
#[derive(Clone, Copy)]
struct At {
    function: u32,
    is_analyzed: bool,
    /// The number of tries with a catch around.
    tries: u32,
}

/// collectCallableLeaves: false if it can be something else than functions and names.
fn leaves(a: &Ast, n: Node, out: &mut Vec<Node>) -> bool {
    match a.token(n) {
        FUNCTION | GETPROP | OPTCHAIN_GETPROP | NAME => {
            out.push(n);
            true
        }
        AND | OR | COALESCE => leaves(a, a.first(n), out) && leaves(a, a.second(n), out),
        COMMA | ASSIGN => leaves(a, a.second(n), out),
        HOOK => leaves(a, a.second(n), out) && leaves(a, a.last(n), out),
        _ => false,
    }
}

/// isDefinitelyRValue.
fn is_value(a: &Ast, n: Node, is_extern: bool) -> bool {
    let p = a.parent(n);
    match a.token(p) {
        AND | ARRAYLIT | CALL | COALESCE | COMMA | EQ | GETELEM | GETPROP | HOOK | INSTANCEOF | NEW | NOT | NAME
        | OPTCHAIN_CALL | OPTCHAIN_GETELEM | OPTCHAIN_GETPROP | OR | RETURN | SHEQ | TAGGED_TEMPLATELIT | TYPEOF
        | YIELD => true,
        CASE | IF | SWITCH | WHILE => a.first(p) == n,
        EXPR_RESULT => !is_extern,
        ASSIGN | CLASS => a.second(p) == n,
        STRING_KEY => a.token(a.parent(p)) == OBJECTLIT,
        _ => false,
    }
}
/// getRValueOfLValue.
fn value_of(a: &Ast, n: Node) -> Node {
    let p = a.parent(n);
    match a.token(p) {
        VAR | LET | CONST | OBJECTLIT => a.last(n),
        FUNCTION => p,
        t if is_assignment(t) => a.next(n),
        _ => Node::NULL,
    }
}

/// `f.call(…)` and `f.apply(…)`.
fn is_via_call(a: &Ast, n: Node) -> bool {
    let f = a.first(n);
    if !matches!(a.token(n), CALL | OPTCHAIN_CALL) || !a.is_normal_get(f) {
        return false;
    }
    let name = match a.token(f) {
        GETPROP | OPTCHAIN_GETPROP => f,
        _ if a.token(a.last(f)) == STRINGLIT => a.last(f),
        _ => return false,
    };
    matches!(a.names.get(a.string(name)), b"call" | b"apply")
        && matches!(a.token(a.first(f)), NAME | GETPROP | OPTCHAIN_GETPROP)
}
/// The function for the value and the one for the key, or null, of a call of goog.reflect.cache.
fn cache(a: &Ast, n: Node) -> Option<[Node; 2]> {
    let f = a.first(n);
    let is = |n: Node, t, s: &[u8]| a.token(n) == t && a.names.get(a.string(n)) == s;
    let is_cache = is(f, NAME, b"goog$reflect$cache")
        || is(f, GETPROP, b"cache") && is(a.first(f), GETPROP, b"reflect") && is(a.first(a.first(f)), NAME, b"goog");
    if a.token(n) != CALL || !is_cache || !matches!(a.child_count(n), 4 | 5) {
        return None;
    }
    let value = a.next(a.next(a.next(f)));
    Some([value, a.next(value)])
}
/// allArgsUnescapedLocal.
pub fn has_only_local_arguments(a: &Ast, n: Node) -> bool {
    a.children(n).skip(1).all(|c| a.is_local_value(c))
}

impl Finder<'_> {
    fn new_node(&mut self) -> u32 {
        self.graph.push(Does::default());
        self.is_set.push(false);
        self.is_unknown.push(false);
        self.graph.len() as u32 - 1
    }
    fn variable(&mut self, s: Str) -> u32 {
        let i = s.0 as usize;
        if self.state[i] & state::GLOBAL == 0 {
            return 0;
        }
        if self.variables[i] == 0 {
            self.variables[i] = self.new_node();
        }
        self.variables[i]
    }
    fn property(&mut self, s: Str) -> u32 {
        let i = s.0 as usize;
        if self.is_accessor[i] {
            return 0;
        }
        if self.properties[i] == 0 {
            self.properties[i] = self.new_node();
        }
        self.properties[i]
    }
    /// The node of the graph for a name, or 0: it can do anything.
    fn named(&mut self, n: Node) -> u32 {
        let s = self.a.string(n);
        if self.a.token(n) == NAME { self.variable(s) } else { self.property(s) }
    }

    /// A use of a name, which can give it a value (populateFunctionDefinitions).
    fn reference(&mut self, node: u32, n: Node, is_extern: bool) {
        let a = self.a;
        if node == 0 || self.is_unknown[node as usize] || is_value(a, n, is_extern) {
            return;
        }
        let value = value_of(a, n);
        let start = self.leaves.len();
        if value.is_null() || !leaves(a, value, &mut self.leaves) {
            self.leaves.truncate(start);
            self.is_unknown[node as usize] = true;
            return;
        }
        self.is_set[node as usize] = true;
        for v in self.leaves.drain(start..) {
            if !(a.token(v) == NAME && a.names.get(a.string(v)) == b"undefined") {
                self.values.push((node, v));
            }
        }
    }

    fn walk_children(&mut self, n: Node, at: At) {
        let mut c = self.a.first(n);
        while !c.is_null() {
            self.walk(c, at);
            c = self.a.next(c);
        }
    }

    fn walk(&mut self, n: Node, mut at: At) {
        let a = self.a;
        let t = a.token(n);
        if t == FUNCTION {
            return self.function(n, at);
        }
        if t == TRY {
            let block = a.first(n);
            let has_catch = !a.first(a.next(block)).is_null();
            at.tries += has_catch as u32;
            self.walk(block, at);
            at.tries -= has_catch as u32;
            let mut c = a.next(block);
            while !c.is_null() {
                self.walk(c, at);
                c = a.next(c);
            }
            return;
        }
        self.walk_children(n, at);
        match t {
            NAME => {
                let s = a.string(n);
                if s == Str(0) {
                    return;
                }
                let node = self.variable(s);
                self.reference(node, n, false);
                let p = a.parent(n);
                if a.is_name_declaration(p) {
                    self.declared[s.0 as usize] = at.function + 1;
                    let value = a.first(n);
                    if !value.is_null() && !a.is_local_value(value) {
                        self.state[s.0 as usize] |= state::SHARED;
                    }
                } else if a.token(p) == CATCH {
                    self.declared[s.0 as usize] = at.function + 1;
                    self.state[s.0 as usize] |= state::CAUGHT;
                }
            }
            GETPROP | OPTCHAIN_GETPROP => {
                let node = self.property(a.string(n));
                self.reference(node, n, false);
            }
            STRING_KEY | MEMBER_FUNCTION_DEF | GETTER_DEF | SETTER_DEF if !a.has(n, flag::QUOTED) => {
                let node = self.property(a.string(n));
                self.reference(node, n, false);
            }
            CALL | NEW | OPTCHAIN_CALL | TAGGED_TEMPLATELIT => {
                self.reflection(n, false);
                self.calls.push(Call {
                    node: n,
                    function: if at.is_analyzed { at.function } else { 0 },
                    throws: at.tries == 0,
                });
            }
            CLASS | OBJECT_PATTERN | ARRAY_PATTERN | YIELD | AWAIT | FOR_OF | FOR_AWAIT_OF | ITER_SPREAD
            | OBJECT_SPREAD | ITER_REST | OBJECT_REST | DYNAMIC_IMPORT => self.p.unsupported(n, "after ES5"),
            _ if !at.is_analyzed => {}
            ASSIGN => {
                let to = a.first(n);
                self.target(at.function, to, a.is_local_value(a.next(to)));
            }
            FOR_IN => {
                let mut to = a.first(n);
                if a.is_name_declaration(to) {
                    to = a.first(to);
                }
                self.target(at.function, to, true);
            }
            INC | DEC | DELPROP => self.target(at.function, a.first(n), true),
            THROW if at.tries == 0 => self.function_node(at.function).flags |= THROWS,
            _ if is_assignment(t) => self.target(at.function, a.first(n), true),
            _ => {}
        }
    }

    fn reflection(&mut self, n: Node, is_extern: bool) {
        let f = self.a.first(n);
        let name = self.a.next(f);
        if self.a.token(n) == CALL
            && !name.is_null()
            && self.a.token(name) == STRINGLIT
            && is_property_reflection(self.a, f)
        {
            let node = self.property(self.a.string(name));
            self.reference(node, n, is_extern);
        }
    }

    fn function_node(&mut self, f: u32) -> &mut Does {
        &mut self.graph[self.functions[f as usize].1 as usize]
    }

    fn function(&mut self, n: Node, outer: At) {
        let a = self.a;
        let name = a.first(n);
        let node = self.new_node();
        self.functions.push((n, node));
        let function = self.functions.len() as u32 - 1;
        let is_pure = a.best_doc(n).is_some_and(|d| a.docs.has(d, bit::NOSIDEEFFECTS));
        if a.string(name) != Str(0) {
            let node = self.variable(a.string(name));
            self.reference(node, name, false);
            let of = if a.is_declaration(n) { outer.function } else { function };
            self.declared[a.string(name).0 as usize] = of + 1;
        }
        for c in a.children(a.second(n)) {
            if a.token(c) != NAME {
                self.p.unsupported(c, "a parameter after ES5");
            }
            self.declared[a.string(c).0 as usize] = function + 1;
            self.state[a.string(c).0 as usize] |= state::PARAMETER;
        }
        self.walk_children(a.last(n), At { function, is_analyzed: !is_pure, tries: 0 });
    }

    /// visitLhsNode.
    fn target(&mut self, f: u32, n: Node, is_local: bool) {
        let a = self.a;
        if !a.is_normal_get(n) {
            return self.assigned.push((f, a.string(n), is_local));
        }
        let of = a.first(n);
        match a.token(of) {
            THIS => self.function_node(f).flags |= THIS_,
            NAME => self.changed.push((f, a.string(of))),
            _ => *self.function_node(f) = ANYTHING,
        }
    }

    // --- after the walk

    fn walk_externs(&mut self, n: Node, functions: &mut Vec<Node>) {
        let a = self.a;
        let mut c = a.first(n);
        while !c.is_null() {
            self.walk_externs(c, functions);
            c = a.next(c);
        }
        match a.token(n) {
            NAME if a.string(n) != Str(0) => {
                let node = self.variable(a.string(n));
                self.reference(node, n, true);
            }
            GETPROP | OPTCHAIN_GETPROP => {
                let node = self.property(a.string(n));
                self.reference(node, n, true);
            }
            STRING_KEY | MEMBER_FUNCTION_DEF | GETTER_DEF | SETTER_DEF if !a.has(n, flag::QUOTED) => {
                let node = self.property(a.string(n));
                self.reference(node, n, true);
            }
            CALL => self.reflection(n, true),
            FUNCTION => functions.push(n),
            CLASS => self.p.unsupported(n, "after ES5"),
            _ => {}
        }
    }

    /// updateSideEffectsForExternFunction.
    fn declare_extern(&mut self, f: Node, node: u32) {
        let a = self.a;
        let x = &mut self.graph[node as usize];
        let Some(d) = a.best_doc(f) else {
            *x = ANYTHING;
            return;
        };
        if let Some((has_this, has_arguments)) = a.docs.modifies(d, &a.names) {
            x.flags |= if has_this { THIS_ } else { 0 };
            if has_arguments {
                x.flags |= ARGUMENTS;
                x.parameters = u64::MAX;
            }
        }
        if a.docs.get(d, prop::THROWS_ANNOTATIONS).is_some() {
            x.flags |= THROWS;
        }
        if !a.docs.has(d, bit::NOSIDEEFFECTS) && x.flags == 0 {
            *x = ANYTHING;
        }
    }

    fn is_local_variable(&self, s: Str, f: u32) -> bool {
        const NOT: u8 = state::SHARED | state::PARAMETER | state::CAUGHT;
        let i = s.0 as usize;
        self.arguments == Some(s) || self.declared[i] == f + 1 && self.state[i] & NOT == 0
    }
    /// holdsLocalValue.
    fn is_local(&self, n: Node, f: u32) -> bool {
        self.a.is_local_value(n) || self.a.token(n) == NAME && self.is_local_variable(self.a.string(n), f)
    }

    /// What functions do with their variables.
    fn finish_functions(&mut self) {
        for (f, s, is_local) in std::mem::take(&mut self.assigned) {
            if self.declared[s.0 as usize] == f + 1 {
                self.state[s.0 as usize] |= if is_local { 0 } else { state::SHARED };
            } else if self.arguments != Some(s) {
                *self.function_node(f) = ANYTHING;
            }
        }
        for (f, s) in std::mem::take(&mut self.changed) {
            if self.is_local_variable(s, f) {
                continue;
            }
            let state = self.state[s.0 as usize];
            if self.declared[s.0 as usize] == f + 1 && state & (state::PARAMETER | state::SHARED) == state::PARAMETER {
                let list = self.a.second(self.functions[f as usize].0);
                let at = self.a.children(list).position(|c| self.a.string(c) == s).expect("a parameter");
                let x = self.function_node(f);
                x.flags |= ARGUMENTS;
                x.parameters |= if at < 64 { 1 << at } else { u64::MAX };
            } else {
                *self.function_node(f) = ANYTHING;
            }
        }
    }

    /// getSummariesForCallee: the nodes of the graph that the call can be of.
    fn callees(&mut self, n: Node, names: &FxHashMap<Node, Vec<u32>>, of: &FxHashMap<Node, u32>, out: &mut Vec<u32>) {
        let a = self.a;
        out.clear();
        let mut found = std::mem::take(&mut self.leaves);
        let is_known = if let Some([value, key]) = cache(a, n) {
            leaves(a, value, &mut found) && (key.is_null() || leaves(a, key, &mut found))
        } else if is_via_call(a, n) {
            found.push(a.first(a.first(n)));
            true
        } else {
            leaves(a, a.first(n), &mut found)
        };
        if !is_known {
            out.push(0);
        } else {
            for &c in &found {
                if a.token(c) != FUNCTION {
                    out.push(self.named(c));
                } else if let Some(names) = names.get(&c) {
                    out.extend(names);
                } else {
                    out.push(of[&c]);
                }
            }
        }
        found.clear();
        self.leaves = found;
    }

    /// visitCall.
    fn edges_of(&mut self, c: &Call, callees: &[u32], out: &mut Vec<Edge>) {
        let (a, e, n) = (self.a, self.p.effects(), c.node);
        let does_something = match a.token(n) {
            CALL => e.call(n),
            NEW => e.construct(n),
            _ => true,
        };
        if !does_something {
            return;
        }
        let f = a.first(n);
        let is_via_call = is_via_call(a, n);
        let is_new = a.token(n) == NEW;
        let mut flags = if c.throws { edge::THROWS } else { 0 };
        let mut arguments = 0;
        if is_via_call || a.token(n) == TAGGED_TEMPLATELIT || cache(a, n).is_some() {
            flags |= if has_only_local_arguments(a, n) { 0 } else { edge::ESCAPES };
        } else {
            for (i, x) in a.children(n).skip(1).enumerate() {
                if !self.is_local(x, c.function) {
                    if i < 64 { arguments |= 1 << i } else { flags |= edge::ESCAPES }
                }
            }
        }
        let is_get = matches!(a.token(f), GETPROP | OPTCHAIN_GETPROP);
        if is_new {
            flags |= edge::IS_NEW;
        } else {
            let this = if is_via_call {
                a.next(f)
            } else if is_get {
                a.first(f)
            } else {
                Node::NULL
            };
            if !this.is_null() && a.token(this) == THIS {
                flags |= edge::SAME_THIS;
            }
            if !is_via_call && is_get && self.is_local(a.first(f), c.function) {
                flags |= edge::LOCAL_THIS;
            }
        }
        let to = self.functions[c.function as usize].1;
        out.extend(callees.iter().map(|&from| Edge { from, to, arguments, flags }));
    }
}

/// SideEffectPropagation.propagate.
fn propagate(from: Does, e: &Edge, to: &mut Does) -> bool {
    let before = *to;
    if e.flags & edge::ALIAS != 0 {
        to.flags |= from.flags;
        to.parameters |= from.parameters;
    } else if from.flags & GLOBAL != 0
        || from.flags & ARGUMENTS != 0 && (e.flags & edge::ESCAPES != 0 || from.parameters & e.arguments != 0)
    {
        *to = ANYTHING;
    } else {
        if e.flags & edge::THROWS != 0 {
            to.flags |= from.flags & THROWS;
        }
        if from.flags & THIS_ != 0 && e.flags & edge::IS_NEW == 0 {
            if e.flags & edge::SAME_THIS != 0 {
                to.flags |= THIS_;
            } else if e.flags & edge::LOCAL_THIS == 0 {
                *to = ANYTHING;
            }
        }
    }
    to.flags != before.flags || to.parameters != before.parameters
}

fn spread(graph: &mut [Does], edges: &[Edge]) {
    let mut start = vec![0u32; graph.len() + 1];
    edges.iter().for_each(|e| start[e.from as usize + 1] += 1);
    (1..start.len()).for_each(|i| start[i] += start[i - 1]);
    let mut at = start.clone();
    let mut sorted = vec![0u32; edges.len()];
    for (i, e) in edges.iter().enumerate() {
        sorted[at[e.from as usize] as usize] = i as u32;
        at[e.from as usize] += 1;
    }
    let mut waits: Vec<bool> = graph.iter().map(|x| x.flags != 0).collect();
    let mut queue: VecDeque<u32> = (0..graph.len() as u32).filter(|&i| waits[i as usize]).collect();
    while let Some(i) = queue.pop_front() {
        let i = i as usize;
        waits[i] = false;
        for &e in &sorted[start[i] as usize..start[i + 1] as usize] {
            let e = &edges[e as usize];
            let from = graph[i];
            if propagate(from, e, &mut graph[e.to as usize]) && !std::mem::replace(&mut waits[e.to as usize], true) {
                queue.push_back(e.to);
            }
        }
    }
}

pub fn mark_pure_functions(p: &mut Program) {
    let count = p.ast.names.len();
    let mut is_accessor = vec![false; count];
    p.accessors.keys().for_each(|s| is_accessor[s.0 as usize] = true);
    let mut state = vec![0; count];
    let mut globals = vec![];
    global_variables(&p.ast, p.externs, &mut globals);
    global_variables(&p.ast, p.js, &mut globals);
    globals.iter().for_each(|s| state[s.0 as usize] = state::GLOBAL);
    let mut x = Finder {
        p,
        a: &p.ast,
        graph: vec![ANYTHING, Does::default()],
        variables: vec![0; count],
        properties: vec![0; count],
        state,
        declared: vec![0; count],
        is_accessor,
        values: vec![],
        is_set: vec![false; 2],
        is_unknown: vec![false; 2],
        functions: vec![(p.js, 1)],
        calls: vec![],
        changed: vec![],
        assigned: vec![],
        arguments: p.ast.names.find(b"arguments"),
        leaves: vec![],
    };
    let mut externs = vec![];
    x.walk_externs(p.externs, &mut externs);
    x.walk(p.js, At { function: 0, is_analyzed: false, tries: 0 });
    x.finish_functions();

    // What names stand for.
    for s in 0..count {
        for node in [x.variables[s], x.properties[s]] {
            if node != 0 && (x.is_unknown[node as usize] || !x.is_set[node as usize]) {
                x.is_unknown[node as usize] = true;
                x.graph[node as usize] = ANYTHING;
            }
        }
    }
    let of: FxHashMap<Node, u32> = x.functions.iter().copied().collect();
    let mut edges = vec![];
    let mut names: FxHashMap<Node, Vec<u32>> = FxHashMap::default();
    for (to, value) in std::mem::take(&mut x.values) {
        if x.is_unknown[to as usize] {
            continue;
        }
        let from = if p.ast.token(value) == FUNCTION {
            names.entry(value).or_default().push(to);
            let Some(&f) = of.get(&value) else { continue };
            f
        } else {
            x.named(value)
        };
        edges.push(Edge { from, to, arguments: 0, flags: edge::ALIAS });
    }
    for f in externs {
        for &node in names.get(&f).into_iter().flatten() {
            x.declare_extern(f, node);
        }
    }
    let calls = std::mem::take(&mut x.calls);
    let mut callees = vec![];
    for c in calls.iter().filter(|c| c.function != 0) {
        x.callees(c.node, &names, &of, &mut callees);
        x.edges_of(c, &callees, &mut edges);
    }
    spread(&mut x.graph, &edges);

    // markPureFunctionCalls
    let mut marks: Vec<(Node, u32)> = Vec::with_capacity(calls.len());
    for c in &calls {
        let n = c.node;
        x.callees(n, &names, &of, &mut callees);
        let mut does = callees.iter().fold(0, |f, &c| f | x.graph[c as usize].flags);
        if p.ast.token(n) == NEW {
            does &= !THIS_;
        } else if does & THIS_ != 0 && is_via_call(&p.ast, n) {
            does = does & !THIS_ | ARGUMENTS;
        }
        if does & GLOBAL != 0 {
            does |= ARGUMENTS | THIS_;
        }
        let e = p.effects();
        if !(if p.ast.token(n) == NEW { e.construct(n) } else { e.call(n) }) {
            does = 0;
        }
        let without = |what: u8, f: u32| if does & what == 0 { f } else { 0 };
        marks.push((
            n,
            without(GLOBAL, flag::NO_GLOBAL_CHANGE)
                | without(THIS_, flag::NO_THIS_CHANGE)
                | without(ARGUMENTS, flag::NO_ARGUMENT_CHANGE)
                | without(THROWS, flag::NO_THROW),
        ));
    }
    for (n, flags) in marks {
        if p.ast.flags(n) & flag::NO_EFFECTS != flags {
            p.ast.set(n, flag::NO_EFFECTS, false);
            p.ast.set(n, flags, true);
            p.changed(n);
        }
    }
}
