//! FunctionToBlockMutator and FunctionArgumentInjector: a function's body with the arguments of a call
//! in it, new names, and without `return`.
use crate::colors::Color;
use crate::inline_functions::{is_call_method, needs_variable, shallow, uses};
use crate::jsdoc::bit;
use crate::names::{Names, Str};
use crate::node::{Node, flag};
use crate::program::Program;
use crate::token::Token::{self, *};
use memchr::memmem;

/// The number of `this` in the arguments.
pub const SELF: usize = 0;

/// What a call gives for `this` or a parameter, or gives without a parameter for it.
struct Argument {
    /// Null if there is none.
    parameter: Node,
    name: Str,
    /// Null for `void 0`.
    value: Node,
    /// The value is in its new place already.
    used: bool,
    /// It gets a variable.
    kept: bool,
}

pub struct Mutator {
    /// By name, for the time of a walk: the number of what goes there plus one.
    pub place: Vec<u32>,
    arguments: Vec<Argument>,
    call: Node,
    /// By name: the new one and the scope that it is for.
    renamed: Vec<(Str, u32)>,
    /// Renamed names with what they were before.
    undo: Vec<(Str, (Str, u32))>,
    scope: u32,
    scopes: u32,
    /// The labels around, in functions around, too.
    labels: Vec<Str>,
    /// Where the labels of the function start.
    first_label: usize,
    /// The names of labels with how deep they are.
    label_uses: Vec<(Node, u32)>,
}

impl Mutator {
    pub fn new(names: usize) -> Mutator {
        Mutator {
            place: vec![0; names],
            arguments: vec![],
            call: Node::NULL,
            renamed: vec![(Names::EMPTY, 0); names],
            undo: vec![],
            scope: 0,
            scopes: 0,
            labels: vec![],
            first_label: 0,
            label_uses: vec![],
        }
    }

    // --- arguments

    /// getFunctionCallParameterMap. Arguments without a parameter use up names, if `count`.
    pub fn set_arguments(&mut self, p: &mut Program, f: Node, parameters: Node, call: Node, count: bool) {
        self.call = call;
        self.arguments.clear();
        let mut add = |parameter, name, value| {
            self.arguments.push(Argument { parameter, name, value, used: false, kept: false })
        };
        let mut value = p.ast.second(call);
        let mut this = Node::NULL;
        if !value.is_null() && is_call_method(&p.ast, call) {
            this = value;
            value = p.ast.next(value);
            if p.ast.has(f, flag::ARROW_FN) {
                this = p.ast.make(Token::THIS);
            }
        }
        add(Node::NULL, Names::EMPTY, this);
        let mut c = p.ast.first(parameters);
        while !c.is_null() {
            add(c, p.ast.string(c), value);
            if !value.is_null() {
                value = p.ast.next(value);
            }
            c = p.ast.next(c);
        }
        while !value.is_null() {
            let mut name = Names::EMPTY;
            if count {
                name = p.ast.names.add(format!("JSCompiler_inline_anon_param_{}", p.next_name).as_bytes());
                p.next_name += 1;
            }
            add(Node::NULL, name, value);
            value = p.ast.next(value);
        }
    }
    /// Whether a function without variables can not get the arguments.
    pub fn needs_variables(&self, p: &Program, uses: &[u8], trivial: bool) -> bool {
        let trivial = trivial && self.is_minimal(p);
        self.arguments.iter().enumerate().any(|(i, x)| needs_variable(p, x.value, uses_of(uses, i), i, trivial))
    }
    /// No `this`, and one argument.
    fn is_minimal(&self, p: &Program) -> bool {
        self.arguments.len() <= 2 && !self.has_this(p)
    }
    fn has_this(&self, p: &Program) -> bool {
        let this = self.arguments[SELF].value;
        // Only an arrow function has a new `this`.
        !this.is_null() && !p.ast.is_undefined(this) && !p.ast.parent(this).is_null()
    }
    /// gatherCallArgumentsNeedingTemps, with the modified ones: all up to the last that needs a variable.
    pub fn find_variables(&mut self, p: &Program, uses: &[u8], trivial: bool) -> bool {
        let trivial = trivial && self.is_minimal(p);
        let needs = |(i, x): (usize, &Argument)| {
            uses_of(uses, i) & uses::MODIFIED != 0 || needs_variable(p, x.value, uses_of(uses, i), i, trivial)
        };
        let Some(last) = self.arguments.iter().enumerate().rposition(needs) else { return false };
        let has_this = self.has_this(p);
        for (i, x) in self.arguments[..=last].iter_mut().enumerate() {
            x.kept = i != SELF || has_this;
        }
        true
    }

