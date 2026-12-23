//! VariableReferenceCheck. Java keeps a list of the references of each variable and goes through it
//! when the scope ends. Here a variable has 16 bytes that say what matters of the references so
//! far; the warnings are the same, but in another order.
use super::{Known, Warning};
use crate::consts::{Block, Collector, Event, is_declaration, is_hoisted, is_initializing, is_lvalue};
use crate::jsdoc::prop;
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::token::Token::{self, *};
use crate::walk::{Found, Scope, Var, VarKind, Visitor, Walk};

const NONE: u32 = u32::MAX;


mod is {
    pub const STARTED: u8 = 1;
    /// A declaration was there, or a hoisted function will be.
    pub const SEEN: u8 = 2;
    pub const ERRORS: u8 = 4;
    pub const READ: u8 = 8;
    /// The first reference is a declaration for which it matters that nobody reads it.
    pub const LOCAL: u8 = 16;
    /// Of `exports`: it has a value from here on.
    pub const ASSIGNED: u8 = 32;
    pub const LVALUE: u8 = 64;
}

#[derive(Clone, Copy)]
struct State {
    /// The event of its first hoisted function.
    hoisted: u32,
    /// The block of the first declaration.
    block: u32,
    last_assigned: Node,
    /// VAR, LET, CONST, FUNCTION, CLASS, CATCH, IMPORT or PARAM_LIST.
    kind: Token,
    is: u8,
}
const _: () = assert!(size_of::<State>() == 16);

struct Order<'a> {
    a: &'a Ast,
    k: Known,
    externs_end: u32,
    vars: &'a [Var],
    scopes: &'a [Scope],
    containers: Vec<u32>,
    events: &'a [Event],
    blocks: &'a [Block],
    done: Vec<bool>,
    states: Vec<State>,
    /// The other blocks with a declaration of a variable.
    more: Vec<(u32, u32)>,
    /// References to `exports` that are wrong if it gets a value later.
    early_exports: Vec<(u32, Node)>,
    warnings: Vec<Warning>,
}

/// The references, and the names in default values that are not known there.
struct Refs {
    collector: Collector,
    /// The scope of the last body of a function, if it had variables.
    body: u32,
    early: Vec<(Node, u32)>,
}

impl Refs {
    fn defaults(&mut self, w: &Walk, n: Node) {
        match w.ast.token(n) {
            NAME if w.ast.string(n).0 != 0 => {
                let name = w.ast.string(n);
                if w.var(name) == Found::Nothing
                    && self.body != NONE
                    && w.vars_of(self.body).any(|v| v.name == name)
                {
                    self.early.push((n, w.scope));
                }
                self.children(w, n);
            }
            FUNCTION => self.defaults(w, w.ast.first(n)),
            _ => self.children(w, n),
        }
    }
    fn children(&mut self, w: &Walk, n: Node) {
        let mut c = w.ast.first(n);
        while !c.is_null() {
            self.defaults(w, c);
            c = w.ast.next(c);
        }
    }
}

impl Visitor for Refs {
    fn enter_scope(&mut self, w: &mut Walk) {
        self.collector.enter_scope(w);
    }
    fn exit_scope(&mut self, w: &mut Walk) {
        self.collector.exit_scope(w);
        let r = w.root();
        if w.ast.token(r) == BLOCK {
            if w.ast.is_function_block(r) {
                self.body = if w.vars_of(w.scope).next().is_some() { w.scope } else { NONE };
            }
        } else if w.ast.token(r) == FUNCTION {
            let mut p = w.ast.first(w.ast.second(r));
            while !p.is_null() {
                if w.ast.token(p) == DEFAULT_VALUE && w.ast.token(w.ast.first(p)) == NAME {
                    self.defaults(w, w.ast.second(p));
                }
                p = w.ast.next(p);
            }
        }
    }
    fn should_traverse(&mut self, w: &mut Walk, n: Node) -> bool {
        self.collector.should_traverse(w, n)
    }
    fn visit(&mut self, w: &mut Walk, n: Node) {
        self.collector.visit(w, n)
    }
}

/// Var.declarationType.
fn kind(a: &Ast, v: &Var) -> Token {
    if v.kind != VarKind::Declared {
        return EMPTY;
    }
    let mut n = a.parent(v.node);
    loop {
        match a.token(n) {
            t @ (VAR | LET | CONST | FUNCTION | CLASS | CATCH | IMPORT | PARAM_LIST) => return t,
            _ => n = a.parent(n),
        }
    }
}

