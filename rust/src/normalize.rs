//! Normalize: one declaration for each statement, nothing in the first part of a `for`, functions
//! before the other statements, no name twice.
//!
//! Java does all of it on two walks. Here the statements are a scan of the nodes, which looks
//! closer at a few only, and what needs the scopes is one walk.
//! Not in it: `export`.
use crate::names::{Names, Str};
use crate::node::{Ast, Node, flag};
use crate::program::Program;
use crate::token::Token::{self, *};
use crate::walk::{Found, Visitor, Walk};
use rustc_hash::FxHashSet;

pub fn normalize(p: &mut Program) {
    let (mut loops, mut declarations, mut patterns, mut bodies) = (vec![], vec![], vec![], vec![]);
    let mut has_logical = false;
    for n in (1..p.ast.len() as u32).map(Node) {
        let a = &mut p.ast;
        if a.parent(n).is_null() {
            continue;
        }
        match a.token(n) {
            LABEL => {
                let last = a.last(n);
                if !matches!(a.token(last), LABEL | BLOCK | FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | WHILE | DO) {
                    let block = a.make(BLOCK);
                    a.set_place(block, a.place(last));
                    a.replace(last, block);
                    a.add_back(block, last);
                }
            }
            FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF => loops.push(n),
            WHILE => {
                a.set_token(n, FOR);
                let (x, y) = (a.make(EMPTY), a.make(EMPTY));
                a.set_place(x, a.place(n));
                a.set_place(y, a.place(n));
                let condition = a.first(n);
                a.insert_before(x, condition);
                a.insert_after(y, condition);
            }
            VAR | LET | CONST => {
                if !a.has_one_child(n) {
                    declarations.push(n);
                }
                if a.token(n) == VAR && a.children(n).any(|c| a.token(c) == DESTRUCTURING_LHS) {
                    patterns.push(n);
                }
            }
            FUNCTION => {
                let body = a.last(n);
                if a.token(body) != BLOCK {
                    let (block, ret) = (a.make(BLOCK), a.make(RETURN));
                    a.set_place(block, a.place(body));
                    a.set_place(ret, a.place(body));
                    a.replace(body, block);
                    a.add_back(block, ret);
                    a.add_back(ret, body);
                }
                let around = a.parent(n);
                if (a.is_function_block(around) || a.is_static_block(around)) && a.is_declaration(n) {
                    let before = a.previous(n);
                    if !before.is_null() && !(a.token(before) == FUNCTION && a.is_declaration(before)) {
                        bodies.push(around);
                    }
                }
            }
            ARRAYLIT | CALL | PARAM_LIST | NEW | OBJECTLIT | OPTCHAIN_CALL => a.set(n, flag::TRAILING_COMMA, false),
            ASSIGN_OR | ASSIGN_AND | ASSIGN_COALESCE => has_logical = true,
            t if a.token(a.first(n)) == NAME && t.assigned_operator().is_some() => shorthand(p, n),
            _ => {}
        }
    }
    for n in loops {
        extract_initializer(p, n);
    }
    for n in declarations {
        let a = &mut p.ast;
        if a.parent(n).is_null() || !a.is_statement_block(a.parent(n)) {
            continue;
        }
        while a.first(n) != a.last(n) {
            let (first, new) = (a.first(n), a.make(a.token(n)));
            a.detach(first);
            a.add_back(new, first);
            a.set_place(new, a.place(a.parent(n)));
            a.insert_before(new, n);
            if a.token(new) == VAR && a.token(first) == DESTRUCTURING_LHS {
                patterns.push(new);
            }
        }
    }
    for n in patterns {
        split_pattern(p, n);
    }
    bodies.dedup();
    for body in bodies {
        functions_first(&mut p.ast, body);
    }

    let mut names = Unique {
        externs: p.externs,
        used: vec![],
        new_names: vec![],
        extern_declared: FxHashSet::default(),
        logical: vec![],
        assignments: vec![],
    };
    let root = p.root;
    let mut w = Walk::new(&mut p.ast);
    w.run(root, &mut names);
    let Unique { logical, assignments, .. } = names;
    for n in assignments {
        let color = p.color(p.ast.last(n));
        p.set_color(n, color);
    }
    debug_assert!(has_logical || logical.is_empty());
    for n in logical {
        rewrite_logical_assignment(p, n);
    }
}

