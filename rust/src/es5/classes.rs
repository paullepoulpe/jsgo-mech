//! Classes: Es6NormalizeClasses, Es6ConvertSuper, Es6RewriteClass, Es6ConvertSuperConstructorCalls.
//! Not in it: private members.
use super::{Files, feature, getters, wrap};
use crate::colors::Color;
use crate::decompose::{self, Decomposer, Kind};
use crate::globals::Globals;
use crate::jsdoc::bit;
use crate::names::Str;
use crate::node::{Node, flag};
use crate::program::Program;
use crate::token::Token::{self, *};
use rustc_hash::FxHashSet;

/// isEs6ConstructorMemberFunctionDef.
pub fn is_constructor(p: &Program, member: Node) -> bool {
    let a = &p.ast;
    a.token(member) == MEMBER_FUNCTION_DEF
        && a.token(a.parent(member)) == CLASS_MEMBERS
        && !a.has(member, flag::STATIC_MEMBER)
        && a.names.get(a.string(member)) == b"constructor"
}

fn constructor_of(p: &Program, class: Node) -> Option<Node> {
    p.ast.children(p.ast.last(class)).find(|&m| is_constructor(p, m))
}

fn is_interface(p: &Program, class: Node) -> bool {
    p.ast.best_doc(class).is_some_and(|d| p.ast.docs.has(d, bit::INTERFACE))
}

struct Class {
    /// The name between `class` and `{`, or null.
    inner: Node,
    /// What the class is called outside of it.
    name: Node,
    super_name: Node,
    extract: bool,
    extract_super: bool,
    super_calls: Vec<Node>,
}

pub fn normalize(p: &mut Program, files: &mut Files) {
    for s in files.with(feature::CLASSES) {
        Normalize { p, files, script: s, classes: vec![], decomposer: Decomposer::default() }.visit(s, false);
    }
}

struct Normalize<'a> {
    p: &'a mut Program,
    files: &'a mut Files,
    script: Node,
    classes: Vec<Class>,
    decomposer: Decomposer,
}