    /// The value, or a copy if it is somewhere already.
    fn take(&mut self, p: &mut Program, i: usize) -> Node {
        let x = &mut self.arguments[i];
        if x.value.is_null() {
            return p.void_zero(self.call);
        }
        if x.used {
            return p.copy_tree(x.value);
        }
        x.used = true;
        if !p.ast.parent(x.value).is_null() {
            p.ast.detach(x.value);
        }
        x.value
    }

    /// Puts the arguments that get no variable into n, and returns what is there then.
    pub fn inject(&mut self, p: &mut Program, n: Node) -> Node {
        for (i, x) in self.arguments.iter().enumerate() {
            if !x.parameter.is_null() && !x.kept {
                let s = x.name.0 as usize;
                if s >= self.place.len() {
                    self.place.resize(s + 1 + s / 8, 0);
                }
                self.place[s] = i as u32 + 1;
            }
        }
        let n = self.put(p, n, true);
        for x in &self.arguments {
            if let Some(i) = self.place.get_mut(x.name.0 as usize) {
                *i = 0;
            }
        }
        n
    }
    fn put(&mut self, p: &mut Program, n: Node, mut this: bool) -> Node {
        let mut i = usize::MAX;
        match p.ast.token(n) {
            NAME => {
                let s = p.ast.string(n).0 as usize;
                i = self.place.get(s).map_or(0, |&i| i as usize).wrapping_sub(1);
            }
            Token::THIS if this => {
                let v = self.arguments[SELF].value;
                if v.is_null() || p.ast.token(v) != Token::THIS {
                    i = SELF;
                }
            }
            FUNCTION if !p.ast.has(n, flag::ARROW_FN) => this = false,
            _ => {}
        }
        if i != usize::MAX {
            let new = self.take(p, i);
            if p.ast.parent(n).is_null() {
                p.missing_at(new, n);
            } else {
                p.ast.replace(n, new);
            }
            return new;
        }
        let mut c = p.ast.first(n);
        while !c.is_null() {
            c = self.put(p, c, this);
            c = p.ast.next(c);
        }
        n
    }

    /// aliasAndInlineArguments.
    pub fn replace_arguments(&mut self, p: &mut Program, body: Node, uses_this: bool) {
        let mut variables = vec![];
        for i in 0..self.arguments.len() {
            let x = &self.arguments[i];
            if !x.kept {
                continue;
            }
            let name = if i == SELF {
                let is_this = p.ast.token(x.value) == Token::THIS;
                if is_this || !uses_this && !p.may_do(x.value) {
                    continue;
                }
                let name = p.ast.names.add(format!("JSCompiler_inline_this_{}", p.next_name).as_bytes());
                p.next_name += 1;
                p.ast.make_string(NAME, name)
            } else if x.parameter.is_null() {
                p.ast.make_string(NAME, x.name)
            } else {
                p.copy(x.parameter)
            };
            let value = self.take(p, i);
            p.at(name, value);
            if i == SELF {
                let new = p.copy(name);
                self.arguments[SELF].value = new;
                self.arguments[SELF].used = false;
            }
            let var = p.node(VAR, &[name]);
            p.at(var, value);
            p.ast.add_back(name, value);
            variables.push(var);
        }
        self.inject(p, body);
        for &var in variables.iter().rev() {
            p.add_front(body, var);
        }
    }

    // --- names

