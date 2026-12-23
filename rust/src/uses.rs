//! ReferenceCollector for a program that is normalized, where a name says what variable it is: all
//! uses of all variables, in the order in which the program comes to them, and the block of each.
//! Java makes three objects for a use and a list for a variable. Here a use has 8 bytes, and those
//! of a variable are next to each other.
use crate::names::Str;
use crate::node::{Ast, Node};
use crate::token::Token::*;
use crate::util::is_assignment;
use rustc_hash::FxHashSet;

#[derive(Clone, Copy)]
pub struct Block {
    /// The first one, 0, has none and has itself here.
    pub parent: u32,
    pub root: Node,
}

#[derive(Clone, Copy, Default)]
pub struct Use {
    pub node: Node,
    pub block: u32,
}

pub struct Uses {
    pub blocks: Vec<Block>,
    all: Vec<Use>,
    /// By name, where in `all` its uses begin.
    start: Vec<u32>,
}

impl Uses {
    /// `root` is the program, with or without the externs.
    pub fn new(a: &Ast, root: Node) -> Uses {
        let mut c = Collect {
            a,
            blocks: vec![Block { parent: 0, root }],
            found: vec![],
            functions: vec![Node::NULL; a.names.len()],
            seen: FxHashSet::default(),
        };
        c.declare_scripts(root);
        c.visit(root, Node::NULL, 0);
        let Collect { blocks, found, .. } = c;
        let mut start = vec![0u32; a.names.len() + 2];
        for (name, _) in &found {
            start[name.0 as usize + 2] += 1;
        }
        for i in 1..start.len() {
            start[i] += start[i - 1];
        }
        let mut all = vec![Use::default(); found.len()];
        for (name, u) in found {
            let at = &mut start[name.0 as usize + 1];
            all[*at as usize] = u;
            *at += 1;
        }
        Uses { blocks, all, start }
    }

    pub fn of(&self, name: Str) -> &[Use] {
        let i = name.0 as usize;
        if i + 1 >= self.start.len() {
            return &[];
        }
        &self.all[self.start[i] as usize..self.start[i + 1] as usize]
    }

    /// provablyExecutesBefore.
    pub fn is_before(&self, x: u32, mut y: u32) -> bool {
        while y > x {
            y = self.blocks[y as usize].parent;
        }
        x == y
    }

    /// isWellDefined: the first use gives it a value, and all others come after that.
    pub fn is_well_defined(&self, a: &Ast, uses: &[Use]) -> bool {
        let Some(i) = first_value(a, uses) else { return false };
        uses[1..].iter().all(|u| self.is_before(uses[i].block, u.block))
    }

    /// isAssignedOnceInLifetime.
    pub fn is_assigned_once(&self, a: &Ast, uses: &[Use]) -> bool {
        let mut all = uses.iter().filter(|u| gives_value(a, u.node));
        let (Some(u), None) = (all.next(), all.next()) else { return false };
        let scope = uses.iter().find(|u| is_declaration(a, u.node)).map_or(Node::NULL, |u| scope_of(a, u.node));
        let mut b = u.block;
        loop {
            let Block { parent, root } = self.blocks[b as usize];
            if a.token(root) == FUNCTION {
                return hoist_scope(a, scope) == hoist_scope(a, u.node);
            }
            if root == scope {
                return true;
            }
            if matches!(a.token(a.parent(root)), DO | WHILE | FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF) {
                return false;
            }
            if b == 0 {
                return true;
            }
            b = parent;
        }
    }
}

/// getInitializingReference, as an index.
pub fn first_value(a: &Ast, uses: &[Use]) -> Option<usize> {
    let first = uses.first()?.node;
    if is_first_value(a, first) {
        return Some(0);
    }
    let second = uses.get(1)?.node;
    let p = a.parent(second);
    let is_value = matches!(a.token(a.parent(first)), VAR | LET) && a.token(p) == ASSIGN && a.first(p) == second;
    (is_value && a.script_of(first) == a.script_of(second)).then_some(1)
}

/// isDeclaration, without patterns and modules.
pub fn is_declaration(a: &Ast, n: Node) -> bool {
    let p = a.parent(n);
    match a.token(p) {
        CLASS => a.first(p) == n,
        VAR | LET | CONST | PARAM_LIST | FUNCTION | CATCH => true,
        _ => false,
    }
}

/// isInitializingDeclaration.
pub fn is_first_value(a: &Ast, n: Node) -> bool {
    !a.first(n).is_null() || is_declaration(a, n) && !matches!(a.token(a.parent(n)), VAR | LET)
}

