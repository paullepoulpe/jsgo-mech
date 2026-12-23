//! What comes after the rewriting of modules and before the optimizations: RewriteCallerCodeLocation,
//! GenerateExports with FindExportableNodes, GatherExternProperties.
//!
//! All three start from the array of nodes. Only scripts with an @export are gone through, to get
//! the exports in the order of the program, and the program only if it has goog.callerLocation.
use super::Typed;
use crate::checks::Warning;
use crate::jsdoc::bit;
use crate::names::Str;
use crate::node::{Ast, File, NOWHERE, Node, flag};
use crate::token::Token::*;
use crate::types::Native;
use crate::walk::{Found, Visitor, Walk};
use rustc_hash::{FxHashMap, FxHashSet};

/// The @export comments in one script.
#[derive(Default)]
struct Exports {
    /// The name with the function, class, assignment, declaration or field, in the order in which
    /// the names came first.
    named: Vec<(Str, Node)>,
    at: FxHashMap<Str, usize>,
    methods: Vec<(Node, Str)>,
    local: Vec<Str>,
}

impl Exports {
    fn add(&mut self, name: Str, n: Node) {
        let at = *self.at.entry(name).or_insert(self.named.len());
        if at == self.named.len() {
            self.named.push((name, n));
        } else {
            self.named[at].1 = n;
        }
    }
}

/// goog.exportSymbol and goog.exportProperty.
struct Words {
    prototype: Str,
    goog: Str,
    symbol: Str,
    property: Str,
}

/// getClassesDefinedByCall is not null.
fn defines_class(a: &Ast, n: Node) -> bool {
    let f = a.first(n);
    if !matches!(a.token(f), NAME | GETPROP) {
        return false;
    }
    let s = a.names.get(a.string(f));
    let first = a.next(f);
    let second = if first.is_null() { first } else { a.next(first) };
    if second.is_null() {
        return false;
    }
    let of = if a.token(f) == GETPROP { a.first(f) } else { Node::NULL };
    let by_jscomp = if of.is_null() {
        s == b"$jscomp$inherits"
    } else {
        s == b"inherits" && a.token(of) == NAME && a.names.get(a.string(of)) == b"$jscomp"
    };
    if by_jscomp && a.next(second).is_null() && a.is_qualified_name(first) && a.is_qualified_name(second) {
        return true;
    }
    let is = |end: &str| {
        if of.is_null() { s.ends_with(format!("${end}").as_bytes()) } else { s == end.as_bytes() }
    };
    let strip = |n: Node| {
        if a.token(n) == GETPROP && a.names.get(a.string(n)) == b"prototype" { a.first(n) } else { n }
    };
    let (first, second) = match () {
        _ if is("inherits") => (first, second),
        _ if is("mixin") => (strip(first), strip(second)),
        _ => return false,
    };
    a.is_unscoped_name(first) && a.is_unscoped_name(second)
}

/// A function with goog.callerLocation: the node of its name, and the place of the argument.
type Caller = (Option<Node>, usize);

struct Callers {
    caller: Str,
    goog: Str,
    lists: FxHashSet<Node>,
    found: FxHashMap<Str, Caller>,
    calls: Vec<(Node, usize)>,
    finds: bool,
    out: Vec<Warning>,
}

impl Visitor for Callers {
    fn visit(&mut self, w: &mut Walk, n: Node) {
        if self.finds {
            if self.lists.contains(&n) {
                self.parameters(w, n);
            }
        } else if w.ast.token(n) == CALL {
            self.call(w, n);
        }
    }
}

fn declaration(w: &Walk, name: Str) -> Option<Node> {
    if let Found::Var(v) = w.var(name) { Some(w.vars[v as usize].node) } else { None }
}

impl Callers {
    /// visitParamListAndAddCallerLocationFunctionNames.
    fn parameters(&mut self, w: &mut Walk, n: Node) {
        let mut defaults = 0;
        let list: Vec<Node> = w.ast.children(n).collect();
        for (i, c) in list.into_iter().enumerate() {
            if w.ast.token(c) != DEFAULT_VALUE {
                continue;
            }
            defaults += 1;
            let call = w.ast.second(c);
            if w.ast.token(call) != CALL || !w.ast.is_qualified_as(w.ast.first(call), &[self.caller, self.goog]) {
                continue;
            }
            if defaults > 1 {
                let text = "Please make sure there is only one goog.callerLocation argument in your functions \
                            parameter list, and it is the first optional argument in the list";
                self.out.push(warning("JSC_CALLER_LOCATION_POSITION_ERROR", c, text));
            }
            let f = w.ast.first(w.ast.parent(n));
            let name = w.ast.string(f);
            if name == Str(0) {
                let text = "Do not use goog.callerLocation in an anonymous functions. Functions that use \
                            goog.callerLocation should be named.";
                return self.out.push(warning("JSC_ANONYMOUS_FUNCTION_CODE_LOCATION_ERROR", f, text));
            }
            self.found.insert(name, (declaration(w, name), i + 1));
        }
    }

