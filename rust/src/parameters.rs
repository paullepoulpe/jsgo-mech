//! OptimizeReturns and OptimizeParameters: values that no call uses, parameters that no function
//! uses, and arguments that are the same in all calls.
use crate::calls::References;
use crate::decompose::{can_change, is_known_constant};
use crate::jsdoc::bit;
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::program::Program;
use crate::token::Token::*;

pub fn optimize_calls(p: &mut Program) {
    let r = References::new(p);
    optimize_returns(p, &r);
    Parameters::default().optimize(p, &r);
}

impl Ast {
    /// The CALL or NEW that calls n, also as `n.call(..)`; or null.
    fn call_of(&self, n: Node) -> Node {
        let p = self.parent(n);
        if matches!(self.token(p), CALL | NEW) && self.first(p) == n {
            return p;
        }
        let call = self.parent(p);
        let is = self.token(p) == GETPROP
            && self.token(call) == CALL
            && self.first(call) == p
            && self.names.get(self.string(p)) == b"call";
        if is { call } else { Node::NULL }
    }
    /// getFirstArgumentForCallOrNewOrDotCall.
    fn first_argument(&self, call: Node, target: Node) -> Node {
        let first = self.second(call);
        if self.first(call) == target || first.is_null() { first } else { self.next(first) }
    }
    /// isAllowedReference.
    fn is_harmless_use(&self, n: Node) -> bool {
        let p = self.parent(n);
        match self.token(p) {
            FOR_IN | FOR_OF | FOR_AWAIT_OF => self.second(p) == n,
            INSTANCEOF | TYPEOF | IN => true,
            GETELEM | GETPROP => self.first(p) != n || self.token(self.parent(p)) != CALL,
            VAR | LET | CONST => self.first(n).is_null(),
            _ => false,
        }
    }
    /// The function value that n gets: null if it is no definition.
    fn definition_of(&self, n: Node) -> Node {
        let p = self.parent(n);
        match self.token(p) {
            FUNCTION if self.is_declaration(p) => p,
            ASSIGN if self.first(p) == n && self.token(self.parent(p)) == EXPR_RESULT => self.last(p),
            _ if self.token(n) == NAME => self.first(n),
            _ => Node::NULL,
        }
    }
}

/// mayBeOptimizableName.
fn may_optimize(a: &Ast, s: Str) -> bool {
    let s = a.names.get(s);
    !s.starts_with(b"$super")
        && !matches!(s, b"JSCompiler_renameProperty" | b"inherits" | b"$jscomp$inherits" | b"goog$inherits")
}

/// Whether all functions that n can be are fine. Named expressions are not.
fn all_functions(a: &Ast, n: Node, is_fine: &dyn Fn(Node) -> bool) -> bool {
    match a.token(n) {
        FUNCTION => (a.is_declaration(n) || a.string(a.first(n)) == Str(0)) && is_fine(n),
        CAST | COMMA => all_functions(a, a.last(n), is_fine),
        HOOK => all_functions(a, a.second(n), is_fine) && all_functions(a, a.last(n), is_fine),
        OR | AND | COALESCE => all_functions(a, a.first(n), is_fine) && all_functions(a, a.last(n), is_fine),
        _ => false,
    }
}

fn optimize_returns(p: &mut Program, r: &References) {
    let mut functions = vec![];
    for x in [&r.variables, &r.properties] {
        for i in 0..x.len() {
            let uses = &x.nodes[x.of(i)];
            if may_optimize(&p.ast, x.names[i]) && ignores_results(&p.ast, uses) {
                uses.iter().for_each(|&n| p.ast.functions_of(n, &mut functions));
            }
        }
    }
    let mut returns = vec![];
    for f in functions {
        let body = p.ast.last(f);
        find_returns(&p.ast, body, &mut returns);
        for n in returns.drain(..) {
            let value = p.ast.first(n);
            let keeps = !is_removable(&p.ast, value);
            p.ast.detach(value);
            if keeps {
                let s = p.statement(value);
                p.ast.insert_before(s, n);
            }
            p.changed(body);
        }
    }
}

