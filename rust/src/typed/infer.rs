//! TypeInference: the types of all expressions, by data flow over the control flow graph of each
//! function (DataFlowAnalysis, TypeInferencePass).
//!
//! Java keeps an object with the state before and after for each node of the graph and one for
//! each edge. Here a state is two numbers (`flow.rs`), and those of a function are two columns that
//! the next function uses again.
use super::flow::Flow;
use super::calls::BigInt;
use super::reverse::Outcome;
use super::*;
use crate::cfg::{Branch, Cfg, NONE, RETURN_ROW};
use crate::jsdoc::Doc;
use crate::names::Names as Strings;
use crate::types::function_type::{ASSERTS_MATCHES_RETURN, ASSERTS_TRUTHY};

/// containsDeclarationExcludingTypelessConst: bits and properties.
pub(super) const DECLARES: u64 = bit::CONSTRUCTOR
    | bit::DEFINE
    | bit::OVERRIDE
    | bit::EXPORT
    | bit::DEPRECATED
    | bit::INTERFACE
    | bit::IMPLICITCAST
    | bit::NOSIDEEFFECTS
    | bit::RECORD;
pub(super) const DECLARES_BY: u64 = 1 << prop::TYPE
    | 1 << prop::RETURN_TYPE
    | 1 << prop::ENUM_PARAMETER_TYPE
    | 1 << prop::TYPEDEF_TYPE
    | 1 << prop::THIS_TYPE
    | 1 << prop::PARAMETERS
    | 1 << prop::IMPLEMENTED_INTERFACES
    | 1 << prop::BASE_TYPE
    | 1 << prop::VISIBILITY;

macro_rules! names {
    ($($field:ident $text:literal)*) => {
        /// The strings that have a meaning for the inference.
        pub(super) struct InferNames { $(pub $field: Str,)* returning: [Str; 8] }
        impl InferNames {
            pub fn new(a: &mut Ast) -> InferNames {
                InferNames {
                    $($field: a.names.add($text.as_bytes()),)*
                    returning: [
                        "assertArray", "assertBoolean", "assertElement", "assertFunction",
                        "assertInstanceof", "assertNumber", "assertObject", "assertString",
                    ]
                    .map(|s| a.names.add(s.as_bytes())),
                }
            }
        }
    };
}
names! {
    constructor "constructor" is_object "isObject" is_array "isArray" array "Array" function "Function" call "call"
    bind "bind" goog_bind "goog$bind" partial "partial" goog_partial "goog$partial"
    asserts "asserts" assert "assert" require_dynamic "requireDynamic"
}

/// What the function at hand needs, kept for the next one.
#[derive(Default)]
pub(super) struct Run {
    cfg: Cfg,
    /// After each block, by row.
    out: Vec<Flow>,
    /// On each edge.
    edge: Vec<Flow>,
    /// The scope of each block and the namespace if it is that of a module; null: not known yet.
    at: Vec<(Scope, Str)>,
    /// The blocks to look at, by priority.
    queue: Vec<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum How {
    /// `var x = 3;`
    Declare,
    /// `x = 4;`
    Assign,
    /// The pattern is a parameter.
    Param,
}

/// BooleanOutcomePair. The sets have 1 for true and 2 for false.
#[derive(Clone, Copy)]
struct Pair {
    outcomes: u8,
    values: u8,
    left: Flow,
    right: Flow,
    joined: Option<Flow>,
}

/// What createFlowBrancher keeps between the edges of a block.
#[derive(Default)]
struct Condition {
    node: Node,
    flow: Option<Flow>,
    pair: Option<Pair>,
}

const TRUE_OR_FALSE: u8 = 3;

fn set_of(b: bool) -> u8 {
    if b { 1 } else { 2 }
}

impl Typed {
    /// The second walk of TypeInferencePass.
    pub fn infer(&mut self) {
        let root = self.t.scope_root(self.global);
        self.flows.bottom_scope = self.t.new_scope(root, Scope::NULL);
        self.qualified = vec![0; self.t.ast.len()];
        for s in std::mem::take(&mut self.to_infer) {
            self.infer_scope(s);
        }
        let unknown = self.t.native(Native::Unknown);
        self.t.set_missing_types(unknown);
    }

    // --- DataFlowAnalysis

