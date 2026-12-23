//! InlineFunctions with FunctionInjector: the body of a function in the place of a call.
//!
//! One walk over the program collects the calls, the functions and how names are used; the rest looks
//! at these lists. A function that is used up by its last call is moved there and not copied, and so
//! are the arguments.
use crate::decompose::{Decomposer, Kind, can_change};
use crate::disambiguate::is_property_reflection;
use crate::globals::{global_names, is_within_loop};
use crate::inject::{Mutator, SELF, replace_returns, set_uninitialized};
use crate::jsdoc::bit;
use crate::names::{Names, Str};
use crate::node::{Ast, Node, flag};
use crate::print::cost;
use crate::program::Program;
use crate::token::Token::{self, *};
use crate::util::is_assignment;
use rustc_hash::FxHashMap;

// What is known of a function.
const INLINE: u16 = 1;
const REMOVE: u16 = 1 << 1;
/// It only returns something, or does nothing.
const DIRECT: u16 = 1 << 2;
const THIS: u16 = 1 << 3;
const INNER: u16 = 1 << 4;
const DECLARES: u16 = 1 << 5;
/// No part of the body runs only sometimes.
const TRIVIAL: u16 = 1 << 6;
/// Taken off the list.
const DROPPED: u16 = 1 << 7;
/// The body has calls that get a function, too.
const HAS_CALLS: u16 = 1 << 8;
/// `node` is a copy from before anything changed.
const COPY: u16 = 1 << 9;
const ENCOURAGED: u16 = 1 << 10;
const MODIFIES: u16 = 1 << 11;

/// What the body does with a parameter.
pub mod uses {
    pub const ONE: u8 = 1;
    pub const MANY: u8 = 2;
    pub const AFTER_EFFECT: u8 = 4;
    pub const AFTER_NAME: u8 = 8;
    pub const MODIFIED: u8 = 16;
}

struct Function {
    /// The definition: the function or the VAR that has it, or null for one that is called right there.
    statement: Node,
    node: Node,
    /// EMPTY for one without a statement; then `label` is its name.
    name: Str,
    label: u32,
    /// Of its parameters in `uses`.
    uses: u32,
    /// The first and the last of its calls, plus one.
    calls: [u32; 2],
    direct: u32,
    block: u32,
    cost: u32,
    returns: u32,
    is: u16,
}
impl Function {
    fn is(&self, bits: u16) -> bool {
        self.is & bits != 0
    }
}

struct Call {
    node: Node,
    function: u32,
    next: u32,
    direct: bool,
    prepare: bool,
    dropped: bool,
}

// How a name is used, other than to call it.
const TARGET: u8 = 1;
const VALUE: u8 = 2;
const NONE: u32 = u32::MAX;

/// The first walk.
struct Collect<'a> {
    a: &'a Ast,
    declared: Vec<Node>,
    /// By name: the function that declares it.
    owner: Vec<Node>,
    used: Vec<u8>,
    /// Functions, with their statements.
    functions: Vec<(Node, Node)>,
    /// Calls and what they call, a name or a function.
    calls: Vec<(Node, Node)>,
    function: Node,
}
impl Collect<'_> {
    fn visit(&mut self, n: Node) {
        let a = self.a;
        let t = a.token(n);
        let around = self.function;
        if t == FUNCTION {
            self.function = n;
        }
        let mut c = a.first(n);
        while !c.is_null() {
            self.visit(c);
            c = a.next(c);
        }
        self.function = around;
        match t {
            NAME => self.name(n),
            VAR | LET | CONST if a.is_statement(n) => {
                let f = a.first(a.first(n));
                if a.token(a.first(n)) == NAME && !f.is_null() && a.token(f) == FUNCTION {
                    self.functions.push((n, f));
                }
            }
            FUNCTION if a.is_declaration(n) => self.functions.push((n, n)),
            CALL | OPTCHAIN_CALL => {
                let f = a.first(n);
                let f = if is_call_method(a, n) { a.first(f) } else { f };
                if a.token(f) == FUNCTION {
                    self.functions.push((Node::NULL, f));
                }
                if matches!(a.token(f), FUNCTION | NAME) {
                    self.calls.push((n, f));
                }
            }
            _ => {}
        }
    }
    fn name(&mut self, n: Node) {
        let a = self.a;
        let p = a.parent(n);
        let i = a.string(n).0 as usize;
        match a.token(p) {
            VAR | LET | CONST | PARAM_LIST | CATCH | FUNCTION => {
                if self.declared[i].is_null() {
                    self.declared[i] = n;
                    self.owner[i] = self.function;
                }
                if matches!(a.token(p), PARAM_LIST | CATCH) {
                    self.used[i] |= TARGET;
                }
            }
            CALL | OPTCHAIN_CALL if a.first(p) == n => {}
            GETPROP | OPTCHAIN_GETPROP | GETELEM
                if a.first(p) == n && {
                    let call = a.parent(p);
                    a.token(call) == CALL && a.first(call) == p && is_call_method(a, call)
                } => {}
            _ => self.used[i] |= if a.is_lvalue(n) { TARGET } else { VALUE },
        }
    }
}