/// isCandidate.
fn ignores_results(a: &Ast, uses: &[Node]) -> bool {
    let (mut has_call, mut has_definition) = (false, false);
    for &n in uses {
        let call = a.call_of(n);
        if !call.is_null() && a.token(call) == CALL {
            if a.is_result_used(call) {
                return false;
            }
            has_call = true;
            continue;
        }
        let f = a.definition_of(n);
        if !f.is_null() && (a.parent(n) == f || all_functions(a, f, &|_| true)) {
            has_definition = true;
        } else if !a.is_harmless_use(n) {
            return false;
        }
    }
    has_call && has_definition
}

fn find_returns(a: &Ast, n: Node, out: &mut Vec<Node>) {
    let mut c = a.first(n);
    while !c.is_null() {
        match a.token(c) {
            RETURN if !a.first(c).is_null() => out.push(c),
            RETURN | FUNCTION | EXPR_RESULT | VAR | LET | CONST | THROW => {}
            _ => find_returns(a, c, out),
        }
        c = a.next(c);
    }
}

/// isRemovableValue.
fn is_removable(a: &Ast, n: Node) -> bool {
    match a.token(n) {
        TEMPLATELIT | ARRAYLIT => a.children(n).all(|c| a.token(c) == EMPTY || is_removable(a, c)),
        REGEXP | STRINGLIT | NUMBER | NULL | TRUE | FALSE | TEMPLATELIT_STRING => true,
        TEMPLATELIT_SUB | CAST | NOT | VOID | NEG => is_removable(a, a.first(n)),
        _ => false,
    }
}

#[derive(Clone, Copy)]
struct Argument {
    /// That of the first call.
    value: Node,
    goes: bool,
    has_effects: bool,
    can_change: bool,
}

#[derive(Default)]
struct Parameters {
    functions: Vec<Node>,
    arguments: Vec<Argument>,
    /// By the number of a parameter.
    used: Vec<bool>,
    stays: Vec<bool>,
    removed: Vec<Node>,
    zeros: Vec<Node>,
}

impl Parameters {
    fn optimize(&mut self, p: &mut Program, r: &References) {
        let mut all = vec![];
        for x in [&r.variables, &r.properties] {
            for i in 0..x.len() {
                let uses = &x.nodes[x.of(i)];
                if may_optimize(&p.ast, x.names[i]) && is_candidate(&p.ast, uses) {
                    all.push(uses);
                }
            }
        }
        for uses in &all {
            self.remove_missing(p, uses);
        }
        for uses in &all {
            self.remove_constant(p, uses, &r.declared);
        }
        for uses in &all {
            self.find_unused(p, uses);
        }
        for n in std::mem::take(&mut self.removed) {
            if p.ast.is_in_program(n) {
                p.delete(n);
            }
        }
        for n in std::mem::take(&mut self.zeros) {
            if p.ast.is_in_program(n) {
                let zero = p.ast.make_number(0.0);
                p.put(n, zero);
            }
        }
    }
    fn functions_of(&mut self, a: &Ast, uses: &[Node]) {
        self.functions.clear();
        uses.iter().for_each(|&n| a.functions_of(n, &mut self.functions));
    }

    /// tryEliminateOptionalArgs: parameters that no call has an argument for become variables.
    fn remove_missing(&mut self, p: &mut Program, uses: &[Node]) {
        let a = &p.ast;
        let most = calls(a, uses).map(|(_, first)| siblings(a, first).count()).max().unwrap_or(0);
        self.functions_of(a, uses);
        for &f in &self.functions {
            let list = p.ast.second(f);
            let extra: Vec<Node> = p.ast.children(list).skip(most).collect();
            for &n in extra.iter().rev() {
                p.ast.detach(n);
                let var = p.node(VAR, &[n]);
                p.at(var, n);
                p.add_after_functions(p.ast.last(f), var);
                p.changed(var);
            }
        }
    }