    fn infer_scope(&mut self, s: Scope) {
        let root = self.t.scope_root(s);
        self.t.set_scope_root(self.flows.bottom_scope, root);
        let mut r = std::mem::take(&mut self.run);
        r.cfg.compute(&self.t.ast, root);
        self.flows.start(s);
        let bottom = self.flows.bottom();
        r.out.clear();
        r.out.resize(r.cfg.blocks.len(), bottom);
        r.edge.clear();
        r.edge.resize(r.cfg.edges.len(), bottom);
        r.at.clear();
        r.at.resize(r.cfg.blocks.len(), (Scope::NULL, Str(0)));
        let n = r.cfg.order.len();
        r.queue.clear();
        r.queue.resize(n.div_ceil(64), !0);
        if !n.is_multiple_of(64) {
            r.queue[n / 64] = (1 << (n % 64)) - 1;
        }
        let mut steps = 0;
        let mut word = 0;
        while word < r.queue.len() {
            let bits = r.queue[word];
            if bits == 0 {
                word += 1;
                continue;
            }
            r.queue[word] = bits & (bits - 1);
            let row = r.cfg.order[word * 64 + bits.trailing_zeros() as usize];
            steps += 1;
            assert!(steps < 20_000 * n, "the data flow does not come to an end");
            if !self.step(&mut r, row) {
                continue;
            }
            for e in r.cfg.out_edges(row) {
                let to = r.cfg.edges[e as usize].to;
                if to != RETURN_ROW {
                    let i = r.cfg.blocks[to as usize].priority as usize - 1;
                    r.queue[i / 64] |= 1 << (i % 64);
                    word = word.min(i / 64);
                }
            }
        }
        self.run = r;
    }
    /// joinInputs and flow: whether something is new after the block.
    fn step(&mut self, r: &mut Run, row: u32) -> bool {
        let b = r.cfg.blocks[row as usize];
        let input = if row == r.cfg.entry {
            let f = self.flows.entry();
            let f = self.declare_unbound(f);
            self.parameters(f)
        } else if b.first_in == NONE {
            self.flows.bottom()
        } else {
            let mut f = r.edge[b.first_in as usize];
            let mut e = r.cfg.edges[b.first_in as usize].next_in;
            while e != NONE {
                f = self.flows.join(&mut self.t, f, r.edge[e as usize]);
                e = r.cfg.edges[e as usize].next_in;
            }
            f
        };
        let out = if input == self.flows.bottom() { input } else { self.through(r, row, b.node, input) };
        let old = std::mem::replace(&mut r.out[row as usize], out);
        let mut changed = !self.flows.same(&mut self.t, old, out);
        let mut c = Condition::default();
        for e in r.cfg.out_edges(row) {
            let to = self.branch(b.node, out, r.cfg.edges[e as usize].branch, &mut c);
            let old = std::mem::replace(&mut r.edge[e as usize], to);
            changed = changed || !self.flows.same(&mut self.t, old, to);
        }
        changed
    }
    /// flowThrough.
    fn through(&mut self, r: &mut Run, row: u32, n: Node, input: Flow) -> Flow {
        let (mut s, mut module) = r.at[row as usize];
        if s.is_null() {
            let mut root = n;
            s = loop {
                let a = &self.t.ast;
                if a.parent(root).is_null() {
                    break self.global;
                }
                let has_scope = matches!(a.token(root), FUNCTION | MODULE_BODY | MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF)
                    || a.creates_block_scope(root);
                if has_scope {
                    module = self.words.module_of(a, root).unwrap_or(Str(0));
                    break self.scopes[&root];
                }
                root = a.parent(root);
            };
            r.at[row as usize] = (s, module);
        }
        let f = self.flows.with_scope(&self.t, input, s);
        let f = self.declare_unbound(f);
        let f = self.expr(n, f);
        if module != Str(0) {
            self.update_module(module, s);
        }
        f
    }
    /// inferDeclarativelyUnboundVarsWithoutTypes.
    fn declare_unbound(&mut self, mut f: Flow) -> Flow {
        if !self.flows.is_new(f.scope) {
            return f;
        }
        let mut l = std::mem::take(&mut self.unbound);
        l.clear();
        l.extend(self.t.vars_of(f.scope).filter(|&v| {
            let v = self.t.var(v);
            v.ty.is_null() && !v.node.is_null() && self.t.ast.token(self.t.ast.parent(v.node)) == VAR
        }));
        for &v in &l {
            let (node, name) = (self.t.var(v).node, self.t.var(v).name);
            if !self.t.is_extern(node) && !self.is_unflowable(v) {
                let void = self.t.native(Native::Void);
                f = self.flows.infer(&mut self.t, f, v, name, void);
            }
        }
        self.unbound = l;
        f
    }
    /// inferParameters.
    fn parameters(&mut self, mut f: Flow) -> Flow {
        let function = self.t.scope_root(self.flows.container);
        let a = &self.t.ast;
        if a.token(function) != FUNCTION || self.words.is_bundle(a, a.parent(function)) {
            return f;
        }
        let mut arg = if a.is_invocation_target(function) { a.next(function) } else { Node::NULL };
        let mut p = a.first(a.second(function));
        let l = self.t.params(self.t.function(self.t.node_type(function)));
        let mut i = 0;
        while !p.is_null() {
            if !arg.is_null() && self.t.ast.token(arg) == ITER_SPREAD {
                arg = Node::NULL;
            }
            let mut ty = self.type_of(p);
            let given = if !arg.is_null() {
                self.t.node_type(arg)
            } else if i < l.len() {
                self.t.param(l, i).ty
            } else {
                Type::NULL
            };
            if !given.is_null() {
                ty = given;
            }
            let (mut n, mut default) = (p, Node::NULL);
            match self.t.ast.token(p) {
                DEFAULT_VALUE => {
                    default = self.t.ast.second(p);
                    f = self.expr(default, f);
                    n = self.t.ast.first(p);
                    ty = self.with_default(ty, default);
                }
                ITER_REST => {
                    n = self.t.ast.first(p);
                    ty = self.t.templatized_with(self.t.native(Native::Array), &[ty]);
                }
                _ => {}
            }
            if self.t.ast.is_destructuring(n) {
                f = self.pattern(n, f, ty, How::Param);
            } else {
                let v = self.t.find(self.flows.container, self.t.ast.string(n));
                self.t.set_node_type(n, ty);
                if self.t.var(v).inferred {
                    self.t.var_mut(v).ty = ty;
                } else if !default.is_null() {
                    f = self.redeclare(f, n, ty);
                }
            }
            i += 1;
            if !arg.is_null() {
                arg = self.t.ast.next(arg);
            }
            p = self.t.ast.next(p);
        }
        f
    }
    fn with_default(&mut self, ty: Type, default: Node) -> Type {
        let ty = self.t.restrict_not_undefined(ty);
        self.t.join(ty, self.type_of(default))
    }
    /// updateModuleScope.
    fn update_module(&mut self, name: Str, s: Scope) {
        let v = self.t.find(s, self.words.exports);
        let v = *self.t.var(v);
        let ty = if v.ty.is_null() { self.t.native(Native::Unknown) } else { v.ty };
        let root = self.t.scope_root(s);
        let a = &self.t.ast;
        let at = if a.token(root) == MODULE_BODY { root } else { a.first(a.second(a.parent(root))) };
        self.t.set_node_type(at, ty);
        if v.ty.is_null() || self.modules.get(&name).is_none_or(|m| m.kind != Kind::Legacy) {
            return;
        }
        let g = self.t.find(self.global, name);
        if g != 0 && self.t.var(g).inferred {
            self.t.var_mut(g).ty = ty;
        }
        if let Some(p) = self.t.ast.names.parts(name) {
            let of = self.t.look_up(self.global, p.owner);
            let of = if of.is_null() { of } else { self.t.to_object(of) };
            if !of.is_null() && !self.t.is_property_declared(of, p.last.into()) {
                self.t.define_inferred(of, p.last, ty, v.node);
            }
        }
    }
    /// branchFlow.
    fn branch(&mut self, n: Node, out: Flow, branch: Branch, c: &mut Condition) -> Flow {
        let token = self.t.ast.token(n);
        let truthy = match branch {
            Branch::True if matches!(token, FOR_IN | FOR_OF | FOR_AWAIT_OF) => return self.enhanced_for(n, out),
            Branch::True => true,
            Branch::False => false,
            _ => return out,
        };
        if c.node.is_null() {
            if token == CASE {
                c.node = n;
                c.flow = Some(self.expr(self.t.ast.first(n), out));
            } else {
                c.node = self.t.ast.condition(n);
                if c.node.is_null() {
                    return out;
                }
            }
        }
        let token = self.t.ast.token(c.node);
        let f = if matches!(token, AND | OR) {
            let mut p = c.pair.take().unwrap_or_else(|| self.short_circuit(c.node, out));
            let f = self.outcome_flow(&mut p, token, truthy);
            c.pair = Some(p);
            f
        } else {
            match c.flow {
                Some(f) => f,
                None => *c.flow.insert(self.expr(c.node, out)),
            }
        };
        self.given(c.node, f, Outcome::of(truthy))
    }

    // --- nodes

    /// getQualifiedName, looked up once for each GETPROP.
    pub(super) fn name_of(&mut self, n: Node) -> Str {
        if self.t.ast.token(n) != GETPROP {
            return self.t.ast.qualified_name(n);
        }
        let known = self.qualified[n.0 as usize];
        if known != 0 {
            return Str(known - 1);
        }
        let owner = self.name_of(self.t.ast.first(n));
        let last = self.t.ast.string(n);
        let name = if owner == Str(0) { owner } else { self.t.ast.names.join(owner, last) };
        self.qualified[n.0 as usize] = name.0 + 1;
        name
    }
    /// getJSType: unknown if the node has none.
    pub(super) fn type_of(&self, n: Node) -> Type {
        let t = self.t.node_type(n);
        if t.is_null() { self.t.native(Native::Unknown) } else { t }
    }
    fn set(&mut self, n: Node, ty: Native) {
        self.t.set_node_type(n, self.t.native(ty));
    }
    fn is_unflowable(&self, v: u32) -> bool {
        if v == 0 {
            return false;
        }
        let v = self.t.var(v);
        v.escaped && !self.t.scope_parent(v.scope).is_null() && self.t.container_scope(v.scope) == self.flows.container
    }
    fn children(&mut self, n: Node, mut f: Flow) -> Flow {
        let mut c = self.t.ast.first(n);
        while !c.is_null() {
            f = self.expr(c, f);
            c = self.t.ast.next(c);
        }
        f
    }