impl Ast {
    /// NodeUtil.isStatementBlock.
    pub fn is_statement_block(&self, n: Node) -> bool {
        matches!(self.token(n), ROOT | SCRIPT | BLOCK | MODULE_BODY)
    }
}

/// `a += b` becomes `a = a + b`.
fn shorthand(p: &mut Program, n: Node) {
    let operator = p.ast.token(n).assigned_operator().expect("an assignment with an operator");
    let (to, value, color) = (p.ast.first(n), p.ast.last(n), p.color(n));
    let from = p.copy(to);
    p.ast.detach(value);
    let result = p.colored(operator, color, &[from, value]);
    p.at(result, n);
    p.set_color(to, color);
    p.ast.set_token(n, ASSIGN);
    p.ast.add_back(n, result);
}

/// The names that a pattern declares, each with a `var` before the statement.
fn declare_names(p: &mut Program, pattern: Node, before: Node, keep_constant: bool) {
    let mut names = vec![];
    p.ast.lhs_names(pattern, &mut names);
    for n in names {
        let a = &mut p.ast;
        let (name, var) = (a.make_string(NAME, a.string(n)), a.make(VAR));
        a.set(name, flag::IS_CONSTANT_NAME, keep_constant && a.has(n, flag::IS_CONSTANT_NAME));
        a.set_place(name, a.place(n));
        a.set_place(var, a.place(n));
        a.add_back(var, name);
        a.insert_before(var, before);
    }
}

fn extract_initializer(p: &mut Program, n: Node) {
    let mut before = n;
    while p.ast.token(p.ast.parent(before)) == LABEL {
        before = p.ast.parent(before);
    }
    let init = p.ast.first(n);
    if p.ast.parent(before).is_null() {
        return;
    }
    if p.ast.token(n) != FOR {
        if p.ast.token(init) != VAR {
            return;
        }
        let lhs = p.ast.first(init);
        if p.ast.token(lhs) == DESTRUCTURING_LHS {
            declare_names(p, lhs, before, false);
            let pattern = p.ast.first(lhs);
            p.ast.detach(pattern);
            p.ast.replace(init, pattern);
        } else {
            let name = p.copy(lhs);
            p.ast.replace(init, name);
            p.ast.insert_before(init, before);
        }
        return;
    }
    if matches!(p.ast.token(init), EMPTY | LET | CONST | CLASS | FUNCTION) {
        return;
    }
    let empty = p.ast.make(EMPTY);
    p.at(empty, n);
    p.ast.replace(init, empty);
    let statement = if p.ast.token(init) == VAR { init } else { p.statement(init) };
    p.ast.insert_before(statement, before);
}

/// `var {a, b} = c` becomes `var a; var b; ({a, b} = c)`.
fn split_pattern(p: &mut Program, n: Node) {
    // The declarations with more than one part were taken apart before.
    let lhs = p.ast.first(n);
    if p.ast.token(lhs) != DESTRUCTURING_LHS || p.ast.parent(n).is_null() {
        return;
    }
    let (pattern, value) = (p.ast.first(lhs), p.ast.last(lhs));
    if pattern == value {
        return;
    }
    declare_names(p, lhs, n, true);
    p.ast.detach(pattern);
    p.ast.detach(value);
    let e = p.assign(pattern, value);
    p.at(e, n);
    let statement = p.statement(e);
    p.ast.replace(n, statement);
}

fn functions_first(a: &mut Ast, body: Node) {
    let mut last = Node::NULL;
    let mut n = a.first(body);
    let is_function = |a: &Ast, n: Node| a.token(n) == FUNCTION && a.is_declaration(n);
    while !n.is_null() && is_function(a, n) {
        last = n;
        n = a.next(n);
    }
    while !n.is_null() {
        let next = a.next(n);
        if is_function(a, n) {
            a.detach(n);
            if last.is_null() { a.insert_before(n, a.first(body)) } else { a.insert_after(n, last) }
            last = n;
        }
        n = next;
    }
}