/// isFunctionObjectCall.
pub fn is_call_method(a: &Ast, call: Node) -> bool {
    let f = a.first(call);
    match a.token(f) {
        GETPROP | OPTCHAIN_GETPROP => a.names.get(a.string(f)) == b"call",
        GETELEM | OPTCHAIN_GETELEM => {
            a.token(a.last(f)) == STRINGLIT && a.names.get(a.string(a.last(f))) == b"call"
        }
        _ => false,
    }
}

/// One look at the body of a function.
struct Look<'a> {
    p: &'a Program,
    /// By name: the number of the parameter plus one.
    place: &'a [u32],
    uses: &'a mut [u8],
    is_local: &'a dyn Fn(Str) -> bool,
    /// The names of the function.
    names: [Str; 2],
    has_effect: bool,
    has_name: bool,
    loops: u32,
    /// In a function in it; in one with its own `this`.
    inner: bool,
    own_this: bool,
    found: Found,
}
#[derive(Default, Clone, Copy)]
struct Found {
    blocked: bool,
    this: bool,
    inner: bool,
}
impl Look<'_> {
    fn visit(&mut self, n: Node) {
        let a = &self.p.ast;
        let t = a.token(n);
        let is_loop = matches!(t, FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | DO | WHILE);
        let before = (self.inner, self.own_this);
        if is_loop {
            self.loops += 1;
        } else if t == FUNCTION {
            self.found.inner = true;
            self.inner = true;
            self.own_this |= !a.has(n, flag::ARROW_FN);
        }
        let mut c = a.first(n);
        while !c.is_null() {
            self.visit(c);
            c = a.next(c);
        }
        (self.inner, self.own_this) = before;
        let mut parameter = 0;
        match t {
            NAME => {
                let s = a.string(n);
                parameter = self.place.get(s.0 as usize).copied().unwrap_or(0) as usize;
                if s != Names::EMPTY && self.names.contains(&s)
                    || match a.names.get(s) {
                        b"arguments" => !self.own_this,
                        b"eval" => true,
                        _ => false,
                    }
                {
                    self.found.blocked = true;
                }
                if parameter != 0 {
                    let u = &mut self.uses[parameter - 1];
                    *u |= if *u & uses::ONE != 0 { uses::MANY } else { uses::ONE };
                    if self.has_name {
                        *u |= uses::AFTER_NAME;
                    }
                    if self.inner || a.is_lvalue(n) && !matches!(a.token(a.declaring_parent(n)), CONST | LET) {
                        *u |= uses::MODIFIED;
                    }
                }
                self.has_name = true;
            }
            Token::THIS => self.found.this |= !self.own_this,
            SUPER | NEW_TARGET => self.found.blocked = true,
            _ if is_loop => {
                self.loops -= 1;
                if self.loops == 0 && !self.has_effect {
                    self.uses.iter_mut().for_each(|u| *u &= !uses::AFTER_EFFECT);
                }
            }
            CALL => self.has_effect = self.has_effect || self.p.effects().call(n),
            NEW => self.has_effect = self.has_effect || self.p.effects().construct(n),
            DELPROP => self.has_effect = true,
            INC | DEC => self.assign(n),
            t if is_assignment(t) => self.assign(n),
            _ => {}
        }
        if parameter != 0 && (self.has_effect || self.loops != 0) {
            self.uses[parameter - 1] |= uses::AFTER_EFFECT;
        }
    }
    fn assign(&mut self, n: Node) {
        let a = &self.p.ast;
        let to = a.first(n);
        self.has_effect |= a.token(to) != NAME || !(self.is_local)(a.string(to));
    }
}