    /// makeLocalNamesUnique.
    pub fn rename(&mut self, p: &mut Program, parameters: Node, body: Node, in_loop: bool) {
        if self.renamed.len() < p.ast.names.len() {
            self.renamed.resize(p.ast.names.len() + p.ast.names.len() / 8, (Names::EMPTY, 0));
        }
        self.label_uses.clear();
        self.function(p, Node::NULL, parameters, body, in_loop);
        let deepest = self.label_uses.iter().map(|x| x.1).max().unwrap_or(0);
        let names: Vec<Str> = (0..deepest)
            .map(|i| p.ast.names.add(format!("JSCompiler_inline_label_{}", p.next_name + i).as_bytes()))
            .collect();
        p.next_name += deepest;
        for &(n, depth) in &self.label_uses {
            p.ast.set_string(n, names[depth as usize - 1]);
        }
    }
    fn enter(&mut self) -> (u32, usize) {
        self.scopes += 1;
        (std::mem::replace(&mut self.scope, self.scopes), self.undo.len())
    }
    fn leave(&mut self, (scope, start): (u32, usize)) {
        self.scope = scope;
        for (s, old) in self.undo.drain(start..).rev() {
            self.renamed[s.0 as usize] = old;
        }
    }
    fn function(&mut self, p: &mut Program, name: Node, parameters: Node, body: Node, strip: bool) {
        let outer = self.enter();
        if !name.is_null() {
            self.declare(p, name);
        }
        let mut c = p.ast.first(parameters);
        while !c.is_null() {
            self.declare(p, c);
            c = p.ast.next(c);
        }
        if !name.is_null() {
            self.visit(p, name, strip);
        }
        self.visit(p, parameters, strip);
        let inner = self.enter();
        self.scan(p, body, body, true, true);
        let first_label = std::mem::replace(&mut self.first_label, self.labels.len());
        self.visit_children(p, body, strip);
        self.first_label = first_label;
        self.leave(inner);
        self.leave(outer);
    }
    fn visit_children(&mut self, p: &mut Program, n: Node, strip: bool) {
        let mut c = p.ast.first(n);
        while !c.is_null() {
            self.visit(p, c, strip);
            c = p.ast.next(c);
        }
    }
    fn visit(&mut self, p: &mut Program, n: Node, strip: bool) {
        match p.ast.token(n) {
            NAME => {
                self.visit_children(p, n, strip);
                let (new, scope) = self.renamed.get(p.ast.string(n).0 as usize).copied().unwrap_or((Names::EMPTY, 0));
                if scope == 0 {
                    return;
                }
                if strip {
                    p.ast.set(n, flag::IS_CONSTANT_NAME, false);
                    let of = p.ast.best_doc_node(n);
                    if let Some(d) = (!of.is_null()).then(|| p.ast.doc(of)).flatten()
                        && p.ast.docs.has(d, bit::CONST)
                    {
                        let d = p.ast.docs.without_bits(d, bit::CONST);
                        p.ast.set_doc(of, d);
                    }
                }
                p.ast.set_string(n, new);
            }
            FUNCTION => {
                let name = p.ast.first(n);
                let own = p.ast.is_function_expression(n) && p.ast.string(name) != Names::EMPTY;
                if !own {
                    self.visit(p, name, strip);
                }
                let (parameters, body) = (p.ast.second(n), p.ast.last(n));
                self.function(p, if own { name } else { Node::NULL }, parameters, body, strip);
            }
            LABEL => {
                let name = p.ast.first(n);
                self.labels.push(p.ast.string(name));
                self.label_uses.push((name, (self.labels.len() - self.first_label) as u32));
                self.visit(p, p.ast.last(n), strip);
                self.labels.pop();
            }
            BREAK | CONTINUE => {
                let name = p.ast.first(n);
                if !name.is_null() {
                    let s = p.ast.string(name);
                    if let Some(i) = self.labels[self.first_label..].iter().rposition(|&l| l == s) {
                        self.label_uses.push((name, i as u32 + 1));
                    }
                }
            }
            CLASS => p.unsupported(n, "a class after ES5"),
            _ if p.ast.creates_block_scope(n) => {
                let outer = self.enter();
                self.scan(p, n, n, false, true);
                self.visit_children(p, n, strip);
                self.leave(outer);
            }
            _ => self.visit_children(p, n, strip),
        }
    }
    /// scanVars.
    fn scan(&mut self, p: &mut Program, n: Node, root: Node, vars: bool, block: bool) {
        match p.ast.token(n) {
            t @ (VAR | LET | CONST) => {
                if if t == VAR { vars } else { block } {
                    let mut c = p.ast.first(n);
                    while !c.is_null() {
                        self.declare(p, c);
                        c = p.ast.next(c);
                    }
                }
                return;
            }
            FUNCTION => {
                if block && p.ast.is_declaration(n) {
                    self.declare(p, p.ast.first(n));
                }
                return;
            }
            CATCH => {
                if block {
                    self.declare(p, p.ast.first(n));
                }
                return self.scan(p, p.ast.second(n), root, vars, block);
            }
            _ => {}
        }
        let enters = n != root && p.ast.creates_block_scope(n);
        if enters && !vars || n != root && !p.ast.has_statements(n) {
            return;
        }
        let mut c = p.ast.first(n);
        while !c.is_null() {
            self.scan(p, c, root, vars, block && !enters);
            c = p.ast.next(c);
        }
    }
    /// InlineRenamer.addDeclaredName.
    fn declare(&mut self, p: &mut Program, n: Node) {
        if p.ast.token(n) != NAME {
            p.unsupported(n, "a pattern after ES5");
        }
        let s = p.ast.string(n);
        let old = self.renamed[s.0 as usize];
        if old.1 == self.scope {
            return;
        }
        let name = p.ast.names.get(s);
        let name = &name[..memmem::rfind(name, b"$jscomp$").unwrap_or(name.len())];
        let mut new = Vec::with_capacity(name.len() + 32);
        if name.starts_with(b"$super") {
            new.extend_from_slice(b"JSCompiler_");
        }
        new.extend_from_slice(name);
        new.extend_from_slice(b"$jscomp$inline_");
        new.extend_from_slice(p.next_name.to_string().as_bytes());
        p.next_name += 1;
        self.undo.push((s, old));
        self.renamed[s.0 as usize] = (p.ast.names.add(&new), self.scope);
    }
}

