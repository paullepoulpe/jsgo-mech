//! Es6RewriteGenerators: generator functions as programs with a `switch` over where to go on.
use super::{Files, feature};
use crate::colors::Color;
use crate::decompose::{Decomposer, Kind, may_be_expression};
use crate::names::Str;
use crate::node::{Node, flag};
use crate::program::Program;
use crate::token::Token::{self, *};
use rustc_hash::{FxHashMap, FxHashSet};

pub fn convert(p: &mut Program, files: &Files) {
    for s in files.with(feature::GENERATOR) {
        if p.ast.parent(s) == p.js {
            find(p, s);
        }
    }
}

fn find(p: &mut Program, n: Node) {
    let mut c = p.ast.first(n);
    while !c.is_null() {
        let next = p.ast.next(c);
        find(p, c);
        c = next;
    }
    if p.ast.token(n) == FUNCTION && p.ast.has(n, flag::GENERATOR_FN) {
        let id = p.unique_id(n);
        Generator::convert(p, n, id);
    }
}

type Case = usize;

struct CaseData {
    id: usize,
    block: Node,
    /// The numbers that name it.
    references: Vec<Node>,
    jump_to: Option<Case>,
    embed_into: Option<Node>,
    falls_through: bool,
}

struct Catch {
    case: Case,
    finally_blocks: usize,
}

struct Generator<'a> {
    p: &'a mut Program,
    id: String,
    /// The first body, which gets empty.
    old: Node,
    /// Where the variables and functions go: before the last statement, and in front.
    outside: Node,
    context: Color,
    /// What has a `yield` in it.
    marked: FxHashSet<Node>,
    /// Jumps, which are not looked at again.
    safe: FxHashSet<Node>,
    cases: Vec<CaseData>,
    order: Vec<Case>,
    current: Case,
    labels: FxHashMap<Str, (Case, Option<Case>)>,
    breaks: Vec<Case>,
    continues: Vec<Case>,
    catches: Vec<Catch>,
    finallies: Vec<Case>,
    catch_names: FxHashSet<Str>,
    switch_breaks: Vec<Node>,
    nested_finally: usize,
    has_this: bool,
    has_arguments: bool,
    for_ins: u32,
}

fn is_loop(t: Token) -> bool {
    matches!(t, FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | DO | WHILE)
}

