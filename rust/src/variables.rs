//! InferConsts for a normalized program, and InlineVariables: a variable that has one value, or none,
//! or one use, goes away. Java makes six objects for each variable that it looks at.
use crate::globals::{adds_singleton_getter, defines_class, global_names, global_variables};
use crate::jsdoc::bit;
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::program::Program;
use crate::token::Token::*;
use crate::uses::{self, Use, Uses, first_value, is_declaration, is_first_value, is_target};
use rustc_hash::{FxHashMap, FxHashSet};

pub fn infer_constants(p: &mut Program) {
    let uses = Uses::new(&p.ast, p.js);
    let mut found = vec![];
    let mut declared = vec![];
    for &s in &uses.scopes {
        for &name in uses.declared(s) {
            let (a, all) = (&p.ast, uses.of(name));
            let Some(d) = all.iter().find(|u| is_declaration(a, u.node)) else { continue };
            if a.best_doc(d.node).is_some_and(|d| a.docs.is_constant(d)) || a.token(a.parent(d.node)) == CONST {
                declared.push(d.node);
            }
            if !uses.is_assigned_once(a, all) {
                continue;
            }
            let is_const = a.token(a.parent(d.node)) != VAR
                || is_first_value(a, all[0].node) && all.iter().all(|u| uses.is_before(all[0].block, u.block));
            if is_const {
                found.push(d.node);
            }
        }
    }
    let mut externs = |a: &Ast, n: Node| {
        if a.best_doc(n).is_some_and(|d| a.docs.is_constant(d)) || a.token(a.parent(n)) == CONST {
            declared.push(n);
        }
    };
    global_names(&p.ast, p.externs, &mut |n| externs(&p.ast, n));
    for n in declared {
        p.ast.set(n, flag::DECLARED_CONST, true);
    }
    for n in found {
        p.ast.set(n, flag::INFERRED_CONST, true);
    }
    p.uses = Some(uses);
}

/// What is known of a variable once its scope was looked at (InlineVarAnalysis).
#[derive(Clone, Copy, PartialEq)]
enum State {
    /// No use of it can stand for another variable.
    Never,
    /// It can, if it has one value.
    IfOneValue,
    Always,
    Inlined,
}

/// A variable that has the value of another one waits until that one was looked at.
struct Waiting {
    name: Str,
    changed_by_arguments: bool,
}

struct Inline<'a> {
    p: &'a mut Program,
    uses: Uses,
    /// By name, the scope that it was looked at in, and the result.
    done: Vec<(u32, State)>,
    waiting: FxHashMap<Str, Vec<Waiting>>,
    externs: FxHashSet<Str>,
    scope: u32,
    changed: bool,
}

/// InlineVariables. Whether something changed.
pub fn inline(p: &mut Program) -> bool {
    let uses = match p.uses.take() {
        Some(u) => u,
        None => Uses::new(&p.ast, p.js),
    };
    let scopes = uses.scopes.clone();
    let done = vec![(u32::MAX, State::Never); p.ast.names.len()];
    let mut externs = vec![];
    global_variables(&p.ast, p.externs, &mut externs);
    let known = externs.iter().copied().collect();
    let mut x = Inline { p, uses, done, waiting: FxHashMap::default(), externs: known, scope: 0, changed: false };
    for (i, &s) in scopes.iter().enumerate() {
        x.scope = i as u32;
        if i + 1 == scopes.len() {
            for &name in &externs {
                x.finish(name, State::Never);
            }
        }
        let changed_by_arguments = x.uses.arguments(s).iter().any(|&n| !is_safe(&x.p.ast, n));
        for j in 0..x.uses.declared(s).len() {
            let name = x.uses.declared(s)[j];
            if x.done[name.0 as usize].0 == x.scope {
                continue;
            }
            if let Some(state) = x.analyze(name, i + 1 < scopes.len(), changed_by_arguments) {
                x.finish(name, state);
            }
        }
    }
    x.changed
}

/// isSafeUseOfArguments.
fn is_safe(a: &Ast, n: Node) -> bool {
    let p = a.parent(n);
    if a.is_normal_get(p) || matches!(a.token(p), OPTCHAIN_GETPROP | OPTCHAIN_GETELEM) {
        return a.first(p) == n && !a.is_lvalue(p);
    }
    let f = a.first(p);
    matches!(a.token(p), CALL | OPTCHAIN_CALL)
        && matches!(a.token(f), GETPROP | OPTCHAIN_GETPROP)
        && a.names.get(a.string(f)) == b"apply"
        && !a.next(f).is_null()
        && a.next(a.next(f)) == n
}