impl Normalize<'_> {
    /// `is_static`: `this` is the class, as in a static block and in the value of a static field.
    fn visit(&mut self, n: Node, is_static: bool) {
        let a = &self.p.ast;
        match a.token(n) {
            CLASS => return self.class(n, is_static),
            NAME => self.name(n),
            THIS if is_static => {
                let new = self.reference();
                self.p.at_tree(new, n);
                return self.p.ast.replace(n, new);
            }
            SUPER if a.token(a.parent(n)) == CALL && a.first(a.parent(n)) == n => {
                let call = a.parent(n);
                self.classes.last_mut().expect("a class").super_calls.push(call);
            }
            _ => {}
        }
        let is_static = is_static && (self.p.ast.token(n) != FUNCTION || self.p.ast.has(n, flag::ARROW_FN));
        self.children(n, is_static);
    }
    fn children(&mut self, n: Node, is_static: bool) {
        let mut c = self.p.ast.first(n);
        while !c.is_null() {
            let next = self.p.ast.next(c);
            self.visit(c, is_static);
            c = next;
        }
    }
    /// maybeUpdateClassSelfRef.
    fn name(&mut self, n: Node) {
        let a = &self.p.ast;
        let s = a.string(n);
        let same = |c: &&Class| {
            !c.inner.is_null() && c.inner != n && a.string(c.inner) == s && !a.is_name_of(c.name, a.string(c.inner))
        };
        if let Some(c) = self.classes.iter().rev().find(same) {
            let is_name = a.token(c.name) == NAME;
            let new = if is_name { self.p.copy(c.name) } else { self.p.copy_tree(c.name) };
            self.p.at(new, n);
            self.p.ast.replace(n, new);
        }
    }
    fn reference(&mut self) -> Node {
        let name = self.classes.last().expect("a class").name;
        if self.p.ast.token(name) == NAME { self.p.copy(name) } else { self.p.copy_tree(name) }
    }

    /// canExtractExtendsSimply.
    fn is_simple(&self, n: Node) -> bool {
        let a = &self.p.ast;
        let (s, parent) = (a.enclosing_statement(n), a.parent(n));
        s == n
            || (a.is_name_declaration(s) && a.token(parent) == NAME && a.first(s) == parent)
            || (a.is_expr_assign(s)
                && a.first(s) == parent
                && a.second(parent) == n
                && !self.p.effects().may_have(a.first(parent)))
    }

    fn class(&mut self, n: Node, is_static: bool) {
        let p = &mut *self.p;
        let a = &p.ast;
        let parent = a.parent(n);
        let (inner, extends) = (a.first(n), a.second(n));
        let extract_super = a.token(extends) != EMPTY && !a.is_qualified_name(extends);
        let known = a.is_declaration(n)
            || a.token(parent) == NAME
            || (a.token(parent) == ASSIGN
                && a.is_qualified_name(a.first(parent))
                && a.token(a.parent(parent)) == EXPR_RESULT);
        let mut super_name = if a.token(extends) == EMPTY { Node::NULL } else { extends };
        if extract_super {
            let name = format!("$jscomp$classExtends${}", p.unique_id(n));
            super_name = p.new_name(&name, p.color(extends));
        }
        let extract = !known || (extract_super && !self.is_simple(n));
        let p = &mut *self.p;
        let name = if extract {
            let name = format!("$jscomp$classDecl${}", p.unique_id(n));
            p.new_name(&name, p.color(n))
        } else if p.ast.is_declaration(n) {
            inner
        } else if p.ast.token(parent) == ASSIGN {
            p.ast.first(parent)
        } else {
            parent
        };
        let inner = if p.ast.token(inner) == NAME { inner } else { Node::NULL };
        self.classes.push(Class { inner, name, super_name, extract, extract_super, super_calls: vec![] });
        self.visit(self.p.ast.first(n), is_static);
        self.visit(self.p.ast.second(n), is_static);
        self.members(self.p.ast.last(n));
        self.leave(n);
    }

    fn members(&mut self, members: Node) {
        let mut m = self.p.ast.first(members);
        while !m.is_null() {
            let a = &self.p.ast;
            let next = a.next(m);
            if a.has(m, flag::PRIVATE_IDENTIFIER) {
                self.p.unsupported(m, "a private member");
            }
            let of_class = a.has(m, flag::STATIC_MEMBER);
            match a.token(m) {
                BLOCK => self.children(m, true),
                MEMBER_FIELD_DEF => self.children(m, of_class),
                COMPUTED_FIELD_DEF => {
                    let value = a.second(m);
                    self.visit(a.first(m), false);
                    if !value.is_null() {
                        self.visit(value, of_class);
                    }
                }
                _ => self.children(m, false),
            }
            m = next;
        }
    }

    fn leave(&mut self, n: Node) {
        if self.classes.last().expect("a class").extract_super {
            if !self.is_simple(n) {
                self.into_function(n);
            }
            self.extract_super(n);
        }
        let (extract, inner) = (self.classes.last().expect("a class").extract, self.classes.last().expect("a class").inner);
        if extract {
            if self.decomposer.can_expose(self.p, n) != Kind::Movable {
                self.into_function(n);
            }
            self.extract(n);
        }
        let p = &mut *self.p;
        let place = p.ast.enclosing_statement(n);
        if !inner.is_null() && matches!(p.ast.token(p.ast.parent(n)), NAME | ASSIGN) {
            let empty = p.ast.make(EMPTY);
            p.ast.replace(p.ast.first(n), empty);
        }
        let all: Vec<Node> = p.ast.children(p.ast.last(n)).collect();
        for &m in &all {
            if matches!(p.ast.token(m), COMPUTED_PROP | COMPUTED_FIELD_DEF) && decompose::can_change(&p.ast, p.ast.first(m), &|n| decompose::is_known_constant(&p.ast, n)) {
                let name = format!("$jscomp$compField${}", p.unique_id(m));
                let e = p.take_first(m);
                let var = p.new_variable(VAR, &name, e);
                p.missing_at(var, n);
                let name = p.copy(p.ast.first(var));
                p.add_front(m, name);
                p.ast.insert_before(var, place);
            }
        }
        let is = |p: &Program, m: Node, of_class: bool| {
            let field = matches!(p.ast.token(m), MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF);
            (field && p.ast.has(m, flag::STATIC_MEMBER) == of_class) || (of_class && p.ast.token(m) == BLOCK)
        };
        let fields: Vec<_> = all.iter().copied().filter(|&m| is(p, m, false)).collect();
        if !fields.is_empty() {
            self.instance_fields(n, fields);
        }
        let p = &mut *self.p;
        let fields: Vec<_> = all.iter().copied().filter(|&m| is(p, m, true)).collect();
        if !fields.is_empty() {
            self.static_fields(n, fields, place);
        }
        self.classes.pop();
    }

    /// pushDownNodeIntoNewIife.
    fn into_function(&mut self, n: Node) {
        let p = &mut *self.p;
        wrap(p, n, |p, n| {
            let back = p.node(RETURN, &[n]);
            p.at(back, n);
            let (name, parameters) = (p.ast.make_string(NAME, Str(0)), p.node(PARAM_LIST, &[]));
            let body = p.node(BLOCK, &[back]);
            let f = p.colored(FUNCTION, Color::UNKNOWN, &[name, parameters, body]);
            p.ast.set(f, flag::ARROW_FN, true);
            let call = p.call(f, Color::UNKNOWN, &[]);
            p.missing_at(call, n)
        });
        self.files.add(self.script, feature::ARROW);
    }

    fn extract_super(&mut self, n: Node) {
        let name = self.classes.last().expect("a class").super_name;
        let p = &mut *self.p;
        let place = p.ast.enclosing_statement(n);
        let old = p.ast.second(n);
        if p.ast.token(old) == CLASS && p.ast.token(p.ast.first(old)) == NAME {
            let empty = p.ast.make(EMPTY);
            p.ast.replace(p.ast.first(old), empty);
        }
        p.ast.replace(old, name);
        let copy = p.copy(name);
        let alias = p.declaration(CONST, copy, old);
        p.at(alias, old);
        p.ast.insert_before(alias, place);
    }

    fn extract(&mut self, n: Node) {
        let outer = self.reference();
        let p = &mut *self.p;
        let parent = p.ast.parent(n);
        let doc = p.ast.best_doc(n);
        let s = p.ast.enclosing_statement(parent);
        let here = p.copy_tree(outer);
        p.ast.replace(n, here);
        let new = p.declaration(CONST, outer, n);
        p.missing_at(new, n);
        p.set_doc(new, doc);
        p.ast.insert_before(new, s);
        let a = &p.ast;
        let holder = if a.is_name_declaration(s) && a.has_one_child(s) && a.first(s) == parent {
            s
        } else if a.is_expr_assign(s) && a.is_qualified_name(a.first(a.first(s))) && a.second(a.first(s)) == here {
            a.first(s)
        } else {
            return;
        };
        let d = p.ast.docs.with_constructor(p.ast.doc(holder));
        p.ast.set_doc(holder, d);
    }

    /// rewriteInstanceMembers: the fields are set in the constructor.
    fn instance_fields(&mut self, class: Node, fields: Vec<Node>) {
        synthesize_constructor(self.p, self.files, self.script, class);
        let p = &mut *self.p;
        let f = p.ast.first(constructor_of(p, class).expect("a constructor"));
        let body = p.ast.last(f);
        let calls = &self.classes.last().expect("a class").super_calls;
        let hole = p.ast.make(EMPTY);
        let is_super = |s| p.ast.is_expr_call(s) && p.ast.token(p.ast.first(p.ast.first(s))) == SUPER;
        if let &[call] = &calls[..] {
            if p.ast.token(p.ast.parent(call)) != EXPR_RESULT {
                self.decomposer.expose(p, call);
                self.decomposer.move_out(p, call);
            }
            let s = p.ast.enclosing_statement(call);
            p.ast.insert_after(hole, s);
        } else {
            let first = p.ast.children(body).find(|&s| is_super(s));
            match first {
                Some(s) => p.ast.insert_after(hole, s),
                None => p.add_after_functions(body, hole),
            }
        }
        let color = p.instance_color(p.color(class));
        for m in fields {
            let this = p.colored(THIS, color, &[]);
            let s = field(p, this, m);
            p.ast.insert_before(s, hole);
        }
        let parameters = p.ast.second(f);
        if p.ast.token(p.ast.second(class)) == EMPTY && uses_this(p, parameters) {
            self.move_defaults(parameters, hole);
        }
        self.p.ast.detach(hole);
    }

    /// moveConstructorParamDefaultsAfterFields.
    fn move_defaults(&mut self, parameters: Node, hole: Node) {
        let p = &mut *self.p;
        let all: Vec<Node> = p.ast.children(parameters).collect();
        for param in all {
            let a = &p.ast;
            let s;
            if a.token(param) == DEFAULT_VALUE {
                let to = p.take_first(param);
                let value = p.take_first(param);
                let doc = p.ast.doc(to);
                p.ast.clear_doc(to);
                let new = if p.ast.token(to) == NAME {
                    let same = p.copy(to);
                    let value = p.default_value(same, value);
                    let same = p.copy(to);
                    let set = p.assign(same, value);
                    s = p.statement(set);
                    to
                } else {
                    let name = format!("$jscomp$tmp${}", p.unique_id(hole));
                    let new = p.new_name(&name, p.color(to));
                    let same = p.copy(new);
                    let value = p.default_value(same, value);
                    s = p.declaration(LET, to, value);
                    new
                };
                p.missing_at(s, param);
                p.ast.replace(param, new);
                p.set_doc(new, doc);
            } else {
                let to = if a.token(param) == ITER_REST { a.first(param) } else { param };
                if !a.is_destructuring(to) {
                    continue;
                }
                let doc = a.doc(to);
                p.ast.clear_doc(to);
                let name = format!("$jscomp$tmp${}", p.unique_id(hole));
                let new = p.new_name(&name, p.color(to));
                p.ast.replace(to, new);
                p.set_doc(new, doc);
                let same = p.copy(new);
                s = p.declaration(LET, to, same);
                p.missing_at(s, param);
            }
            p.ast.insert_before(s, hole);
        }
    }

    fn static_fields(&mut self, class: Node, fields: Vec<Node>, place: Node) {
        let all = self.p.ast.make(BLOCK);
        for m in fields {
            let name = self.reference();
            let p = &mut *self.p;
            p.at_tree(name, m);
            if p.ast.token(m) == BLOCK {
                p.ast.detach(m);
                if !p.ast.first(m).is_null() {
                    p.ast.add_back(all, m);
                }
            } else {
                let s = field(p, name, m);
                p.ast.add_back(all, s);
            }
        }
        let p = &mut *self.p;
        if !uses_super(p, all) {
            loop {
                let s = p.ast.last(all);
                if s.is_null() {
                    return;
                }
                p.ast.detach(s);
                p.ast.insert_after(s, place);
            }
        }
        let name = format!("$jscomp$staticInit${}", p.unique_id(class));
        let name = p.ast.names.add(name.as_bytes());
        let body = p.node(BLOCK, &[]);
        p.ast.move_children(all, body);
        let member = new_method(p, name, Color::TOP_OBJECT, body);
        p.ast.set(member, flag::STATIC_MEMBER, true);
        let members = p.ast.last(class);
        p.missing_at(member, members);
        p.ast.add_back(members, member);
        let owner = self.reference();
        let p = &mut *self.p;
        let f = p.get_prop(owner, name, Color::TOP_OBJECT);
        let call = p.call(f, Color::NULL_OR_VOID, &[]);
        p.missing_at(call, members);
        let s = p.statement(call);
        p.ast.insert_after(s, place);
        self.files.add(self.script, feature::LATE);
    }
}