impl Generator<'_> {
    fn convert(p: &mut Program, f: Node, id: String) {
        let old = p.ast.last(f);
        p.ast.set(f, flag::GENERATOR_FN, false);
        let context = p.library("generator.Context");
        let context = p.instance_color(p.color(context));
        let parent = p.ast.parent(f);
        let callee = p.ast.first(parent);
        let is_async = p.ast.token(parent) == CALL
            && callee != f
            && p.ast.next(callee) == f
            && p.ast.last(parent) == f
            && p.is_library(callee, "asyncExecutePromiseGeneratorFunction");
        let new = p.ast.make(BLOCK);
        let outside = if is_async { p.ast.grandparent(parent) } else { p.node(BLOCK, &[]) };
        let mut g = Generator {
            p,
            id,
            old,
            outside,
            context,
            marked: FxHashSet::default(),
            safe: FxHashSet::default(),
            cases: vec![],
            order: vec![],
            current: 1,
            labels: FxHashMap::default(),
            breaks: vec![],
            continues: vec![],
            catches: vec![],
            finallies: vec![],
            catch_names: FxHashSet::default(),
            switch_breaks: vec![],
            nested_finally: 0,
            has_this: false,
            has_arguments: false,
            for_ins: 0,
        };
        let end = g.new_case();
        let first = g.new_case();
        g.order.push(first);
        if is_async {
            let p = &mut *g.p;
            let program = p.library("asyncExecutePromiseGeneratorProgram");
            p.at_tree(program, callee);
            p.ast.replace(callee, program);
            let param = g.context_name(old);
            let list = g.p.ast.previous(old);
            g.p.ast.add_back(list, param);
            g.p.ast.replace(old, new);
        } else {
            let name = g.p.ast.first(f);
            if g.p.ast.string(name) == Str(0) {
                let s = g.scoped("function");
                let s = g.p.ast.names.add(s.as_bytes());
                g.p.ast.set_string(name, s);
                g.p.set_color(name, g.p.color(f));
                g.p.set_constant(name);
            }
            let param = g.context_name(old);
            let list = g.p.node(PARAM_LIST, &[param]);
            let program = g.p.function(list, new, Color::TOP_OBJECT);
            let p = &mut *g.p;
            let create = p.library("generator.createGenerator");
            let name = p.copy(name);
            let call = p.call(create, Color::UNKNOWN, &[name, program]);
            let back = p.node(RETURN, &[call]);
            p.at_tree(back, old);
            p.ast.add_back(outside, back);
            p.ast.replace(old, outside);
        }
        g.mark(old);
        let ends = g.ends_unreachable(old);
        loop {
            let s = g.p.take_first(old);
            if s.is_null() {
                break;
            }
            g.statement(s, None, None);
        }
        let last = g.p.ast.make(BLOCK);
        if !ends {
            let s = g.context_statement(old, "jumpToEnd", &[]);
            g.p.ast.add_back(last, s);
        }
        g.jump(end, last);
        let current = g.current;
        g.cases[current].falls_through = true;
        g.finish(new);
    }

    // The nodes with a `yield`.

    fn mark(&mut self, n: Node) -> bool {
        let t = self.p.ast.token(n);
        if t == FUNCTION {
            return false;
        }
        let mut is = t == YIELD;
        let mut c = self.p.ast.first(n);
        while !c.is_null() {
            is |= self.mark(c);
            c = self.p.ast.next(c);
        }
        if is {
            self.marked.insert(n);
        }
        // A mark from before counts too.
        self.is_marked(n)
    }
    fn is_marked(&self, n: Node) -> bool {
        !n.is_null() && self.marked.contains(&n)
    }
    fn unmark(&mut self, n: Node) {
        self.marked.remove(&n);
    }

    /// YieldExposer.
    fn expose(&mut self, d: &mut Decomposer, n: Node) {
        self.unmark(n);
        match self.p.ast.token(n) {
            FUNCTION => return,
            YIELD => {
                if self.p.ast.token(self.p.ast.parent(n)) == EXPR_RESULT {
                    return;
                }
                if d.can_expose(self.p, n) == Kind::Undecomposable {
                    self.p.unsupported(n, "a yield or await at this place");
                }
                return d.expose(self.p, n);
            }
            _ => {}
        }
        let mut c = self.p.ast.first(n);
        while !c.is_null() {
            let next = self.p.ast.next(c);
            self.expose(d, c);
            c = next;
        }
    }

    fn ends_unreachable(&self, block: Node) -> bool {
        let a = &self.p.ast;
        let last = a.last(block);
        !last.is_null()
            && match a.token(last) {
                BLOCK => self.ends_unreachable(last),
                RETURN | THROW | CONTINUE | BREAK => true,
                _ => false,
            }
    }

    // Nodes.

    fn scoped(&self, name: &str) -> String {
        format!("$jscomp$generator${name}${}", self.id)
    }
    fn context_name(&mut self, like: Node) -> Node {
        let s = self.scoped("context");
        let n = self.p.new_name(&s, self.context);
        self.p.at(n, like)
    }
    fn context_call(&mut self, like: Node, method: &str, color: Color, arguments: &[Node]) -> Node {
        let owner = self.context_name(like);
        let f = self.p.get(owner, method, Color::UNKNOWN);
        self.p.at(f, like);
        let n = self.p.call(f, color, arguments);
        self.p.at(n, like)
    }
    fn context_statement(&mut self, like: Node, method: &str, arguments: &[Node]) -> Node {
        let call = self.context_call(like, method, Color::NULL_OR_VOID, arguments);
        self.p.statement(call)
    }
    fn context_return(&mut self, like: Node, method: &str, color: Color, arguments: &[Node]) -> Node {
        let call = self.context_call(like, method, color, arguments);
        let n = self.p.node(RETURN, &[call]);
        self.p.at(n, like)
    }
    fn number(&mut self, mut c: Case, like: Node) -> Node {
        while let Some(to) = self.cases[c].jump_to {
            c = to;
        }
        let n = self.p.number(self.cases[c].id as f64);
        self.cases[c].references.push(n);
        self.p.at(n, like)
    }
    fn plain_number(&mut self, v: usize, like: Node) -> Node {
        let n = self.p.number(v as f64);
        self.p.at(n, like)
    }
    fn number_or_zero(&mut self, c: Option<Case>, like: Node) -> Node {
        match c {
            Some(c) => self.number(c, like),
            None => self.plain_number(0, like),
        }
    }
    fn new_break(&mut self, like: Node) -> Node {
        let n = self.p.ast.make(BREAK);
        self.switch_breaks.push(n);
        self.p.at(n, like)
    }
    fn jump_node(&mut self, c: Case, like: Node) -> Node {
        let n = self.number(c, like);
        self.context_return(like, "jumpTo", Color::NULL_OR_VOID, &[n])
    }
    fn jump_block(&mut self, c: Case, can_embed: bool, like: Node) -> Node {
        let n = self.number(c, like);
        let s = self.context_statement(like, "jumpTo", &[n]);
        let b = self.new_break(like);
        let block = self.p.node(BLOCK, &[s, b]);
        if can_embed {
            self.cases[c].embed_into = Some(block);
        }
        self.p.at(block, like)
    }
    fn hoist(&mut self, var: Node) {
        let last = self.p.ast.last(self.outside);
        self.p.ast.insert_before(var, last);
    }

    // The cases.

    fn new_case(&mut self) -> Case {
        let block = self.p.ast.make(BLOCK);
        self.p.at(block, self.old);
        let id = self.cases.len();
        self.cases.push(CaseData {
            id,
            block,
            references: vec![],
            jump_to: None,
            embed_into: None,
            falls_through: true,
        });
        id
    }
    fn or_new(&mut self, c: Option<Case>) -> Case {
        c.unwrap_or_else(|| self.new_case())
    }
    fn follow(&mut self, c: Case) {
        let current = &mut self.cases[self.current];
        if current.jump_to.is_none() && self.p.ast.first(current.block).is_null() {
            current.jump_to = Some(c);
        }
    }
    fn go_on_with(&mut self, c: Case) {
        self.follow(c);
        self.order.push(c);
        self.current = c;
    }
    /// Case.jumpTo.
    fn jump(&mut self, c: Case, block: Node) {
        self.follow(c);
        let current = self.current;
        self.p.ast.move_children(block, self.cases[current].block);
        self.cases[current].falls_through = false;
    }
    fn write_jump(&mut self, c: Case, like: Node) {
        let block = self.jump_block(c, false, like);
        self.jump(c, block);
    }
    fn write(&mut self, n: Node) {
        let current = &self.cases[self.current];
        assert!(current.jump_to.is_none(), "a statement after a jump");
        self.p.ast.add_back(current.block, n);
    }
    fn write_and_break(&mut self, n: Node) {
        self.write(n);
        let b = self.new_break(n);
        self.write(b);
        self.stop();
    }
    fn stop(&mut self) {
        self.cases[self.current].falls_through = false;
    }

    /// optimizeCaseIds.
    fn join_cases(&mut self) {
        let set = |p: &mut Program, all: &[Node], id: usize| {
            for &n in all {
                p.ast.set_number(n, id as f64);
            }
        };
        for i in 0..self.order.len() {
            let c = self.order[i];
            let Some(mut to) = self.cases[c].jump_to else { continue };
            while let Some(next) = self.cases[to].jump_to {
                to = next;
            }
            self.cases[c].jump_to = Some(to);
            let embed = self.cases[c].embed_into.take();
            if embed.is_some() && self.cases[c].references.len() == 1 {
                self.cases[to].embed_into = embed;
            }
            let all = std::mem::take(&mut self.cases[c].references);
            set(self.p, &all, self.cases[to].id);
            self.cases[to].references.extend(all);
        }
        let mut kept = vec![self.order[0]];
        for &c in &self.order[1..] {
            let before = *kept.last().expect("the first case");
            let (block, to) = (self.cases[c].block, self.cases[before].block);
            if self.cases[c].references.is_empty() {
                if self.cases[before].falls_through {
                    self.p.ast.move_children(block, to);
                    self.cases[before].falls_through = self.cases[c].falls_through;
                }
                continue;
            }
            if let Some(place) = self.cases[c].embed_into
                && self.cases[c].references.len() == 1
                && !self.cases[c].falls_through
            {
                self.p.ast.replace(place, block);
                continue;
            }
            if self.cases[before].jump_to == Some(c) {
                self.p.ast.move_children(block, to);
                self.cases[before].falls_through = self.cases[c].falls_through;
                let all = std::mem::take(&mut self.cases[c].references);
                set(self.p, &all, self.cases[before].id);
                self.cases[before].jump_to = self.cases[c].jump_to;
                self.cases[before].references.extend(all);
                continue;
            }
            kept.push(c);
        }
        self.order = kept;
    }

    /// finalizeTransformation.
    fn finish(&mut self, body: Node) {
        self.join_cases();
        let mut all = std::mem::take(&mut self.order);
        let address = |g: &mut Self| g.context_call(body, "getNextAddressJsc", Color::NUMBER, &[]);
        let only_if = |g: &mut Self, t: Token, id: usize, c: Case| {
            let (n, id) = (address(g), g.p.number(id as f64));
            let is = g.p.colored(t, Color::BOOLEAN, &[n, id]);
            let s = g.p.node(IF, &[is, g.cases[c].block]);
            g.p.missing_at(s, body);
            g.p.ast.add_back(body, s);
        };
        if matches!(all.len(), 2 | 3) {
            let c = all.remove(0);
            only_if(self, EQ, 1, c);
        }
        if all.len() == 2 {
            let c = all.remove(0);
            only_if(self, NE, self.cases[all[0]].id, c);
        }
        if let &[c] = &all[..] {
            self.p.ast.move_children(self.cases[c].block, body);
            for b in std::mem::take(&mut self.switch_breaks) {
                let s = self.p.ast.previous(b);
                let e = self.p.take_first(s);
                let back = self.p.node(RETURN, &[e]);
                self.p.ast.replace(s, back);
                self.p.ast.detach(b);
            }
            return;
        }
        let n = self.context_call(body, "getNextAddressJsc", Color::NUMBER, &[]);
        let list = self.p.ast.make(SWITCH_BODY);
        self.p.at(list, body);
        let switch = self.p.node(SWITCH, &[n, list]);
        self.p.at(switch, body);
        self.p.ast.add_back(body, switch);
        for c in all {
            let (id, block) = (self.cases[c].id, self.cases[c].block);
            let n = self.plain_number(id, block);
            self.p.ast.set(block, flag::ADDED_BLOCK, true);
            let case = self.p.node(CASE, &[n, block]);
            self.p.at(case, block);
            self.p.ast.add_back(list, case);
        }
    }

    // The statements.

    fn statement(&mut self, n: Node, out: Option<Case>, next: Option<Case>) {
        if !self.is_marked(n) {
            return self.unmarked(n);
        }
        match self.p.ast.token(n) {
            LABEL => self.label(n),
            BLOCK => loop {
                let s = self.p.take_first(n);
                if s.is_null() {
                    break;
                }
                self.statement(s, None, None);
            },
            EXPR_RESULT => {
                let e = self.p.take_first(n);
                let e = self.expose_rest(e);
                let is_yield = self.p.ast.token(e) == YIELD;
                let done = self.yields(e);
                if !is_yield {
                    let e = self.for_write(done);
                    self.p.ast.add_back(n, e);
                    self.unmark(n);
                    self.write(n);
                }
            }
            VAR => {
                self.unmark(n);
                let mut name = self.p.ast.first(n);
                while !name.is_null() {
                    let next = self.p.ast.next(name);
                    if self.is_marked(name) {
                        self.p.ast.detach(name);
                        let value = self.p.take_first(name);
                        let value = self.expression(value);
                        self.p.add_front(name, value);
                        self.unmark(name);
                        let var = self.p.copy(n);
                        self.p.ast.add_back(var, name);
                        self.unmarked(var);
                    } else {
                        // One name in each after Normalize.
                        self.unmarked(n);
                    }
                    name = next;
                }
            }
            RETURN => {
                let e = self.p.take_first(n);
                let e = self.expression(e);
                let e = self.for_write(e);
                let e = self.returned(n, e);
                self.p.ast.add_back(n, e);
                self.write(n);
                self.stop();
            }
            THROW => {
                let e = self.p.take_first(n);
                let e = self.expression(e);
                let e = self.for_write(e);
                self.p.ast.add_back(n, e);
                self.write(n);
                self.stop();
            }
            IF => self.condition(n, out),
            FOR => self.for_loop(n, out, next),
            FOR_IN => self.for_in(n, out, next),
            DO => self.do_loop(n, out, next),
            TRY => self.try_catch(n, out),
            SWITCH => self.switch(n, out),
            _ => self.p.unsupported(n, "a yield or await in this statement"),
        }
    }

    /// transpileUnmarkedNode.
    fn unmarked(&mut self, n: Node) {
        if self.p.ast.token(n) == FUNCTION {
            return self.p.add_front(self.outside, n);
        }
        let is_block = self.p.ast.token(n) == BLOCK;
        let block = if is_block { n } else { self.p.node(BLOCK, &[n]) };
        if self.p.ast.first(block).is_null() {
            return;
        }
        self.jumps(block, 0, 0);
        loop {
            let s = self.p.take_first(block);
            if s.is_null() {
                break;
            }
            self.write(s);
        }
    }

    fn label(&mut self, mut n: Node) {
        let mut names = vec![];
        while self.p.ast.token(n) == LABEL {
            let name = self.p.take_first(n);
            names.push(self.p.ast.string(name));
            n = self.p.take_first(n);
        }
        let next = is_loop(self.p.ast.token(n)).then(|| self.new_case());
        let out = self.new_case();
        self.labels.extend(names.iter().map(|&s| (s, (out, next))));
        self.statement(n, Some(out), next);
        names.iter().for_each(|s| {
            self.labels.remove(s);
        });
        if self.current != out {
            self.go_on_with(out);
        }
    }

    fn returned(&mut self, like: Node, e: Node) -> Node {
        let arguments: &[Node] = if e.is_null() { &[] } else { &[e] };
        self.context_call(like, "return", Color::NULL_OR_VOID, arguments)
    }

    /// exposeYieldAndTranspileRest.
    fn expose_rest(&mut self, n: Node) -> Node {
        let t = self.p.ast.token(n);
        if t == YIELD {
            return n;
        }
        let is_expression = may_be_expression(t);
        let last = if is_expression { self.p.node(RETURN, &[n]) } else { n };
        let block = self.p.node(BLOCK, &[last]);
        self.expose(&mut Decomposer::default(), n);
        self.mark(block);
        let last = self.p.ast.last(block);
        self.p.ast.detach(last);
        self.statement(block, None, None);
        if is_expression { self.p.take_first(last) } else { last }
    }
    /// maybeDecomposeExpression.
    fn expression(&mut self, n: Node) -> Node {
        if !self.is_marked(n) {
            return n;
        }
        let e = self.expose_rest(n);
        self.yields(e)
    }
    /// prepareNodeForWrite.
    fn for_write(&mut self, n: Node) -> Node {
        if n.is_null() {
            return n;
        }
        let around = if may_be_expression(self.p.ast.token(n)) && self.p.ast.token(n) != FUNCTION {
            self.p.statement(n)
        } else {
            self.p.node(BLOCK, &[n])
        };
        self.jumps(around, 0, 0);
        self.p.take_first(around)
    }

    /// transpileYields: there is one in n, or none.
    fn yields(&mut self, n: Node) -> Node {
        fn find(p: &Program, n: Node) -> Option<Node> {
            match p.ast.token(n) {
                FUNCTION => None,
                YIELD => Some(n),
                _ => p.ast.children(n).find_map(|c| find(p, c)),
            }
        }
        if !self.is_marked(n) {
            return n;
        }
        let after = self.new_case();
        let y = find(self.p, n).expect("a yield");
        let value = self.p.take_first(y);
        let value = self.expression(value);
        let value = self.for_write(value);
        let s = if self.p.ast.has(y, flag::YIELD_ALL) {
            let to = self.number(after, y);
            self.context_return(y, "yieldAll", Color::UNKNOWN, &[value, to])
        } else {
            let value = if value.is_null() {
                let e = self.p.undefined();
                self.p.at_tree(e, y)
            } else {
                value
            };
            let to = self.number(after, y);
            self.context_return(y, "yield", Color::UNKNOWN, &[value, to])
        };
        self.write(s);
        self.stop();
        self.go_on_with(after);
        let result = self.context_call(y, "getYieldResultJsc", Color::UNKNOWN, &[]);
        if y == n {
            return result;
        }
        self.p.ast.replace(y, result);
        let mut c = result;
        while c != n {
            c = self.p.ast.parent(c);
            self.unmark(c);
        }
        n
    }

    fn condition(&mut self, n: Node, out: Option<Case>) {
        let mut condition = self.p.take_first(n);
        condition = self.expression(condition);
        let mut then = self.p.ast.first(n);
        let mut otherwise = self.p.ast.next(then);
        if !self.is_marked(then) && !self.is_marked(otherwise) {
            self.p.add_front(n, condition);
            self.unmark(n);
            return self.unmarked(n);
        }
        self.p.ast.detach(then);
        if otherwise.is_null() {
            otherwise = self.p.ast.make(BLOCK);
            self.p.at(otherwise, n);
        } else {
            self.p.ast.detach(otherwise);
        }
        if self.is_marked(then) && !self.is_marked(otherwise) {
            condition = self.not(condition);
            std::mem::swap(&mut then, &mut otherwise);
        }
        if !self.is_marked(then) {
            let end = self.or_new(out);
            let jump = self.jump_block(end, false, then);
            self.safe.extend(self.p.ast.children(jump));
            self.p.ast.move_children(jump, then);
            let s = self.p.node(IF, &[condition, then]);
            self.p.at(s, n);
            self.unmarked(s);
            self.statement(otherwise, None, None);
            return self.go_on_with(end);
        }
        let inside = self.new_case();
        let end = self.or_new(out);
        let condition = self.for_write(condition);
        let jump = self.jump_block(inside, true, n);
        let condition = self.for_write(condition);
        let s = self.p.node(IF, &[condition, jump]);
        self.p.at(s, n);
        self.write(s);
        self.statement(otherwise, None, None);
        self.write_jump(end, otherwise);
        self.go_on_with(inside);
        self.statement(then, None, None);
        self.go_on_with(end);
    }
    fn not(&mut self, e: Node) -> Node {
        let n = self.p.colored(NOT, Color::BOOLEAN, &[e]);
        self.p.at(n, e)
    }

    fn for_loop(&mut self, n: Node, out: Option<Case>, next: Option<Case>) {
        let mut init = self.p.take_first(n);
        init = self.expression(init);
        let condition = self.p.ast.first(n);
        let step = self.p.ast.next(condition);
        let body = self.p.ast.next(step);
        if ![condition, step, body].iter().any(|&c| self.is_marked(c)) {
            self.p.add_front(n, init);
            self.unmark(n);
            return self.unmarked(n);
        }
        if self.p.ast.token(init) != EMPTY {
            if may_be_expression(self.p.ast.token(init)) {
                init = self.p.statement(init);
            }
            self.unmarked(init);
        }
        let start = self.new_case();
        let next = self.or_new(next);
        let end = self.or_new(out);
        self.go_on_with(start);
        if self.p.ast.token(condition) != EMPTY {
            self.p.ast.detach(condition);
            let e = self.expression(condition);
            let e = self.for_write(e);
            let e = self.not(e);
            let jump = self.jump_block(end, true, n);
            let s = self.p.node(IF, &[e, jump]);
            self.p.at(s, n);
            self.write(s);
        }
        self.breaks.push(end);
        self.continues.push(next);
        self.p.ast.detach(body);
        self.statement(body, None, None);
        self.breaks.pop();
        self.continues.pop();
        self.go_on_with(next);
        if self.p.ast.token(step) != EMPTY {
            self.p.ast.detach(step);
            let e = self.expression(step);
            let s = self.p.statement(e);
            self.unmarked(s);
        }
        self.write_jump(start, n);
        self.go_on_with(end);
    }

    fn for_in(&mut self, n: Node, out: Option<Case>, next: Option<Case>) {
        let e = self.p.ast.second(n);
        self.p.ast.detach(e);
        let e = self.expression(e);
        let mut target = self.p.ast.first(n);
        let body = self.p.ast.second(n);
        if !self.is_marked(target) && !self.is_marked(body) {
            self.p.ast.insert_after(e, target);
            self.unmark(n);
            return self.unmarked(n);
        }
        self.p.ast.detach(target);
        let is_marked = self.is_marked(target);
        let init;
        if self.p.ast.token(target) == VAR {
            init = target;
            target = self.p.copy(self.p.ast.first(init));
        } else {
            init = self.p.ast.make(VAR);
            self.p.at(init, target);
        }
        let child = self.context_call(target, "forIn", Color::TOP_OBJECT, &[e]);
        let name = format!("{}${}", self.scoped("forin"), self.for_ins);
        self.for_ins += 1;
        let p = &mut *self.p;
        let variable = p.new_name(&name, Color::TOP_OBJECT);
        p.at(variable, target);
        let owner = p.copy(variable);
        p.ast.add_back(variable, child);
        p.ast.add_back(init, variable);
        let f = p.get(owner, "getNext", Color::TOP_OBJECT);
        p.at(f, e);
        let nullable = p.colors.union(&[Color::NULL_OR_VOID, Color::STRING]);
        let call = p.call(f, nullable, &[]);
        p.at(call, e);
        p.set_color(target, nullable);
        let set = p.assign(target, call);
        p.at(set, e);
        let null = p.null();
        p.at(null, variable);
        let condition = p.colored(NE, Color::BOOLEAN, &[set, null]);
        p.at(condition, e);
        let empty = p.ast.make(EMPTY);
        p.at(empty, n);
        p.ast.detach(body);
        let s = p.node(FOR, &[init, condition, empty, body]);
        p.at(s, n);
        if is_marked {
            self.marked.insert(condition);
        }
        self.for_loop(s, out, next);
    }

    fn do_loop(&mut self, n: Node, out: Option<Case>, next: Option<Case>) {
        let start = self.new_case();
        let out = self.or_new(out);
        let next = self.or_new(next);
        self.go_on_with(start);
        let body = self.p.take_first(n);
        self.breaks.push(out);
        self.continues.push(next);
        self.statement(body, None, None);
        self.breaks.pop();
        self.continues.pop();
        self.go_on_with(next);
        let e = self.p.take_first(n);
        let e = self.expression(e);
        let e = self.for_write(e);
        let jump = self.jump_block(start, false, n);
        let s = self.p.node(IF, &[e, jump]);
        self.p.at(s, n);
        self.write(s);
        self.go_on_with(out);
    }

    fn switch(&mut self, n: Node, out: Option<Case>) {
        let e = self.p.take_first(n);
        let e = self.expression(e);
        self.p.add_front(n, e);
        let list = self.p.ast.second(n);
        let sections: Vec<Node> = self.p.ast.children(list).collect();
        if !sections.iter().any(|&c| self.is_marked(c)) {
            self.unmark(n);
            return self.unmarked(n);
        }
        let mut moved = vec![];
        let mut can_skip = true;
        for c in sections {
            if self.p.ast.token(c) != DEFAULT_CASE && self.is_marked(self.p.ast.first(c)) {
                self.p.unsupported(c, "a case with a yield or await");
            }
            let body = self.p.ast.last(c);
            if self.p.ast.first(body).is_null() || (can_skip && !self.is_marked(body)) {
                continue;
            }
            can_skip = self.ends_unreachable(body);
            let case = self.new_case();
            self.p.at(self.cases[case].block, body);
            let jump = self.jump_node(case, body);
            let new = self.p.node(BLOCK, &[jump]);
            self.p.ast.set(new, flag::ADDED_BLOCK, true);
            self.safe.insert(new);
            self.p.ast.replace(body, new);
            moved.push((case, body));
            self.unmark(c);
        }
        let end = self.or_new(out);
        self.unmark(n);
        self.unmark(list);
        self.unmarked(n);
        self.write_jump(end, n);
        self.breaks.push(end);
        for (case, body) in moved {
            self.go_on_with(case);
            self.statement(body, None, None);
        }
        self.breaks.pop();
        self.go_on_with(end);
    }

    // try

    fn next_catch(&self) -> Option<Case> {
        self.catches.last().filter(|c| c.finally_blocks == 0).map(|c| c.case)
    }
    fn enter(&mut self, catch: Option<Case>, finally: Option<Case>) {
        if let Some(f) = finally {
            if let Some(c) = self.catches.last_mut() {
                c.finally_blocks += 1;
            }
            self.finallies.push(f);
        }
        if let Some(case) = catch {
            self.catches.push(Catch { case, finally_blocks: 0 });
        }
    }
    fn exit(&mut self, catch: Option<Case>, finally: Option<Case>) {
        if catch.is_some() {
            self.catches.pop();
        }
        if finally.is_some() {
            if let Some(c) = self.catches.last_mut() {
                c.finally_blocks -= 1;
            }
            self.finallies.pop();
        }
    }

    fn try_catch(&mut self, n: Node, out: Option<Case>) {
        let body = self.p.take_first(n);
        let handler = self.p.take_first(n);
        let last = self.p.take_first(n);
        let has_catch = !self.p.ast.first(handler).is_null();
        let catch = has_catch.then(|| self.new_case());
        let finally = (!last.is_null()).then(|| self.new_case());
        let end = self.or_new(out);
        self.enter(catch, finally);
        let mut arguments = vec![];
        for c in [catch, finally].into_iter().flatten() {
            arguments.push(self.number(c, body));
        }
        let method = if has_catch { "setCatchFinallyBlocks" } else { "setFinallyBlock" };
        let s = self.context_statement(body, method, &arguments);
        self.write(s);
        self.statement(body, None, None);
        if let Some(f) = finally {
            self.go_on_with(f);
            self.enter_finally(catch, f, last);
            self.statement(last, None, None);
            let mut arguments = vec![self.number(end, last)];
            self.nested_finally -= 1;
            if self.nested_finally != 0 {
                arguments.push(self.plain_number(self.nested_finally, last));
            }
            let s = self.context_statement(last, "leaveFinallyBlock", &arguments);
            self.write_and_break(s);
        } else {
            self.exit(catch, None);
            let mut arguments = vec![self.number(end, body)];
            if let Some(c) = self.next_catch() {
                arguments.push(self.number(c, body));
            }
            let s = self.context_statement(body, "leaveTryBlock", &arguments);
            self.write_and_break(s);
        }
        if let Some(c) = catch {
            self.go_on_with(c);
            let clause = self.p.ast.first(handler);
            let name = self.p.take_first(clause);
            self.enter_catch(finally, name);
            let body = self.p.take_first(clause);
            self.statement(body, None, None);
            if let Some(f) = finally {
                self.exit(None, finally);
                self.write_jump(f, body);
            }
        }
        self.go_on_with(end);
    }

    fn enter_catch(&mut self, finally: Option<Case>, name: Node) {
        self.enter(None, finally);
        if self.catch_names.insert(self.p.ast.string(name)) {
            let same = self.p.copy(name);
            let var = self.p.node(VAR, &[same]);
            self.p.at(var, name);
            self.hoist(var);
        }
        let mut arguments = vec![];
        if let Some(c) = self.next_catch() {
            arguments.push(self.number(c, name));
        }
        let call = self.context_call(name, "enterCatchBlock", Color::UNKNOWN, &arguments);
        self.p.set_color(name, Color::UNKNOWN);
        let set = self.p.assign(name, call);
        self.p.at(set, name);
        let s = self.p.statement(set);
        self.write(s);
    }

    fn enter_finally(&mut self, catch: Option<Case>, finally: Case, like: Node) {
        self.exit(catch, Some(finally));
        let (c, f) = (self.next_catch(), self.finallies.last().copied());
        let mut arguments = vec![];
        if self.nested_finally != 0 {
            arguments.push(self.number_or_zero(c, like));
            arguments.push(self.number_or_zero(f, like));
            arguments.push(self.plain_number(self.nested_finally, like));
        } else if c.is_some() || f.is_some() {
            arguments.push(self.number_or_zero(c, like));
            if let Some(f) = f {
                arguments.push(self.number(f, like));
            }
        }
        let s = self.context_statement(like, "enterFinallyBlock", &arguments);
        self.write(s);
        self.nested_finally += 1;
    }

    // What has no `yield`.

    /// UnmarkedNodeTranspiler: jumps out of it, `this`, `arguments` and variables. `breaks` and
    /// `continues`: how many statements around, inside of what this started with, take them.
    fn jumps(&mut self, n: Node, mut breaks: u32, mut continues: u32) {
        if self.safe.remove(&n) {
            return;
        }
        let t = self.p.ast.token(n);
        if is_loop(t) {
            continues += 1;
        }
        if is_loop(t) || t == SWITCH {
            breaks += 1;
        }
        match t {
            BREAK | CONTINUE => return self.break_or_continue(n, breaks, continues),
            FUNCTION => return,
            SUPER => self.p.unsupported(n, "super in a generator"),
            _ => {}
        }
        let mut c = self.p.ast.first(n);
        while !c.is_null() {
            let next = self.p.ast.next(c);
            self.jumps(c, breaks, continues);
            c = next;
        }
        match t {
            THIS => {
                let new = self.p.new_name(&self.scoped("this"), self.p.color(n));
                self.p.ast.replace(n, new);
                if !std::mem::replace(&mut self.has_this, true) {
                    self.p.at(new, n);
                    self.keep(new, n);
                }
            }
            NAME if self.p.is_name(n, "arguments") => {
                let new = self.p.new_name(&self.scoped("arguments"), self.p.color(n));
                self.p.ast.replace(n, new);
                if !std::mem::replace(&mut self.has_arguments, true) {
                    self.keep(new, n);
                }
            }
            RETURN => {
                let e = self.p.take_first(n);
                let e = self.returned(n, e);
                self.p.ast.add_back(n, e);
            }
            VAR => self.variables(n),
            _ => {}
        }
    }
    /// A variable outside for the value that is another one inside.
    fn keep(&mut self, name: Node, value: Node) {
        let name = self.p.copy(name);
        self.p.ast.add_back(name, value);
        let var = self.p.node(VAR, &[name]);
        self.p.at(var, self.outside);
        self.hoist(var);
    }

    fn variables(&mut self, n: Node) {
        let p = &mut *self.p;
        let parent = p.ast.parent(n);
        if p.ast.token(parent) == FOR_IN {
            let name = p.copy(p.ast.first(n));
            p.ast.clear_doc(name);
            p.ast.replace(n, name);
            return self.hoist(n);
        }
        let mut all = Node::NULL;
        let names: Vec<Node> = p.ast.children(n).collect();
        for name in names {
            if p.ast.first(name).is_null() {
                continue;
            }
            let to = p.copy(name);
            p.ast.clear_doc(to);
            let value = p.take_first(name);
            let set = p.assign(to, value);
            p.at(set, name);
            all = if all.is_null() {
                set
            } else {
                let e = p.comma(all, set);
                p.at(e, set)
            };
        }
        if p.ast.token(parent) == FOR {
            let new = if all.is_null() { p.ast.make(EMPTY) } else { all };
            p.ast.replace(n, new);
        } else if all.is_null() {
            p.ast.detach(n);
        } else {
            let s = p.statement(all);
            p.ast.replace(n, s);
        }
        self.hoist(n);
    }

    fn break_or_continue(&mut self, n: Node, breaks: u32, continues: u32) {
        let is_break = self.p.ast.token(n) == BREAK;
        let label = self.p.ast.first(n);
        let to = if !label.is_null() {
            match self.labels.get(&self.p.ast.string(label)) {
                Some(&(out, next)) => Some(if is_break { out } else { next.expect("the label of a loop") }),
                None => None,
            }
        } else if is_break && breaks == 0 {
            Some(*self.breaks.last().expect("a statement to break"))
        } else if !is_break && continues == 0 {
            Some(*self.continues.last().expect("a loop"))
        } else {
            None
        };
        let Some(to) = to else { return };
        // replaceBreakContinueWithJump.
        let direct = self.nested_finally == 0 && self.finallies.last().is_none_or(|&f| f < to);
        let method = if direct { "jumpTo" } else { "jumpThroughFinallyBlocks" };
        let number = self.number(to, n);
        if breaks == 0 {
            let s = self.context_statement(n, method, &[number]);
            self.p.ast.insert_before(s, n);
            let b = self.new_break(n);
            self.p.ast.replace(n, b);
        } else {
            let s = self.context_return(n, method, Color::NULL_OR_VOID, &[number]);
            self.p.ast.replace(n, s);
        }
    }
}