    /// tryEliminateConstantArgs.
    fn remove_constant(&mut self, p: &mut Program, uses: &[Node], declared: &[Node]) {
        let a = &p.ast;
        if !self.find_fixed(p, uses, declared) {
            return;
        }
        self.functions_of(a, uses);
        let &[f] = &self.functions[..] else { return };
        if !self.keep_order(a, f) {
            return;
        }
        for &n in uses {
            let call = p.ast.call_of(n);
            if call.is_null() || !p.ast.is_in_program(n) {
                continue;
            }
            let mut arguments: Vec<Node> = siblings(&p.ast, p.ast.first_argument(call, n)).collect();
            arguments.truncate(self.arguments.len());
            for (i, x) in self.arguments.iter().enumerate().rev().filter(|x| x.1.goes) {
                if let Some(&n) = arguments.get(i) {
                    p.delete(n);
                }
                let has = |f| p.ast.has(call, f);
                let changes_arguments = !has(flag::NO_ARGUMENT_CHANGE) && !p.ast.is_immutable(x.value);
                if x.has_effects || changes_arguments {
                    // Java leaves a call alone that may throw.
                    if has(flag::NO_THROW) && has(flag::NO_GLOBAL_CHANGE) {
                        let all = flag::NO_GLOBAL_CHANGE | flag::NO_THIS_CHANGE | flag::NO_ARGUMENT_CHANGE;
                        p.ast.set(call, all, false);
                    }
                }
            }
        }
        let body = p.ast.last(f);
        let parameters: Vec<Node> = p.ast.children(p.ast.second(f)).collect();
        for (i, x) in self.arguments.iter().enumerate().rev().filter(|x| x.1.goes) {
            let statement = match parameters.get(i) {
                Some(&n) => {
                    p.ast.detach(n);
                    p.ast.add_back(n, x.value);
                    let var = p.node(VAR, &[n]);
                    p.at(var, n)
                }
                None => p.statement(x.value),
            };
            p.add_after_functions(body, statement);
            p.changed(statement);
        }
    }
    /// findFixedArguments: whether some argument is the same everywhere.
    fn find_fixed(&mut self, p: &Program, uses: &[Node], declared: &[Node]) -> bool {
        let a = &p.ast;
        self.arguments.clear();
        let mut is_first = true;
        for (_, first) in calls(a, uses) {
            let mut any = false;
            let mut count = 0;
            for (i, n) in siblings(a, first).enumerate() {
                let has_effects = p.effects().may_have(n);
                let can_change = can_change(a, n, &|n| is_known_constant(a, n));
                match self.arguments.get_mut(i) {
                    None => {
                        let goes = is_first && is_movable(a, n, declared);
                        any |= goes;
                        self.arguments.push(Argument { value: n, goes, has_effects, can_change });
                    }
                    Some(x) => {
                        x.goes = x.goes && a.is_equivalent(n, x.value);
                        any |= x.goes;
                        x.has_effects |= has_effects;
                        x.can_change |= can_change;
                    }
                }
                count = i + 1;
            }
            is_first = false;
            self.arguments[count..].iter_mut().for_each(|x| x.goes = false);
            if !any {
                return false;
            }
        }
        !is_first
    }
    /// adjustForConstraints: what stays must not see an effect of what goes, or the other way round.
    fn keep_order(&mut self, a: &Ast, f: Node) -> bool {
        if a.best_doc(f).is_some_and(|d| a.docs.has(d, bit::NOINLINE)) {
            return false;
        }
        let (mut any, mut effects, mut can_change) = (false, false, false);
        for x in self.arguments.iter_mut().rev() {
            x.goes &= !(effects && x.can_change || can_change && x.has_effects);
            if x.goes {
                any = true;
            } else {
                can_change |= x.can_change;
                effects |= x.has_effects;
            }
        }
        any
    }