/// `name(){body}`.
fn new_method(p: &mut Program, name: Str, color: Color, body: Node) -> Node {
    let (f_name, parameters) = (p.ast.make_string(NAME, Str(0)), p.node(PARAM_LIST, &[]));
    let f = p.colored(FUNCTION, color, &[f_name, parameters, body]);
    let m = p.ast.make_string(MEMBER_FUNCTION_DEF, name);
    p.ast.add_back(m, f);
    p.set_color(m, color);
    m
}

/// The statement that sets a field of `owner`. The field is gone after it.
fn field(p: &mut Program, owner: Node, m: Node) -> Node {
    p.ast.detach(m);
    let key = if p.ast.token(m) == COMPUTED_FIELD_DEF { p.take_first(m) } else { Node::NULL };
    let mut value = p.take_first(m);
    if value.is_null() {
        value = p.undefined();
    }
    let proto = |n| p.ast.names.get(p.ast.string(n)) == b"__proto__";
    let e = if key.is_null() && proto(m) || !key.is_null() && p.ast.token(key) == STRINGLIT && proto(key) {
        p.unsupported(m, "a field with the name __proto__")
    } else {
        let to = if key.is_null() {
            p.get_prop(owner, p.ast.string(m), p.color(m))
        } else {
            p.colored(GETELEM, Color::UNKNOWN, &[owner, key])
        };
        p.assign(to, value)
    };
    let s = p.statement(e);
    p.set_doc(e, p.ast.doc(m));
    p.missing_at(s, m)
}