/// bodyMayHaveConditionalCode, for all of the body.
fn is_trivial(a: &Ast, body: Node) -> bool {
    let conditional = |n: Node| {
        matches!(a.token(n), FUNCTION | AND | OR | HOOK | COALESCE | OPTCHAIN_CALL | OPTCHAIN_GETELEM | OPTCHAIN_GETPROP)
    };
    let s = a.first(body);
    s.is_null()
        || a.has_one_child(body) && matches!(a.token(s), RETURN | EXPR_RESULT) && !a.any(s, &conditional, &|_| true)
}

/// Whether there are declarations and how many returns, without looking into expressions.
pub fn shallow(a: &Ast, body: Node) -> (bool, u32) {
    fn visit(a: &Ast, n: Node, out: &mut (bool, u32)) {
        match a.token(n) {
            RETURN => out.1 += 1,
            VAR | LET | CONST => out.0 = true,
            FUNCTION | CLASS => out.0 |= a.is_declaration(n),
            _ => {}
        }
        if a.token(n) == BLOCK || a.token(n) != FUNCTION && a.has_statements(a.parent(n)) {
            a.children(n).for_each(|c| visit(a, c, out));
        }
    }
    let mut out = (false, 0);
    visit(a, body, &mut out);
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Site {
    Unsupported,
    Statement,
    Assignment,
    Variable,
    Movable,
    Decomposable,
}

struct Inliner<'a> {
    p: &'a mut Program,
    functions: Vec<Function>,
    calls: Vec<Call>,
    /// By name: the number of the function plus one.
    function_of: Vec<u32>,
    call_of: FxHashMap<Node, u32>,
    uses: Vec<u8>,
    owner: Vec<Node>,
    m: Mutator,
    d: Decomposer,
    /// By function: whether it has `eval`, and the function in it: null if there is none, itself if
    /// there is more than one.
    callers: FxHashMap<Node, (bool, Node)>,
    /// How many functions have no statement.
    labels: u32,
}

pub fn inline_functions(p: &mut Program) {
    let count = p.ast.names.len();
    let a = &p.ast;
    let mut declared = vec![Node::NULL; count];
    global_names(a, p.externs, &mut |n| {
        let d = &mut declared[a.string(n).0 as usize];
        if d.is_null() {
            *d = n;
        }
    });
    let mut c = Collect {
        a,
        declared,
        owner: vec![Node::NULL; count],
        used: vec![0; count],
        functions: vec![],
        calls: vec![],
        function: Node::NULL,
    };
    c.visit(p.js);
    let Collect { declared, owner, used, functions, calls, .. } = c;
    if functions.is_empty() {
        return;
    }
    let mut i = Inliner {
        p,
        functions: Vec::with_capacity(functions.len()),
        calls: vec![],
        function_of: vec![0; count],
        call_of: FxHashMap::default(),
        uses: vec![],
        owner,
        m: Mutator::new(count),
        d: Decomposer { variables: declared, ..Default::default() },
        callers: FxHashMap::default(),
        labels: 0,
    };
    let mut direct_calls = FxHashMap::default();
    for (statement, f) in functions {
        if statement.is_null() {
            direct_calls.insert(f, i.functions.len() as u32);
        }
        i.add(statement, f, &used);
    }
    i.d.known = vec![false; count];
    for (call, callee) in calls {
        let f = if i.p.ast.token(callee) == NAME {
            i.function_of[i.p.ast.string(callee).0 as usize].wrapping_sub(1)
        } else {
            direct_calls[&callee]
        };
        if f != NONE && i.functions[f as usize].is(INLINE) {
            i.add_call(call, f);
        }
    }
    for f in &mut i.functions {
        if !f.is(INLINE) {
            f.is |= DROPPED;
        } else if f.name != Names::EMPTY {
            i.d.known[f.name.0 as usize] = true;
        }
    }
    for f in 0..i.functions.len() {
        let x = &i.functions[f];
        if x.is(DROPPED) {
            continue;
        }
        let keep = if x.direct + x.block != 0 { i.minimize_cost(f) } else { x.is(REMOVE) };
        if !keep {
            i.functions[f].is |= DROPPED;
        }
    }
    if i.functions.iter().all(|f| f.is(DROPPED)) {
        return;
    }
    (0..i.functions.len()).for_each(|f| i.resolve_conflicts(f));
    i.decompose();
    i.collect_calls();
    i.inline_all(i.p.js);
    i.remove();
}