/// isLvalue, without patterns.
pub fn is_target(a: &Ast, n: Node) -> bool {
    let p = a.parent(n);
    match a.token(p) {
        VAR | LET | CONST => !a.first(n).is_null() || is_enhanced_for(a, a.parent(p)),
        INC | DEC | CATCH | PARAM_LIST => true,
        FOR_IN | FOR_OF | FOR_AWAIT_OF => a.first(p) == n,
        t => is_assignment(t) && a.first(p) == n,
    }
}
fn is_enhanced_for(a: &Ast, n: Node) -> bool {
    matches!(a.token(n), FOR_IN | FOR_OF | FOR_AWAIT_OF)
}
pub fn gives_value(a: &Ast, n: Node) -> bool {
    is_target(a, n) || is_first_value(a, n)
}

/// The root of the scope that a declaration is for.
pub fn scope_of(a: &Ast, n: Node) -> Node {
    let p = a.parent(n);
    match a.token(p) {
        PARAM_LIST => a.parent(p),
        FUNCTION if a.is_function_expression(p) => p,
        VAR => hoist_scope(a, p),
        _ => {
            let mut s = a.parent(p);
            while !a.creates_scope(s) {
                s = a.parent(s);
            }
            s
        }
    }
}

/// The body of the function around n or n itself, or the root of the program.
pub fn hoist_scope(a: &Ast, mut n: Node) -> Node {
    while !a.is_function_block(n) && !a.parent(n).is_null() {
        n = a.parent(n);
    }
    n
}

/// isHoistedFunctionDeclaration.
pub fn is_hoisted_function(a: &Ast, n: Node) -> bool {
    a.token(n) == FUNCTION && {
        let p = a.parent(n);
        matches!(a.token(p), SCRIPT | MODULE_BODY | EXPORT) || a.is_function_block(p)
    }
}

struct Collect<'a> {
    a: &'a Ast,
    blocks: Vec<Block>,
    found: Vec<(Str, Use)>,
    /// By name, the functions that are hoisted. The walk goes into one at its first use.
    functions: Vec<Node>,
    seen: FxHashSet<Node>,
}

impl Collect<'_> {
    fn declare_scripts(&mut self, n: Node) {
        if self.a.token(n) == SCRIPT {
            return self.declare(n);
        }
        for c in self.a.children(n) {
            self.declare_scripts(c);
        }
    }
    fn declare(&mut self, n: Node) {
        let a = self.a;
        for c in a.children(n).filter(|&c| a.token(c) == FUNCTION) {
            self.functions[a.string(a.first(c)).0 as usize] = c;
        }
    }

    fn visit(&mut self, n: Node, parent: Node, mut block: u32) {
        let a = self.a;
        let t = a.token(n);
        if t == FUNCTION && is_hoisted_function(a, n) && !self.seen.insert(n) {
            return;
        }
        if !parent.is_null() && is_boundary(a, n, parent) {
            block = self.push(block, n);
        }
        if a.is_function_block(n) {
            block = self.push(block, n);
            self.declare(n);
        }
        let mut c = a.first(n);
        while !c.is_null() {
            self.visit(c, n, block);
            c = a.next(c);
        }
        if t == NAME && a.string(n).0 != 0 {
            let name = a.string(n);
            self.found.push((name, Use { node: n, block }));
            let f = self.functions[name.0 as usize];
            if !f.is_null() {
                self.jump(f, block);
            }
        }
    }

    /// maybeJumpToHoistedFunction.
    fn jump(&mut self, f: Node, mut block: u32) {
        if !self.seen.insert(f) {
            return;
        }
        let a = self.a;
        let around = a.parent(f);
        if a.token(around) == SCRIPT {
            block = 0;
        } else {
            let mut b = block;
            while b != 0 && self.blocks[b as usize].root != around {
                b = self.blocks[b as usize].parent;
            }
            if b != 0 {
                block = b;
            }
        }
        let name = a.first(f);
        self.found.push((a.string(name), Use { node: name, block }));
        let parameters = a.next(name);
        self.visit(parameters, f, block);
        self.visit(a.next(parameters), f, block);
    }

    fn push(&mut self, parent: u32, root: Node) -> u32 {
        self.blocks.push(Block { parent, root });
        self.blocks.len() as u32 - 1
    }
}

fn is_boundary(a: &Ast, n: Node, parent: Node) -> bool {
    match a.token(parent) {
        DO | FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | TRY | WHILE | WITH | CLASS | SWITCH_BODY => true,
        AND | HOOK | IF | OR | COALESCE | OPTCHAIN_GETPROP | OPTCHAIN_GETELEM | OPTCHAIN_CALL | DEFAULT_VALUE => {
            n != a.first(parent)
        }
        _ => a.token(n) == CASE,
    }
}