    /// traverse.
    fn expr(&mut self, n: Node, f: Flow) -> Flow {
        let token = self.t.ast.token(n);
        match token {
            ASSIGN => self.assign(n, f),
            NAME => self.name(n, f),
            OPTCHAIN_GETPROP | OPTCHAIN_CALL | OPTCHAIN_GETELEM => self.opt_chain(n, f),
            GETPROP => {
                let f = self.children(n, f);
                self.get_prop(n, f)
            }
            GETELEM => {
                let f = self.children(n, f);
                self.get_elem(n, f)
            }
            CLASS => self.class(n, f),
            ASSIGN_AND | ASSIGN_OR => {
                let left = self.t.ast.first(n);
                let is_and = token == ASSIGN_AND;
                let of_left = self.within(left, f);
                let mut p = self.short_circuit_with(n, is_and, left, of_left);
                let f = self.joined(&mut p);
                if of_left.outcomes == set_of(!is_and) {
                    return f;
                }
                self.assign_to(f, left, self.t.node_type(n), true, How::Assign)
            }
            AND | OR => {
                let mut p = self.short_circuit(n, f);
                self.joined(&mut p)
            }
            ASSIGN_COALESCE | COALESCE => self.coalesce(n, f, token == ASSIGN_COALESCE),
            HOOK => self.hook(n, f),
            OBJECTLIT => self.object_literal_values(n, f),
            CALL => {
                let f = self.children(n, f);
                let f = self.call(n, f);
                self.after_assertion(n, f)
            }
            TAGGED_TEMPLATELIT => {
                let f = self.children(n, f);
                let f = self.call(n, f);
                if self.t.node_type(n).is_null() {
                    self.set(n, Native::Unknown);
                }
                f
            }
            NEW => {
                let f = self.children(n, f);
                self.instantiate(n, self.t.node_type(self.t.ast.first(n)), f);
                f
            }
            NEW_TARGET => {
                self.new_target(n);
                f
            }
            ASSIGN_ADD | ADD => self.add(n, f, token == ASSIGN_ADD),
            POS => {
                let f = self.children(n, f);
                let big = self.bigint(self.type_of(self.t.ast.first(n))) != BigInt::None;
                self.set(n, if big { Native::No } else { Native::Number });
                f
            }
            NEG | BITNOT | DEC | INC => {
                let f = self.children(n, f);
                let ty = match self.bigint(self.type_of(self.t.ast.first(n))) {
                    BigInt::All => Native::BigInt,
                    BigInt::None => Native::Number,
                    _ => Native::BigIntNumber,
                };
                self.set(n, ty);
                f
            }
            ARRAYLIT => {
                let f = self.children(n, f);
                if self.array_of_unknown.is_null() {
                    let unknown = self.t.native(Native::Unknown);
                    self.array_of_unknown = self.t.templatized_with(self.t.native(Native::Array), &[unknown]);
                }
                self.t.set_node_type(n, self.array_of_unknown);
                f
            }
            THIS => {
                let ty = self.t.scope_this(f.scope);
                self.t.set_node_type(n, ty);
                f
            }
            ASSIGN_LSH | ASSIGN_RSH | ASSIGN_DIV | ASSIGN_MOD | ASSIGN_BITAND | ASSIGN_BITXOR | ASSIGN_BITOR
            | ASSIGN_MUL | ASSIGN_SUB | ASSIGN_EXPONENT => {
                let f = self.children(n, f);
                self.arithmetic(n);
                self.assign_to(f, self.t.ast.first(n), self.t.node_type(n), false, How::Assign)
            }
            BITAND | BITXOR | BITOR | LSH | RSH | SUB | MUL | DIV | MOD | EXPONENT => {
                let f = self.children(n, f);
                self.arithmetic(n);
                f
            }
            URSH | ASSIGN_URSH => {
                let f = self.children(n, f);
                let (x, y) = (self.t.ast.first(n), self.t.ast.last(n));
                let big = self.bigint(self.type_of(x)) != BigInt::None || self.bigint(self.type_of(y)) != BigInt::None;
                self.set(n, if big { Native::No } else { Native::Number });
                if token == URSH {
                    return f;
                }
                self.assign_to(f, x, self.t.node_type(n), false, How::Assign)
            }
            COMMA => {
                let f = self.children(n, f);
                self.t.set_node_type(n, self.type_of(self.t.ast.last(n)));
                f
            }
            TEMPLATELIT | TYPEOF => {
                let f = self.children(n, f);
                self.set(n, Native::String);
                f
            }
            DELPROP | LT | LE | GT | GE | NOT | EQ | NE | SHEQ | SHNE | INSTANCEOF | IN => {
                let f = self.children(n, f);
                self.set(n, Native::Boolean);
                f
            }
            TEMPLATELIT_SUB | THROW | ITER_SPREAD | OBJECT_SPREAD => self.children(n, f),
            EXPR_RESULT => {
                let f = self.children(n, f);
                let get = self.t.ast.first(n);
                if self.t.ast.token(get) == GETPROP {
                    let of = self.type_of(self.t.ast.first(get));
                    let of = self.t.restrict_not_null_or_undefined(of);
                    let of = self.t.to_object(of);
                    if !of.is_null() {
                        self.declare_property_of_var(get, of, f);
                    }
                }
                f
            }
            SWITCH => self.expr(self.t.ast.first(n), f),
            RETURN => {
                let f = self.children(n, f);
                let value = self.t.ast.first(n);
                if !value.is_null() {
                    let of = self.t.node_type(self.t.scope_root(self.flows.container));
                    let of = if of.is_null() { of } else { self.t.function(of) };
                    let ty = self.t.node_type(value);
                    if !of.is_null() && !ty.is_null() {
                        self.t.match_constraint(ty, self.t.return_type(of));
                    }
                }
                f
            }
            YIELD => {
                let f = self.children(n, f);
                let ty = if self.t.ast.has(n, flag::YIELD_ALL) {
                    self.returned_by(self.type_of(self.t.ast.first(n)))
                } else {
                    self.t.native(Native::Unknown)
                };
                self.t.set_node_type(n, ty);
                f
            }
            VAR | LET | CONST => {
                let mut f = f;
                let mut c = self.t.ast.first(n);
                while !c.is_null() {
                    f = if self.t.ast.token(c) == NAME {
                        self.name(c, f)
                    } else {
                        let (pattern, value) = (self.t.ast.first(c), self.t.ast.second(c));
                        let g = self.expr(value, f);
                        self.pattern(pattern, g, self.type_of(value), How::Declare)
                    };
                    c = self.t.ast.next(c);
                }
                f
            }
            CATCH => {
                let target = self.t.ast.first(n);
                let unknown = self.t.native(Native::Unknown);
                if self.t.ast.token(target) == NAME {
                    let ty = self.type_of(target);
                    self.t.set_node_type(target, ty);
                    self.redeclare(f, target, ty)
                } else if self.t.ast.is_destructuring(target) {
                    self.pattern(target, f, unknown, How::Declare)
                } else {
                    f
                }
            }
            CAST => {
                let f = self.children(n, f);
                let d = self.t.ast.doc(n).filter(|&d| self.t.ast.docs.get(d, prop::TYPE).is_some());
                let ty = match d {
                    Some(d) => {
                        let ty = self.t.from_doc(self.t.ast.docs.ty(d, prop::TYPE), f.scope);
                        self.t.resolve(ty)
                    }
                    None => self.t.native(Native::Unknown),
                };
                self.t.set_node_type(n, ty);
                f
            }
            SUPER => {
                self.super_(n, f);
                f
            }
            AWAIT => {
                let f = self.children(n, f);
                let ty = self.awaited(self.type_of(self.t.ast.first(n)));
                self.t.set_node_type(n, ty);
                f
            }
            VOID => {
                self.set(n, Native::Void);
                self.children(n, f)
            }
            DYNAMIC_IMPORT => {
                let unknown = self.t.native(Native::Unknown);
                let ty = self.t.templatized_with(self.t.native(Native::Promise), &[unknown]);
                self.t.set_node_type(n, ty);
                self.children(n, f)
            }
            IMPORT_META => {
                self.set(n, Native::Unknown);
                f
            }
            _ => f,
        }
    }