impl Inliner<'_> {
    /// maybeAddFunction.
    fn add(&mut self, statement: Node, f: Node, used: &[u8]) {
        let a = &self.p.ast;
        let mut name = Names::EMPTY;
        let mut other = 0;
        let mut is = INLINE | REMOVE;
        if !statement.is_null() {
            name = a.string(a.first(statement));
            let i = &mut self.function_of[name.0 as usize];
            if *i != 0 {
                // Defined twice.
                self.functions[*i as usize - 1].is &= !(INLINE | REMOVE);
                return;
            }
            *i = self.functions.len() as u32 + 1;
            other = used[name.0 as usize];
        }
        let label = self.labels;
        self.labels += statement.is_null() as u32;
        if other != 0 {
            is &= if other & TARGET != 0 { !(INLINE | REMOVE) } else { !REMOVE };
        }
        let first = self.uses.len();
        let mut returns = 0;
        if is & INLINE != 0 {
            match self.look_at(statement, f, name) {
                Some((x, r)) => (is, returns) = (is | x, r),
                None => is &= !(INLINE | REMOVE),
            }
        }
        self.functions.push(Function {
            statement,
            node: f,
            name,
            label,
            uses: first as u32,
            calls: [0; 2],
            direct: 0,
            block: 0,
            cost: NONE,
            returns,
            is,
        });
    }

    /// updateFunctionStateForInlining: None if the function can not be inlined.
    fn look_at(&mut self, statement: Node, f: Node, name: Str) -> Option<(u16, u32)> {
        let a = &self.p.ast;
        let mut is = 0;
        if let Some(d) = a.best_doc(f) {
            if a.docs.has(d, bit::NOINLINE) {
                return None;
            }
            if a.docs.has(d, bit::ENCOURAGE_INLINING | bit::REQUIRE_INLINING) {
                is |= ENCOURAGED;
            }
        }
        let (parameters, body) = (a.second(f), a.last(f));
        if a.flags(f) & (flag::GENERATOR_FN | flag::ASYNC_FN) != 0
            || a.names.get(name).starts_with(b"$super")
            || !statement.is_null() && is_property_reflection(a, a.first(statement))
        {
            return None;
        }
        let first = self.uses.len();
        for (i, c) in a.children(parameters).enumerate() {
            if a.token(c) != NAME {
                self.p.unsupported(c, "a parameter after ES5");
            }
            self.m.place[a.string(c).0 as usize] = i as u32 + 1;
            self.uses.push(0);
        }
        let mut look = Look {
            p: self.p,
            place: &self.m.place,
            uses: &mut self.uses[first..],
            is_local: &|s| self.owner[s.0 as usize] == f,
            names: [name, a.string(a.first(f))],
            has_effect: false,
            has_name: false,
            loops: 0,
            inner: false,
            own_this: false,
            found: Found::default(),
        };
        look.visit(body);
        let found = look.found;
        for c in a.children(parameters) {
            self.m.place[a.string(c).0 as usize] = 0;
        }
        if found.blocked {
            return None;
        }
        let (declares, returns) = shallow(a, body);
        let s = a.first(body);
        if s.is_null() || a.has_one_child(body) && a.token(s) == RETURN && !a.first(s).is_null() {
            is |= DIRECT;
        }
        if found.inner {
            is |= INNER;
            if declares || !a.first(parameters).is_null() {
                return None;
            }
        }
        if !statement.is_null() && a.token(statement) == VAR {
            // Constants of the block around would not be there.
            let block = a.parent(statement);
            let is_block = a.token(block) == BLOCK && !a.is_function_block(block);
            if is_block && a.any(block, &|n| matches!(a.token(n), LET | CONST), &|_| true) {
                return None;
            }
        }
        let set = |x: bool, bit: u16| if x { bit } else { 0 };
        let modifies = self.uses[first..].iter().any(|u| u & uses::MODIFIED != 0);
        is |= set(found.this, THIS)
            | set(declares, DECLARES)
            | set(is_trivial(a, body), TRIVIAL)
            | set(modifies, MODIFIES);
        Some((is, returns))
    }

    /// maybeAddReference.
    fn add_call(&mut self, call: Node, f: u32) {
        let mode = if self.functions[f as usize].is(DIRECT) && self.can_inline(call, f, true).is_some() {
            Some((true, false))
        } else {
            self.can_inline(call, f, false).map(|prepare| (false, prepare))
        };
        let x = &mut self.functions[f as usize];
        let Some((direct, prepare)) = mode else {
            x.is &= !REMOVE;
            return;
        };
        self.calls.push(Call { node: call, function: f, next: 0, direct, prepare, dropped: false });
        let i = self.calls.len() as u32;
        if x.calls[0] == 0 {
            x.calls[0] = i;
        } else {
            self.calls[x.calls[1] as usize - 1].next = i;
        }
        x.calls[1] = i;
        if direct { x.direct += 1 } else { x.block += 1 }
    }

    /// canInlineReferenceToFunction: None if not, or whether something has to change before.
    fn can_inline(&mut self, call: Node, f: u32, direct: bool) -> Option<bool> {
        let a = &self.p.ast;
        let x = &self.functions[f as usize];
        let of_method = is_call_method(a, call);
        if a.children(call).skip(1).any(|c| a.token(c) == ITER_SPREAD)
            || x.is(INNER) && (!is_in_global_scope(a, call) || is_within_loop(a, call))
            || x.is(THIS) && !of_method
        {
            return None;
        }
        if direct {
            let this = a.second(call);
            if of_method && !a.has(x.node, flag::ARROW_FN) && (this.is_null() || a.token(this) != Token::THIS)
                || x.is(MODIFIES)
            {
                return None;
            }
            return self.fits(call, f, false).then_some(false);
        }
        let site = self.site(call);
        if site == Site::Unsupported || !self.can_have_block(call, f) {
            return None;
        }
        Some(matches!(site, Site::Movable | Site::Decomposable))
    }

    /// callMeetsBlockInliningRequirements.
    fn can_have_block(&mut self, call: Node, f: u32) -> bool {
        let a = &self.p.ast;
        let mut caller = a.parent(call);
        while !matches!(a.token(caller), FUNCTION | SCRIPT) {
            caller = a.parent(caller);
        }
        if a.token(caller) == SCRIPT {
            return true;
        }
        let x = &self.functions[f as usize];
        let (eval, inner) = *self.callers.entry(caller).or_insert_with(|| look_at_caller(a, caller));
        if !eval && (inner.is_null() || inner == x.node) {
            return true;
        }
        // No new variables.
        if x.is(DECLARES) {
            return false;
        }
        // Java counts the names even if it does not use them.
        let modifies = x.is(MODIFIES);
        self.fits(call, f, true) && !modifies
    }
    /// Whether the arguments need no variables.
    fn fits(&mut self, call: Node, f: u32, count: bool) -> bool {
        let x = &self.functions[f as usize];
        let parameters = self.p.ast.second(x.node);
        let first = x.uses as usize;
        let uses = &self.uses[first..first + self.p.ast.child_count(parameters)];
        self.m.set_arguments(self.p, x.node, parameters, call, count);
        !self.m.needs_variables(self.p, uses, x.is(TRIVIAL))
    }

    /// classifyCallSite.
    fn site(&self, call: Node) -> Site {
        let a = &self.p.ast;
        let p = a.parent(call);
        let g = a.parent(p);
        let is_variable = |n| a.token(n) == NAME && !a.has(n, flag::IS_CONSTANT_NAME);
        if a.is_expr_call(p) {
            Site::Statement
        } else if a.is_expr_assign(g) && a.first(p) != call && is_variable(a.first(p)) {
            Site::Assignment
        } else if is_variable(p) && a.token(g) == VAR && a.has_one_child(g) {
            Site::Variable
        } else {
            match self.d.can_expose(self.p, call) {
                Kind::Movable => Site::Movable,
                Kind::Decomposable => Site::Decomposable,
                Kind::Undecomposable => Site::Unsupported,
            }
        }
    }

    // --- what is worth it

    /// Returns whether to go on with the function.
    fn minimize_cost(&mut self, f: usize) -> bool {
        if self.lowers_cost(f) {
            return true;
        }
        if self.functions[f].block == 0 {
            return false;
        }
        let x = &mut self.functions[f];
        x.is &= !REMOVE;
        x.block = 0;
        let mut i = x.calls[0];
        while i != 0 {
            let c = &mut self.calls[i as usize - 1];
            c.dropped |= !c.direct;
            i = c.next;
        }
        x.direct != 0 && self.lowers_cost(f)
    }

    /// inliningLowersCost.
    fn lowers_cost(&mut self, f: usize) -> bool {
        let x = &self.functions[f];
        let (direct, block) = (x.direct as i32, x.block as i32);
        if x.is(ENCOURAGED) || direct + block == 0 {
            return true;
        }
        let a = &self.p.ast;
        let mut remove = x.is(REMOVE);
        if remove {
            let chunk = self.p.chunk(x.node);
            let mut i = x.calls[0];
            while i != 0 && remove {
                let c = &self.calls[i as usize - 1];
                if !c.dropped {
                    let of = self.p.chunk(c.node);
                    remove = of == chunk || self.p.chunks.depends_on(of, chunk);
                }
                i = c.next;
            }
        }
        if direct + block == 1 && remove && direct == 1 {
            return true;
        }
        let parameters = a.child_count(a.second(x.node)) as i32;
        let mut call_cost = 2 + 2 + if x.is(THIS) { 10 } else { 0 };
        if parameters > 0 {
            call_cost += parameters * 2 + parameters - 1;
        }
        let overhead = 15 + (parameters - 1).max(0) + parameters * 2;
        let (mut direct_delta, mut block_delta) = (-overhead, -overhead);
        if !a.first(a.last(x.node)).is_null() {
            direct_delta -= 7;
            let first = x.uses as usize;
            let aliases = self.uses[first..first + parameters as usize].iter().filter(|&u| u & uses::MODIFIED != 0);
            let returns = x.returns as i32;
            if returns > 0 {
                block_delta += 4 + returns * 2 + (returns - 1) * 3;
            }
            block_delta += aliases.count() as i32 * 3;
        }
        let copies = direct + block - remove as i32;
        if copies == 0 {
            return block <= 0 || block_delta <= 0;
        }
        let threshold = (call_cost * (direct + block) - direct * direct_delta - block * block_delta) / copies;
        if x.cost == NONE {
            self.functions[f].cost = cost(a, x.node) as u32;
        }
        self.functions[f].cost as i32 <= threshold
    }

    /// resolveInlineConflictsForFunction.
    fn resolve_conflicts(&mut self, f: usize) {
        let x = &self.functions[f];
        if x.is(DROPPED) || !x.is(INLINE) || x.direct + x.block == 0 {
            return;
        }
        let node = x.node;
        let mut names = false;
        let mut calls = false;
        self.find_called(self.p.ast.last(node), &mut names, &mut calls);
        if calls {
            self.functions[f].is |= HAS_CALLS;
            if names {
                self.functions[f].node = self.p.copy_tree(node);
                self.functions[f].is |= COPY;
            }
        }
    }
    fn find_called(&mut self, n: Node, names: &mut bool, calls: &mut bool) {
        let a = &self.p.ast;
        if a.token(n) == NAME && is_candidate_use(a, n) {
            *names = true;
            let g = self.function_of.get(a.string(n).0 as usize).map_or(NONE, |i| i.wrapping_sub(1)) as usize;
            if g != NONE as usize && !self.functions[g].is(DROPPED) {
                *calls |= self.functions[g].direct + self.functions[g].block != 0;
                if self.functions[g].is(REMOVE) {
                    self.functions[g].is &= !REMOVE;
                    if !self.minimize_cost(g) && !self.functions[g].is(ENCOURAGED) {
                        let g = &mut self.functions[g];
                        g.is &= !INLINE;
                        (g.direct, g.block, g.calls) = (0, 0, [0; 2]);
                    }
                }
            }
        }
        let a = &self.p.ast;
        if matches!(a.token(n), CALL | OPTCHAIN_CALL) {
            let c = a.first(n);
            *calls |= a.token(c) == FUNCTION || is_call_method(a, n) && a.token(a.first(c)) == FUNCTION;
        }
        let mut c = a.first(n);
        while !c.is_null() {
            self.find_called(c, names, calls);
            c = self.p.ast.next(c);
        }
    }

    // --- the changes

    /// maybePrepareCall for all.
    fn decompose(&mut self) {
        for f in 0..self.functions.len() {
            if self.functions[f].is(DROPPED) || !self.functions[f].is(INLINE) {
                continue;
            }
            let mut i = self.functions[f].calls[0];
            while i != 0 {
                let Call { node, next, prepare, dropped, .. } = self.calls[i as usize - 1];
                i = next;
                if !prepare || dropped {
                    continue;
                }
                let mut site = self.site(node);
                if site == Site::Decomposable {
                    self.d.expose(self.p, node);
                    site = self.site(node);
                }
                if site == Site::Movable {
                    self.d.move_out(self.p, node);
                }
            }
        }
    }

    fn collect_calls(&mut self) {
        for (i, c) in self.calls.iter().enumerate() {
            let f = &self.functions[c.function as usize];
            if !c.dropped && f.is(INLINE) && !f.is(DROPPED) {
                self.call_of.insert(c.node, i as u32);
            }
        }
    }

    fn inline_all(&mut self, n: Node) {
        let mut c = self.p.ast.first(n);
        while !c.is_null() {
            let next = self.p.ast.next(c);
            if !self.p.ast.first(c).is_null() {
                self.inline_all(c);
            }
            c = next;
        }
        if matches!(self.p.ast.token(n), CALL | OPTCHAIN_CALL)
            && let Some(&i) = self.call_of.get(&n)
        {
            self.inline(i as usize);
        }
    }

    fn inline(&mut self, i: usize) {
        let Call { node: call, function, direct, .. } = self.calls[i];
        let f = &mut self.functions[function as usize];
        if direct { f.direct -= 1 } else { f.block -= 1 }
        let is_last = f.direct + f.block == 0;
        let can_move =
            is_last && (f.is(COPY) || f.statement.is_null() || f.is(REMOVE) && !f.is(HAS_CALLS));
        let node = f.node;
        let new = if direct { self.inline_value(node, call, can_move) } else { self.inline_block(function, call, can_move) };
        self.p.changed(new);
        self.p.changed(new);
    }

    /// inlineReturnValue.
    fn inline_value(&mut self, f: Node, call: Node, can_move: bool) -> Node {
        let p = &mut *self.p;
        self.m.set_arguments(p, f, p.ast.second(f), call, true);
        let body = p.ast.last(f);
        let statement = p.ast.first(body);
        let new = if statement.is_null() {
            p.void_zero(body)
        } else {
            let value = p.ast.first(statement);
            let value = if can_move {
                p.ast.detach(value);
                value
            } else {
                p.copy_tree(value)
            };
            let value = self.m.inject(p, value);
            p.new_functions(value);
            value
        };
        if p.ast.has(call, flag::COLOR_FROM_CAST) && !p.color(call).is_null() {
            p.set_color(new, p.color(call));
            p.ast.set(new, flag::COLOR_FROM_CAST, true);
        }
        p.ast.replace(call, new);
        new
    }

    /// inlineFunction.
    fn inline_block(&mut self, function: u32, call: Node, can_move: bool) -> Node {
        let site = self.site(call);
        let p = &mut *self.p;
        let parent = p.ast.parent(call);
        let around = p.ast.parent(parent);
        let result = match site {
            Site::Statement => Names::EMPTY,
            Site::Assignment => p.ast.string(p.ast.first(parent)),
            Site::Variable => p.ast.string(parent),
            _ => panic!("a call in the wrong place: {site:?}"),
        };
        if result != Names::EMPTY
            && let Some(&d) = self.d.variables.get(result.0 as usize)
            && !d.is_null()
        {
            p.ast.set(d, flag::DECLARED_CONST, false);
        }
        let x = &self.functions[function as usize];
        let (parameters, body) = (p.ast.second(x.node), p.ast.last(x.node));
        let count = p.ast.child_count(parameters);
        let (parameters, body) = if can_move {
            p.ast.detach(parameters);
            p.ast.detach(body);
            (parameters, body)
        } else {
            (p.copy_tree(parameters), p.copy_tree(body))
        };
        let in_loop = is_within_loop(&p.ast, call);
        self.m.rename(p, parameters, body, in_loop);
        // A function with functions in it has no variables and no parameters, so what was found out about
        // the body is still true.
        let first = x.uses as usize;
        self.m.set_arguments(p, x.node, parameters, call, true);
        self.m.find_variables(p, &self.uses[first..first + count], x.is(TRIVIAL));
        self.m.replace_arguments(p, body, x.is(THIS));
        if in_loop {
            set_uninitialized(p, body, body, false);
        }
        let id = p.next_name;
        p.next_name += 1;
        let label = if x.name == Names::EMPTY { x.label.to_string().into_bytes() } else { p.ast.names.get(x.name).to_vec() };
        let new = replace_returns(p, body, result, (&label, id));
        p.new_functions(new);
        if site == Site::Variable {
            p.ast.detach(call);
            p.ast.insert_after(new, around);
        } else {
            p.ast.replace(if site == Site::Statement { parent } else { around }, new);
        }
        new
    }

    /// removeInlinedFunctions.
    fn remove(&mut self) {
        for f in &self.functions {
            if f.is(DROPPED) || !f.is(REMOVE) || f.statement.is_null() {
                continue;
            }
            assert!(f.direct + f.block == 0, "all calls are inlined");
            self.p.changed(f.statement);
            self.p.remove_child(f.statement);
        }
    }
}