    fn call(&mut self, w: &mut Walk, n: Node) {
        let f = w.ast.first(n);
        if !matches!(w.ast.token(f), NAME | GETPROP) {
            return;
        }
        let name = w.ast.qualified_name(f);
        if name == Str(0) {
            return;
        }
        let name = w.ast.names.text(name).replace('.', "_").replace("module$exports$", "module$contents$");
        let name = w.ast.names.add(name.as_bytes());
        if let Some(&(Some(of), at)) = self.found.get(&name)
            && declaration(w, name) == Some(of)
        {
            self.calls.push((n, at));
        }
    }
}

fn warning(code: &'static str, node: Node, text: impl Into<String>) -> Warning {
    Warning { pass: 0, code, node, text: text.into() }
}

impl Typed {
    /// The script for names that no file declares, before the externs.
    pub(super) fn synthetic_externs(&mut self) -> Node {
        let externs = self.t.ast.first(self.t.scope_root(self.global));
        let a = &mut self.t.ast;
        let first = a.first(externs);
        if !first.is_null() && a.place(first)[0] != NOWHERE && a.file_of(a.place(first)[0]).name == SYNTHETIC {
            return first;
        }
        let base = a.files.last().map_or(0, |f| f.base + f.text.len() as u32 + 1);
        a.files.push(File::new(SYNTHETIC.into(), String::new(), base));
        let script = a.make(SCRIPT);
        a.set_place(script, [base, 0]);
        if first.is_null() { a.add_back(externs, script) } else { a.insert_before(script, first) }
        script
    }

    /// RewriteCallerCodeLocation.
    pub fn rewrite_caller_locations(&mut self) -> Vec<Warning> {
        let a = &mut self.t.ast;
        let (caller, goog) = (a.names.add(b"callerLocation"), a.names.add(b"goog"));
        let mut c = Callers {
            caller,
            goog,
            lists: FxHashSet::default(),
            found: FxHashMap::default(),
            calls: vec![],
            finds: true,
            out: vec![],
        };
        for n in (1..a.len() as u32).map(Node) {
            if a.token(n) != GETPROP || a.string(n) != caller || !a.is_name_of(a.first(n), goog) || !a.is_in_program(n) {
                continue;
            }
            let p = a.parent(n);
            let up = a.parent(p);
            let is_fine = if a.token(p) == CALL && a.token(up) == DEFAULT_VALUE {
                if a.token(a.parent(up)) == PARAM_LIST && a.second(up) == p {
                    c.lists.insert(a.parent(up));
                }
                a.token(a.parent(up)) != STRING_KEY
            } else {
                a.token(p) == ASSIGN && !a.next(n).is_null() && a.token(a.next(n)) == FUNCTION
            };
            if !is_fine {
                let text = "goog.callerLocation should only be used as a default parameter initializer";
                c.out.push(warning("JSC_CALLER_LOCATION_MISUSE_ERROR", up, text));
            }
        }
        if c.lists.is_empty() {
            return c.out;
        }
        let root = self.t.scope_root(self.global);
        let a = &mut self.t.ast;
        Walk::new(a).run(root, &mut c);
        c.finds = false;
        if !c.found.is_empty() {
            Walk::new(a).run(root, &mut c);
        }
        for (n, at) in std::mem::take(&mut c.calls) {
            let arg = self.t.ast.children(n).nth(at);
            if let Some(arg) = arg {
                let ty = self.t.node_type(arg);
                if !ty.is_null() && self.t.is_explicitly_voidable(ty) {
                    let text = "Do not pass in undefined as an argument to goog.CodeLocation parameter";
                    c.out.push(warning("JSC_UNDEFINED_CODE_LOCATION_ERROR", self.t.ast.first(n), text));
                }
                continue;
            }
            let a = &mut self.t.ast;
            let place = a.place(n);
            let file = a.file_of(place[0]);
            let (line, column) = file.line_column(place[0] - file.base);
            let id = format!("{}:{line}:{column}", file.name);
            let (id, method) = (a.names.add(id.as_bytes()), a.names.add(b"callerLocationIdInternalDoNotCallOrElse"));
            let (of, get) = (a.make_string(NAME, goog), a.make_string(GETPROP, method));
            let (call, arg) = (a.make(CALL), a.make_string(STRINGLIT, id));
            a.add_back(get, of);
            a.add_back(call, get);
            a.add_back(call, arg);
            a.set_place_of_tree(call, place);
            a.add_back(n, call);
            for (n, ty) in [(get, Native::Unknown), (call, Native::Unknown), (arg, Native::String)] {
                let ty = self.t.native(ty);
                self.t.set_node_type(n, ty);
            }
        }
        c.out
    }