/// The value that the name n gets, or the function that it names (getAssignedValue).
pub fn value_of(a: &Ast, n: Node) -> Node {
    let p = a.parent(n);
    match a.token(p) {
        VAR | LET | CONST => a.last(n),
        FUNCTION | CLASS => p,
        t if crate::util::is_assignment(t) => a.next(n),
        _ => Node::NULL,
    }
}

impl Inline<'_> {
    /// retryAliases.
    fn finish(&mut self, name: Str, state: State) {
        self.done[name.0 as usize] = (self.scope, state);
        if self.waiting.is_empty() {
            return;
        }
        for w in self.waiting.remove(&name).unwrap_or_default() {
            let state = self.analyze_again(&w, name);
            self.finish(w.name, state);
        }
    }

    fn is_constant(&self, d: Node) -> bool {
        self.p.ast.has(d, flag::INFERRED_CONST | flag::DECLARED_CONST | flag::IS_CONSTANT_NAME)
    }

    /// The use that gives the variable its value.
    fn first_value(&self, name: Str, constant: bool) -> Option<usize> {
        let (a, all) = (&self.p.ast, self.uses.of(name));
        if !constant {
            return first_value(a, all);
        }
        (0..all.len()).find(|&i| {
            let n = all[i].node;
            is_first_value(a, n)
                || i > 0
                    && matches!(a.token(a.parent(all[i - 1].node)), VAR | LET)
                    && a.token(a.parent(n)) == ASSIGN
                    && a.first(a.parent(n)) == n
        })
    }

    /// None if it has to wait for the variable that it has the value of.
    fn analyze(&mut self, name: Str, local: bool, changed_by_arguments: bool) -> Option<State> {
        let a = &self.p.ast;
        let all = self.uses.of(name);
        let s = a.names.get(name);
        if local && s.starts_with(b"$super") {
            return Some(State::Never);
        }
        if matches!(s, b"JSCompiler_renameProperty" | b"goog$reflect$objectProperty") {
            return Some(State::Always);
        }
        let Some(d) = all.iter().find(|u| is_declaration(a, u.node)).map(|u| u.node) else {
            return Some(State::Never);
        };
        let negative = if changed_by_arguments { State::Never } else { State::IfOneValue };
        if a.best_doc(d).is_some_and(|d| a.docs.has(d, bit::NOINLINE)) || all.iter().any(|u| is_weak(a, u.node)) {
            return Some(negative);
        }
        let constant = self.is_constant(d);
        let first = self.first_value(name, constant);
        let value = first.map_or(Node::NULL, |i| value_of(a, all[i].node));
        if constant && !value.is_null() && a.is_immutable(value) && self.uses.is_assigned_once(a, all) {
            self.replace_all(name, d, value);
            return Some(State::Inlined);
        }
        if let Some(other) = self.alias(name, d, value) {
            let scope = self.done[other.0 as usize];
            let w = Waiting { name, changed_by_arguments };
            if scope.0 == self.scope {
                return Some(self.analyze_again(&w, other));
            }
            self.waiting.entry(other).or_default().push(w);
            return None;
        }
        Some(self.analyze_value(name, d, first, value, negative))
    }

    /// getAliasedVar: the variable that is the value, if it can be seen from where `d` is declared.
    fn alias(&self, name: Str, d: Node, value: Node) -> Option<Str> {
        let a = &self.p.ast;
        if value.is_null() || a.token(value) != NAME || a.string(value) == name {
            return None;
        }
        let other = a.string(value);
        if self.externs.contains(&other) {
            return Some(other);
        }
        if a.names.get(other) == b"arguments" {
            let mut n = d;
            while !n.is_null() && a.token(n) != FUNCTION {
                n = a.parent(n);
            }
            return (!n.is_null()).then_some(other);
        }
        let to = self.uses.of(other).iter().find(|u| is_declaration(a, u.node))?.node;
        let scope = uses::scope_of(a, to);
        let mut n = uses::scope_of(a, d);
        while !n.is_null() && n != scope {
            n = a.parent(n);
        }
        (!n.is_null()).then_some(other)
    }

    /// reanalyzeAfterAliasedVar.
    fn analyze_again(&mut self, w: &Waiting, other: Str) -> State {
        let a = &self.p.ast;
        let all = self.uses.of(w.name);
        let d = all.iter().find(|u| is_declaration(a, u.node)).expect("a declaration").node;
        let constant = self.is_constant(d);
        let first = self.first_value(w.name, constant);
        let value = first.map_or(Node::NULL, |i| value_of(a, all[i].node));
        let is_alias = self.alias(w.name, d, value) == Some(other);
        if constant && !value.is_null() && a.is_immutable(value) && self.uses.is_assigned_once(a, all)
            || is_alias && self.is_safe_for_aliases(other) && self.has_one_value(w.name)
        {
            self.replace_all(w.name, d, value);
            return State::Inlined;
        }
        let negative = if w.changed_by_arguments { State::Never } else { State::IfOneValue };
        self.analyze_value(w.name, d, first, value, negative)
    }

    fn is_safe_for_aliases(&self, name: Str) -> bool {
        match self.done[name.0 as usize].1 {
            State::Never => false,
            State::IfOneValue => self.has_one_value(name),
            State::Always | State::Inlined => true,
        }
    }
    /// isWellDefinedAssignedOnce.
    fn has_one_value(&self, name: Str) -> bool {
        let (a, all) = (&self.p.ast, self.uses.of(name));
        self.uses.is_well_defined(a, all) && self.uses.is_assigned_once(a, all)
    }

    /// analyzeWithInitialValue.
    fn analyze_value(&mut self, name: Str, d: Node, first: Option<usize>, value: Node, negative: State) -> State {
        let a = &self.p.ast;
        let all = self.uses.of(name);
        if all.len() < 2 {
            return negative;
        }
        // isValidDeclaration.
        let declaration = all[0].node;
        let around = a.parent(declaration);
        let is_valid = match a.token(around) {
            VAR | LET | CONST => {
                !matches!(a.token(a.parent(around)), FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | DO | WHILE)
            }
            FUNCTION => a.first(around) == declaration && a.is_declaration(around),
            _ => false,
        };
        if !is_valid {
            return negative;
        }
        let is_assigned = |u: &Use| is_target(a, u.node) || is_first_value(a, u.node);
        if first.is_none() && all.iter().any(is_assigned) {
            return negative;
        }
        let other = |i: usize| i == 0 || Some(i) == first;
        if (0..all.len()).any(|i| !other(i) && (is_declaration(a, all[i].node) || is_target(a, all[i].node))) {
            return negative;
        }
        let Some(first) = first else {
            let new = self.p.undefined();
            let place = self.p.ast.place(declaration);
            self.p.ast.set_place_of_tree(new, place);
            self.p.set_color(new, crate::colors::Color::NULL);
            let zero = self.p.ast.first(new);
            self.p.set_color(zero, crate::colors::Color::NULL);
            self.replace_all(name, d, new);
            return State::Inlined;
        };
        if self.uses.is_well_defined(a, all)
            && (a.is_immutable(value) || a.token(value) == THIS && !self.is_this_rebound(all))
        {
            self.replace_all(name, d, value);
            return State::Inlined;
        }
        let read = if first == 0 { 1 } else { 2 };
        if all.len() == read {
            self.replace_all(name, d, value);
            return State::Inlined;
        }
        if all.len() == read + 1 && self.can_move(all[0], all[first], all[read], value) {
            let nodes = [all[0].node, all[first].node, all[read].node];
            self.move_value(nodes, value);
            return State::Inlined;
        }
        negative
    }

    fn is_this_rebound(&self, all: &[Use]) -> bool {
        let a = &self.p.ast;
        let scope = uses::hoist_scope(a, all[0].node);
        all[1..].iter().any(|u| uses::hoist_scope(a, u.node) != scope)
    }

    /// inlineWellDefinedVariable.
    fn replace_all(&mut self, name: Str, declaration: Node, value: Node) {
        self.changed = true;
        for i in 0..self.uses.of(name).len() {
            let n = self.uses.of(name)[i].node;
            let parent = self.p.ast.parent(n);
            if n == declaration {
                self.remove_declaration(n);
            } else if self.p.ast.token(parent) == ASSIGN && self.p.ast.first(parent) == n {
                self.p.ast.detach(value);
                self.replace(parent, value);
            } else {
                let new = self.p.copy_tree(value);
                self.p.new_functions(new);
                self.replace(n, new);
            }
        }
    }

    /// inline.
    fn move_value(&mut self, [declaration, first, read]: [Node; 3], value: Node) {
        self.changed = true;
        let is_function = self.p.ast.token(value) == FUNCTION && self.p.ast.is_declaration(value);
        if is_function {
            let name = self.p.ast.first(value);
            self.p.ast.set_string(name, Str(0));
            self.p.changed_scope(value);
            self.p.changed(self.p.ast.parent(value));
        }
        self.p.ast.detach(value);
        self.replace(read, value);
        if declaration != first {
            let statement = self.p.ast.grandparent(first);
            assert!(self.p.ast.token(statement) == EXPR_RESULT, "a statement");
            self.p.remove_child(statement);
        }
        if !is_function {
            self.remove_declaration(declaration);
        }
    }

    fn remove_declaration(&mut self, n: Node) {
        let var = self.p.ast.parent(n);
        assert!(self.p.ast.is_name_declaration(var), "a declaration of a variable");
        self.p.changed(var);
        self.p.ast.detach(n);
        if self.p.ast.first(var).is_null() {
            self.p.remove_child(var);
        }
    }

    /// inlineValue.
    fn replace(&mut self, old: Node, new: Node) {
        self.p.changed(self.p.ast.parent(old));
        if self.p.ast.has(old, flag::COLOR_FROM_CAST) && self.p.color(old) != crate::colors::Color::NULL {
            self.p.set_color(new, self.p.color(old));
            self.p.ast.set(new, flag::COLOR_FROM_CAST, true);
        }
        self.p.ast.replace(old, new);
    }

    /// canInline.
    fn can_move(&self, declaration: Use, first: Use, read: Use, value: Node) -> bool {
        let a = &self.p.ast;
        if declaration.node != first.node && a.token(a.grandparent(first.node)) != EXPR_RESULT
            || declaration.block != first.block
            || declaration.block != read.block
        {
            return false;
        }
        let parent = a.parent(read.node);
        if a.token(value) == GETPROP && a.token(parent) == CALL && a.first(parent) == read.node {
            return false;
        }
        if a.token(value) == FUNCTION && a.token(parent) == CALL {
            if adds_singleton_getter(a, parent) || defines_class(a, parent) {
                return false;
            }
        }
        let scope = self.scope_around(first.node);
        if scope != self.scope_around(declaration.node) {
            return false;
        }
        let mut s = read.node;
        while !s.is_null() && s != scope {
            s = a.parent(s);
        }
        !s.is_null() && (a.is_literal(value) || a.token(value) == FUNCTION || self.can_move_far(first.node, read.node))
    }
    fn scope_around(&self, n: Node) -> Node {
        let a = &self.p.ast;
        let mut s = a.parent(n);
        if a.token(s) == FUNCTION {
            s = a.parent(s);
        }
        while !a.creates_scope(s) && !a.parent(s).is_null() {
            s = a.parent(s);
        }
        s
    }

    /// canMoveModerately, with LocalVarMotion: whether nothing on the way to the use matters.
    fn can_move_far(&self, first: Node, read: Node) -> bool {
        const MAX_STEPS: u32 = 5000;
        let a = &self.p.ast;
        let effects = self.p.effects();
        let parent = a.parent(first);
        let name = a.string(first);
        let value = if a.token(parent) == ASSIGN { a.next(first) } else { a.first(first) };
        let has_effects = !value.is_null() && effects.may_have(value);
        // How many nodes around it are known; the way ends after the last one.
        let (mut n, mut depth) = if a.token(parent) == ASSIGN { (parent, 3) } else { (first, 3) };
        for _ in 0..=MAX_STEPS {
            // FunctionlessLocalScope: children first, functions not at all.
            loop {
                if depth == 1 && a.next(n).is_null() {
                    return false;
                }
                if a.next(n).is_null() {
                    n = a.parent(n);
                    depth -= 1;
                } else {
                    n = a.next(n);
                    while a.token(n) != FUNCTION && !a.first(n).is_null() {
                        n = a.first(n);
                        depth += 1;
                    }
                }
                if a.token(n) != FUNCTION {
                    break;
                }
            }
            let up = if depth >= 2 { a.parent(n) } else { Node::NULL };
            let t = a.token(n);
            if has_effects {
                let is_read = t == NAME && a.string(n) != name
                    || matches!(t, GETPROP | GETELEM | OPTCHAIN_GETPROP | OPTCHAIN_GETELEM);
                let is_target = !up.is_null()
                    && (a.token(up) == ASSIGN && a.first(up) == n || a.is_name_declaration(up));
                if is_read && !is_target || matches!(t, CALL | NEW | OPTCHAIN_CALL) {
                    return false;
                }
            }
            if t != NAME && effects.may_have_itself(n) || t == NAME && !up.is_null() && a.token(up) == CATCH {
                return false;
            }
            if n == read {
                return true;
            }
            if t == NAME && a.string(n) == name {
                return false;
            }
        }
        false
    }
}

/// isReferencedWeakly: goog.weakUsage(x).
fn is_weak(a: &Ast, n: Node) -> bool {
    let p = a.parent(n);
    let f = a.first(p);
    a.token(p) == CALL
        && match a.token(f) {
            NAME => a.names.get(a.string(f)) == b"goog$weakUsage",
            GETPROP => {
                let g = a.first(f);
                a.names.get(a.string(f)) == b"weakUsage" && a.token(g) == NAME && a.names.get(a.string(g)) == b"goog"
            }
            _ => false,
        }
}