/// isCandidateUsage.
fn is_candidate_use(a: &Ast, n: Node) -> bool {
    let p = a.parent(n);
    match a.token(p) {
        VAR | LET | CONST | FUNCTION => true,
        CALL | OPTCHAIN_CALL => a.first(p) == n,
        GETPROP | GETELEM => {
            let call = a.parent(p);
            a.first(p) == n && a.token(call) == CALL && a.first(call) == p && is_call_method(a, call)
        }
        _ => false,
    }
}

fn is_in_global_scope(a: &Ast, mut n: Node) -> bool {
    while !n.is_null() && a.token(n) != SCRIPT {
        if a.creates_scope(n) {
            return false;
        }
        n = a.parent(n);
    }
    true
}

fn look_at_caller(a: &Ast, f: Node) -> (bool, Node) {
    fn visit(a: &Ast, n: Node, f: Node, in_function: bool, out: &mut (bool, Node)) {
        let mut c = a.first(n);
        while !c.is_null() {
            let mut inner = in_function;
            if a.token(c) == FUNCTION {
                out.1 = if out.1.is_null() { c } else { f };
                inner = true;
            } else if a.token(c) == NAME && !in_function && a.names.get(a.string(c)) == b"eval" {
                out.0 = true;
            }
            visit(a, c, f, inner, out);
            c = a.next(c);
        }
    }
    let mut out = (false, Node::NULL);
    visit(a, f, f, false, &mut out);
    out
}

/// Whether a value needs a variable where the body uses it as said; `SELF` is `this`.
pub fn needs_variable(p: &Program, value: Node, uses: u8, of: usize, trivial: bool) -> bool {
    // Nothing: `void 0`.
    if value.is_null() {
        return false;
    }
    let a = &p.ast;
    let effects = p.effects().may_have(value);
    if of == SELF || uses & uses::ONE == 0 {
        return effects;
    }
    let after = uses & uses::AFTER_EFFECT != 0;
    let can_change = || can_change(a, value, &|n| crate::decompose::is_known_constant(a, n));
    if trivial
        && uses & uses::MANY == 0
        && !(after && can_change())
        && (!effects || uses & uses::AFTER_NAME == 0)
    {
        return false;
    }
    if effects || p.effects().may_change_state(value) || after && can_change() {
        return true;
    }
    uses & uses::MANY != 0
        && match a.token(value) {
            NAME => a.names.get(a.string(value)).starts_with(b"$super"),
            Token::THIS => false,
            // Java's length.
            STRINGLIT => a.names.get(a.string(value)).len() >= 2 && crate::values::units(a.names.get(a.string(value))).len() >= 2,
            _ => !a.is_immutable(value),
        }
}