    /// GenerateExports. With `local`, an @export on a property that is not global keeps its name
    /// too (--export_local_property_definitions).
    pub fn generate_exports(&mut self, local: bool) -> Vec<Warning> {
        let js = self.t.ast.last(self.t.scope_root(self.global));
        let a = &mut self.t.ast;
        let mut hits: Vec<Node> = vec![];
        for n in (1..a.len() as u32).map(Node) {
            if let Some(d) = a.doc(n)
                && a.docs.has(d, bit::EXPORT)
                && a.is_in_program(n)
            {
                let mut script = n;
                while a.token(script) != SCRIPT {
                    script = a.parent(script);
                }
                if a.parent(script) == js && !hits.contains(&script) {
                    hits.push(script);
                }
            }
        }
        if hits.is_empty() {
            return vec![];
        }
        hits.sort_by_key(|&s| a.place(s)[0]);
        let (mut e, mut out) = (Exports::default(), vec![]);
        for s in hits {
            find_exports(a, s, local, &mut e, &mut out);
        }
        let k = Words {
            prototype: a.names.add(b"prototype"),
            goog: a.names.add(b"goog"),
            symbol: a.names.add(b"goog.exportSymbol"),
            property: a.names.add(b"goog.exportProperty"),
        };
        if !e.local.is_empty() {
            let script = self.synthetic_externs();
            let object = self.t.native(Native::ObjectFunction);
            for &name in &e.local {
                let a = &mut self.t.ast;
                let of = a.names.add(b"Object.prototype");
                let of = a.make_qualified_name(of);
                let (get, statement) = (a.make_string(GETPROP, name), a.make(EXPR_RESULT));
                a.add_back(get, of);
                a.add_back(statement, get);
                a.set_place_of_tree(statement, a.place(script));
                a.add_back(script, statement);
                let root = a.first(of);
                self.t.set_node_type(root, object);
            }
        }
        let first = e.named.first().map(|x| x.1).or(e.methods.first().map(|x| x.0));
        let Some(first) = first else { return out };
        if self.t.own_var(self.global, k.goog) == 0 {
            let text = "@export cannot be used without including closure/base.js or other definition of \
                        goog.exportSymbol and goog.exportProperty";
            out.push(warning("JSC_MISSING_EXPORT_SYMBOL_DEFINITION", first, text));
            let script = self.synthetic_externs();
            let a = &mut self.t.ast;
            let (var, name) = (a.make(VAR), a.make_string(NAME, k.goog));
            a.add_back(var, name);
            a.set_place_of_tree(var, a.place(first));
            a.add_back(script, var);
        }
        let a = &mut self.t.ast;
        for (method, owner) in e.methods {
            let name = a.string(method);
            let full = a.names.join(owner, name);
            export_property(a, &k, owner, method, full, name);
        }
        for &(name, n) in &e.named {
            let target = a.first(n);
            let (mut owner, mut on_prototype) = (Str(0), false);
            if !target.is_null() && a.token(target) == GETPROP {
                let of = a.first(target);
                owner = a.qualified_name(of);
                on_prototype = a.token(of) == GETPROP && a.string(of) == k.prototype;
            }
            if on_prototype || owner != Str(0) && e.at.contains_key(&owner) {
                let property = a.string(target);
                export_property(a, &k, owner, n, name, property);
            } else {
                let root = a.names.parts(name).map_or(name, |p| p.root);
                self.exported.insert(root);
                call(a, n, k.symbol, |a| {
                    let text = a.make_string(STRINGLIT, name);
                    [text, a.make_qualified_name(name)].to_vec()
                });
            }
        }
        out
    }

    /// GatherExternProperties before the optimizations: the names in record types of the externs.
    pub fn gather_extern_types(&mut self) {
        let end = self.t.externs_end;
        let a = &mut self.t.ast;
        let mut found = FxHashSet::default();
        for n in (1..a.len() as u32).map(Node) {
            let at = a.place(n)[0];
            if at >= end && at != NOWHERE {
                break;
            }
            let Some(d) = a.doc(n) else { continue };
            if a.is_in_program(n) {
                for r in a.docs.type_roots(d) {
                    record_names(a, r, &mut found);
                }
            }
        }
        for name in found {
            let s = a.names.get(name);
            let bare = if matches!(s, [b'\'' | b'"', _, ..]) { s[1..s.len() - 1].to_vec() } else { s.to_vec() };
            self.extern_properties.insert(a.names.add(&bare));
        }
    }
}

const SYNTHETIC: &str = " [synthetic:externs] ";

fn record_names(a: &Ast, n: Node, out: &mut FxHashSet<Str>) {
    for c in a.children(n) {
        if a.token(n) == LB {
            out.insert(a.string(if a.token(c) == COLON { a.first(c) } else { c }));
        }
        record_names(a, c, out);
    }
}