    /// initializeEnhancedForScope.
    fn enhanced_for(&mut self, n: Node, f: Flow) -> Flow {
        let a = &self.t.ast;
        let (mut item, of) = (a.first(n), a.second(n));
        let token = a.token(n);
        let how = if a.is_name_declaration(item) {
            item = a.first(item);
            How::Declare
        } else {
            How::Assign
        };
        if a.token(item) == DESTRUCTURING_LHS {
            item = a.first(item);
        }
        let f = self.expr(of, f);
        let of = self.type_of(of);
        let ty = if token == FOR_IN {
            let string = self.t.native(Native::String);
            let o = self.t.autobox(of);
            let key = self.t.keys().object_index;
            let index = self.t.resolved_template(o, key);
            if index.is_null() || self.t.is_unknown(index) {
                string
            } else {
                let m = self.t.meet(string, index);
                if self.t.is_empty_type(m) { string } else { m }
            }
        } else {
            let ty = self.elements_of(of);
            if token == FOR_OF { ty } else { self.awaited(ty) }
        };
        if self.t.ast.is_destructuring(item) {
            return self.pattern(item, f, ty, how);
        }
        let f = self.expr(item, f);
        self.assign_to(f, item, ty, true, how)
    }

    /// traverseSuper.
    fn super_(&mut self, n: Node, f: Flow) {
        let p = self.t.ast.parent(n);
        let ty = if self.t.ast.token(p) == CALL {
            let s = self.function_around();
            let g = if s.is_null() { Type::NULL } else { self.t.node_type(self.t.scope_root(s)) };
            let g = if g.is_null() { g } else { self.t.function(g) };
            if !g.is_null() && self.t.is_constructor(g) { self.t.super_constructor(g) } else { Type::NULL }
        } else {
            let v = self.t.find(f.scope, Strings::SUPER);
            let ty = if v == 0 { Type::NULL } else { self.t.var(v).ty };
            if ty.is_null() { ty } else { self.t.to_object(ty) }
        };
        self.t.set_node_type(n, if ty.is_null() { self.t.native(Native::Unknown) } else { ty });
    }
    /// The scope of the function around that is no arrow function, or null.
    fn function_around(&self) -> Scope {
        let mut s = self.flows.container;
        while !s.is_null() && !self.t.ast.is_ordinary_function(self.t.scope_root(s)) {
            s = self.t.scope_parent(s);
        }
        s
    }
    fn new_target(&mut self, n: Node) {
        let s = self.function_around();
        if s.is_null() {
            return self.set(n, Native::Unknown);
        }
        let a = &self.t.ast;
        let member = a.parent(self.t.scope_root(s));
        if a.token(a.grandparent(member)) != CLASS {
            let (f, v) = (self.t.native(Native::Function), self.t.native(Native::Void));
            let ty = self.t.join(f, v);
            return self.t.set_node_type(n, ty);
        }
        let is = a.is_constructor_member(member, self.infer_names.constructor);
        self.set(n, if is { Native::Function } else { Native::Void });
    }

    fn assign(&mut self, n: Node, f: Flow) -> Flow {
        let (target, value) = (self.t.ast.first(n), self.t.ast.last(n));
        let is_pattern = self.t.ast.is_destructuring(target);
        let f = if is_pattern { self.expr(value, f) } else { self.children(n, f) };
        let ty = self.type_of(value);
        self.t.set_node_type(n, ty);
        if is_pattern { self.pattern(target, f, ty, How::Assign) } else { self.assign_to(f, target, ty, true, How::Assign) }
    }
    fn is_possible_mixin(&self, target: Node, value: Node) -> bool {
        if self.t.is_extern(target) {
            return true;
        }
        let a = &self.t.ast;
        !value.is_null()
            && a.token(value) == CALL
            && a.is_qualified_name(target)
            && a.best_doc(target).is_some_and(|d| {
                a.docs.has(d, bit::CONSTRUCTOR) && !a.docs.list(d, prop::IMPLEMENTED_INTERFACES).is_empty()
            })
    }
    /// getRValueOfLValue, as far as it can be a call.
    fn assigned_value(&self, target: Node) -> Node {
        let a = &self.t.ast;
        let p = a.parent(target);
        match a.token(p) {
            DESTRUCTURING_LHS => a.next(target),
            VAR | LET | CONST => a.last(target),
            t if crate::util::is_assignment(t) => a.next(target),
            _ => Node::NULL,
        }
    }
    fn add_interface_properties(&mut self, ty: Type) {
        if ty.is_null() || !self.t.is_constructor(ty) {
            return;
        }
        let f = self.t.function(ty);
        let l = self.t.implemented_interfaces(f);
        if l.is_empty() {
            return;
        }
        let proto = self.t.prototype(f);
        for i in 0..l.len() {
            let of = self.t.at(l, i);
            for k in self.t.all_names(of) {
                if !self.t.has_property(proto, k) {
                    let ty = self.t.property_type(of, k);
                    self.t.define_declared(proto, k, ty, Node::NULL);
                }
            }
        }
    }
    fn contains_declaration(&self, d: Doc) -> bool {
        self.t.ast.docs.has(d, DECLARES) || self.t.ast.docs.keys(d) & DECLARES_BY != 0
    }

