//! CrossChunkCodeMotion: declarations of global variables move to the chunk that has all their uses.
//!
//! Java makes objects for the variables, their statements and sets of both. Here they are rows of
//! tables, linked by number, and the chunks that use a variable are a list instead of a set of bits.
use crate::chunks::Chunk;
use crate::globals::{defines_class, global_variables, is_define_properties};
use crate::names::{Names, Str};
use crate::node::{Ast, Node};
use crate::program::Program;
use crate::token::Token::*;
use crate::uses::{Statement, Uses};

const NONE: u32 = u32::MAX;

/// A global variable.
struct Symbol {
    /// Its last group of statements.
    groups: u32,
    /// The chunks with uses that can not move, a list.
    fixed: u32,
    /// What it uses that is declared after it, a range of `Motion::users`.
    users: [u32; 2],
    /// 0 before the walk comes here.
    number: u32,
    is_done: bool,
}

/// Statements that declare the same variable in the same chunk.
struct Group {
    chunk: Chunk,
    /// The last one.
    statements: u32,
    /// The one before of the same variable.
    before: u32,
}

/// What is declared, and the value if the statement can move only with the right one.
struct Declaration {
    name: Node,
    value: Node,
}

struct Motion<'a> {
    p: &'a mut Program,
    uses: Uses,
    statements: Vec<Statement>,
    /// What each statement declares, if it does.
    declarations: Vec<Option<Declaration>>,
    /// The statement before it in its group.
    before: Vec<u32>,
    /// All uses in all statements, in order.
    found: Vec<(Str, Node)>,
    symbols: Vec<Symbol>,
    /// By name.
    symbol_of: Vec<u32>,
    groups: Vec<Group>,
    /// Lists of chunks: the chunk and the next one.
    fixed: Vec<(Chunk, u32)>,
    users: Vec<u32>,
    /// Variables that use each other are together, those that use others come before them.
    order: Vec<Vec<u32>>,
    contents: Vec<u32>,
    roots: Vec<u32>,
    count: u32,
    scripts: Vec<Node>,
}

pub fn move_code(p: &mut Program) {
    if p.chunks.len() < 2 {
        return;
    }
    let mut names = vec![];
    global_variables(&p.ast, p.js, &mut names);
    let mut wanted = vec![false; p.ast.names.len()];
    names.into_iter().for_each(|s| wanted[s.0 as usize] = true);
    let (uses, statements, found) = Uses::of_statements(&p.ast, p.js, &wanted);
    let a = &p.ast;
    let declarations: Vec<_> = statements.iter().map(|s| declaration(a, s.node)).collect();
    let mut scripts = vec![Node::NULL; p.chunks.len()];
    for s in a.children(p.js) {
        let first = &mut scripts[p.chunk(s).0 as usize];
        if first.is_null() {
            *first = s;
        }
    }
    let mut m = Motion {
        before: vec![NONE; statements.len()],
        symbol_of: vec![NONE; a.names.len()],
        p,
        uses,
        statements,
        declarations,
        found,
        symbols: vec![],
        groups: vec![],
        fixed: vec![],
        users: vec![],
        order: vec![],
        contents: vec![],
        roots: vec![],
        count: 0,
        scripts,
    };
    m.collect();
    // The last one that was found is the first.
    for s in (0..m.symbols.len() as u32).rev() {
        if m.symbols[s as usize].number == 0 {
            m.sort(s);
        }
    }
    // From here on it says whether the statements moved.
    m.symbols.iter_mut().for_each(|s| s.is_done = false);
    let mut row = vec![];
    for all in std::mem::take(&mut m.order) {
        m.move_together(&all, &mut row);
    }
}