/// Whether `this` or `super` is in it, not looking into functions with their own.
fn uses_this(p: &Program, n: Node) -> bool {
    let a = &p.ast;
    matches!(a.token(n), THIS | SUPER)
        || a.children(n).any(|c| (a.token(c) != FUNCTION || a.has(c, flag::ARROW_FN)) && uses_this(p, c))
}
fn uses_super(p: &Program, n: Node) -> bool {
    let a = &p.ast;
    let own = |c| a.token(c) == CLASS || (a.token(c) == FUNCTION && !a.has(c, flag::ARROW_FN));
    a.token(n) == SUPER || (!own(n) && a.children(n).any(|c| uses_super(p, c)))
}

/// SynthesizeExplicitConstructors.
fn synthesize_constructor(p: &mut Program, files: &mut Files, script: Node, class: Node) {
    if constructor_of(p, class).is_some() {
        return;
    }
    let color = p.color(class);
    let name = p.ast.names.add(b"constructor");
    let extends = p.ast.second(class);
    let body = p.node(BLOCK, &[]);
    let member = new_method(p, name, color, body);
    if p.ast.token(extends) != EMPTY {
        // Java makes this one another way, and then the name has a color.
        p.set_color(p.ast.first(p.ast.first(member)), color);
        if p.ast.parent(script) == p.js && !is_interface(p, class) {
            let arguments = arguments(p);
            let all = p.node(ITER_SPREAD, &[arguments]);
            let callee = p.colored(SUPER, p.color(extends), &[]);
            let c = p.instance_color(color);
            let call = p.call(callee, c, &[all]);
            let s = p.node(EXPR_RESULT, &[call]);
            p.ast.add_back(body, s);
            files.add(script, feature::SUPERS | feature::SPREAD);
        }
    }
    p.missing_at(member, class);
    p.add_front(p.ast.last(class), member);
    files.add(script, feature::LATE);
}

/// createArgumentsReference.
pub fn arguments(p: &mut Program) -> Node {
    let c = p.colors.native(crate::colors::standard::ARGUMENTS);
    let s = p.ast.names.add(b"arguments");
    p.name(s, c)
}

/// Es6ConvertSuper.
pub fn convert_super(p: &mut Program, files: &mut Files) {
    let mut has_getter: Option<FxHashSet<Str>> = None;
    for s in files.with(feature::SUPERS | feature::CLASSES) {
        super_in(p, files, s, s, &mut has_getter);
    }
}

fn super_in(p: &mut Program, files: &mut Files, script: Node, n: Node, getters: &mut Option<FxHashSet<Str>>) {
    let mut c = p.ast.first(n);
    while !c.is_null() {
        let next = p.ast.next(c);
        super_in(p, files, script, c, getters);
        c = next;
    }
    match p.ast.token(n) {
        CLASS => synthesize_constructor(p, files, script, n),
        SUPER => convert_one_super(p, n, getters),
        _ => {}
    }
}

fn convert_one_super(p: &mut Program, n: Node, has_getter: &mut Option<FxHashSet<Str>>) {
    let a = &p.ast;
    let parent = a.parent(n);
    let is_member = matches!(a.token(parent), GETPROP | GETELEM) && a.first(parent) == n;
    let mut member = if is_member { a.parent(parent) } else { parent };
    while !member.is_null() && !matches!(a.token(member), MEMBER_FUNCTION_DEF | GETTER_DEF | SETTER_DEF | COMPUTED_PROP) {
        member = a.parent(member);
    }
    if member.is_null() || a.token(a.parent(member)) == OBJECTLIT || !(is_member || a.token(parent) == CALL) {
        p.unsupported(n, "this use of super");
    }
    let class = a.grandparent(member);
    let extends = a.second(class);
    if !a.is_qualified_name(extends) {
        return;
    }
    if a.token(parent) == CALL {
        if p.ast.parent(p.ast.script_of(n)) == p.externs || is_interface(p, class) {
            p.ast.detach(p.ast.enclosing_statement(n));
        }
        return;
    }
    let of_class = a.has(member, flag::STATIC_MEMBER);
    let call = a.parent(parent);
    let is_call = a.token(call) == CALL && a.first(call) == parent;
    if !is_call && a.is_lvalue(parent) {
        p.unsupported(n, "an assignment to a property of super");
    }
    let no_collapse = |p: &mut Program| {
        if of_class {
            let d = p.ast.docs.with_bits(p.ast.doc(member), bit::NOCOLLAPSE);
            p.ast.set_doc(member, d);
        }
    };
    let owner = p.copy_tree(extends);
    let new = if of_class { owner } else { p.prototype_of(owner) };
    p.at_tree(new, n);
    let this_color = if of_class { p.color(class) } else { p.instance_color(p.color(class)) };
    if is_call {
        p.ast.replace(n, new);
        p.ast.detach(parent);
        let f = p.get(parent, "call", Color::UNKNOWN);
        p.add_front(call, f);
        let this = p.colored(THIS, this_color, &[]);
        p.ast.insert_after(this, f);
        if !of_class {
            p.ast.set(call, flag::FREE_CALL, false);
        }
        p.missing_at(call, parent);
        no_collapse(p);
        return;
    }
    if p.ast.token(parent) == GETPROP {
        let property = p.ast.string(parent);
        if has_getter.get_or_insert_with(|| getters(p)).contains(&property) {
            let reflect = p.new_name("Reflect", Color::UNKNOWN);
            p.set_constant(reflect);
            let f = p.get(reflect, "get", Color::UNKNOWN);
            let rename = p.new_name("JSCompiler_renameProperty", Color::UNKNOWN);
            let name = p.string(property);
            let owner = p.copy_tree(extends);
            p.at_tree(owner, n);
            let key = p.call(rename, Color::STRING, &[name, owner]);
            let this = p.colored(THIS, p.color(class), &[]);
            let call = p.call(f, p.color(parent), &[new, key, this]);
            p.missing_at(call, parent);
            p.ast.replace(parent, call);
            return no_collapse(p);
        }
    }
    p.ast.replace(n, new);
}