    /// tryEliminateUnusedArgs.
    fn find_unused(&mut self, p: &mut Program, uses: &[Node]) {
        let a = &p.ast;
        self.functions_of(a, uses);
        self.used.clear();
        for &f in &self.functions {
            for (i, n) in a.children(a.second(f)).enumerate() {
                if self.used.len() <= i {
                    self.used.push(false);
                }
                self.used[i] |= !a.has(n, flag::UNUSED_PARAMETER);
            }
        }
        self.stays.clone_from(&self.used);
        for (_, first) in calls(a, uses) {
            for (n, stays) in siblings(a, first).zip(&mut self.stays) {
                *stays = *stays || p.effects().may_have(n);
            }
        }
        for (_, first) in calls(a, uses).filter(|x| a.is_in_program(x.0)) {
            self.remove_arguments(p, first, 0);
        }
        for &f in &self.functions {
            let parameters: Vec<Node> = p.ast.children(p.ast.second(f)).collect();
            for (&n, _) in parameters.iter().zip(&self.stays).rev().filter(|x| !x.1) {
                p.delete(n);
            }
        }
    }
    /// recordRemovalCallArguments: whether n and all after it go.
    fn remove_arguments(&mut self, p: &Program, n: Node, i: usize) -> bool {
        let a = &p.ast;
        if n.is_null() {
            return true;
        }
        let rest_goes = self.remove_arguments(p, a.next(n), i + 1);
        let has_effects = p.effects().may_have(n);
        if i >= self.used.len() {
            if !has_effects {
                self.removed.push(n);
            }
            return !has_effects && rest_goes;
        }
        if rest_goes && a.is_undefined(n) {
            if !has_effects {
                self.removed.push(n);
                return true;
            }
            if !self.used[i] {
                self.shorten_comma(p, n);
            }
        } else if !self.used[i] {
            if has_effects {
                self.shorten_comma(p, n);
            } else if self.stays[i] {
                self.replace_with_zero(a, n);
            } else {
                self.removed.push(n);
                return rest_goes;
            }
        }
        false
    }
    /// removeFromCommaIfNoSideEffects.
    fn shorten_comma(&mut self, p: &Program, mut n: Node) {
        while p.ast.token(n) == COMMA {
            n = p.ast.second(n);
            if !p.effects().may_have(n) {
                return self.replace_with_zero(&p.ast, n);
            }
        }
    }
    fn replace_with_zero(&mut self, a: &Ast, n: Node) {
        if a.token(n) != NUMBER || a.number(n) != 0.0 {
            self.zeros.push(n);
        }
    }
}

/// The calls among the uses, each with its first argument.
fn calls<'a>(a: &'a Ast, uses: &'a [Node]) -> impl Iterator<Item = (Node, Node)> + 'a {
    uses.iter().filter_map(|&n| {
        let call = a.call_of(n);
        (!call.is_null()).then(|| (call, a.first_argument(call, n)))
    })
}
fn siblings(a: &Ast, first: Node) -> impl Iterator<Item = Node> {
    std::iter::successors(Some(first), |&n| Some(a.next(n))).take_while(|n| !n.is_null())
}

/// analyzeCandidate.
fn is_candidate(a: &Ast, uses: &[Node]) -> bool {
    let (mut has_call, mut has_definition) = (false, false);
    for &n in uses {
        if !a.call_of(n).is_null() {
            has_call = true;
            continue;
        }
        let f = a.definition_of(n);
        if !f.is_null() && all_functions(a, f, &|f| can_change_parameters(a, f)) {
            has_definition = true;
        } else if !a.is_harmless_use(n) {
            return false;
        }
    }
    has_call && has_definition
}
fn can_change_parameters(a: &Ast, f: Node) -> bool {
    let list = a.second(f);
    let is_repeated = |n: Node| siblings(a, a.next(n)).any(|m| a.string(m) == a.string(n));
    a.children(list).all(|n| a.token(n) == NAME && !is_repeated(n))
        && !a.has_arguments(f)
        && !a.best_doc(f).is_some_and(|d| a.docs.has(d, bit::USED_VIA_DOT_CONSTRUCTOR))
}

/// isMovableValue: it means the same in the function that is called.
fn is_movable(a: &Ast, n: Node, declared: &[Node]) -> bool {
    match a.token(n) {
        AWAIT | YIELD | THIS | SUPER | ITER_SPREAD | OBJECT_SPREAD | NEW_TARGET | IMPORT_META | FUNCTION => false,
        NAME if declared[a.string(n).0 as usize].is_null() || a.names.get(a.string(n)) == b"arguments" => false,
        _ => a.children(n).all(|c| is_movable(a, c, declared)),
    }
}