fn uses_of(uses: &[u8], i: usize) -> u8 {
    if i == SELF { 0 } else { uses.get(i - 1).copied().unwrap_or(0) }
}

/// fixUninitializedVarDeclarations: a variable without a value has the one from the last round of a loop.
pub fn set_uninitialized(p: &mut Program, n: Node, block: Node, in_loop: bool) {
    let t = p.ast.token(n);
    match t {
        FUNCTION => return,
        FOR | FOR_IN | FOR_OF | FOR_AWAIT_OF | DO | WHILE => {
            let body = if t == DO { p.ast.first(n) } else { p.ast.last(n) };
            set_uninitialized(p, body, block, true);
            if t == FOR && p.ast.token(p.ast.first(n)) != EMPTY {
                set_uninitialized(p, p.ast.first(n), block, true);
            }
            return;
        }
        _ => {}
    }
    let is_one = p.ast.has_one_child(n);
    let parent = p.ast.parent(n);
    let is_start = !parent.is_null() && p.ast.token(parent) == FOR && p.ast.first(parent) == n;
    if in_loop && t == VAR && is_one {
        let name = p.ast.first(n);
        let to = p.copy(name);
        p.ast.clear_doc(to);
        let var = p.node(VAR, &[to]);
        p.at(var, n);
        let nothing = p.void_zero(name);
        p.ast.add_back(to, nothing);
        p.add_front(block, var);
        let value = p.ast.first(name);
        if !value.is_null() {
            p.ast.detach(value);
            p.ast.detach(name);
            let mut new = p.node(ASSIGN, &[name, value]);
            p.at(new, n);
            if !is_start {
                new = p.statement(new);
            }
            p.ast.replace(n, new);
        } else {
            remove(p, n, is_start);
        }
        return;
    }
    if !in_loop && matches!(t, VAR | LET) && is_one {
        let name = p.ast.first(n);
        if p.ast.first(name).is_null() {
            let nothing = p.void_zero(name);
            p.ast.add_back(name, nothing);
            remove(p, n, is_start);
            p.add_front(block, n);
        }
        return;
    }
    // Java goes on from where a variable is now, and stops where one was replaced.
    let mut c = p.ast.first(n);
    while !c.is_null() {
        set_uninitialized(p, c, block, in_loop);
        c = p.ast.next(c);
    }
}
fn remove(p: &mut Program, n: Node, is_start: bool) {
    if is_start {
        let empty = p.ast.make(EMPTY);
        p.ast.replace(n, empty);
    } else {
        p.ast.detach(n);
    }
}