/// initializeDraftStatement.
fn declaration(a: &Ast, n: Node) -> Option<Declaration> {
    let first = a.first(n);
    let found = |name, value| Some(Declaration { name, value });
    match a.token(n) {
        VAR | LET | CONST => found(first, a.first(first)),
        CLASS | FUNCTION => found(first, n),
        EXPR_RESULT => match a.token(first) {
            ASSIGN => {
                let mut to = a.first(first);
                let property = a.last(to);
                if a.token(to) == GETELEM && is_symbol_property(a, property) {
                    to = a.first(to);
                }
                while a.token(to) == GETPROP {
                    to = a.first(to);
                }
                if a.token(to) == NAME { found(to, a.second(first)) } else { None }
            }
            CALL if defines_class(a, first) => {
                let mut class = a.second(first);
                let is_mixin = a.names.get(a.string(a.first(first))).ends_with(b"mixin");
                if is_mixin && a.token(class) == GETPROP && a.string(class) == Names::PROTOTYPE {
                    class = a.first(class);
                }
                if a.token(class) != NAME {
                    return None;
                }
                let name = a.string(class);
                let named = a.children(first).skip(1).find(|&c| a.token(c) == NAME && a.string(c) == name);
                named.and_then(|c| found(c, Node::NULL))
            }
            CALL if is_define_properties(a, first) => {
                let of = a.second(first);
                let name = if a.token(of) == NAME { of } else { a.first(of) };
                if name.is_null() { None } else { found(name, a.next(of)) }
            }
            _ => None,
        },
        _ => None,
    }
}
/// `Symbol.iterator`.
fn is_symbol_property(a: &Ast, n: Node) -> bool {
    a.token(n) == GETPROP && is_symbol(a, a.first(n))
}
fn is_symbol(a: &Ast, n: Node) -> bool {
    a.token(n) == NAME && a.names.get(a.string(n)) == b"Symbol"
}