/// Es6RewriteClass.
pub fn convert(p: &mut Program, files: &Files) {
    for s in files.with(feature::CLASSES) {
        classes_in(p, s);
    }
    let js: Vec<_> = files.with(feature::SUPERS).into_iter().filter(|&s| p.ast.parent(s) == p.js).collect();
    let mut calls = SuperCalls { globals: None, found: vec![] };
    for s in js {
        calls.visit(p, s);
    }
}

fn classes_in(p: &mut Program, n: Node) {
    let mut c = p.ast.first(n);
    while !c.is_null() {
        let next = p.ast.next(c);
        classes_in(p, c);
        c = next;
    }
    if p.ast.token(n) == CLASS {
        Convert::class(p, n);
    }
}

struct Convert {
    /// The last statement of the class.
    last: Node,
    full_name: Node,
    prototype: Node,
    /// The accessors that go into the next call of defineProperties, of the prototype and of the class.
    accessors: [Node; 2],
    declared: Vec<(Str, bool, Color)>,
}

impl Convert {
    fn class(p: &mut Program, n: Node) {
        let a = &p.ast;
        let parent = a.parent(n);
        let (name, extends) = (a.first(n), a.second(n));
        let is_declaration = a.is_declaration(n);
        let last = a.enclosing_statement(n);
        let full_name = match a.token(parent) {
            _ if is_declaration => name,
            ASSIGN if a.token(a.parent(parent)) == EXPR_RESULT && a.is_qualified_name(a.first(parent)) => a.first(parent),
            NAME => p.copy(parent),
            _ => p.unsupported(n, "a class at this place"),
        };
        let owner = p.copy_tree(full_name);
        let prototype = p.prototype_of(owner);
        let mut x = Convert { last, full_name, prototype, accessors: [Node::NULL; 2], declared: vec![] };
        let mut constructor = Node::NULL;
        let members: Vec<Node> = p.ast.children(p.ast.last(n)).collect();
        for m in members {
            match p.ast.token(m) {
                COMPUTED_PROP if p.ast.flags(m) & (flag::COMPUTED_PROP_GETTER | flag::COMPUTED_PROP_SETTER) != 0 => {
                    x.computed_accessor(p, m)
                }
                GETTER_DEF | SETTER_DEF => x.accessor(p, m),
                EMPTY => {}
                _ if is_constructor(p, m) => {
                    constructor = p.take_first(m);
                    p.set_color(constructor, p.color(n));
                    if is_declaration {
                        let new = p.copy(name);
                        p.ast.replace(p.ast.first(constructor), new);
                    }
                }
                _ => x.method(p, m),
            }
        }
        x.flush(p, 0, n);
        x.flush(p, 1, n);
        let doc = p.ast.best_doc(n);
        let doc = p.ast.docs.with_constructor(doc);
        let mut at = p.ast.enclosing_statement(n);
        if p.ast.token(extends) != EMPTY && p.is_in_js(n) {
            let f = p.library("inherits");
            let (child, parent) = (p.copy_tree(full_name), p.copy_tree(extends));
            let call = p.call(f, Color::NULL_OR_VOID, &[child, parent]);
            let s = p.node(EXPR_RESULT, &[call]);
            p.missing_at(s, extends);
            p.ast.insert_after(s, at);
        }
        for (property, quoted, color) in std::mem::take(&mut x.declared) {
            let owner = p.copy_tree(full_name);
            let e = if quoted {
                let key = p.string(property);
                p.colored(GETELEM, Color::UNKNOWN, &[owner, key])
            } else {
                p.get_prop(owner, property, color)
            };
            let d = p.ast.docs.of_bits(bit::NOCOLLAPSE);
            p.ast.set_doc(e, d);
            let s = p.statement(e);
            p.missing_at(s, name);
            p.ast.insert_after(s, at);
            at = s;
        }
        if is_declaration {
            p.ast.set_string(p.ast.first(constructor), Str(0));
            let new = p.copy(name);
            let var = p.declaration(LET, new, constructor);
            p.missing_at(var, n);
            p.ast.replace(n, var);
            p.ast.set_doc(var, doc);
        } else {
            p.ast.replace(n, constructor);
            let holder = if p.ast.token(parent) == NAME { p.ast.parent(parent) } else { parent };
            p.ast.set_doc(holder, doc);
        }
    }

    fn insert(&mut self, p: &mut Program, s: Node) {
        p.ast.insert_after(s, self.last);
        self.last = s;
    }

    fn method(&mut self, p: &mut Program, m: Node) {
        let of_class = p.ast.has(m, flag::STATIC_MEMBER);
        self.flush(p, of_class as usize, m);
        let owner = p.copy_tree(if of_class { self.full_name } else { self.prototype });
        let f = p.ast.last(m);
        let to = if p.ast.token(m) == COMPUTED_PROP {
            let key = p.take_first(m);
            let to = p.colored(GETELEM, Color::UNKNOWN, &[owner, key]);
            p.missing_at(to, m)
        } else {
            let to = p.get_prop(owner, p.ast.string(m), p.color(m));
            p.at_tree(to, p.ast.first(f))
        };
        p.ast.detach(f);
        let set = p.assign(to, f);
        p.at(set, f);
        let mut doc = p.ast.doc(m);
        if of_class && p.ast.children(f).skip(1).any(|c| uses_this(p, c)) {
            doc = Some(p.ast.docs.with_this(doc));
        }
        p.set_doc(set, doc);
        let s = p.statement(set);
        self.insert(p, s);
    }

    fn define(p: &mut Program, method: &'static str) -> Node {
        let n = p.standard(method);
        let object = p.ast.first(n);
        let global = p.library("global");
        let new = p.get(global, "Object", p.color(object));
        p.ast.replace(object, new);
        n
    }