// --- returns

/// replaceReturns: the value goes to the variable `result`, or nowhere if that is EMPTY.
pub fn replace_returns(p: &mut Program, block: Node, result: Str, label: (&[u8], u32)) -> Node {
    let mut root = block;
    let (_, mut returns) = shallow(&p.ast, block);
    let mut at_exit = false;
    if returns > 0 {
        let last = p.ast.last(block);
        at_exit = p.ast.token(last) == RETURN;
        if at_exit {
            let new = without_return(p, last, result);
            if new.is_null() {
                p.ast.detach(last);
            } else {
                p.ast.replace(last, new);
            }
            returns -= 1;
        }
        if returns > 0 {
            let mut name = b"JSCompiler_inline_label_".to_vec();
            name.extend_from_slice(label.0);
            name.extend_from_slice(format!("_{}", label.1).as_bytes());
            let name = p.ast.names.add(&name);
            let mut c = p.ast.first(block);
            while !c.is_null() {
                c = to_break(p, c, result, name);
                c = p.ast.next(c);
            }
            let name = p.ast.make_string(LABEL_NAME, name);
            let label = p.node(LABEL, &[name, block]);
            root = p.node(BLOCK, &[label]);
            for n in [name, label, root] {
                p.at(n, block);
            }
        }
    }
    if result != Names::EMPTY && !at_exit {
        let nothing = p.void_zero(block);
        let s = set_result(p, result, nothing);
        p.missing_at(s, block);
        p.ast.add_back(block, s);
    }
    root
}
/// createAssignStatementNode.
fn set_result(p: &mut Program, result: Str, value: Node) -> Node {
    let to = p.name(result, Color::NULL);
    let e = p.node(ASSIGN, &[to, value]);
    p.statement(e)
}
/// getReplacementReturnStatement: null if there is nothing to do.
fn without_return(p: &mut Program, n: Node, result: Str) -> Node {
    let mut value = p.ast.first(n);
    if !value.is_null() {
        p.ast.detach(value);
    }
    let new = if result == Names::EMPTY {
        if value.is_null() {
            return value;
        }
        p.statement(value)
    } else {
        if value.is_null() {
            value = p.void_zero(n);
        }
        set_result(p, result, value)
    };
    p.missing_at(new, n)
}
/// replaceReturnWithBreak: returns what is there now.
fn to_break(p: &mut Program, n: Node, result: Str, label: Str) -> Node {
    match p.ast.token(n) {
        FUNCTION | EXPR_RESULT => {}
        RETURN => {
            let new = without_return(p, n, result);
            let name = p.ast.make_string(LABEL_NAME, label);
            let end = p.node(BREAK, &[name]);
            p.missing_at(end, n);
            p.ast.replace(n, end);
            if !new.is_null() {
                p.ast.insert_before(new, end);
            }
            return end;
        }
        _ => {
            let mut c = p.ast.first(n);
            while !c.is_null() {
                c = to_break(p, c, result, label);
                c = p.ast.next(c);
            }
        }
    }
    n
}
