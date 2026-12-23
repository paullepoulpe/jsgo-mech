//! JSChunkGraph.manageDependencies with SORT_ONLY: a file comes after the ones it requires, and
//! moves to a chunk that all chunks with a need for it depend on.
use crate::chunks::{Chunk, Chunks};
use crate::jsdoc::bit;
use crate::names::Str;
use crate::node::{Ast, Node};
use crate::token::Token::*;
use rustc_hash::FxHashMap;

/// CompilerInput.DepsFinder.
struct Finder<'a> {
    a: &'a Ast,
    goog: Str,
    words: [Str; 5],
    provides: Vec<Str>,
    requires: Vec<Str>,
}
impl Finder<'_> {
    fn visit(&mut self, mut n: Node) {
        let a = self.a;
        match a.token(n) {
            CALL => {
                let (f, arg) = (a.first(n), a.last(n));
                if a.token(f) == GETPROP && a.is_name_of(a.first(f), self.goog) && a.next(f) == arg && !arg.is_null() {
                    if !self.requires.contains(&self.goog) {
                        self.requires.push(self.goog);
                    }
                    let [module, provide, require, load_module, declare_id] = self.words;
                    let is_string = a.token(arg) == STRINGLIT;
                    match a.string(f) {
                        s if s == module || s == provide || s == declare_id => {
                            if is_string {
                                self.provides.push(a.string(arg));
                            }
                            return;
                        }
                        s if s == require => {
                            if is_string {
                                self.requires.push(a.string(arg));
                            }
                            return;
                        }
                        s if s == load_module => n = a.last(arg),
                        _ => return,
                    }
                }
            }
            SCRIPT => {
                if a.doc(n).is_some_and(|d| a.docs.has(d, bit::PROVIDE_GOOG)) {
                    self.provides.push(self.goog);
                }
            }
            MODULE_BODY | EXPR_RESULT | CONST | LET | VAR | BLOCK | NAME | DESTRUCTURING_LHS => {}
            _ => return,
        }
        let mut c = a.first(n);
        while !c.is_null() {
            self.visit(c);
            c = a.next(c);
        }
    }
}

pub struct Order {
    /// The numbers of the files before, in the new order.
    pub files: Vec<u32>,
    /// The chunks in the new order; without a file it is an empty one that the chunk gets.
    pub chunks: Vec<Chunk>,
}

/// The new order, if it is another one.
pub fn sort(a: &mut Ast, js: Node, chunks: &Chunks, externs: usize) -> Option<Order> {
    let goog = a.names.add(b"goog");
    let words = ["module", "provide", "require", "loadModule", "declareModuleId"].map(|s| a.names.add(s.as_bytes()));
    let mut provider: FxHashMap<Str, u32> = FxHashMap::default();
    let mut requires = vec![];
    for (i, s) in a.children(js).enumerate() {
        let mut f = Finder { a, goog, words, provides: vec![], requires: vec![] };
        f.visit(s);
        f.provides.iter().for_each(|&p| _ = provider.insert(p, i as u32));
        requires.push(f.requires);
    }
    let needs: Vec<Vec<u32>> = requires
        .iter()
        .map(|r| {
            let mut l: Vec<u32> = vec![];
            for i in r.iter().filter_map(|s| provider.get(s)) {
                if !l.contains(i) {
                    l.push(*i);
                }
            }
            l
        })
        .collect();

    let mut order = vec![];
    let mut done = vec![false; needs.len()];
    let mut stack: Vec<(u32, usize)> = vec![];
    for i in 0..needs.len() as u32 {
        if !std::mem::replace(&mut done[i as usize], true) {
            stack.push((i, 0));
        }
        while let Some((i, next)) = stack.last_mut() {
            match needs[*i as usize].get(*next) {
                Some(&d) => {
                    *next += 1;
                    if !std::mem::replace(&mut done[d as usize], true) {
                        stack.push((d, 0));
                    }
                }
                None => {
                    order.push(*i);
                    stack.pop();
                }
            }
        }
    }

    // What each chunk needs, and so the chunk of each file.
    let mut of = vec![Chunks::NONE; needs.len()];
    let mut seen = vec![u32::MAX; needs.len()];
    let mut first = 0;
    for c in 0..chunks.len() as u32 {
        let end = first + (first..needs.len()).take_while(|&i| chunks.of_file(externs + i) == Chunk(c)).count();
        let mut stack: Vec<u32> = (first as u32..end as u32).collect();
        stack.iter().for_each(|&i| seen[i as usize] = c);
        while let Some(i) = stack.pop() {
            let old = &mut of[i as usize];
            *old = if *old == Chunks::NONE { Chunk(c) } else { chunks.common(*old, Chunk(c)) };
            for &d in &needs[i as usize] {
                if std::mem::replace(&mut seen[d as usize], c) != c {
                    stack.push(d);
                }
            }
        }
        first = end;
    }
    order.sort_by_key(|&i| of[i as usize]);
    let is_same = order.iter().enumerate().all(|(at, &i)| at as u32 == i && of[at] == chunks.of_file(externs + at))
        && (0..chunks.len() as u32).all(|c| of.binary_search(&Chunk(c)).is_ok());
    if is_same {
        return None;
    }
    let (mut files, mut in_chunks) = (vec![], vec![]);
    let mut rest = order.into_iter().peekable();
    for c in (0..chunks.len() as u32).map(Chunk) {
        let before = files.len();
        while let Some(i) = rest.next_if(|&i| of[i as usize] == c) {
            files.push(i);
        }
        if files.len() == before {
            files.push(u32::MAX);
        }
        in_chunks.resize(files.len(), c);
    }
    Some(Order { files, chunks: in_chunks })
}