/// MakeDeclaredNamesUnique with its ContextualRenamer, PropagateConstantPropertyOverVars and
/// DuplicateDeclarationHandler.
struct Unique {
    externs: Node,
    /// By name: how many variables had it.
    used: Vec<u32>,
    /// By variable: its new name and whether it is constant.
    new_names: Vec<(Str, bool)>,
    /// The variables of the externs that the program declared again; the first time is kept.
    extern_declared: FxHashSet<u32>,
    logical: Vec<Node>,
    /// The assignments that were a `var`, for their colors.
    assignments: Vec<Node>,
}

impl Unique {
    /// Returns the number before.
    fn count(&mut self, s: Str) -> u32 {
        let i = s.0 as usize;
        if self.used.len() <= i {
            self.used.resize(i + 1 + i / 4, 0);
        }
        self.used[i] += 1;
        self.used[i] - 1
    }
    fn is_used(&self, s: Str) -> bool {
        self.used.get(s.0 as usize).is_some_and(|&n| n != 0)
    }
    fn unique(&mut self, names: &mut Names, s: Str) -> Str {
        let mut id = self.count(s);
        if id == 0 {
            return s;
        }
        let with = |names: &mut Names, s: Str, id: u32| {
            let mut t = names.get(s).to_vec();
            t.extend_from_slice(format!("$jscomp${id}").as_bytes());
            names.add(&t)
        };
        let mut new = with(names, s, id);
        while self.is_used(new) {
            id = self.count(new);
            new = with(names, s, id);
        }
        self.count(new);
        new
    }
    fn is_extern(&self, a: &Ast, mut n: Node) -> bool {
        while a.token(n) != SCRIPT {
            n = a.parent(n);
        }
        a.parent(n) == self.externs
    }
    fn to_assignment(&mut self, a: &mut Ast, name: Node) {
        let var = a.parent(name);
        let value = a.first(name);
        if value.is_null() {
            return a.detach(var);
        }
        a.detach(name);
        a.detach(value);
        let (e, s) = (a.make(ASSIGN), a.make(EXPR_RESULT));
        a.add_back(e, name);
        a.add_back(e, value);
        if let Some(d) = a.doc(var) {
            a.set_doc(e, d);
        }
        a.set_place(e, a.place(var));
        a.set_place(s, a.place(var));
        a.add_back(s, e);
        a.replace(var, s);
        self.assignments.push(e);
    }
}

impl Visitor for Unique {
    fn redeclared(&mut self, w: &mut Walk, scope: u32, n: Node) {
        let Found::Var(v) = w.var(w.ast.string(n)) else {
            // `arguments`
            if w.ast.token(w.ast.parent(n)) == VAR {
                self.to_assignment(w.ast, n);
            }
            return;
        };
        let old = w.vars[v as usize].node;
        if scope == 0
            && self.is_extern(w.ast, old)
            && !self.is_extern(w.ast, n)
            && self.extern_declared.insert(v)
        {
            return;
        }
        match w.ast.token(w.ast.parent(n)) {
            FUNCTION if w.ast.token(w.ast.parent(old)) == VAR => {
                w.vars[v as usize].node = n;
                self.to_assignment(w.ast, old);
            }
            VAR => self.to_assignment(w.ast, n),
            _ => {}
        }
    }

    fn enter_scope(&mut self, w: &mut Walk) {
        let first = self.new_names.len();
        for i in first..w.vars.len() {
            let v = w.vars[i];
            let new = if w.is_global() {
                if !self.is_used(v.name) {
                    self.count(v.name);
                }
                v.name
            } else {
                self.unique(&mut w.ast.names, v.name)
            };
            let a = &*w.ast;
            let p = a.parent(v.node);
            let is_constant = a.token(v.node) == NAME
                && (a.token(a.declaring_parent(v.node)) == CONST
                    || a.is_function_expression(p) && a.first(p) == v.node
                    || a.best_doc(v.node).is_some_and(|d| a.docs.is_constant(d)));
            self.new_names.push((new, is_constant));
        }
    }