fn find_exports(a: &mut Ast, n: Node, local: bool, e: &mut Exports, out: &mut Vec<Warning>) {
    let mut c = a.first(n);
    while !c.is_null() {
        find_exports(a, c, local, e, out);
        c = a.next(c);
    }
    let is_export = |a: &Ast, n: Node| a.doc(n).is_some_and(|d| a.docs.has(d, bit::EXPORT));
    if !is_export(a, n) {
        return;
    }
    let (t, p) = (a.token(n), a.parent(n));
    let pt = a.token(p);
    if pt == ASSIGN && matches!(t, FUNCTION | CLASS) && is_export(a, p) {
        return;
    }
    const NOT_HERE: (&str, &str) =
        ("JSC_EXPORT_ANNOTATION_NOT_ALLOWED", "@export is not supported on this expression.");
    let mut name = Str(0);
    let mut property = false;
    match t {
        FUNCTION | CLASS if pt == SCRIPT => name = a.name_of(n),
        ASSIGN if pt == EXPR_RESULT && a.token(a.last(n)) != ASSIGN => {
            let target = a.first(n);
            if a.token(a.parent(p)) == SCRIPT && a.is_qualified_name(target) {
                name = a.qualified_name(target);
            } else if local && a.token(target) == GETPROP {
                (name, property) = (a.string(target), true);
            }
        }
        VAR | LET | CONST if pt == SCRIPT => {
            let value = a.first(a.first(n));
            if !value.is_null() && a.token(value) != ASSIGN && a.token(a.first(n)) == NAME {
                name = a.string(a.first(n));
            }
        }
        GETPROP if local && pt == EXPR_RESULT => (name, property) = (a.string(n), true),
        MEMBER_FIELD_DEF if a.has(n, flag::STATIC_MEMBER) => {
            let class = a.name_of(a.parent(p));
            if class == Str(0) {
                return out.push(warning(NOT_HERE.0, n, NOT_HERE.1));
            }
            name = a.names.join(class, a.string(n));
        }
        MEMBER_FUNCTION_DEF if a.token(a.parent(p)) == CLASS => {
            let class = a.best_lvalue(a.parent(p));
            let mut owner = a.best_lvalue_name(class);
            if owner == Str(0) {
                return out.push(warning(NOT_HERE.0, n, NOT_HERE.1));
            }
            if !a.has(n, flag::STATIC_MEMBER) {
                let prototype = a.names.add(b"prototype");
                owner = a.names.join(owner, prototype);
            }
            return e.methods.push((n, owner));
        }
        MEMBER_FIELD_DEF | MEMBER_FUNCTION_DEF | STRING_KEY | GETTER_DEF | SETTER_DEF if local => {
            (name, property) = (a.string(n), true);
        }
        _ => {}
    }
    if name != Str(0) {
        if !property {
            e.add(name, n);
        } else if !e.local.contains(&name) {
            e.local.push(name);
        }
    } else if !(t == GETPROP && pt == EXPR_RESULT) && !(t == FUNCTION && a.may_be_object_key(p)) {
        if local {
            return out.push(warning(NOT_HERE.0, n, NOT_HERE.1));
        }
        let text = "@export only allowed on symbols/properties defined in the global scope.\nConvert to a global \
                    definition or enable --export_local_property_definitions/ \
                    options.setExportLocalPropertyDefinitions(true)";
        out.push(warning("JSC_NON_GLOBAL_ERROR", n, text));
    }
}

fn export_property(a: &mut Ast, k: &Words, owner: Str, n: Node, full: Str, property: Str) {
    call(a, n, k.property, |a| {
        let of = a.make_qualified_name(owner);
        let text = a.make_string(STRINGLIT, property);
        vec![of, text, a.make_qualified_name(full)]
    });
}

/// addStatement: `f(args)` after the statement of `n` and the calls that belong to its class.
fn call(a: &mut Ast, n: Node, f: Str, args: impl FnOnce(&mut Ast) -> Vec<Node>) {
    let (call, statement) = (a.make(CALL), a.make(EXPR_RESULT));
    let f = a.make_qualified_name(f);
    a.add_back(call, f);
    for x in args(a) {
        a.add_back(call, x);
    }
    a.add_back(statement, call);
    a.set_place_of_tree(statement, a.place(n));
    let mut after = n;
    while !matches!(a.token(a.parent(after)), ROOT | SCRIPT | BLOCK | MODULE_BODY) {
        after = a.parent(after);
    }
    loop {
        let next = a.next(after);
        if next.is_null()
            || a.token(next) != EXPR_RESULT
            || a.token(a.first(next)) != CALL
            || !defines_class(a, a.first(next))
        {
            break;
        }
        after = next;
    }
    a.insert_after(statement, after);
}
