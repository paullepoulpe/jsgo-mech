//! InferConsts with what it needs of ReferenceCollector: marks the names that are assigned once.
//!
//! Java follows a call to a hoisted function when it meets the name, so the references are not in
//! the order of the text. Here one walk makes a list in the order of the text, in which a hoisted
//! function is one range, and `order` goes through the list the way Java goes through the tree.
use crate::node::{Ast, Node, flag};
use crate::token::Token::*;
use crate::walk::{Found, VarKind, Visitor, Walk};

const NONE: u32 = u32::MAX;

/// BasicBlock.
pub(crate) struct Block {
    pub parent: u32,
    pub root: Node,
}

#[derive(Clone, Copy)]
pub(crate) enum Event {
    Ref { var: u32, node: Node, block: u32, scope: u32 },
    /// A hoisted function starts; its end is this place in the list.
    Function { node: Node, end: u32 },
}

pub(crate) struct Collector {
    pub blocks: Vec<Block>,
    block: u32,
    pub events: Vec<Event>,
    open: Vec<u32>,
}

/// What the references of one variable say together.
#[derive(Clone, Copy)]
struct Uses {
    first: Node,
    first_block: u32,
    /// All others are in blocks that run after the first one.
    after: bool,
    assigned: u32,
    assigned_block: u32,
    assigned_scope: u32,
}

pub(crate) fn is_hoisted(a: &Ast, n: Node) -> bool {
    let p = a.parent(n);
    a.is_declaration(n)
        && (matches!(a.token(p), SCRIPT | MODULE_BODY | EXPORT) || a.token(a.parent(p)) == FUNCTION)
}

fn is_boundary(a: &Ast, n: Node) -> bool {
    let p = a.parent(n);
    match a.token(p) {
        DO | FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | TRY | WHILE | WITH | CLASS | SWITCH_BODY => true,
        AND | HOOK | IF | OR | COALESCE | OPTCHAIN_GETPROP | OPTCHAIN_GETELEM | OPTCHAIN_CALL
        | DEFAULT_VALUE => a.first(p) != n,
        _ => a.token(n) == CASE,
    }
}

/// NodeTraversal.isHoistScope, for which a static block is none.
fn is_hoist_scope(w: &Walk) -> bool {
    let r = w.root();
    w.is_global() || matches!(w.ast.token(r), FUNCTION | MODULE_BODY) || w.ast.is_function_block(r)
}

impl Collector {
    pub fn new() -> Self {
        Collector { blocks: vec![], block: NONE, events: vec![], open: vec![] }
    }
    fn push(&mut self, root: Node) {
        self.blocks.push(Block { parent: self.block, root });
        self.block = self.blocks.len() as u32 - 1;
    }
    fn pop(&mut self) {
        self.block = self.blocks[self.block as usize].parent;
    }
}

impl Visitor for Collector {
    fn enter_scope(&mut self, w: &mut Walk) {
        if is_hoist_scope(w) {
            self.push(w.root());
        }
    }
    fn exit_scope(&mut self, w: &mut Walk) {
        if is_hoist_scope(w) {
            self.pop();
        }
    }
    fn should_traverse(&mut self, w: &mut Walk, n: Node) -> bool {
        if w.ast.token(n) == FUNCTION && is_hoisted(w.ast, n) {
            self.open.push(self.events.len() as u32);
            self.events.push(Event::Function { node: n, end: 0 });
        }
        if is_boundary(w.ast, n) {
            self.push(n);
        }
        true
    }
    fn visit(&mut self, w: &mut Walk, n: Node) {
        if matches!(w.ast.token(n), NAME | IMPORT_STAR) && w.ast.string(n).0 != 0 {
            let p = w.ast.parent(n);
            let other_module = match w.ast.token(p) {
                IMPORT_SPEC => w.ast.last(p) != n,
                EXPORT_SPEC => w.ast.first(p) != n,
                _ => false,
            };
            if !other_module
                && let Found::Var(var) = w.var(w.ast.string(n))
                && matches!(w.vars[var as usize].kind, VarKind::Declared | VarKind::Exports)
            {
                self.events.push(Event::Ref { var, node: n, block: self.block, scope: w.scope });
            }
        }
        if is_boundary(w.ast, n) {
            self.pop();
        }
        if w.ast.token(n) == FUNCTION && is_hoisted(w.ast, n) {
            let at = self.open.pop().expect("it was opened");
            self.events[at as usize] = Event::Function { node: n, end: self.events.len() as u32 };
        }
    }
}

/// Reference.isDeclaration.
pub(crate) fn is_declaration(a: &Ast, mut n: Node) -> bool {
    loop {
        let p = a.parent(n);
        let up = a.parent(p);
        if (a.token(p) == CLASS && a.first(p) != n)
            || up.is_null()
            || (a.is_name_declaration(up) && a.second(p) == n)
        {
            return false;
        }
        let part = match a.token(p) {
            DESTRUCTURING_LHS | ARRAY_PATTERN | OBJECT_PATTERN | ITER_REST | OBJECT_REST => true,
            STRING_KEY => a.token(up) == OBJECT_PATTERN,
            COMPUTED_PROP => a.token(up) == OBJECT_PATTERN && a.last(p) == n,
            DEFAULT_VALUE => a.first(p) == n,
            _ => false,
        };
        if !part {
            return match a.token(p) {
                IMPORT | VAR | LET | CONST | PARAM_LIST | CLASS | CATCH => true,
                IMPORT_SPEC => a.last(p) == n,
                FUNCTION => !a.has(p, flag::ARROW_FN) || a.first(p) == n,
                _ => false,
            };
        }
        n = p;
    }
}