    fn visit(&mut self, w: &mut Walk, n: Node) {
        match w.ast.token(n) {
            NAME => {
                let s = w.ast.string(n);
                if s == Names::EMPTY {
                    let p = w.ast.parent(n);
                    if w.ast.is_function_expression(p) {
                        w.ast.set(n, flag::IS_CONSTANT_NAME, true);
                    }
                    return;
                }
                if let Found::Var(v) = w.var(s) {
                    let (new, is_constant) = self.new_names[v as usize];
                    if new != s {
                        w.ast.set_string(n, new);
                    }
                    if is_constant {
                        w.ast.set(n, flag::IS_CONSTANT_NAME, true);
                    }
                }
            }
            ASSIGN_OR | ASSIGN_AND | ASSIGN_COALESCE => self.logical.push(n),
            _ => {}
        }
    }
}

/// RewriteLogicalAssignmentOperatorsHelper: `a.b ||= c` becomes `(t = a).b || (t.b = c)`.
pub fn rewrite_logical_assignment(p: &mut Program, n: Node) {
    let color = p.color(n);
    let operator = match p.ast.token(n) {
        ASSIGN_OR => OR,
        ASSIGN_AND => AND,
        _ => COALESCE,
    };
    let (left, right) = (p.ast.first(n), p.ast.last(n));
    p.ast.detach(left);
    p.ast.detach(right);
    let (test, assign) = if p.ast.token(left) == NAME {
        let assign = p.assign(left, right);
        (p.copy(left), assign)
    } else {
        let mut before = p.ast.enclosing_statement(n);
        while p.ast.token(p.ast.parent(before)) == LABEL {
            before = p.ast.parent(before);
        }
        let id = p.unique_id(n);
        let object = p.ast.first(left);
        p.ast.detach(object);
        let (first, again) = keep(p, "$jscomp$logical$assign$tmp", &id, object, n, before);
        let color = p.color(left);
        let token = p.ast.token(left);
        let (x, y) = if token == GETPROP {
            let s = p.ast.string(left);
            let make = |p: &mut Program, of: Node| {
                let x = p.ast.make_string(GETPROP, s);
                p.ast.add_back(x, of);
                p.set_color(x, color);
                x
            };
            (make(p, first), make(p, again))
        } else {
            let index = p.ast.last(left);
            p.ast.detach(index);
            let (i, j) = keep(p, "$jscomp$logical$assign$tmpindex", &id, index, n, before);
            (p.colored(GETELEM, color, &[first, i]), p.colored(GETELEM, color, &[again, j]))
        };
        p.at(x, left);
        p.at(y, right);
        (x, p.assign(y, right))
    };
    p.at(assign, right);
    let new = p.colored(operator, color, &[test, assign]);
    p.at(new, n);
    p.ast.replace(n, new);
}

/// Declares a variable for the value: `(t = value)` and `t`.
fn keep(p: &mut Program, prefix: &str, id: &str, value: Node, at: Node, before: Node) -> (Node, Node) {
    let s = p.ast.names.add(format!("{prefix}{id}").as_bytes());
    let name = p.name(s, crate::colors::Color::NULL_OR_VOID);
    let declaration = p.node(LET, &[name]);
    p.ast.set_place_of_tree(declaration, p.ast.place(at));
    p.ast.insert_before(declaration, before);
    let name = p.name(s, p.color(value));
    p.at(name, value);
    let again = p.copy(name);
    let first = p.assign(name, value);
    (p.at(first, value), again)
}

impl Token {
    /// NodeUtil.getOpFromAssignmentOp, without the logical ones.
    pub fn assigned_operator(self) -> Option<Token> {
        Some(match self {
            ASSIGN_BITOR => BITOR,
            ASSIGN_BITXOR => BITXOR,
            ASSIGN_BITAND => BITAND,
            ASSIGN_LSH => LSH,
            ASSIGN_RSH => RSH,
            ASSIGN_URSH => URSH,
            ASSIGN_ADD => ADD,
            ASSIGN_SUB => SUB,
            ASSIGN_MUL => MUL,
            ASSIGN_DIV => DIV,
            ASSIGN_MOD => MOD,
            ASSIGN_EXPONENT => EXPONENT,
            _ => return None,
        })
    }
}