fn is_enhanced_for(t: Token) -> bool {
    matches!(t, FOR_IN | FOR_OF | FOR_AWAIT_OF)
}

pub fn check_references(ast: &mut Ast, root: Node, externs_end: u32, unused: bool, out: &mut Vec<Warning>) {
    let k = Known::new(ast);
    let mut refs = Refs { collector: Collector::new(), body: NONE, early: vec![] };
    let (vars, scopes) = {
        let mut w = Walk::new(ast);
        w.execution_order = true;
        w.run(root, &mut refs);
        (w.vars, w.scopes)
    };
    let a = &*ast;
    let mut containers = Vec::with_capacity(scopes.len());
    for (i, s) in scopes.iter().enumerate() {
        let own = i == 0
            || matches!(a.token(s.root), FUNCTION | MODULE_BODY)
            || a.is_static_block(s.root);
        // The scope of a body is in the one of its function.
        containers.push(if own { i as u32 } else { containers[s.parent as usize] });
    }
    let events = &refs.collector.events[..];
    let mut states: Vec<State> = vars
        .iter()
        .map(|v| State { hoisted: NONE, block: NONE, last_assigned: Node::NULL, kind: kind(a, v), is: 0 })
        .collect();
    for (i, e) in events.iter().enumerate() {
        // The name of a function comes right after its start.
        if let Event::Function { node, .. } = *e
            && let Some(&Event::Ref { var, node: name, .. }) = events.get(i + 1)
            && name == a.first(node)
            && states[var as usize].hoisted == NONE
        {
            states[var as usize].hoisted = i as u32;
        }
    }
    let mut o = Order {
        a,
        k,
        externs_end,
        vars: &vars,
        scopes: &scopes,
        containers,
        events,
        blocks: &refs.collector.blocks,
        done: vec![false; events.len()],
        states,
        more: vec![],
        early_exports: vec![],
        warnings: vec![],
    };
    for &(n, _) in &refs.early {
        o.warn_name("JSC_REFERENCE_BEFORE_DECLARE_ERROR", n, a.string(n));
    }
    o.play(0, events.len() as u32);
    for (v, n) in std::mem::take(&mut o.early_exports) {
        if o.states[v as usize].is & is::ASSIGNED != 0 {
            o.early(v, n, None);
        }
    }
    if unused {
        for v in 0..vars.len() as u32 {
            let s = o.states[v as usize];
            if vars[v as usize].kind == VarKind::Declared
                && !s.last_assigned.is_null()
                && s.is & (is::READ | is::ERRORS) == 0
            {
                o.unused(v, s.last_assigned);
            }
        }
    }
    out.append(&mut o.warnings);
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
                    // Java goes on in the function when it meets its name.
                    let f = self.states[var as usize].hoisted;
                    if f != NONE
                        && !self.done[f as usize]
                        && let Event::Function { node: function, end } = self.events[f as usize]
                        && self.a.first(function) == self.vars[var as usize].node
                    {
                        self.done[f as usize] = true;
                        self.play(f + 1, end);
                    }
                }
            }
            i += 1;
        }
    }

    fn warn(&mut self, code: &'static str, node: Node, text: String) {
        self.warnings.push(Warning { pass: super::pass::REFERENCES, code, node, text });
    }
    fn warn_name(&mut self, code: &'static str, n: Node, name: Str) {
        let what = match code {
            "JSC_REFERENCE_BEFORE_DECLARE" => "Variable referenced before declaration: ",
            "JSC_REFERENCE_BEFORE_DECLARE_ERROR" => "Illegal variable reference before declaration: ",
            "JSC_REDECLARED_VARIABLE" => "Redeclared variable: ",
            "JSC_REDECLARED_VARIABLE_ERROR" => "Illegal redeclared variable: ",
            "JSC_REASSIGNED_CONSTANT" => "Constant reassigned: ",
            _ => "Block-scoped declaration not directly within block: ",
        };
        self.warn(code, n, format!("{what}{}", self.a.names.text(name)));
    }

    /// checkVar, for one reference.
    fn add(&mut self, var: u32, n: Node, block: u32, scope: u32) {
        let a = self.a;
        let v = self.vars[var as usize];
        let mut s = self.states[var as usize];
        let (p, declared) = (a.parent(n), is_declaration(a, n));
        let lvalue = is_lvalue(a, n);
        if v.kind == VarKind::Exports {
            if lvalue || is_initializing(a, n) {
                s.is |= is::ASSIGNED;
            }
            if lvalue {
                s.is |= is::LVALUE;
            } else if s.is & is::LVALUE == 0 && self.is_early(var, n, scope) {
                self.early_exports.push((var, n));
            }
            self.states[var as usize] = s;
            return;
        }
        if s.is & is::STARTED == 0 {
            s.is |= is::STARTED;
            if s.hoisted != NONE {
                s.is |= is::SEEN;
                s.block = self.function_block(s.hoisted);
            }
            let up = a.parent(p);
            let of_loop = a.token(up) == FOR_IN && a.first(a.first(up)) == n;
            if scope != 0 && a.is_name_declaration(p) && !of_loop && !a.is_extern(n, self.externs_end) {
                s.is |= is::LOCAL;
            }
        }
        if s.kind == PARAM_LIST
            && n != v.node
            && (a.token(p) == VAR || (a.token(p) == FUNCTION && a.first(p) == n && is_hoisted(a, p)))
        {
            // checkShadowParam
            self.warn_name("JSC_REDECLARED_VARIABLE", n, v.name);
        }
        if s.hoisted != NONE && self.function_name(s.hoisted) == n {
            self.states[var as usize] = s;
            return;
        }
        let set = |s: &mut State, bit: u8, on: bool| s.is = if on { s.is | bit } else { s.is & !bit };
        if declared {
            let errors = self.redeclared(var, &s, n, block, scope);
            s.is |= is::SEEN;
            set(&mut s, is::ERRORS, errors);
            if s.block == NONE {
                s.block = block;
            } else {
                self.more.push((var, block));
            }
            let up = a.parent(p);
            if a.token(p) != VAR
                && a.has(up, flag::ADDED_BLOCK)
                && matches!(a.token(a.parent(up)), IF | FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | WHILE)
            {
                self.warn_name("JSC_DECLARATION_NOT_DIRECTLY_IN_BLOCK", n, v.name);
            }
            if a.token(up) == EXPORT {
                s.is |= is::READ;
            }
        } else {
            if s.is & is::SEEN == 0 {
                let early = self.is_early(var, n, scope);
                if early {
                    self.early(var, n, Some(s.kind));
                }
                set(&mut s, is::ERRORS, early);
            }
            if s.kind == CONST && lvalue && s.is & is::ERRORS == 0 {
                self.warn_name("JSC_REASSIGNED_CONSTANT", n, v.name);
            }
            if matches!(s.kind, LET | CONST)
                && v.scope == scope
                && is_enhanced_for(a.token(self.scopes[scope as usize].root))
            {
                self.warn_name("JSC_REFERENCE_BEFORE_DECLARE_ERROR", n, v.name);
            }
        }
        if declared || lvalue {
            if s.is & is::LOCAL != 0 {
                s.last_assigned = n;
            }
            let compound = matches!(a.token(p), INC | DEC) || (a.is_assignment(p) && a.token(p) != ASSIGN);
            if compound && a.is_result_used(n) {
                s.is |= is::READ;
            }
        } else {
            s.is |= is::READ;
        }
        self.states[var as usize] = s;
    }

    fn function_block(&self, event: u32) -> u32 {
        let Event::Ref { block, .. } = self.events[event as usize + 1] else { unreachable!() };
        block
    }
    fn function_name(&self, event: u32) -> Node {
        let Event::Function { node, .. } = self.events[event as usize] else { unreachable!() };
        self.a.first(node)
    }

    /// provablyExecutesBefore.
    fn runs_before(&self, first: u32, second: u32) -> bool {
        let mut b = second;
        while b != NONE && b != first {
            b = self.blocks[b as usize].parent;
        }
        let top = |b: u32| self.blocks[b as usize].parent == NONE;
        b != NONE || (top(first) && top(second))
    }

    /// checkRedeclaration.
    fn redeclared(&mut self, var: u32, s: &State, n: Node, block: u32, scope: u32) -> bool {
        let a = self.a;
        let v = self.vars[var as usize];
        let (p, of) = (a.parent(n), a.parent(v.node));
        let shadows_var = a.token(of) == VAR && matches!(a.token(p), LET | CONST);
        let same = v.node == n;
        let shadows_catch = a.token(of) == CATCH && !same;
        let again = s.block != NONE
            && (self.runs_before(s.block, block)
                || self.more.iter().any(|&(x, b)| x == var && self.runs_before(b, block)));
        if again
            && !a.is_extern_namespace(n, self.externs_end)
            && !a.is_suppressed(v.node, &[self.k.duplicate, self.k.check_types, self.k.missing_sources])
        {
            let block_scoped = match a.token(p) {
                LET | CONST | CATCH => true,
                CLASS => a.is_declaration(p),
                FUNCTION => is_block_function(a, p),
                _ => false,
            };
            let shadows_param =
                s.kind == PARAM_LIST && block_scoped && v.scope == self.scopes[scope as usize].parent;
            let is_function = a.token(of) == FUNCTION && a.first(of) == n;
            let mut at = n;
            let code = if matches!(s.kind, LET | CONST | CLASS | IMPORT)
                || shadows_var
                || shadows_catch
                || shadows_param
                || is_function
            {
                "JSC_REDECLARED_VARIABLE_ERROR"
            } else if a.token(p) == CATCH {
                return false;
            } else {
                if same && s.hoisted != NONE {
                    at = self.function_name(s.hoisted);
                }
                if v.scope == 0 {
                    let text = declared_again(a, v.name, v.node);
                    self.warn("JSC_VAR_MULTIPLY_DECLARED_ERROR", at, text);
                    return true;
                }
                "JSC_REDECLARED_VARIABLE"
            };
            self.warn_name(code, at, v.name);
            return true;
        }
        if (shadows_var || shadows_catch) && v.scope == scope {
            self.warn_name("JSC_REDECLARED_VARIABLE_ERROR", n, v.name);
            return true;
        }
        false
    }

    /// checkEarlyReference, without the warning.
    fn is_early(&self, var: u32, n: Node, scope: u32) -> bool {
        let a = self.a;
        let v = self.vars[var as usize];
        if self.containers[scope as usize] != self.containers[v.scope as usize]
            || v.name == self.k.goog
            || a.is_extern(n, self.externs_end)
        {
            return false;
        }
        if self.states[var as usize].kind == VAR {
            // var a = a || {}
            let mut p = a.parent(n);
            while a.token(p) == OR && a.first(a.parent(p)) == p {
                p = a.parent(p);
            }
            if a.is_name_of(p, v.name) {
                return false;
            }
        }
        let root = self.scopes[scope as usize].root;
        a.token(root) != MEMBER_FIELD_DEF || a.is_static(root)
    }
    fn early(&mut self, var: u32, n: Node, kind: Option<Token>) {
        let name = self.vars[var as usize].name;
        match kind {
            None => self.warn(
                "JSC_EXPORTS_REFERENCE_BEFORE_ASSIGN",
                n,
                "Illegal reference to `exports` before assignment `exports = ...`".into(),
            ),
            Some(LET | CONST | CLASS | PARAM_LIST) => {
                self.warn_name("JSC_REFERENCE_BEFORE_DECLARE_ERROR", n, name)
            }
            _ => self.warn_name("JSC_REFERENCE_BEFORE_DECLARE", n, name),
        }
    }

    /// checkForUnusedLocalVar.
    fn unused(&mut self, var: u32, n: Node) {
        let (a, k) = (self.a, self.k);
        let v = self.vars[var as usize];
        if v.scope == 0 || a.best_doc(n).is_some_and(|d| a.docs.get(d, prop::TYPEDEF_TYPE).is_some()) {
            return;
        }
        let root = self.scopes[v.scope as usize].root;
        if a.is_function_block(root) {
            // The function of a goog.scope.
            let f = a.parent(root);
            let before = a.children(a.parent(f)).take_while(|&c| c != f).last();
            if before.is_some_and(|c| a.is_qualified_as(c, &[k.scope, k.goog])) {
                return;
            }
        }
        if a.token(root) == MODULE_BODY {
            let statement = a.enclosing_statement(v.node);
            let value = a.first(a.first(statement));
            if a.is_name_declaration(statement) && !value.is_null() {
                let imports = |f| a.token(value) == CALL && a.is_qualified_as(a.first(value), &[f, k.goog]);
                if imports(k.forward_declare)
                    || imports(k.require_type)
                    || imports(k.require)
                    || a.is_qualified_name(value)
                {
                    return;
                }
            }
        }
        let text = format!("Value assigned to local variable {} is never read", a.names.text(v.name));
        self.warn("JSC_UNUSED_LOCAL_ASSIGNMENT", n, text);
    }
}

pub(super) fn declared_again(a: &Ast, name: Str, first: Node) -> String {
    format!("Variable {} declared more than once. First occurrence: {}", a.names.text(name), a.location(first))
}

/// isBlockScopedFunctionDeclaration.
fn is_block_function(a: &Ast, n: Node) -> bool {
    let mut p = a.parent(n);
    while a.token(p) == LABEL {
        p = a.parent(p);
    }
    a.is_declaration(n) && a.token(p) == BLOCK && a.token(a.parent(p)) != FUNCTION
}