    fn descriptor(p: &mut Program) -> Node {
        let all = ["configurable", "enumerable"].map(|k| {
            let v = p.boolean(true);
            let k = p.ast.names.add(k.as_bytes());
            p.key(k, v)
        });
        p.colored(OBJECTLIT, Color::TOP_OBJECT, &all)
    }

    fn flush(&mut self, p: &mut Program, of_class: usize, place: Node) {
        let all = std::mem::replace(&mut self.accessors[of_class], Node::NULL);
        if all.is_null() {
            return;
        }
        let owner = p.copy_tree(if of_class == 1 { self.full_name } else { self.prototype });
        let f = Self::define(p, "Object.defineProperties");
        let call = p.call(f, p.color(owner), &[owner, all]);
        let s = p.node(EXPR_RESULT, &[call]);
        p.missing_at(s, place);
        self.insert(p, s);
    }

    /// addToDefinePropertiesObject.
    fn accessor(&mut self, p: &mut Program, m: Node) {
        let of_class = p.ast.has(m, flag::STATIC_MEMBER) as usize;
        let name = p.ast.string(m);
        let kind = p.ast.names.add(if p.ast.token(m) == GETTER_DEF { b"get" } else { b"set" });
        let find = |p: &Program, object: Node, name: Str| {
            let has = |&c: &Node| p.ast.token(c) != COMPUTED_PROP && p.ast.string(c) == name;
            if object.is_null() { None } else { p.ast.children(object).find(has) }
        };
        let mut property = find(p, self.accessors[of_class], name).map(|k| p.ast.first(k));
        if property.is_some_and(|d| find(p, d, kind).is_some()) {
            self.flush(p, of_class, m);
            property = None;
        }
        if self.accessors[of_class].is_null() {
            self.accessors[of_class] = p.colored(OBJECTLIT, p.color(self.full_name), &[]);
        }
        let d = property.unwrap_or_else(|| {
            if p.ast.names.get(name) == b"__proto__" {
                p.unsupported(m, "an accessor with the name __proto__");
            }
            let d = Self::descriptor(p);
            let k = p.key(name, d);
            p.ast.set(k, flag::QUOTED, p.ast.has(m, flag::QUOTED));
            p.ast.add_back(self.accessors[of_class], k);
            d
        });
        let f = p.ast.last(m);
        let doc = p.ast.best_doc(f);
        p.ast.detach(f);
        let k = p.key(kind, f);
        p.set_doc(k, doc);
        p.ast.add_back(d, k);
        p.missing_at(d, m);
        if of_class == 1 {
            let e = (name, p.ast.has(m, flag::QUOTED), p.color(m));
            match self.declared.iter_mut().find(|d| d.0 == name) {
                Some(d) => *d = e,
                None => self.declared.push(e),
            }
        }
    }

    /// extractComputedProperty.
    fn computed_accessor(&mut self, p: &mut Program, m: Node) {
        let of_class = p.ast.has(m, flag::STATIC_MEMBER);
        p.ast.detach(m);
        self.flush(p, of_class as usize, m);
        let owner = p.copy_tree(if of_class { self.full_name } else { self.prototype });
        let (key, f) = (p.take_first(m), p.take_first(m));
        let d = Self::descriptor(p);
        let kind = p.ast.names.add(if p.ast.has(m, flag::COMPUTED_PROP_GETTER) { b"get" } else { b"set" });
        let k = p.key(kind, f);
        p.ast.add_back(d, k);
        let f = Self::define(p, "Object.defineProperty");
        let call = p.call(f, p.color(owner), &[owner, key, d]);
        let s = p.node(EXPR_RESULT, &[call]);
        p.missing_at(s, m);
        self.insert(p, s);
    }
}

/// Es6ConvertSuperConstructorCalls.
struct SuperCalls {
    globals: Option<Globals>,
    /// The calls in each of the functions around.
    found: Vec<Vec<Node>>,
}

impl SuperCalls {
    fn visit(&mut self, p: &mut Program, n: Node) {
        let is_function = p.ast.token(n) == FUNCTION;
        if is_function {
            self.found.push(vec![]);
        }
        if p.ast.token(n) == SUPER {
            let call = p.ast.parent(n);
            if p.ast.token(call) != CALL {
                p.unsupported(n, "super without a class that it extends");
            }
            self.found.last_mut().expect("a constructor").push(call);
        }
        let mut c = p.ast.first(n);
        while !c.is_null() {
            let next = p.ast.next(c);
            self.visit(p, c);
            c = next;
        }
        if is_function {
            let calls = self.found.pop().expect("a function");
            if !calls.is_empty() {
                self.constructor(p, n, calls);
            }
        }
    }