    /// updateScopeForAssignment. `update`: the target itself gets the type too.
    fn assign_to(&mut self, mut f: Flow, target: Node, ty: Type, update: bool, how: How) -> Flow {
        let target_type = self.t.node_type(target);
        if self.is_possible_mixin(target, self.assigned_value(target)) {
            self.add_interface_properties(target_type);
        }
        match self.t.ast.token(target) {
            NAME => {
                let name = self.t.ast.string(target);
                let v = self.t.find(f.scope, name);
                let mut better = false;
                let mut typeless = false;
                if v != 0 {
                    let var = *self.t.var(v);
                    if how == How::Declare && !var.inferred && !var.node.is_null() {
                        let a = &self.t.ast;
                        let d = a.best_doc(var.node);
                        typeless = a.token(var.node) == NAME
                            && a.is_constant_declaration(d, var.node)
                            && !d.is_some_and(|d| self.contains_declaration(d))
                            && !(!var.ty.is_null() && self.t.is_no_resolved(var.ty));
                        better = !self.t.is_null_type(ty) && !self.t.is_void(ty) && !typeless;
                    }
                }
                f = self.redeclare_var(f, v, name, if better { self.t.var(v).ty } else { ty });
                if update {
                    self.t.set_node_type(target, ty);
                }
                if v == 0 {
                    return f;
                }
                let a = &self.t.ast;
                if self.t.var(v).inferred && !(a.token(a.parent(target)) == LET && a.first(target).is_null()) {
                    let old = self.t.var(v).ty;
                    let ty = if old.is_null() { ty } else { self.t.join(old, ty) };
                    self.t.var_mut(v).ty = ty;
                } else if typeless {
                    self.t.var_mut(v).ty = ty;
                }
            }
            GETPROP => {
                let name = self.name_of(target);
                if name != Str(0) {
                    let mut declared = false;
                    let of = self.t.node_type(self.t.ast.first(target));
                    if !of.is_null() {
                        let of = self.t.restrict_not_null_or_undefined(of);
                        let of = self.t.to_object(of);
                        declared = !of.is_null() && self.t.is_property_declared(of, self.t.ast.string(target).into());
                    }
                    let left = if target_type.is_null() { self.t.native(Native::Unknown) } else { target_type };
                    f = self.flows.infer_qualified(&mut self.t, f, target, name, [left, ty], declared);
                }
                if update {
                    self.t.set_node_type(target, ty);
                }
                self.ensure_property(target, name, ty, f);
            }
            _ => {}
        }
        f
    }
    /// redeclareSimpleVar.
    pub(super) fn redeclare(&mut self, f: Flow, n: Node, ty: Type) -> Flow {
        let name = self.t.ast.string(n);
        let v = self.t.find(f.scope, name);
        self.redeclare_var(f, v, name, ty)
    }
    fn redeclare_var(&mut self, f: Flow, v: u32, name: Str, ty: Type) -> Flow {
        if self.is_unflowable(v) {
            return f;
        }
        let ty = if ty.is_null() { self.t.native(Native::Unknown) } else { ty };
        self.flows.infer(&mut self.t, f, v, name, ty)
    }

    /// ensurePropertyDefined.
    fn ensure_property(&mut self, get: Node, qualified: Str, ty: Type, f: Flow) {
        let (name, owner) = (self.t.ast.string(get), self.t.ast.first(get));
        let node_type = self.type_of(owner);
        let of = self.t.restrict_not_null_or_undefined(node_type);
        let of = self.t.to_object(of);
        if of.is_null() {
            self.t.register_property(name, node_type);
            return;
        }
        let in_constructor = self.t.ast.token(owner) == THIS && {
            let c = self.type_of(self.t.scope_root(self.flows.container));
            self.t.is_constructor(c)
        };
        if self.t.is_struct(node_type) && !self.t.has_property(of, name.into()) && !in_constructor {
            let a = &self.t.ast;
            let statement = a.grandparent(get);
            let is_static = self.t.scope_parent(self.flows.container).is_null()
                && a.is_expr_assign(statement)
                && {
                    let to = a.first(a.first(statement));
                    a.token(to) == GETPROP
                        && a.token(a.first(to)) == GETPROP
                        && a.string(a.first(to)) == Strings::PROTOTYPE
                }
                && {
                    let c = self.t.owner_function(of);
                    let c = if c.is_null() { Node::NULL } else { self.t.source(c) };
                    !c.is_null() && a.file_of(a.place(c)[0]).name == a.file_of(a.place(statement)[0]).name
                };
            if !is_static {
                return;
            }
        }
        if self.declare_property_of(get, qualified, of, f) || self.t.is_property_declared(of, name.into()) {
            return;
        }
        if self.t.has_property(of, name.into()) || !self.t.is_instance(of) {
            if name == Strings::PROTOTYPE {
                self.define_declared_property(of, name, ty, get);
            } else {
                self.t.define_inferred(of, name, ty, get);
            }
        } else if in_constructor {
            self.t.define_inferred(of, name, ty, get);
        } else {
            self.t.register_property(name, of);
        }
    }
    /// defineDeclaredProperty.
    fn define_declared_property(&mut self, of: Type, name: Str, ty: Type, get: Node) -> bool {
        let p = self.t.ast.parent(get);
        if name == Strings::PROTOTYPE && self.t.ast.token(p) != EXPR_RESULT {
            let f = self.t.function(of);
            let source = if f.is_null() { Node::NULL } else { self.t.source(f) };
            if !source.is_null() && self.t.ast.token(source) == CLASS {
                self.t.warn("JSC_REASSIGN_CLASS_PROTOTYPE", p, "Reassigning a class prototype is not allowed".into());
                return true;
            }
        }
        self.t.define_declared(of, name.into(), ty, get)
    }
    /// ensurePropertyDeclaredHelper.
    fn declare_property_of_var(&mut self, get: Node, of: Type, f: Flow) -> bool {
        let qualified = self.name_of(get);
        self.declare_property_of(get, qualified, of, f)
    }
    fn declare_property_of(&mut self, get: Node, qualified: Str, of: Type, f: Flow) -> bool {
        if qualified == Str(0) {
            return false;
        }
        let v = self.t.find(f.scope, qualified);
        if v == 0 || self.t.var(v).inferred {
            return false;
        }
        let name = self.t.ast.string(get);
        let v = *self.t.var(v);
        let declare = name == Strings::PROTOTYPE
            || (!self.t.has_own_property(of, name.into())
                && (!self.t.is_instance(of) || (self.t.is_extern(v.node) && !self.t.is_native_object(of))));
        declare && self.define_declared_property(of, name, v.ty, get)
    }

    /// traverseDestructuringPatternHelper.
    fn pattern(&mut self, pattern: Node, mut f: Flow, of: Type, how: How) -> Flow {
        let mut c = self.t.ast.first(pattern);
        while !c.is_null() {
            if self.t.ast.token(c) != EMPTY {
                let target = self.t.ast.target(c);
                if self.t.ast.token(c) == COMPUTED_PROP {
                    f = self.expr(self.t.ast.first(c), f);
                }
                let nested = self.t.ast.is_destructuring(target.node);
                if !nested {
                    f = self.expr(target.node, f);
                }
                if !target.default.is_null() {
                    self.expr(target.default, f);
                }
                let mut ty = self.target_type(&target, of);
                if !target.default.is_null() && !self.t.is_unknown(ty) {
                    ty = self.with_default(ty, target.default);
                }
                f = if nested { self.pattern(target.node, f, ty, how) } else { self.declare_target(f, target.node, ty, how) };
            }
            c = self.t.ast.next(c);
        }
        self.t.set_node_type(pattern, of);
        f
    }
    fn declare_target(&mut self, f: Flow, n: Node, ty: Type, how: How) -> Flow {
        if how != How::Param {
            return self.assign_to(f, n, ty, true, how);
        }
        let v = self.t.find(self.flows.container, self.t.ast.string(n));
        if self.t.var(v).inferred {
            self.t.var_mut(v).ty = ty;
            self.t.set_node_type(n, ty);
        }
        let a = &self.t.ast;
        if a.token(a.parent(n)) == DEFAULT_VALUE { self.assign_to(f, n, ty, true, How::Assign) } else { f }
    }

