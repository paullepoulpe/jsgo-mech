//! Arrow functions (Es6RewriteArrowFunction) and async functions (RewriteAsyncFunctions).
use super::{Files, classes, feature};
use crate::colors::{Color, standard};
use crate::names::Str;
use crate::node::{Node, flag};
use crate::program::Program;
use crate::token::Token::*;

/// ThisAndArgumentsContext: the variables for `this` and `arguments` that functions inside need.
pub struct Outer {
    pub body: Node,
    pub id: String,
    is_constructor: bool,
    last_super: Node,
    this: Option<Color>,
    arguments: bool,
}

impl Outer {
    pub fn new(p: &mut Program, body: Node, is_constructor: bool) -> Outer {
        Outer { id: p.unique_id(body), body, is_constructor, last_super: Node::NULL, this: None, arguments: false }
    }
    /// ThisAndArgumentsReferenceUpdater.
    pub fn update(&mut self, p: &mut Program, n: Node) {
        if p.ast.token(n) == FUNCTION && !p.ast.has(n, flag::ARROW_FN) {
            return;
        }
        let mut c = p.ast.first(n);
        while !c.is_null() {
            let next = p.ast.next(c);
            self.update(p, c);
            c = next;
        }
        let name = match p.ast.token(n) {
            THIS => {
                self.this = Some(p.color(n));
                "this"
            }
            NAME if p.is_name(n, "arguments") => {
                self.arguments = true;
                "arguments"
            }
            _ => return,
        };
        let new = p.new_name(&format!("$jscomp${name}${}", self.id), p.color(n));
        p.ast.replace(n, new);
    }
    /// addVarDeclarations.
    pub fn declare(self, p: &mut Program) {
        let insert = |p: &mut Program, var: Node| {
            if p.ast.token(p.ast.parent(self.body)) == FUNCTION {
                p.add_after_functions(self.body, var);
            } else {
                p.add_front(self.body, var);
            }
        };
        if let Some(c) = self.this {
            let this = p.colored(THIS, c, &[]);
            let var = p.new_variable(CONST, &format!("$jscomp$this${}", self.id), this);
            p.missing_at(var, self.body);
            if self.last_super.is_null() { insert(p, var) } else { p.ast.insert_after(var, self.last_super) }
        }
        if self.arguments {
            let value = classes::arguments(p);
            let var = p.new_variable(CONST, &format!("$jscomp$arguments${}", self.id), value);
            p.missing_at(var, self.body);
            insert(p, var);
        }
    }
}

pub fn convert_arrows(p: &mut Program, script: Node) {
    let mut around = vec![Outer::new(p, script, false)];
    let mut c = p.ast.first(script);
    while !c.is_null() {
        let next = p.ast.next(c);
        arrows(p, c, &mut around);
        c = next;
    }
    around.pop().expect("the file").declare(p);
}

fn arrows(p: &mut Program, n: Node, around: &mut Vec<Outer>) {
    let is_function = p.ast.token(n) == FUNCTION;
    let is_arrow = is_function && p.ast.has(n, flag::ARROW_FN);
    if is_function && !is_arrow {
        let is_constructor = classes::is_constructor(p, p.ast.parent(n));
        let body = p.ast.last(n);
        around.push(Outer::new(p, body, is_constructor));
    }
    let parent = p.ast.parent(n);
    if p.ast.token(n) == SUPER && p.ast.token(parent) == CALL && p.ast.first(parent) == n {
        let o = around.last_mut().expect("a function");
        if o.is_constructor {
            let mut s = parent;
            while p.ast.parent(s) != o.body {
                s = p.ast.enclosing_statement(p.ast.parent(s));
            }
            o.last_super = s;
        }
    }
    let mut c = p.ast.first(n);
    while !c.is_null() {
        let next = p.ast.next(c);
        arrows(p, c, around);
        c = next;
    }
    if is_arrow {
        p.ast.set(n, flag::ARROW_FN, false);
        around.last_mut().expect("a function").update(p, p.ast.last(n));
    } else if is_function {
        around.pop().expect("a function").declare(p);
    }
}

struct Function {
    root: Node,
    id: String,
    /// The async function that has the variables for `this` and `arguments`.
    outer: Option<usize>,
    this: Option<Color>,
    arguments: bool,
    supers: Vec<(Str, Node, String)>,
}

#[derive(Clone, Copy)]
enum Around {
    File,
    Function(usize),
    /// Its parameters, and the async function around the function.
    Parameters(usize, Option<usize>),
}

pub fn convert_async(p: &mut Program, files: &mut Files, script: Node) {
    p.unique_id(script);
    Async { p, files, script, functions: vec![] }.visit(script, Around::File);
}

struct Async<'a> {
    p: &'a mut Program,
    files: &'a mut Files,
    script: Node,
    functions: Vec<Function>,
}

