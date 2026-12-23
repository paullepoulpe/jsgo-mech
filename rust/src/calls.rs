//! OptimizeCalls.ReferenceMap: all uses of all global variables and all properties, by name.
use crate::disambiguate::is_property_reflection;
use crate::globals::global_names;
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::program::Program;
use crate::token::Token::*;

/// Nodes by a name, those of a name next to each other.
#[derive(Default)]
pub struct ByName {
    /// The names in the order in which the program comes to them.
    pub names: Vec<Str>,
    /// The end of the nodes of each.
    ends: Vec<u32>,
    pub nodes: Vec<Node>,
}
impl ByName {
    /// `place` has a zero for each name.
    fn new(found: &[(Str, Node)], place: &mut [u32]) -> ByName {
        let mut names = vec![];
        let mut ends = vec![];
        for &(s, _) in found {
            let i = &mut place[s.0 as usize];
            if *i == 0 {
                names.push(s);
                ends.push(0);
                *i = names.len() as u32;
            }
            ends[*i as usize - 1] += 1;
        }
        let mut at = 0;
        for e in &mut ends {
            at += std::mem::replace(e, at);
        }
        let mut nodes = vec![Node::NULL; found.len()];
        for &(s, n) in found {
            let e = &mut ends[place[s.0 as usize] as usize - 1];
            nodes[*e as usize] = n;
            *e += 1;
        }
        names.iter().for_each(|s| place[s.0 as usize] = 0);
        ByName { names, ends, nodes }
    }
    pub fn len(&self) -> usize {
        self.names.len()
    }
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
    pub fn of(&self, i: usize) -> std::ops::Range<usize> {
        let start = if i == 0 { 0 } else { self.ends[i - 1] };
        start as usize..self.ends[i] as usize
    }
}

pub struct References {
    pub variables: ByName,
    pub properties: ByName,
    /// By name, the node that declares a global variable first; the externs come first.
    pub declared: Vec<Node>,
}

const VARIABLE: u8 = 1;
const PINNED: u8 = 2;

struct Walk<'a> {
    a: &'a Ast,
    /// By name: whether it is a global variable of the program, a property that has to stay.
    known: Vec<u8>,
    variables: Vec<(Str, Node)>,
    properties: Vec<(Str, Node)>,
}
impl Walk<'_> {
    fn visit(&mut self, n: Node) {
        let a = self.a;
        let mut c = a.first(n);
        while !c.is_null() {
            self.visit(c);
            c = a.next(c);
        }
        let s = match a.token(n) {
            NAME => {
                let s = a.string(n);
                if self.known[s.0 as usize] & VARIABLE != 0 {
                    self.variables.push((s, n));
                }
                return;
            }
            GETPROP | OPTCHAIN_GETPROP => a.string(n),
            STRING_KEY | GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF | MEMBER_FIELD_DEF
                if !a.has(n, flag::QUOTED) =>
            {
                a.string(n)
            }
            CALL if is_property_reflection(a, a.first(n)) && !a.second(n).is_null() => a.string(a.second(n)),
            _ => return,
        };
        if self.known[s.0 as usize] & PINNED == 0 {
            self.properties.push((s, n));
        }
    }
}

impl References {
    pub fn new(p: &Program) -> References {
        let a = &p.ast;
        let mut declared = vec![Node::NULL; a.names.len()];
        let mut known = vec![0u8; a.names.len()];
        let mut add = |n: Node, k: u8| {
            let i = a.string(n).0 as usize;
            if declared[i].is_null() {
                declared[i] = n;
                known[i] |= k;
            }
        };
        global_names(a, p.externs, &mut |n| add(n, 0));
        global_names(a, p.js, &mut |n| add(n, VARIABLE));
        p.extern_properties.iter().chain(p.accessors.keys()).for_each(|s| known[s.0 as usize] |= PINNED);
        let mut w = Walk { a, known, variables: vec![], properties: vec![] };
        w.visit(p.js);
        let mut place = vec![0; a.names.len()];
        References {
            variables: ByName::new(&w.variables, &mut place),
            properties: ByName::new(&w.properties, &mut place),
            declared,
        }
    }
}

impl Ast {
    /// definitionFunctionNodesFor: the functions that a node defines a name as.
    pub fn functions_of(&self, n: Node, out: &mut Vec<Node>) {
        let p = self.parent(n);
        match self.token(p) {
            _ if matches!(self.token(n), GETTER_DEF | SETTER_DEF) => {}
            FUNCTION => out.push(p),
            OBJECTLIT => self.functions_in(self.last(n), out),
            ASSIGN if self.first(p) == n => self.functions_in(self.last(p), out),
            VAR | LET | CONST if self.token(n) == NAME && !self.first(n).is_null() => {
                self.functions_in(self.first(n), out);
            }
            _ => {}
        }
    }
    fn functions_in(&self, n: Node, out: &mut Vec<Node>) {
        match self.token(n) {
            FUNCTION => out.push(n),
            HOOK | OR | AND | COALESCE => {
                self.functions_in(if self.token(n) == HOOK { self.second(n) } else { self.first(n) }, out);
                self.functions_in(self.last(n), out);
            }
            CAST | COMMA => self.functions_in(self.last(n), out),
            _ => {}
        }
    }
}