pub(crate) fn is_initializing(a: &Ast, n: Node) -> bool {
    !a.first(n).is_null() || (!matches!(a.token(a.parent(n)), VAR | LET) && is_declaration(a, n))
}

/// Reference.isLvalue.
pub(crate) fn is_lvalue(a: &Ast, n: Node) -> bool {
    let p = a.parent(n);
    let first = a.first(p) == n;
    match a.token(p) {
        // Java also asks whether the name is the child of a loop, which it can not be here.
        VAR | LET | CONST => !a.first(n).is_null(),
        DEFAULT_VALUE | FOR_IN | FOR_OF | FOR_AWAIT_OF => first,
        INC | DEC | CATCH | ITER_REST | OBJECT_REST | PARAM_LIST => true,
        ARRAY_PATTERN | STRING_KEY | COMPUTED_PROP => a.is_lhs_by_destructuring(n),
        t => crate::util::is_assignment(t) && first,
    }
}

struct Order<'a> {
    ast: &'a Ast,
    events: &'a [Event],
    blocks: &'a [Block],
    /// By variable: its hoisted function as a place in `events`.
    function_of: Vec<u32>,
    done: Vec<bool>,
    uses: Vec<Uses>,
}

impl Order<'_> {
    fn play(&mut self, mut i: u32, end: u32) {
        while i < end {
            match self.events[i as usize] {
                Event::Function { end, .. } => {
                    if self.done[i as usize] {
                        i = end;
                        continue;
                    }
                    self.done[i as usize] = true;
                }
                Event::Ref { var, node, block, scope } => {
                    self.add(var, node, block, scope);
                    let f = self.function_of[var as usize];
                    if f != NONE && !self.done[f as usize] {
                        self.done[f as usize] = true;
                        let Event::Function { end, .. } = self.events[f as usize] else { unreachable!() };
                        self.play(f + 1, end);
                    }
                }
            }
            i += 1;
        }
    }
    fn add(&mut self, var: u32, node: Node, block: u32, scope: u32) {
        let u = &mut self.uses[var as usize];
        if u.first.is_null() {
            (u.first, u.first_block, u.after) = (node, block, true);
        } else if u.after {
            let mut b = block;
            while b != NONE && b != u.first_block {
                b = self.blocks[b as usize].parent;
            }
            // Two blocks at the top: they are of the same program.
            let top = |b: u32| self.blocks[b as usize].parent == NONE;
            u.after = b != NONE || (top(u.first_block) && top(block));
        }
        if is_lvalue(self.ast, node) || is_initializing(self.ast, node) {
            u.assigned += 1;
            (u.assigned_block, u.assigned_scope) = (block, scope);
        }
    }
}

fn hoist(a: &Ast, scopes: &[crate::walk::Scope], mut s: u32) -> u32 {
    loop {
        let r = scopes[s as usize].root;
        let hoists = s == 0
            || matches!(a.token(r), FUNCTION | MODULE_BODY)
            || a.is_function_block(r)
            || a.is_static_block(r);
        if hoists {
            return s;
        }
        s = scopes[s as usize].parent;
    }
}

/// For the files under `js`, without the externs.
pub fn infer_consts(ast: &mut Ast, js: Node) {
    let mut c = Collector::new();
    let (vars, scopes) = {
        let mut w = Walk::new(ast);
        w.execution_order = true;
        w.run(js, &mut c);
        (w.vars, w.scopes)
    };
    let mut function_of = vec![NONE; vars.len()];
    for (i, e) in c.events.iter().enumerate() {
        // The name of a function comes right after its start.
        if let Event::Function { node, .. } = *e
            && let Some(&Event::Ref { var, node: name, .. }) = c.events.get(i + 1)
            && name == ast.first(node)
            && vars[var as usize].node == name
        {
            function_of[var as usize] = i as u32;
        }
    }
    let none = Uses {
        first: Node::NULL,
        first_block: 0,
        after: false,
        assigned: 0,
        assigned_block: 0,
        assigned_scope: 0,
    };
    let mut o = Order {
        ast,
        events: &c.events,
        blocks: &c.blocks,
        function_of,
        done: vec![false; c.events.len()],
        uses: vec![none; vars.len()],
    };
    o.play(0, c.events.len() as u32);
    let uses = o.uses;
    for (v, u) in vars.iter().zip(&uses) {
        if v.kind == VarKind::Declared && u.assigned == 1 && is_const(ast, v, u, &c.blocks, &scopes) {
            ast.set(v.node, flag::INFERRED_CONST, true);
        }
    }
}

fn is_const(
    a: &Ast,
    v: &crate::walk::Var,
    u: &Uses,
    blocks: &[Block],
    scopes: &[crate::walk::Scope],
) -> bool {
    // isAssignedOnceInLifetime.
    let mut b = u.assigned_block;
    while b != NONE {
        let Block { parent, root } = blocks[b as usize];
        if a.token(root) == FUNCTION {
            if hoist(a, scopes, v.scope) != hoist(a, scopes, u.assigned_scope) {
                return false;
            }
            break;
        }
        if root == scopes[v.scope as usize].root {
            break;
        }
        if matches!(a.token(a.parent(root)), DO | WHILE | FOR | FOR_OF | FOR_AWAIT_OF | FOR_IN) {
            return false;
        }
        b = parent;
    }
    let mut d = a.parent(v.node);
    loop {
        match a.token(d) {
            LET => return a.token(a.parent(v.node)) != LET || !a.first(v.node).is_null(),
            CONST | CATCH | CLASS | PARAM_LIST | FUNCTION => return true,
            IMPORT => return false,
            VAR => return is_initializing(a, u.first) && u.after,
            _ => d = a.parent(d),
        }
    }
}
