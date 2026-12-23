//! A program after the checks, with all that the optimizations need of it.
use crate::changes::Changes;
use crate::checks::Warning;
use crate::chunks::{Chunk, Chunks};
use crate::colors::{Color, Colors};
use crate::effects::Effects;
use crate::jsdoc::prop;
use crate::libraries::{Libraries, TREES};
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::token::Token::*;
use crate::typed::Typed;
use crate::types::Converted;
use crate::uses::Uses;
use crate::walk::{Visitor, Walk};
use rustc_hash::{FxHashMap, FxHashSet};

pub struct Program {
    pub ast: Ast,
    pub root: Node,
    pub externs: Node,
    pub js: Node,
    pub externs_end: u32,
    pub colors: Colors,
    /// By node.
    pub node_colors: Vec<Color>,
    pub libraries: Libraries,
    pub chunks: Chunks,
    /// Not --assume_static_inheritance_is_not_used.
    pub static_inheritance: bool,
    /// Nobody looks at the global properties of RegExp.
    pub pure_regexps: bool,
    pub define_names: FxHashSet<Str>,
    /// The values from the program, CLOSURE_DEFINES.
    pub closure_defines: FxHashMap<Str, Node>,
    pub exported: FxHashSet<Str>,
    pub extern_properties: FxHashSet<Str>,
    /// Declarations in the externs only because the program uses a name that nothing declares.
    pub unfulfilled: Vec<Node>,
    /// The values from the flags.
    pub defines: FxHashMap<Str, Node>,
    pub warnings: Vec<Warning>,
    /// UniqueIdSupplier: by the hash of a path.
    pub unique: FxHashMap<i32, u32>,
    /// getUniqueNameIdSupplier.
    pub next_name: u32,
    /// Of names in the externs and libraries, the last word first.
    pub declarations: FxHashMap<Vec<Str>, Node>,
    /// All uses of variables, from one pass for the next one if nothing changes between them.
    pub uses: Option<Uses>,
    pub changes: Changes,
    /// The memory of the control flow graphs, for the pass that needs it.
    pub cfg: crate::cfg::Cfg,
    /// The properties with getters and setters: see accessors.rs.
    pub accessors: FxHashMap<Str, u8>,
    /// Names are unique, one variable a declaration.
    pub normalized: bool,
}

impl Program {
    /// RemoveCastNodes and ConvertTypesToColors.
    pub fn new(x: Typed, root: Node, chunks: Chunks) -> Program {
        let externs_end = x.t.externs_end;
        let Converted { mut ast, colors, nodes, libraries } = x.t.into_colors(&x.checked.mismatches, TREES);
        ast.docs.simplify(&mut ast.names);
        for &(n, _) in &x.checked.before_cast {
            ast.set(n, flag::COLOR_FROM_CAST, true);
        }
        for n in (1..ast.len() as u32).map(Node) {
            if let Some(d) = ast.doc(n)
                && ast.docs.is_blank(d)
            {
                ast.clear_doc(n);
            }
            if ast.token(n) == CAST && !ast.parent(n).is_null() {
                let e = ast.first(n);
                ast.detach(e);
                ast.replace(n, e);
            }
        }
        Program {
            externs: ast.first(root),
            js: ast.last(root),
            root,
            externs_end,
            colors,
            node_colors: nodes,
            libraries: Libraries::new(libraries),
            chunks,
            static_inheritance: false,
            pure_regexps: false,
            define_names: x.define_names,
            closure_defines: x.closure_defines,
            exported: x.exported,
            extern_properties: x.extern_properties,
            unfulfilled: vec![],
            defines: FxHashMap::default(),
            warnings: vec![],
            unique: FxHashMap::default(),
            next_name: 0,
            declarations: FxHashMap::default(),
            uses: None,
            changes: Changes::default(),
            cfg: Default::default(),
            accessors: FxHashMap::default(),
            normalized: false,
            ast,
        }
    }

    /// RemoveUnnecessarySyntheticExterns: what by now has a declaration needs none in the externs.
    pub fn remove_unnecessary_externs(&mut self) {
        let mut all: FxHashMap<Str, Node> = FxHashMap::default();
        for v in std::mem::take(&mut self.unfulfilled) {
            all.insert(self.ast.string(self.ast.first(v)), v);
        }
        if all.is_empty() {
            return;
        }
        let mut found = Declared { all, found: vec![] };
        Walk::new(&mut self.ast).global_scope(self.root, &mut found);
        for v in found.found {
            self.ast.detach(v);
        }
    }

    pub fn is_in_js(&self, mut n: Node) -> bool {
        while !n.is_null() && self.ast.token(n) != SCRIPT {
            n = self.ast.parent(n);
        }
        !n.is_null() && self.ast.parent(n) == self.js
    }
    pub fn effects(&self) -> Effects<'_> {
        Effects { ast: &self.ast, regexps: self.pure_regexps, colors: &self.node_colors }
    }
    pub fn color(&self, n: Node) -> Color {
        self.node_colors.get(n.0 as usize).copied().unwrap_or(Color::NULL)
    }
    pub fn set_color(&mut self, n: Node, c: Color) {
        let i = n.0 as usize;
        if self.node_colors.len() <= i {
            self.node_colors.resize(self.ast.len().max(i + 1), Color::NULL);
        }
        self.node_colors[i] = c;
    }
    /// The chunk that a node of the program is in, by its script.
    pub fn chunk(&self, mut n: Node) -> Chunk {
        while self.ast.token(n) != SCRIPT {
            n = self.ast.parent(n);
        }
        let at = self.ast.place(n)[0];
        self.chunks.of_file(self.ast.files.partition_point(|f| f.base <= at) - 1)
    }
    pub fn first_script(&self, c: Chunk) -> Node {
        let a = &self.ast;
        a.children(self.js).find(|&s| self.chunk(s) == c).expect("a chunk with files")
    }
    pub fn is_provided_already(&self, d: Option<crate::jsdoc::Doc>) -> bool {
        d.is_some_and(|d| self.ast.docs.has(d, crate::jsdoc::bit::PROVIDE_ALREADY_PROVIDED))
    }
    pub fn has_enum(&self, d: crate::jsdoc::Doc) -> bool {
        self.ast.docs.get(d, prop::ENUM_PARAMETER_TYPE).is_some()
    }
}

struct Declared {
    all: FxHashMap<Str, Node>,
    found: Vec<Node>,
}
impl Visitor for Declared {
    fn redeclared(&mut self, w: &mut Walk, _scope: u32, n: Node) {
        self.found.extend(self.all.remove(&w.ast.string(n)));
    }
    fn visit(&mut self, _w: &mut Walk, _n: Node) {}
}