impl Async<'_> {
    fn visit(&mut self, n: Node, mut around: Around) {
        let p = &mut *self.p;
        let t = p.ast.token(n);
        if t == FUNCTION {
            let outer = match around {
                Around::File => None,
                Around::Function(f) => self.functions[f].outer,
                Around::Parameters(_, outer) => outer,
            };
            let f = self.functions.len();
            let outer = match (p.ast.has(n, flag::ARROW_FN), p.ast.has(n, flag::ASYNC_FN)) {
                (true, true) => outer.or(Some(f)),
                (true, false) => outer,
                (false, true) => Some(f),
                (false, false) => None,
            };
            let id = p.unique_id(n);
            self.functions.push(Function { root: n, id, outer, this: None, arguments: false, supers: vec![] });
            around = Around::Function(f);
        } else if let (PARAM_LIST, Around::Function(f)) = (t, around) {
            p.unique_id(n);
            around = Around::Parameters(f, self.functions[f].outer.filter(|&o| o != f));
        }
        let mut c = self.p.ast.first(n);
        while !c.is_null() {
            let next = self.p.ast.next(c);
            self.visit(c, around);
            c = next;
        }
        match around {
            Around::Function(f) => self.leave(n, f),
            Around::Parameters(f, Some(_)) => self.leave(n, f),
            _ => {}
        }
    }

    fn leave(&mut self, n: Node, f: usize) {
        let p = &mut *self.p;
        if self.functions[f].root == n && p.ast.has(n, flag::ASYNC_FN) {
            return self.convert(n, f);
        }
        let Some(o) = self.functions[f].outer else { return };
        let o = &mut self.functions[o];
        match p.ast.token(n) {
            NAME if p.is_name(n, "arguments") => {
                let s = p.ast.names.add(format!("$jscomp$async$arguments${}", o.id).as_bytes());
                p.ast.set_string(n, s);
                p.set_constant(n);
                o.arguments = true;
            }
            THIS => {
                o.this = Some(p.color(n));
                let new = p.new_name(&format!("$jscomp$async$this${}", o.id), p.color(n));
                p.ast.replace(n, new);
            }
            SUPER => {
                let get = p.ast.parent(n);
                let around = p.ast.parent(get);
                if p.ast.token(get) != GETPROP || p.ast.is_lvalue(get) || p.ast.token(around) == TAGGED_TEMPLATELIT {
                    p.unsupported(n, "this use of super in an async function");
                }
                let name = p.ast.string(get);
                let i = o.supers.iter().position(|s| s.0 == name).unwrap_or_else(|| {
                    let text = String::from_utf8_lossy(p.ast.names.get(name)).into_owned();
                    let f = format!("$jscomp$async$super$get${}${text}", p.unique_id(n));
                    o.supers.push((name, get, f));
                    o.supers.len() - 1
                });
                let (_, first, f) = &o.supers[i];
                let color = p.color(*first);
                let callee = p.new_name(f, Color::TOP_OBJECT);
                let mut new = p.call(callee, color, &[]);
                if p.ast.token(around) == CALL && p.ast.first(around) == get {
                    new = p.get(new, "call", Color::UNKNOWN);
                    let mut class = o.root;
                    while p.ast.token(class) != CLASS {
                        class = p.ast.parent(class);
                    }
                    let c = p.instance_color(p.color(class));
                    let this = p.new_name(&format!("$jscomp$async$this${}", o.id), c);
                    p.at(this, get);
                    p.ast.insert_after(this, get);
                    o.this = Some(c);
                }
                p.at_tree(new, get);
                p.ast.replace(get, new);
            }
            AWAIT => {
                let value = p.take_first(n);
                let new = p.colored(YIELD, p.color(n), &[value]);
                p.ast.replace(n, new);
            }
            _ => {}
        }
    }

    fn convert(&mut self, n: Node, f: usize) {
        let p = &mut *self.p;
        let f = &self.functions[f];
        p.ast.set(n, flag::ASYNC_FN, false);
        let body = p.ast.last(n);
        let new = p.node(BLOCK, &[]);
        p.ast.replace(body, new);
        if let Some(c) = f.this {
            let this = p.colored(THIS, c, &[]);
            let var = p.new_variable(CONST, &format!("$jscomp$async$this${}", f.id), this);
            p.ast.add_back(new, var);
        }
        if f.arguments {
            let value = classes::arguments(p);
            let var = p.new_variable(CONST, &format!("$jscomp$async$arguments${}", f.id), value);
            p.ast.add_back(new, var);
        }
        for (_, first, name) in &f.supers {
            let get = p.copy_tree(*first);
            let back = p.node(RETURN, &[get]);
            let (none, parameters) = (p.ast.make_string(NAME, Str(0)), p.node(PARAM_LIST, &[]));
            let body = p.node(BLOCK, &[back]);
            let arrow = p.colored(FUNCTION, Color::TOP_OBJECT, &[none, parameters, body]);
            p.ast.set(arrow, flag::ARROW_FN, true);
            let var = p.new_variable(CONST, name, arrow);
            p.ast.add_back(new, var);
            self.files.add(self.script, feature::ARROW);
        }
        let parameters = p.node(PARAM_LIST, &[]);
        let generator = p.function(parameters, body, Color::TOP_OBJECT);
        p.ast.set(generator, flag::GENERATOR_FN, true);
        let callee = p.library("asyncExecutePromiseGeneratorFunction");
        let c = p.colors.native(standard::PROMISE);
        let call = p.call(callee, c, &[generator]);
        p.ast.set(call, flag::FREE_CALL, true);
        let back = p.node(RETURN, &[call]);
        p.ast.add_back(new, back);
        // `replace` gave the block the place of the body already.
        p.missing_at(new, body);
        self.files.add(self.script, feature::GENERATOR);
    }
}