    /// traverseName.
    fn name(&mut self, n: Node, f: Flow) -> Flow {
        let a = &self.t.ast;
        let (value, p) = (a.first(n), a.parent(n));
        if !value.is_null() {
            let f = self.expr(value, f);
            return self.assign_to(f, n, self.type_of(value), true, How::Declare);
        }
        let mut ty = self.t.node_type(n);
        let above = a.token(p);
        if matches!(above, VAR | LET | CONST) && self.t.is_extern(n) {
            self.add_interface_properties(ty);
        }
        if above == LET {
            if ty.is_null() {
                ty = self.t.native(Native::Void);
            }
            let f = self.assign_to(f, n, ty, true, How::Declare);
            self.t.set_node_type(n, ty);
            return f;
        }
        let name = self.t.ast.string(n);
        let (v, own) = self.flows.look_up(&mut self.t, f, name);
        if v != 0 || !own.is_null() {
            let var = if v == 0 { None } else { Some(*self.t.var(v)) };
            let inferred = !own.is_null() || var.is_some_and(|v| v.inferred);
            let hidden = inferred
                && (self.is_unflowable(v)
                    || (own.is_null() && var.is_some_and(|v| !v.assigned_once) && {
                        let outer = self.t.scope_parent(self.flows.container);
                        !outer.is_null() && self.t.find(outer, name) == v
                    }));
            if !hidden {
                ty = if own.is_null() { var.map_or(own, |v| v.ty) } else { own };
                if ty.is_null() {
                    ty = self.t.native(Native::Unknown);
                }
            }
        }
        self.t.set_node_type(n, ty);
        f
    }

    /// traverseBigIntCompatibleBinaryOperator, after the children.
    fn arithmetic(&mut self, n: Node) {
        let (x, y) = (self.type_of(self.t.ast.first(n)), self.type_of(self.t.ast.last(n)));
        let (x, y) = (self.bigint(x), self.bigint(y));
        self.set(
            n,
            match x {
                _ if x != y => Native::No,
                BigInt::None => Native::Number,
                BigInt::All => Native::BigInt,
                BigInt::OrNumber => Native::BigIntNumber,
                BigInt::OrOther => Native::No,
            },
        );
    }

    fn class(&mut self, n: Node, f: Flow) -> Flow {
        let mut f = self.expr(self.t.ast.second(n), f);
        let members = self.t.ast.last(n);
        let mut m = self.t.ast.first(members);
        while !m.is_null() {
            if matches!(self.t.ast.token(m), COMPUTED_PROP | COMPUTED_FIELD_DEF) {
                f = self.expr(self.t.ast.first(m), f);
            }
            m = self.t.ast.next(m);
        }
        m = self.t.ast.first(members);
        while !m.is_null() {
            let a = &self.t.ast;
            let value = match a.token(m) {
                MEMBER_FIELD_DEF => a.first(m),
                COMPUTED_FIELD_DEF => a.second(m),
                _ => Node::NULL,
            };
            if !value.is_null() {
                let is_static = a.has(m, flag::STATIC_MEMBER);
                let inside = self.flows.with_scope(&self.t, f, self.scopes[&m]);
                let after = self.expr(value, inside);
                let after = self.flows.with_scope(&self.t, after, f.scope);
                if is_static {
                    f = after;
                }
            }
            m = self.t.ast.next(m);
        }
        f
    }

    /// traverseObjectLiteral.
    fn object_literal_values(&mut self, n: Node, mut f: Flow) -> Flow {
        let ty = self.t.node_type(n);
        let mut spread = false;
        let mut k = self.t.ast.first(n);
        while !k.is_null() {
            spread = spread || self.t.ast.token(k) == OBJECT_SPREAD;
            f = self.children(k, f);
            k = self.t.ast.next(k);
        }
        let of = if ty.is_null() { ty } else { self.t.to_object(ty) };
        if of.is_null() || self.t.ast.has(n, flag::REFLECTED) || !self.t.enum_type(of).is_null() {
            return f;
        }
        k = self.t.ast.first(n);
        let mut object = None;
        while !k.is_null() {
            match self.t.ast.token(k) {
                COMPUTED_PROP => {}
                OBJECT_SPREAD => {
                    self.set(n, Native::Object);
                    break;
                }
                token => {
                    let name = self.t.ast.string(k);
                    let value = self.key_type(k, self.t.node_type(self.t.ast.first(k)));
                    let value = if value.is_null() { self.t.native(Native::Unknown) } else { value };
                    if !spread || !self.t.is_native_object(self.t.node_type(n)) {
                        self.t.define_inferred(of, name, value, k);
                    }
                    let object = *object.get_or_insert_with(|| {
                        let to = self.t.ast.best_lvalue(n);
                        self.t.ast.best_lvalue_name(to)
                    });
                    if object != Str(0) && token == STRING_KEY {
                        let q = self.t.ast.names.join(object, name);
                        let v = self.t.find(f.scope, q);
                        let old = if v == 0 { Type::NULL } else { self.t.var(v).ty };
                        if v != 0 && self.t.var(v).inferred {
                            // Java joins the old type with itself.
                            self.t.var_mut(v).ty = if old.is_null() { value } else { self.t.join(old, old) };
                        }
                        let bottom = if old.is_null() { self.t.native(Native::Unknown) } else { old };
                        f = self.flows.infer_qualified(&mut self.t, f, k, q, [bottom, value], false);
                    }
                }
            }
            k = self.t.ast.next(k);
        }
        f
    }