impl Motion<'_> {
    fn symbol(&mut self, name: Str) -> u32 {
        let at = &mut self.symbol_of[name.0 as usize];
        if *at == NONE {
            *at = self.symbols.len() as u32;
            self.symbols.push(Symbol { groups: NONE, fixed: NONE, users: [0; 2], number: 0, is_done: false });
        }
        *at
    }
    fn fix(&mut self, symbol: u32, chunk: Chunk) {
        let s = &mut self.symbols[symbol as usize];
        assert!(!s.is_done, "a variable moved before one that uses it");
        if s.fixed != NONE && self.fixed[s.fixed as usize].0 == chunk {
            return;
        }
        self.fixed.push((chunk, s.fixed));
        s.fixed = self.fixed.len() as u32 - 1;
    }

    /// GlobalSymbolCollector.
    fn collect(&mut self) {
        let mut pairs: Vec<(u32, u32)> = vec![];
        let (mut script, mut chunk) = (Node::NULL, Chunk(0));
        for i in 0..self.statements.len() {
            let Statement { node, start, end } = self.statements[i];
            let around = self.p.ast.parent(node);
            if around != script {
                script = around;
                chunk = self.p.chunk(script);
            }
            let uses = start as usize..end as usize;
            let name = self.declarations[i].as_ref().map_or(Node::NULL, |d| d.name);
            if name.is_null() || !self.found[uses.clone()].iter().any(|x| x.1 == name) {
                self.declarations[i] = None;
                for u in uses {
                    let s = self.symbol(self.found[u].0);
                    self.fix(s, chunk);
                }
                continue;
            }
            let declared = self.symbol(self.p.ast.string(name));
            let last = self.symbols[declared as usize].groups;
            if last == NONE || self.groups[last as usize].chunk != chunk {
                self.symbols[declared as usize].groups = self.groups.len() as u32;
                self.groups.push(Group { chunk, statements: NONE, before: last });
            }
            let g = &mut self.groups[self.symbols[declared as usize].groups as usize];
            self.before[i] = std::mem::replace(&mut g.statements, i as u32);
            for u in uses {
                let s = self.symbol(self.found[u].0);
                if s != declared {
                    pairs.push((s, declared));
                }
            }
        }
        // By what is used, in order.
        let mut at = 0;
        for &(s, _) in &pairs {
            self.symbols[s as usize].users[1] += 1;
        }
        for s in &mut self.symbols {
            let n = s.users[1];
            s.users = [at; 2];
            at += n;
        }
        self.users = vec![0; pairs.len()];
        for (s, user) in pairs {
            let end = &mut self.symbols[s as usize].users[1];
            self.users[*end as usize] = user;
            *end += 1;
        }
    }

    /// OrderAndCombineGlobalSymbols: strongly connected components.
    fn sort(&mut self, s: u32) {
        self.count += 1;
        let number = self.count;
        self.symbols[s as usize].number = number;
        self.roots.push(s);
        self.contents.push(s);
        let [start, end] = self.symbols[s as usize].users;
        for i in start..end {
            let user = self.users[i as usize];
            let Symbol { number, is_done, .. } = self.symbols[user as usize];
            if number == 0 {
                self.sort(user);
            } else if !is_done {
                while self.symbols[*self.roots.last().expect("a root") as usize].number > number {
                    self.roots.pop();
                }
            }
        }
        if self.roots.last() == Some(&s) {
            self.roots.pop();
            let mut all = vec![];
            loop {
                let c = self.contents.pop().expect("the root is there");
                all.push(c);
                self.symbols[c as usize].is_done = true;
                if c == s {
                    break;
                }
            }
            self.order.push(all);
        }
    }

    /// GlobalSymbolCycle.moveDeclarationStatements.
    fn move_together(&mut self, all: &[u32], row: &mut Vec<u64>) {
        // The last chunk comes first, and in it the last variable.
        let mut groups: Vec<u32> = vec![];
        for &s in all.iter().rev() {
            let mut g = self.symbols[s as usize].groups;
            while g != NONE {
                groups.push(g);
                g = self.groups[g as usize].before;
            }
        }
        if all.len() > 1 {
            groups.sort_by_key(|&g| std::cmp::Reverse(self.groups[g as usize].chunk));
        }
        row.clear();
        row.resize(self.p.chunks.len().div_ceil(64), 0);
        let mut start = 0;
        while start < groups.len() {
            let from = self.groups[groups[start] as usize].chunk;
            let is_there = |&&g: &&u32| self.groups[g as usize].chunk == from;
            let len = groups[start..].iter().take_while(is_there).count();
            let groups = &groups[start..start + len];
            start += len;
            for &s in all {
                let mut i = std::mem::replace(&mut self.symbols[s as usize].fixed, NONE);
                while i != NONE {
                    let (c, next) = self.fixed[i as usize];
                    row[c.0 as usize / 64] |= 1 << (c.0 % 64);
                    i = next;
                }
            }
            let mut statements = vec![];
            for &g in groups {
                let mut s = self.groups[g as usize].statements;
                while s != NONE {
                    statements.push(s);
                    s = self.before[s as usize];
                }
            }
            let to = if row.iter().all(|&w| w == 0) || !statements.iter().all(|&s| self.can_move(s)) {
                from
            } else {
                self.p.chunks.smallest_tree(from, row)
            };
            if to != from {
                if groups.len() > 1 {
                    statements.sort_by_key(|&s| std::cmp::Reverse(s));
                }
                let script = self.scripts[to.0 as usize];
                for &s in &statements {
                    let n = self.statements[s as usize].node;
                    self.p.delete(n);
                    self.p.add_front(script, n);
                    self.p.changed(n);
                }
            }
            // makeReferencesImmovable.
            for &g in groups {
                self.groups[g as usize].chunk = to;
            }
            for &s in &statements {
                let Statement { start, end, .. } = self.statements[s as usize];
                for u in start..end {
                    let s = self.symbol_of[self.found[u as usize].0.0 as usize];
                    self.fix(s, to);
                }
            }
        }
        all.iter().for_each(|&s| self.symbols[s as usize].is_done = true);
    }

    fn can_move(&self, statement: u32) -> bool {
        let d = self.declarations[statement as usize].as_ref().expect("a declaration");
        d.value.is_null() || self.can_move_value(d.value)
    }
    /// canMoveValue.
    fn can_move_value(&self, n: Node) -> bool {
        let a = &self.p.ast;
        if a.is_literal_value(n, true) || a.token(n) == FUNCTION {
            return true;
        }
        if a.best_doc(n).is_some_and(|d| a.docs.has(d, crate::jsdoc::bit::PURE_OR_BREAK_MY_CODE)) {
            return true;
        }
        match a.token(n) {
            CLASS | TEMPLATELIT => self.p.unsupported(n, "classes and templates after ES5"),
            CALL => a.token(a.first(n)) == NAME && a.names.get(a.string(a.first(n))) == b"JSCompiler_stubMethod",
            ARRAYLIT => a.children(n).all(|c| self.can_move_value(c)),
            OBJECTLIT => a.children(n).all(|c| a.token(c) != STRING_KEY || self.can_move_value(a.first(c))),
            NAME => {
                let all = self.uses.of(a.string(n));
                self.uses.is_well_defined(a, all) && self.uses.is_assigned_once(a, all)
            }
            GETPROP => is_symbol(a, a.first(n)),
            _ => false,
        }
    }
}