    fn constructor(&mut self, p: &mut Program, f: Node, calls: Vec<Node>) {
        let this_name = format!("$jscomp$super$this${}", p.unique_id(f));
        // The call of $jscomp.inherits that comes after the class says what it extends.
        let a = &mut p.ast;
        let parent = a.parent(f);
        let class = match a.token(parent) {
            NAME => a.string(parent),
            ASSIGN => {
                let to = a.first(parent);
                a.qualified_name(to)
            }
            _ => a.string(a.first(f)),
        };
        let mut s = a.next(a.enclosing_statement(f));
        let extends = loop {
            assert!(!s.is_null(), "no call of $jscomp.inherits");
            let call = p.ast.first(s);
            if p.ast.is_expr_call(s) && p.is_library(p.ast.first(call), "inherits") {
                let (_, child) = (p.ast.first(call), p.ast.second(call));
                if p.ast.qualified_name(child) == class {
                    break p.ast.next(child);
                }
            }
            s = p.ast.next(s);
        };
        let name = p.ast.qualified_name(extends);
        let this = p.instance_color(p.color(f));
        let text = p.ast.names.get(name).to_vec();
        let globals = self.globals.get_or_insert_with(|| Globals::new(&mut p.ast, p.root, true));
        let g = globals.find(&mut p.ast.names, name);
        let in_sources = g != 0
            && globals.refs_of(g).any(|r| {
                let r = globals.at(r);
                r.what.is_set() && p.is_in_js(r.node)
            });
        let native = !in_sources && p.ast.token(extends) == NAME;
        if native && text == b"Object" {
            for call in calls {
                self.only_this(p, call, this);
            }
        } else if native && is_native_error(&text) {
            for call in calls {
                self.error(p, call, extends, this);
            }
        } else if native && is_native(&text) {
            construct(p, f, &calls, extends, this, &this_name);
        } else if self.returns_nothing(p, g) {
            for call in calls {
                let color = Color::NULL_OR_VOID;
                let s = p.ast.parent(call);
                let is_statement = p.ast.has_one_child(s) && p.ast.is_statement(s);
                wrap(p, call, |p, call| {
                    let new = plain_call(p, extends, call, this, color);
                    if is_statement {
                        return new;
                    }
                    let this = p.colored(THIS, this, &[]);
                    let new = p.comma(new, this);
                    p.missing_at(new, call)
                });
            }
        } else {
            keep_result(p, f, &calls, extends, this, &this_name);
        }
    }

    fn only_this(&mut self, p: &mut Program, call: Node, color: Color) {
        wrap(p, call, |p, call| {
            p.take_first(call);
            let mut new = p.colored(THIS, color, &[]);
            p.at(new, call);
            let mut kept = Node::NULL;
            loop {
                let mut x = p.take_first(call);
                if x.is_null() {
                    break;
                }
                if p.ast.token(x) == ITER_SPREAD {
                    x = p.take_first(x);
                }
                if p.effects().may_have(x) {
                    kept = if kept.is_null() { x } else { p.comma(kept, x) };
                    p.missing_at(kept, call);
                }
            }
            if !kept.is_null() {
                new = p.comma(kept, new);
                p.missing_at(new, call);
            }
            new
        });
    }

    /// rewriteNativeErrorSuperCalls.
    fn error(&mut self, p: &mut Program, call: Node, extends: Node, this: Color) {
        let result = p.color(call);
        let s = p.ast.enclosing_statement(call);
        let name = format!("$jscomp$tmp$error${}", p.unique_id(call));
        wrap(p, call, |p, call| {
            let made = plain_call(p, extends, call, this, result);
            let var = p.new_name(&name, result);
            let var = p.node(VAR, &[var]);
            p.missing_at(var, call);
            p.ast.insert_before(var, s);
            let tmp = |p: &mut Program| p.new_name(&name, result);
            let same = |p: &mut Program, property: &str| {
                let this = p.colored(THIS, result, &[]);
                let to = p.get(this, property, Color::STRING);
                let t = tmp(p);
                let from = p.get(t, property, Color::STRING);
                p.assign(to, from)
            };
            let t = tmp(p);
            let get = p.assign(t, made);
            let message = same(p, "message");
            let stack = p.ast.names.add(b"stack");
            let stack = p.string(stack);
            let t = tmp(p);
            let has = p.colored(IN, Color::BOOLEAN, &[stack, t]);
            let set = same(p, "stack");
            let stack = p.either(AND, has, set);
            let this = p.colored(THIS, result, &[]);
            let e = p.comma(get, message);
            let e = p.comma(e, stack);
            let e = p.comma(e, this);
            p.missing_at(e, call)
        });
    }

    /// isKnownToReturnOnlyUndefined.
    fn returns_nothing(&self, p: &mut Program, g: u32) -> bool {
        let globals = self.globals.as_ref().expect("the global names");
        if g == 0 {
            return false;
        }
        let mut declared = globals.name(g).declaration;
        if declared == 0 {
            for r in globals.refs_of(g) {
                if globals.at(r).what.is_set() {
                    declared = r;
                }
            }
        }
        if declared == 0 {
            return false;
        }
        let n = globals.at(declared).node;
        if !p.is_in_js(n) {
            return false;
        }
        let a = &p.ast;
        let parent = a.parent(n);
        let value = match a.token(parent) {
            FUNCTION => parent,
            VAR | LET | CONST | OBJECTLIT => a.first(n),
            ASSIGN if a.first(parent) == n => a.second(parent),
            _ => p.unsupported(n, "a class declared this way"),
        };
        !value.is_null() && self.value_returns_nothing(p, value)
    }
    fn value_returns_nothing(&self, p: &mut Program, n: Node) -> bool {
        fn returns(p: &Program, n: Node) -> bool {
            let a = &p.ast;
            match a.token(n) {
                FUNCTION => false,
                RETURN => !a.first(n).is_null() && !p.is_name(a.first(n), "undefined"),
                _ => a.children(n).any(|c| returns(p, c)),
            }
        }
        match p.ast.token(n) {
            FUNCTION => !returns(p, p.ast.last(n)),
            HOOK => self.value_returns_nothing(p, p.ast.second(n)) && self.value_returns_nothing(p, p.ast.last(n)),
            _ if p.ast.is_qualified_name(n) => {
                let name = p.ast.qualified_name(n);
                let g = self.globals.as_ref().expect("the global names").find(&mut p.ast.names, name);
                self.returns_nothing(p, g)
            }
            _ => false,
        }
    }
}

fn is_native_error(s: &[u8]) -> bool {
    let all: [&[u8]; 8] = [
        b"AggregateError",
        b"Error",
        b"EvalError",
        b"RangeError",
        b"ReferenceError",
        b"SyntaxError",
        b"TypeError",
        b"URIError",
    ];
    all.contains(&s)
}
fn is_native(s: &[u8]) -> bool {
    const ALL: &str = "Array ArrayBuffer Boolean DataView Date Float32Array Function Generator GeneratorFunction \
        Int16Array Int32Array Int8Array InternalError Iterator Map Number Object Promise Proxy RegExp Set String \
        Symbol TypedArray Uint16Array Uint32Array Uint8Array Uint8ClampedArray WeakMap WeakSet";
    ALL.split(' ').any(|x| x.as_bytes() == s)
}