    fn add(&mut self, n: Node, f: Flow, assigns: bool) -> Flow {
        let f = self.children(n, f);
        let (left, right) = (self.t.ast.first(n), self.t.ast.last(n));
        let (x, y) = (self.t.node_type(left), self.t.node_type(right));
        let mut ty = Native::Unknown;
        if !x.is_null() && !y.is_null() {
            let unknown = [x, y].map(|t| self.t.is_unknown(t));
            if (!unknown[0] && self.t.is_string(x)) || (!unknown[1] && self.t.is_string(y)) {
                ty = Native::String;
            } else if self.bigint(x) != BigInt::None || self.bigint(y) != BigInt::None {
                // Java visits the operands again and does not assign the result.
                let f = self.children(n, f);
                self.arithmetic(n);
                return f;
            } else if !unknown[0] && !unknown[1] {
                let number = self.t.native(Native::NumberAdditionSupertype);
                let is = self.t.is_subtype(x, number) && self.t.is_subtype(y, number);
                ty = if is { Native::Number } else { Native::NumberString };
            }
        }
        self.set(n, ty);
        if assigns { self.assign_to(f, left, self.t.native(ty), false, How::Assign) } else { f }
    }
    fn hook(&mut self, n: Node, f: Flow) -> Flow {
        let c = self.t.ast.first(n);
        let (yes, no) = (self.t.ast.next(c), self.t.ast.last(n));
        let f = self.expr(c, f);
        let (g, h) = (self.given(c, f, Outcome::True), self.given(c, f, Outcome::False));
        self.expr(yes, g);
        self.expr(no, h);
        let (x, y) = (self.t.node_type(yes), self.t.node_type(no));
        let ty = if x.is_null() || y.is_null() { self.t.native(Native::Unknown) } else { self.t.join(x, y) };
        self.t.set_node_type(n, ty);
        f
    }
    fn coalesce(&mut self, n: Node, f: Flow, assigns: bool) -> Flow {
        let (left, right) = (self.t.ast.first(n), self.t.ast.last(n));
        let mut f = self.expr(left, f);
        let g = self.given(left, f, Outcome::Nullish);
        let g = self.expr(right, g);
        let (x, y) = (self.t.node_type(left), self.t.node_type(right));
        let mut ty = self.t.native(Native::Unknown);
        if !x.is_null() {
            if !self.t.is_nullable(x) && !self.t.is_voidable(x) {
                ty = x;
            } else if !y.is_null() {
                let x = self.t.restrict_not_null_or_undefined(x);
                ty = self.t.join(x, y);
                f = self.flows.join(&mut self.t, f, g);
                if assigns {
                    f = self.assign_to(f, left, ty, true, How::Assign);
                }
            }
        }
        self.t.set_node_type(n, ty);
        f
    }

    // --- && and ||

    fn joined(&mut self, p: &mut Pair) -> Flow {
        match p.joined {
            Some(f) => f,
            None => *p.joined.insert(self.flows.join(&mut self.t, p.left, p.right)),
        }
    }
    /// getOutcomeFlowScope.
    fn outcome_flow(&mut self, p: &mut Pair, token: crate::token::Token, outcome: bool) -> Flow {
        if (token == AND && outcome) || (token == OR && !outcome) { p.right } else { self.joined(p) }
    }
    /// traverseAnd and traverseOr.
    fn short_circuit(&mut self, n: Node, f: Flow) -> Pair {
        let left = self.t.ast.first(n);
        let p = self.within(left, f);
        self.short_circuit_with(n, self.t.ast.token(n) == AND, left, p)
    }
    fn within(&mut self, n: Node, f: Flow) -> Pair {
        if matches!(self.t.ast.token(n), AND | OR) {
            return self.short_circuit(n, f);
        }
        let f = self.expr(n, f);
        let ty = self.t.node_type(n);
        let (outcomes, values) = if ty.is_null() {
            (TRUE_OR_FALSE, TRUE_OR_FALSE)
        } else {
            let boolean = self.t.native(Native::Boolean);
            (self.t.to_boolean(ty), if self.t.is_subtype(boolean, ty) { TRUE_OR_FALSE } else { 0 })
        };
        Pair { outcomes, values, left: f, right: f, joined: Some(f) }
    }
    /// traverseShortCircuitingBinOp.
    fn short_circuit_with(&mut self, n: Node, is_and: bool, left: Node, mut l: Pair) -> Pair {
        let right = self.t.ast.last(n);
        let f = self.outcome_flow(&mut l, self.t.ast.token(left), is_and);
        let f = self.given(left, f, Outcome::of(is_and));
        let mut r = self.within(right, f);
        let (x, y) = (self.t.node_type(left), self.t.node_type(right));
        if x.is_null() || y.is_null() {
            self.set(n, Native::Unknown);
            let (left, right) = (self.joined(&mut l), self.joined(&mut r));
            return Pair { outcomes: TRUE_OR_FALSE, values: TRUE_OR_FALSE, left, right, joined: None };
        }
        let x = self.t.given_outcome(x, !is_and);
        let (mut ty, p) = if l.outcomes == set_of(!is_and) {
            (x, l)
        } else {
            let both = |a: u8, b: u8| b | a & set_of(!is_and);
            let (left, right) = (self.joined(&mut l), self.joined(&mut r));
            let (outcomes, values) = (both(l.outcomes, r.outcomes), both(l.values, r.values));
            (self.t.join(x, y), Pair { outcomes, values, left, right, joined: None })
        };
        let boolean = self.t.native(Native::Boolean);
        if p.values == 0 && self.t.is_subtype(boolean, ty) {
            let u = self.t.union(ty);
            if !u.is_null() {
                ty = self.t.union_without(u, boolean);
            }
        }
        self.t.set_node_type(n, ty);
        p
    }

    // --- calls

    /// setCallNodeTypeAfterChildrenTraversed.
    fn call(&mut self, n: Node, f: Flow) -> Flow {
        if self.t.ast.token(n) == CALL && self.words.is_import(&self.t.ast, n) && self.t.ast.is_result_used(n) {
            let mut ty = self.imported_type(n);
            if self.t.ast.string(self.t.ast.first(n)) == self.infer_names.require_dynamic {
                let of = self.awaited(ty);
                ty = self.t.templatized_with(self.t.native(Native::IThenable), &[of]);
            }
            self.t.set_node_type(n, ty);
            return f;
        }
        let callee = self.t.ast.first(n);
        let ty = self.t.node_type(callee);
        let g = self.type_of(callee);
        let g = self.t.restrict_not_null_or_undefined(g);
        if self.t.ast.token(callee) == SUPER {
            self.instantiate(n, g, f);
            return f;
        }
        let checked = self.t.native(Native::CheckedUnknown);
        let function = self.t.function(g);
        if !function.is_null() {
            self.t.set_node_type(n, self.t.return_type(function));
            self.infer_from_call(n, function, f);
        } else if self.t.equal(g, checked) {
            self.t.set_node_type(n, checked);
        } else if !ty.is_null() && self.t.is_unknown(ty) {
            self.set(n, Native::Unknown);
        }
        f
    }
    /// getGoogModuleDependencyCallResultType.
    fn imported_type(&mut self, n: Node) -> Type {
        let unknown = self.t.native(Native::Unknown);
        let id = self.t.ast.string(self.t.ast.second(n));
        let Some(&Module { kind, .. }) = self.modules.get(&id) else { return unknown };
        let Some((name, root)) = self.import(n) else { return unknown };
        let Some(&s) = self.scopes.get(&root) else { return unknown };
        let v = self.t.find(s, name);
        let ty = if v != 0 {
            self.t.var(v).ty
        } else if kind == Kind::Provide {
            return self.type_through_namespace(s, id);
        } else {
            return unknown;
        };
        if ty.is_null() { unknown } else { ty }
    }
    /// tightenTypesAfterAssertions.
    fn after_assertion(&mut self, n: Node, f: Flow) -> Flow {
        let callee = self.t.ast.first(n);
        let arg = self.t.ast.next(callee);
        if arg.is_null() {
            return f;
        }
        let ty = self.t.node_type(callee);
        let function = if ty.is_null() { ty } else { self.t.function(ty) };
        let mut kind = if function.is_null() { 0 } else { self.t.closure_primitive(function) };
        if !matches!(kind, ASSERTS_TRUTHY | ASSERTS_MATCHES_RETURN) {
            let (a, k) = (&self.t.ast, &self.infer_names);
            if a.token(callee) != GETPROP {
                return f;
            }
            let name = a.string(callee);
            kind = if name == k.assert {
                ASSERTS_TRUTHY
            } else if k.returning.contains(&name) {
                ASSERTS_MATCHES_RETURN
            } else {
                return f;
            };
            if !a.is_qualified_as(callee, &[name, k.asserts, self.words.goog]) {
                return f;
            }
        }
        if kind == ASSERTS_TRUTHY {
            let f = self.given(arg, f, Outcome::True);
            let ty = self.t.restrict_not_null_or_undefined(self.type_of(arg));
            self.t.set_node_type(n, ty);
            return f;
        }
        let asserted = if function.is_null() { self.t.native(Native::Unknown) } else { self.t.return_type(function) };
        let ty = self.type_of(arg);
        let to = if self.t.is_unknown(asserted) || self.t.is_unknown(ty) { asserted } else { self.t.meet(ty, asserted) };
        self.t.set_node_type(n, to);
        if self.t.ast.is_qualified_name(arg) && !self.t.similar(ty, to) { self.narrow_to(f, arg, to) } else { f }
    }
    /// narrowScope.
    fn narrow_to(&mut self, f: Flow, n: Node, ty: Type) -> Flow {
        match self.t.ast.token(n) {
            THIS => f,
            GETPROP => {
                let name = self.name_of(n);
                let from = self.type_of(n);
                self.flows.infer_qualified(&mut self.t, f, n, name, [from, ty], false)
            }
            _ => self.redeclare(f, n, ty),
        }
    }

    // --- properties

    /// inferGetElemType, and then tightenTypeAfterDereference.
    fn get_elem(&mut self, n: Node, f: Flow) -> Flow {
        let owner = self.t.ast.first(n);
        let of = self.t.restrict_not_null_or_undefined(self.type_of(owner));
        let index = self.type_of(self.t.ast.last(n));
        let symbol = self.t.known_symbol(index);
        let ty = if !symbol.is_null() {
            self.indexed(of, Some(symbol))
        } else if self.is_symbol_value(index) {
            Type::NULL
        } else {
            self.indexed(of, None)
        };
        self.t.set_node_type(n, if ty.is_null() { self.t.native(Native::Unknown) } else { ty });
        self.after_dereference(owner, f)
    }
    /// dereferenceKnownSymbolProp and dereferenceIndexSignature.
    fn indexed(&mut self, of: Type, symbol: Option<Type>) -> Type {
        let u = self.t.union(of);
        if u.is_null() {
            return self.element_of_one(of, symbol);
        }
        let l = self.t.alternates(u);
        let mut all = Vec::with_capacity(l.len());
        for i in 0..l.len() {
            let ty = self.element_of_one(self.t.at(l, i), symbol);
            if ty.is_null() {
                return ty;
            }
            all.push(ty);
        }
        self.t.join_all(&all)
    }
    fn element_of_one(&mut self, of: Type, symbol: Option<Type>) -> Type {
        if let Some(s) = symbol {
            let o = self.t.to_object(of);
            return if o.is_null() { o } else { self.t.find_property_type(o, crate::types::Key::symbol(s)) };
        }
        let key = self.t.keys().object_element;
        if self.t.has_template_key(of, key) { self.t.resolved_template(of, key) } else { Type::NULL }
    }
    fn after_dereference(&mut self, n: Node, f: Flow) -> Flow {
        if !self.t.ast.is_qualified_name(n) {
            return f;
        }
        let ty = self.type_of(n);
        let to = self.t.restrict_not_null_or_undefined(ty);
        if ty == to || self.t.equal(ty, to) { f } else { self.narrow_to(f, n, to) }
    }
    /// setGetPropNodeTypeAfterChildrenTraversed.
    fn get_prop(&mut self, n: Node, f: Flow) -> Flow {
        let owner = self.t.ast.first(n);
        let ty = self.property(n, self.t.node_type(owner), f);
        self.t.set_node_type(n, ty);
        self.after_dereference(owner, f)
    }
    /// getPropertyType.
    fn property(&mut self, n: Node, of: Type, f: Flow) -> Type {
        let unknown = self.t.native(Native::Unknown);
        let qualified = self.name_of(n);
        let (mut ty, mut local) = (Type::NULL, false);
        if qualified != Str(0) {
            let (v, own) = self.flows.look_up(&mut self.t, f, qualified);
            local = !own.is_null();
            ty = own;
            if !local && v != 0 && !self.t.var(v).inferred {
                ty = self.t.var(v).ty;
            }
        }
        if ty.is_null() && !of.is_null() {
            ty = self.t.find_property_type(of, self.t.ast.string(n).into());
        }
        if qualified != Str(0) && (ty.is_null() || self.t.is_unknown(ty)) {
            let named = self.t.type_by_name(f.scope, qualified);
            let named = if named.is_null() { named } else { self.t.to_object(named) };
            if !named.is_null() {
                ty = self.t.constructor(named);
            }
        }
        if ty.is_null() {
            unknown
        } else if local && self.t.equal(ty, unknown) {
            self.t.native(Native::CheckedUnknown)
        } else {
            ty
        }
    }

    /// traverseOptChain.
    fn opt_chain(&mut self, n: Node, f: Flow) -> Flow {
        let a = &self.t.ast;
        let is_link = |t| matches!(t, OPTCHAIN_GETPROP | OPTCHAIN_CALL | OPTCHAIN_GETELEM);
        let p = a.parent(n);
        let ends = !(a.first(p) == n && is_link(a.token(p)) && !a.has(p, flag::START_OF_OPT_CHAIN));
        let starts = a.has(n, flag::START_OF_OPT_CHAIN);
        if ends {
            self.chains.push(self.flows.bottom());
        }
        let first = a.first(n);
        let mut g = self.expr(first, f);
        if starts {
            *self.chains.last_mut().expect("a chain") = g;
        }
        let mut c = self.t.ast.next(first);
        while !c.is_null() {
            g = self.expr(c, g);
            c = self.t.ast.next(c);
        }
        let g = match self.t.ast.token(n) {
            OPTCHAIN_GETPROP => self.get_prop(n, g),
            OPTCHAIN_GETELEM => self.get_elem(n, g),
            _ => self.call(n, g),
        };
        if self.t.node_type(n).is_null() {
            self.set(n, Native::Unknown);
        }
        if !ends {
            return g;
        }
        let before = self.chains.pop().expect("a chain");
        let mut start = n;
        while !self.t.ast.has(start, flag::START_OF_OPT_CHAIN) {
            start = self.t.ast.first(start);
        }
        // updateTypeWhenEndOfOptChain.
        let start = self.t.ast.first(start);
        let ty = self.type_of(start);
        if self.t.is_unknown(ty) {
            self.set(n, Native::Unknown);
            self.flows.join(&mut self.t, g, before)
        } else if self.t.is_null_type(ty) || self.t.is_void(ty) {
            self.set(n, Native::Void);
            before
        } else if !self.t.is_nullable(ty) {
            g
        } else {
            let void = self.t.native(Native::Void);
            let ty = self.t.join(void, self.t.node_type(n));
            self.t.set_node_type(n, ty);
            let h = self.given(start, before, Outcome::Nullish);
            self.flows.join(&mut self.t, g, h)
        }
    }
}