fn arguments_of(p: &mut Program, call: Node) -> Vec<Node> {
    let all: Vec<Node> = p.ast.children(call).collect();
    all.iter().for_each(|&a| p.ast.detach(a));
    all
}

/// createArraylitIterable.
fn array(p: &mut Program, all: &[Node]) -> Node {
    let c = p.colors.native(crate::colors::standard::ARRAY);
    p.colored(ARRAYLIT, c, all)
}

/// The one argument, or an array of them: `...arguments` needs no array.
fn spread_arguments(p: &mut Program, all: &[Node], call: Node) -> Node {
    match all {
        &[x] if p.ast.token(x) == ITER_SPREAD && p.is_name(p.ast.first(x), "arguments") => p.take_first(x),
        _ => {
            let list = array(p, all);
            p.at(list, call)
        }
    }
}

/// createNewSuperCall: `Super.call(this, …)`.
fn plain_call(p: &mut Program, extends: Node, call: Node, this: Color, result: Color) -> Node {
    let mut all = arguments_of(p, call);
    let callee = all.remove(0);
    let owner = p.copy_tree(extends);
    let this = p.colored(THIS, this, &[]);
    p.at(this, callee);
    let new = if all.iter().any(|&a| p.ast.token(a) == ITER_SPREAD) {
        let f = p.get(owner, "apply", Color::UNKNOWN);
        p.at_tree(f, callee);
        let list = spread_arguments(p, &all, call);
        p.call(f, result, &[this, list])
    } else {
        let f = p.get(owner, "call", Color::TOP_OBJECT);
        p.at_tree(f, callee);
        all.insert(0, this);
        p.call(f, result, &all)
    };
    p.at(new, call)
}

/// Whether the constructor is only the call.
fn is_only(p: &Program, body: Node, call: Node) -> bool {
    let s = p.ast.first(body);
    p.ast.has_one_child(body) && p.ast.token(s) == EXPR_RESULT && p.ast.first(s) == call
}

/// The variable for what the call returns, instead of `this`.
fn add_this(p: &mut Program, body: Node, name: &str, var: Color, this: Color) {
    let n = p.new_name(name, var);
    let var = p.node(VAR, &[n]);
    p.at_tree(var, body);
    p.add_after_functions(body, var);
    let n = p.new_name(name, this);
    let back = p.node(RETURN, &[n]);
    p.at_tree(back, body);
    p.ast.add_back(body, back);
}

/// updateThisToSuperThis.
fn replace_this(p: &mut Program, n: Node, calls: &[Node], name: &str, color: Color) {
    let mut c = p.ast.first(n);
    while !c.is_null() {
        let next = p.ast.next(c);
        if !calls.contains(&c) && (p.ast.token(c) != FUNCTION || p.ast.has(c, flag::ARROW_FN)) {
            replace_this(p, c, calls, name, color);
        }
        c = next;
    }
    let t: Token = p.ast.token(n);
    if t == THIS {
        let new = p.new_name(name, p.color(n));
        p.ast.replace(n, new);
    } else if t == RETURN && p.ast.first(n).is_null() {
        let new = p.new_name(name, color);
        p.at(new, n);
        p.ast.add_back(n, new);
    }
}

/// createJSCompConstructorCall.
fn construct_call(p: &mut Program, extends: Node, call: Node, this: Color) -> Node {
    let mut all = arguments_of(p, call);
    let callee = all.remove(0);
    let f = p.library("construct");
    p.at_tree(f, callee);
    let owner = p.copy_tree(extends);
    let list = spread_arguments(p, &all, call);
    let this = p.colored(THIS, this, &[]);
    let class = p.get(this, "constructor", p.color(extends));
    p.at_tree(class, call);
    let new = p.call(f, p.color(call), &[owner, list, class]);
    p.at(new, call)
}

/// rewriteSuperCallsToJsCompConstructCalls.
fn construct(p: &mut Program, f: Node, calls: &[Node], extends: Node, this: Color, name: &str) {
    let body = p.ast.last(f);
    if is_only(p, body, calls[0]) {
        let new = construct_call(p, extends, calls[0], this);
        let back = p.node(RETURN, &[new]);
        return p.ast.replace(p.ast.first(body), back);
    }
    replace_this(p, body, calls, name, this);
    add_this(p, body, name, Color::NULL_OR_VOID, this);
    for &call in calls {
        wrap(p, call, |p, call| {
            let to = p.new_name(name, this);
            p.at(to, call);
            let new = construct_call(p, extends, call, this);
            let set = p.assign(to, new);
            p.at(set, call)
        });
    }
}

/// rewriteSuperAndPreserveReturnedThis.
fn keep_result(p: &mut Program, f: Node, calls: &[Node], extends: Node, this: Color, name: &str) {
    let body = p.ast.last(f);
    if is_only(p, body, calls[0]) {
        let s = p.ast.first(body);
        let new = plain_call(p, extends, calls[0], p.color(calls[0]), Color::UNKNOWN);
        let same = p.colored(THIS, this, &[]);
        let or = p.either(OR, new, same);
        let back = p.node(RETURN, &[or]);
        p.missing_at(back, s);
        return p.ast.replace(s, back);
    }
    add_this(p, body, name, this, this);
    replace_this(p, body, calls, name, this);
    for &call in calls {
        wrap(p, call, |p, call| {
            let new = plain_call(p, extends, call, this, Color::UNKNOWN);
            let to = p.new_name(name, this);
            let same = p.colored(THIS, this, &[]);
            let or = p.either(OR, new, same);
            let set = p.assign(to, or);
            p.missing_at(set, call)
        });
    }
}
