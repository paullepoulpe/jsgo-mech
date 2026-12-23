//! InlineAndCollapseProperties: uses the value of an alias of a global name in place of the alias, and
//! makes `a.b.c` a variable `a$b$c` where nothing can see the difference.
use crate::checks::Warning;
use crate::chunks::Chunk;
use crate::colors::Color;
use crate::globals::{Globals, Inline, Normalized, Place, Use as Kind, is_define_properties, kind, value_of_target};
use crate::jsdoc::{Doc, bit, prop};
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::program::Program;
use crate::token::Token::*;
use crate::util::is_js_identifier;
use crate::uses::{self, Use, Uses};
use hashbrown::HashMap;
use rustc_hash::{FxBuildHasher, FxHashSet};
use std::collections::VecDeque;

pub fn inline_and_collapse(p: &mut Program) {
    concretize(p);
    let g = Globals::of_normalized(&mut p.ast, p.js, &p.chunks, p.static_inheritance);
    let mut x = Collapse { p, g, uses: None, changed: true, escaped: FxHashSet::default(), first_scripts: vec![], aliases: vec![], text: vec![] };
    while std::mem::take(&mut x.changed) {
        x.inline_aliases();
    }
    x.uses = None;
    x.collapse();
}

/// ConcretizeStaticInheritanceForInlining: a class gets the static properties of its superclass.
fn concretize(p: &mut Program) {
    let mut c = Classes {
        by_name: HashMap::default(),
        all: vec![],
        inherits: vec![],
        duplicates: FxHashSet::default(),
        not_static: [p.ast.names.add(b"prototype"), p.ast.names.add(b"getInstance")],
        order: 0,
    };
    let mut s = p.ast.first(p.js);
    while !s.is_null() {
        c.find(p, s);
        s = p.ast.next(s);
    }
    for (call, at) in std::mem::take(&mut c.inherits) {
        let sup = p.ast.last(call);
        let sub = p.ast.previous(sup);
        let (sup_name, sub_name) = (p.ast.qualified_name(sup), p.ast.qualified_name(sub));
        if c.duplicates.contains(&sup_name) {
            let text = format!("Multiple classes cannot share the same name: {}", p.ast.names.text(sup_name));
            p.warnings.push(Warning { pass: u8::MAX, code: "DUPLICATE_CLASS", node: call, text });
            return;
        }
        let (Some(&sup_class), Some(&sub_class)) = (c.by_name.get(&sup_name), c.by_name.get(&sub_name)) else {
            continue;
        };
        for i in 0..c.all[sup_class as usize].members.len() {
            let (member, member_at) = c.all[sup_class as usize].members[i];
            let name = p.ast.string(p.ast.first(member));
            let class = &c.all[sub_class as usize];
            let is_own = class.defined.contains(&name)
                || class.members.iter().any(|m| p.ast.string(p.ast.first(m.0)) == name);
            if c.all[sup_class as usize].defined.contains(&name) || is_own || at < member_at {
                continue;
            }
            let mut like = p.ast.last(member);
            if p.ast.token(like) == FUNCTION {
                like = p.ast.first(like);
            }
            let to = p.copy_tree(sub);
            let to = p.get_prop(to, name, Color::NULL);
            let from = p.copy_tree(sup);
            let from = p.get_prop(from, name, Color::NULL);
            let set = p.node(ASSIGN, &[to, from]);
            let d = p.ast.doc(member);
            p.set_doc(set, d);
            let s = p.node(EXPR_RESULT, &[set]);
            p.missing_at(s, like);
            p.ast.insert_after(s, p.ast.parent(call));
            // Java has no number for the new one, so it counts as before every call.
            c.all[sub_class as usize].members.push((set, 0));
        }
    }
}

#[derive(Default)]
struct Class {
    /// The assignments, and their numbers in the order of the program.
    members: Vec<(Node, u32)>,
    defined: FxHashSet<Str>,
}
struct Classes {
    by_name: HashMap<Str, u32, FxBuildHasher>,
    all: Vec<Class>,
    inherits: Vec<(Node, u32)>,
    duplicates: FxHashSet<Str>,
    not_static: [Str; 2],
    order: u32,
}
impl Classes {
    fn find(&mut self, p: &mut Program, n: Node) {
        let mut c = p.ast.first(n);
        while !c.is_null() {
            self.find(p, c);
            c = p.ast.next(c);
        }
        match p.ast.token(n) {
            CALL => {
                if p.is_library(p.ast.first(n), "inherits") {
                    self.order += 1;
                    self.inherits.push((n, self.order));
                }
                if is_define_properties(&p.ast, n)
                    && let of = p.ast.second(n)
                    && let Some(class) = self.class(p, of)
                {
                    let keys = p.ast.next(of);
                    if p.ast.token(keys) == OBJECTLIT {
                        let keys: Vec<Str> = p.ast.children(keys).map(|k| p.ast.string(k)).collect();
                        self.all[class as usize].defined.extend(keys);
                    }
                }
            }
            VAR | LET | CONST => {
                let name = p.ast.first(n);
                let value = p.ast.first(name);
                if let Some(class) = self.class(p, value) {
                    self.by_name.insert(p.ast.string(name), class);
                }
            }
            ASSIGN => {
                let (to, value) = (p.ast.first(n), p.ast.last(n));
                if let Some(class) = self.class(p, value) {
                    if p.ast.is_qualified_name(to) {
                        let name = p.ast.qualified_name(to);
                        self.by_name.insert(name, class);
                    }
                } else if p.ast.token(to) == GETPROP
                    && !self.not_static.contains(&p.ast.string(to))
                    && let Some(class) = self.class(p, p.ast.first(to))
                {
                    self.order += 1;
                    self.all[class as usize].members.push((n, self.order));
                }
            }
            FUNCTION if p.ast.best_doc(n).is_some_and(|d| p.ast.docs.has(d, bit::CONSTRUCTOR)) => {
                let name = p.ast.name_of(n);
                if name != Str(0) {
                    let new = self.all.len() as u32;
                    if *self.by_name.entry(name).or_insert(new) == new {
                        self.all.push(Class::default());
                    } else {
                        self.duplicates.insert(name);
                    }
                }
            }
            _ => {}
        }
    }
    fn class(&self, p: &mut Program, n: Node) -> Option<u32> {
        if n.is_null() || !p.ast.is_qualified_name(n) {
            return None;
        }
        // A name that is not there yet belongs to no class.
        let name = p.ast.qualified_name(n);
        self.by_name.get(&name).copied()
    }
}

struct Collapse<'a> {
    p: &'a mut Program,
    g: Normalized,
    /// Of the local variables, from before the first change. A use that was replaced has no parent.
    uses: Option<Uses>,
    changed: bool,
    escaped: FxHashSet<u32>,
    first_scripts: Vec<Node>,
    /// By name, what alias_of has found.
    aliases: Vec<Str>,
    text: Vec<u8>,
}

/// The name for the uses of a.b.c and of what is in it.
#[derive(Clone, Copy)]
struct Target {
    alias: Str,
    is_constant: bool,
    /// How many words more the uses have.
    more: u32,
}

type Changes = Vec<(Node, Place)>;

impl Collapse<'_> {
    // AggressiveInlineAliases.

    fn inline_aliases(&mut self) {
        let mut work: VecDeque<u32> = self.roots().into();
        while let Some(n) = work.pop_front() {
            if self.g.is_getter(n) {
                continue;
            }
            let x = *self.g.name(n);
            if x.kind & kind::IS_EXTERN == 0 && x.global_sets == 1 && x.local_sets == 0 {
                self.inline_inner_name(n);
                if self.g.name(n).aliasing_gets > 0 {
                    self.inline_aliases_of(n);
                }
            }
            self.add_properties(n, &mut work);
        }
    }
    fn roots(&self) -> Vec<u32> {
        (1..self.g.names.len() as u32).filter(|&n| self.g.name(n).parent == 0).collect()
    }

    /// maybeAddPropertiesToWorklist.
    fn add_properties(&mut self, n: u32, work: &mut VecDeque<u32>) {
        let x = *self.g.name(n);
        if x.kind & (kind::OBJECTLIT | kind::FUNCTION | kind::CLASS) == 0 || self.is_reassigned(n) {
            return;
        }
        let all: Vec<u32> = self.g.properties(n).collect();
        for p in all {
            if x.aliasing_gets == 0 || self.g.can_collapse(&self.p.ast, p) {
                work.push_back(p);
            }
        }
    }

    /// isUnsafelyReassigned.
    fn is_reassigned(&self, n: u32) -> bool {
        self.g.total_sets(n) > 1 && {
            let mut all = self.g.refs_of(n).map(|r| self.g.at(r));
            all.by_ref().filter(|r| r.what.is_set() && !self.is_safe_again(r.node)).nth(1).is_some()
        }
    }
    /// isSafeNamespaceReinit: `a = a || …`.
    fn is_safe_again(&self, n: Node) -> bool {
        let a = &self.p.ast;
        let p = a.parent(n);
        let value = a.last(if a.is_name_declaration(p) { n } else { p });
        a.token(value) == OR && a.is_same_qualified_name(n, a.first(value))
    }

    fn inline_aliases_of(&mut self, n: u32) {
        let all: Vec<u32> = self.g.refs_of(n).filter(|&r| self.g.at(r).what == Kind::AliasingGet).collect();
        for r in all {
            let x = self.g.at(r);
            if x.node.is_null() {
                continue;
            }
            if !self.may_be_global_alias(r) {
                self.inline_local(n, r);
            } else if x.place.is_hoisted_to_global() {
                self.inline_global(n, r);
            }
        }
    }

    fn may_be_global_alias(&mut self, r: u32) -> bool {
        let a = &self.p.ast;
        let x = self.g.at(r);
        if x.place.is_global() {
            return true;
        }
        let p = a.parent(x.node);
        let to = match a.token(p) {
            NAME => p,
            ASSIGN => a.first(p),
            _ => return true,
        };
        if a.token(to) != NAME || self.g.is_global(a.string(to)) {
            return true;
        }
        let all = self.uses_of(a.string(to));
        !all.iter().any(|u| uses::is_declaration(&self.p.ast, u.node))
    }
    fn uses_of(&mut self, name: Str) -> Vec<Use> {
        let uses = self.uses.get_or_insert_with(|| Uses::new(&self.p.ast, self.p.js));
        uses.of(name).iter().copied().filter(|u| !self.p.ast.parent(u.node).is_null()).collect()
    }

    /// maybeInlineInnerName: in `a.b = function f() { f.c }` that f is a.b.
    fn inline_inner_name(&mut self, n: u32) {
        let d = self.g.at(self.g.name(n).declaration);
        let a = &self.p.ast;
        let value = value_of_target(a, d.node);
        if value.is_null() || !a.is_function_expression(value) || a.string(a.first(value)) == Str(0) {
            return;
        }
        let name = a.string(a.first(value));
        let mut new = vec![];
        for u in self.uses_of(name) {
            if self.p.ast.is_normal_get(self.p.ast.parent(u.node)) {
                new.push(self.replace(d.node, u.node, d.place));
            }
        }
        self.add_nodes(new);
    }

    /// replaceAliasReference.
    fn replace(&mut self, by: Node, n: Node, place: Place) -> (Node, Place) {
        let p = &mut *self.p;
        let new = if p.ast.token(by) == NAME { p.copy(by) } else { p.copy_tree(by) };
        p.at_tree(new, n);
        p.ast.replace(n, new);
        (new, place)
    }
    fn add_nodes(&mut self, all: Changes) {
        for (n, place) in all {
            self.g.add_node(&mut self.p.ast, n, place);
        }
    }

    /// inlineAliasIfPossible.
    fn inline_local(&mut self, n: u32, r: u32) {
        let alias = self.g.at(r);
        let a = &self.p.ast;
        let parent = a.parent(alias.node);
        let to = if a.token(parent) == NAME { parent } else { a.first(parent) };
        let name = a.string(to);
        let all = self.uses_of(name);
        let a = &self.p.ast;
        let uses = self.uses.as_ref().expect("the uses");
        if uses.is_well_defined(a, &all)
            && (uses.is_assigned_once(a, &all) || self.is_module_exports_alias(n, &all))
        {
            let first = if uses::is_first_value(a, all[0].node) { 1 } else { 2 };
            let reads: Changes =
                all[first..].iter().map(|u| self.replace(alias.node, u.node, alias.place)).collect();
            let mut new = vec![];
            self.replace_assignment(n, r, to, &mut new);
            new.extend(reads);
            return self.add_nodes(new);
        }
        if self.g.name(n).kind & kind::CONSTRUCTOR_TYPE != 0
            && !self.inline_partially(n, r, &all, to)
            && self.uses_property(n, &all)
        {
            let text = self.p.ast.names.text(name);
            let text = format!("Variable {text} aliases a constructor, so it cannot be assigned multiple times");
            self.warn("JSC_UNSAFE_CTOR_ALIASING", parent, text);
        }
    }

    /// isInlineableModuleExportsAlias.
    fn is_module_exports_alias(&self, n: u32, all: &[Use]) -> bool {
        let a = &self.p.ast;
        let mut root = n;
        while self.g.name(root).parent != 0 {
            root = self.g.name(root).parent;
        }
        if !a.names.get(self.g.name(root).base).starts_with(b"module$exports$") {
            return false;
        }
        let of = self.g.at(self.g.name(n).declaration).node;
        all.iter().all(|u| {
            let p = a.parent(u.node);
            match a.token(p) {
                VAR | ASSIGN => {
                    let value = if a.token(p) == ASSIGN { a.second(p) } else { a.first(u.node) };
                    value.is_null() || a.is_same_qualified_name(value, of)
                }
                t => t == GETPROP,
            }
        })
    }

    /// partiallyInlineAlias: where the alias certainly has its value already.
    fn inline_partially(&mut self, n: u32, r: u32, all: &[Use], to: Node) -> bool {
        let a = &self.p.ast;
        if all.iter().any(|u| u.node != to && uses::is_target(a, u.node)) {
            return false;
        }
        let alias = self.g.at(r);
        let mut reads = vec![];
        let (mut seen, mut is_left) = (None, false);
        let at = all.iter().find(|u| u.node == to).expect("the alias").block;
        for u in all {
            let uses = self.uses.as_ref().expect("the uses");
            if u.node == to {
                seen = Some(());
            } else if uses::is_declaration(&self.p.ast, u.node) {
            } else if if u.block == at { seen.is_some() } else { uses.is_before(at, u.block) } {
                self.changed = true;
                reads.push(self.replace(alias.node, u.node, alias.place));
            } else {
                is_left = true;
            }
        }
        let mut new = vec![];
        if !is_left {
            self.replace_assignment(n, r, to, &mut new);
        }
        new.extend(reads);
        if self.changed {
            self.add_nodes(new);
        }
        !is_left
    }

    /// referencesCollapsibleProperty.
    fn uses_property(&mut self, n: u32, all: &[Use]) -> bool {
        all.iter().any(|u| {
            let a = &self.p.ast;
            let mut p = a.parent(u.node);
            if a.token(p) == ASSIGN {
                p = a.parent(p);
            }
            a.token(p) == GETPROP && {
                let x = self.g.child(n, a.string(p));
                x != 0 && self.g.can_collapse(a, x)
            }
        })
    }

    /// replaceAliasingAssignment.
    fn replace_assignment(&mut self, n: u32, r: u32, to: Node, new: &mut Changes) {
        let alias = self.g.at(r);
        let a = &mut self.p.ast;
        let set = a.parent(to);
        self.g.remove_ref(a, n, r);
        if a.token(set) == ASSIGN && a.is_result_used(set) {
            a.detach(alias.node);
            a.replace(set, alias.node);
            new.push((alias.node, alias.place));
        } else {
            let null = a.make(NULL);
            a.replace(alias.node, null);
        }
        self.changed = true;
    }

    /// inlineGlobalAliasIfPossible.
    fn inline_global(&mut self, n: u32, r: u32) {
        let alias = self.g.at(r);
        let a = &mut self.p.ast;
        let parent = a.parent(alias.node);
        let t = a.token(parent);
        let is_constructor = self.g.name(n).kind & kind::CONSTRUCTOR_TYPE != 0;
        if !(matches!(t, ASSIGN | NAME) && is_executed_once(a, parent) || t == NAME && is_constructor) {
            return;
        }
        let to = if t == NAME { parent } else { a.first(parent) };
        if !a.is_qualified_name(to) {
            return;
        }
        let x = self.g.find_node(a, to);
        if x == 0 || x == n && t == ASSIGN {
            return;
        }
        let how = self.g.inlinability_in(a, &self.p.chunks, x);
        if how == Inline::DoNot {
            return;
        }
        // rewriteAliasReferences.
        let mut reads = vec![];
        let first = self.g.first_chunk(x);
        let all: Vec<u32> = self.g.refs_of(x).collect();
        for r in all {
            let u = self.g.at(r);
            if u.what.is_set_from_global() {
                continue;
            }
            let c = u.place.chunk();
            if how == Inline::UnlessChunkMissing && c != first && !self.p.chunks.depends_on(c, first) {
                continue;
            }
            let new = self.p.copy_tree(alias.node);
            self.p.at(new, u.node);
            self.p.ast.replace(u.node, new);
            reads.push((new, u.place));
            self.g.remove_ref(&self.p.ast, x, r);
        }
        self.rewrite_properties(x, alias.node, 0, &mut reads);
        let mut new = vec![];
        if how == Inline::Completely {
            let first = self.g.name(x).initialization;
            let a = &mut self.p.ast;
            if self.g.at(first).what.is_twin() {
                self.g.remove_ref(a, x, first);
                a.detach(alias.node);
                a.replace(parent, alias.node);
                new.push((alias.node, alias.place));
            } else {
                let null = a.make(NULL);
                a.replace(alias.node, null);
            }
            self.changed = true;
            self.g.remove_ref(&self.p.ast, n, r);
        }
        new.extend(reads);
        self.add_nodes(new);
    }

    /// rewriteAliasProps and rewriteNestedAliasReference.
    fn rewrite_properties(&mut self, n: u32, value: Node, depth: u32, new: &mut Changes) {
        let all: Vec<u32> = self.g.properties(n).collect();
        for x in all {
            self.rewrite_properties(x, value, depth + 1, new);
            let refs: Vec<u32> = self.g.refs_of(x).collect();
            for r in refs {
                let u = self.g.at(r);
                let a = &self.p.ast;
                if a.token(u.node) == MEMBER_FUNCTION_DEF {
                    continue;
                }
                let mut target = u.node;
                for _ in 0..=depth {
                    target = if a.token(target) == GETPROP {
                        a.first(target)
                    } else {
                        assert!(a.is_object_key(target), "a property or a key");
                        let up = a.grandparent(target);
                        if a.token(up) == ASSIGN { a.first(up) } else { up }
                    };
                }
                let by = self.p.copy_tree(value);
                self.p.ast.replace(target, by);
                self.g.remove_ref(&self.p.ast, x, r);
                new.push((u.node, u.place));
                self.changed = true;
            }
        }
    }

    // CollapseProperties.

    fn collapse(&mut self) {
        self.find_escaped();
        self.aliases = vec![Str(0); self.g.names.len()];
        for n in self.roots() {
            let alias = self.g.name(n).base;
            self.flatten_uses(n, alias, None, true);
            self.collapse_declarations(n, alias);
        }
    }

    /// checkNamespaces.
    fn find_escaped(&mut self) {
        for n in 1..self.g.names.len() as u32 {
            let x = *self.g.name(n);
            // isNamespaceObjectLit.
            let is_namespace = x.kind & kind::OBJECTLIT != 0 && x.kind & kind::IS_DECLARED != 0;
            if !is_namespace
                || x.aliasing_gets == 0 && self.g.total_sets(n) <= 1 && x.deletes == 0
            {
                continue;
            }
            let mut is_set = x.declaration != 0;
            let all: Vec<u32> = self.g.refs_of(n).collect();
            for r in all {
                let u = self.g.at(r);
                let is_warned = if u.what == Kind::DeleteProp {
                    is_set
                } else if u.what.is_set() && r != x.declaration {
                    std::mem::replace(&mut is_set, true) && !self.is_safe_again(u.node)
                } else if u.what == Kind::AliasingGet || u.what.is_twin() {
                    let name = self.full_name(n);
                    self.warn("JSC_PARTIAL_NAMESPACE", u.node, format!("Partial alias created for namespace {name}, possibly due to await/yield transpilation.\nThis may prevent optimization of anything nested under this namespace.\nSee https://github.com/google/closure-compiler/wiki/FAQ#i-got-a-partial-alias-created-for-namespace-error--what-do-i-do for more details."));
                    self.escaped.insert(n);
                    break;
                } else {
                    false
                };
                if is_warned {
                    let name = self.full_name(n);
                    self.warn("JSC_NAMESPACE_REDEFINED", u.node, format!("namespace {name} should not be redefined"));
                }
            }
        }
    }
    fn full_name(&mut self, n: u32) -> String {
        let s = self.g.full_name(&mut self.p.ast.names, n);
        self.p.ast.names.text(s)
    }
    fn warn(&mut self, code: &'static str, node: Node, text: String) {
        self.p.warnings.push(Warning { pass: u8::MAX, code, node, text });
    }

    /// appendPropForAlias.
    fn alias(&mut self, root: Str, property: Str) -> Str {
        let names = &mut self.p.ast.names;
        let s = &mut self.text;
        s.clear();
        s.extend(names.get(root));
        s.push(b'$');
        for &c in names.get(property) {
            s.push(c);
            if c == b'$' {
                s.push(b'0');
            }
        }
        let end = s.len();
        let mut i = 1;
        loop {
            let name = names.add(s);
            if self.g.child(0, name) == 0 {
                return name;
            }
            s.truncate(end);
            s.extend(format!("${i}").bytes());
            i += 1;
        }
    }
    fn alias_of(&mut self, root: Str, n: u32) -> Str {
        if self.aliases[n as usize] == Str(0) {
            self.aliases[n as usize] = self.alias(root, self.g.name(n).base);
        }
        self.aliases[n as usize]
    }

    /// flattenReferencesToCollapsibleDescendantNames. Java goes through the uses of a.b.c.d for each
    /// of the names in it that become variables. Here a use changes once, to the longest of them.
    fn flatten_uses(&mut self, n: u32, alias: Str, around: Option<Target>, mut can_collapse: bool) {
        if self.g.name(n).has_no_properties() {
            return;
        }
        can_collapse &= !self.g.no_collapse(&self.p.ast, n) && !self.escaped.contains(&n);
        if !can_collapse && around.is_none() {
            return;
        }
        let around = around.map(|t| Target { more: t.more + 1, ..t });
        let all: Vec<u32> = self.g.properties(n).collect();
        for x in all {
            let mut name = Str(0);
            let mut target = around;
            let d = self.g.name(x).declaration;
            if can_collapse {
                name = self.alias_of(alias, x);
                if self.g.can_collapse(&self.p.ast, x) {
                    target = Some(Target { alias: name, is_constant: self.is_constant(self.g.at(d).node), more: 0 });
                } else if !self.g.no_collapse(&self.p.ast, x) && self.g.is_simple_stub(&self.p.ast, x) {
                    // flattenSimpleStubDeclaration.
                    let r = self.g.refs_of(x).next().expect("a use");
                    let old = self.g.at(r).node;
                    let new = self.p.name(name, Color::NULL);
                    self.p.at(new, old);
                    let var = self.p.node(VAR, &[new]);
                    self.p.at(var, old);
                    let s = self.p.ast.parent(old);
                    self.p.ast.replace(s, var);
                    target = None;
                }
            }
            for r in self.g.refs_of(x) {
                let mut t = target;
                let u = self.g.at(r).node;
                if r == d && t.is_some_and(|t| t.more == 0) {
                    // One that is assigned becomes a variable below.
                    let is_assigned = self.p.ast.token(self.p.ast.parent(u)) == ASSIGN;
                    t = if is_assigned { None } else { around };
                }
                if let Some(t) = t
                    && self.p.ast.token(u) == GETPROP
                {
                    flatten_use(self.p, t, u);
                }
            }
            let target = if self.g.name(x).has_no_properties() { None } else { target.or(around) };
            self.flatten_uses(x, name, target, can_collapse);
        }
    }

    /// shouldAddConstantName.
    fn is_constant(&self, n: Node) -> bool {
        let a = &self.p.ast;
        !n.is_null()
            && (a.has(n, flag::IS_CONSTANT_NAME) || a.best_doc(a.parent(n)).is_some_and(|d| a.docs.is_constant(d)))
    }

    /// collapseDeclarationOfNameAndDescendants.
    fn collapse_declarations(&mut self, n: u32, alias: Str) {
        let is_escaped = self.escaped.contains(&n);
        let properties_too = self.g.can_collapse_properties(&self.p.ast, n) && !is_escaped;
        if self.g.can_collapse(&self.p.ast, n) {
            self.declare(n, alias, properties_too);
        }
        if is_escaped {
            return;
        }
        let all: Vec<u32> = self.g.properties(n).collect();
        for x in all {
            let name = self.alias_of(alias, x);
            self.collapse_declarations(x, name);
        }
    }

    /// updateGlobalNameDeclaration.
    fn declare(&mut self, n: u32, alias: Str, properties_too: bool) {
        let r = self.g.name(n).declaration;
        if r == 0 {
            return;
        }
        let d = self.g.at(r);
        let a = &self.p.ast;
        let statement = a.parent(d.node);
        match a.token(statement) {
            ASSIGN => self.declare_assigned(n, r, alias, properties_too),
            VAR | LET | CONST if properties_too => {
                let value = a.first(d.node);
                let is_literal = a.token(value) == OBJECTLIT;
                if is_literal {
                    let before = self.previous(statement);
                    self.declare_keys(n, self.p.ast.string(d.node), value, statement, before);
                }
                self.add_stubs(n, self.p.ast.string(d.node), statement);
                if is_literal && self.can_eliminate(n, value) {
                    let a = &mut self.p.ast;
                    a.detach(d.node);
                    if a.first(statement).is_null() {
                        a.detach(statement);
                    }
                    self.g.move_ref(r, Node::NULL);
                }
            }
            FUNCTION if properties_too => self.add_stubs(n, self.p.ast.string(d.node), statement),
            CLASS | CLASS_MEMBERS => self.p.unsupported(d.node, "a class"),
            _ => {}
        }
        if self.g.name(n).parent != 0 {
            let mut c = d.place.chunk();
            for r in self.g.refs_of(n) {
                c = self.p.chunks.common(self.g.at(r).place.chunk(), c);
            }
            if c != d.place.chunk() {
                self.move_declaration(r, c);
            }
        }
    }
    fn previous(&self, n: Node) -> Node {
        let a = &self.p.ast;
        if a.first(a.parent(n)) == n { Node::NULL } else { a.previous(n) }
    }
    fn can_eliminate(&mut self, n: u32, value: Node) -> bool {
        let a = &self.p.ast;
        self.g.can_eliminate(a, n)
            && (a.token(value) != OBJECTLIT || a.children(value).all(|k| matches!(a.token(k), STRING_KEY | MEMBER_FUNCTION_DEF)))
    }

    /// moveDeclarationIntoHigherChunk.
    fn move_declaration(&mut self, r: u32, c: Chunk) {
        if self.first_scripts.is_empty() {
            self.first_scripts = vec![Node::NULL; self.p.chunks.len()];
            let all: Vec<Node> = self.p.ast.children(self.p.js).collect();
            for s in all {
                let first = &mut self.first_scripts[self.p.chunk(s).0 as usize];
                if first.is_null() {
                    *first = s;
                }
            }
        }
        let script = self.first_scripts[c.0 as usize];
        let p = &mut *self.p;
        let n = self.g.at(r).node;
        let var = p.ast.parent(n);
        assert!(p.ast.token(var) == VAR, "a variable");
        let value = p.ast.first(n);
        if value.is_null() {
            p.ast.detach(var);
            return p.add_front(script, var);
        }
        let same = p.copy(n);
        let new = p.node(VAR, &[same]);
        p.at(new, n);
        p.add_front(script, new);
        p.ast.detach(n);
        p.ast.detach(value);
        let set = p.node(ASSIGN, &[n, value]);
        let s = p.node(EXPR_RESULT, &[set]);
        p.missing_at(s, n);
        p.ast.replace(var, s);
    }

    /// updateGlobalNameDeclarationAtAssignNode.
    fn declare_assigned(&mut self, n: u32, r: u32, alias: Str, properties_too: bool) {
        let d = self.g.at(r);
        if d.what.is_twin() {
            return self.declare_twin(n, d.node, alias);
        }
        let value = self.p.ast.next(d.node);
        let set = self.p.ast.parent(d.node);
        let statement = self.p.ast.parent(set);
        let is_literal = self.p.ast.token(value) == OBJECTLIT;
        let var = self.p.ast.make(VAR);
        let mut is_new = false;
        if is_literal && self.can_eliminate(n, value) {
            self.p.ast.replace(statement, var);
            self.g.move_ref(r, Node::NULL);
            is_new = true;
        } else if self.g.name(n).parent != 0 {
            if self.p.ast.token(value) == FUNCTION {
                self.check_receiver(n, value, self.g.doc(n));
            }
            let is_constant = self.is_constant(d.node);
            let p = &mut *self.p;
            let doc = p.ast.best_doc(set);
            p.ast.detach(value);
            let name = p.name(alias, Color::NULL);
            p.at(name, statement);
            p.ast.set(name, flag::IS_CONSTANT_NAME, is_constant);
            p.set_doc(var, doc);
            p.ast.add_back(var, name);
            p.ast.add_back(name, value);
            p.ast.replace(statement, var);
            self.g.move_ref(r, name);
            is_new = true;
        }
        if properties_too {
            // For a simple name Java goes on with a VAR that is nowhere.
            assert!(is_new || self.g.name(n).has_no_properties(), "properties of a variable that is assigned");
            if is_new {
                if is_literal {
                    let before = self.previous(var);
                    self.declare_keys(n, alias, value, var, before);
                }
                self.add_stubs(n, alias, var);
            }
        }
        if is_new && self.p.ast.first(var).is_null() {
            self.p.ast.detach(var);
        }
    }

    /// updateTwinnedDeclaration.
    fn declare_twin(&mut self, n: u32, old: Node, alias: Str) {
        if self.p.ast.token(old) != GETPROP {
            return;
        }
        let value = self.p.ast.next(old);
        if self.p.ast.token(value) == FUNCTION {
            self.check_receiver(n, value, self.g.doc(n));
        }
        let p = &mut *self.p;
        let up = p.ast.grandparent(old);
        let name = p.name(alias, Color::NULL);
        p.at(name, p.ast.first(up));
        p.ast.set(name, flag::IS_CONSTANT_NAME, p.ast.has(old, flag::IS_CONSTANT_NAME));
        let mut s = up;
        while !matches!(p.ast.token(p.ast.parent(s)), SCRIPT | BLOCK) {
            s = p.ast.parent(s);
        }
        let same = p.copy(name);
        let var = p.node(VAR, &[same]);
        p.at(var, name);
        p.ast.insert_before(var, s);
        p.ast.replace(old, name);
    }

    /// checkForReceiverAffectedByCollapse.
    fn check_receiver(&mut self, n: u32, f: Node, d: Option<Doc>) {
        let a = &self.p.ast;
        if d.is_some_and(|d| {
            a.docs.has(d, bit::CONSTRUCTOR | bit::INTERFACE) || a.docs.get(d, prop::THIS_TYPE).is_some()
        }) || !uses_this(a, a.last(f)) && !uses_this(a, a.second(f))
        {
            return;
        }
        let name = self.full_name(n);
        self.warn("JSC_RECEIVER_AFFECTED_BY_COLLAPSE", f, format!("Receiver reference in function {name} changes meaning when namespace is collapsed.\n Consider annotating @nocollapse; however, other properties on the receiver may still be collapsed."));
    }

    /// declareVariablesForObjLitValues.
    fn declare_keys(&mut self, n: u32, alias: Str, literal: Node, var: Node, mut after: Node) {
        let discard = !self.g.should_keep_keys(&self.p.ast, n);
        let mut number = 0;
        let keys: Vec<Node> = self.p.ast.children(literal).collect();
        for key in keys {
            let a = &self.p.ast;
            if !matches!(a.token(key), STRING_KEY | MEMBER_FUNCTION_DEF) {
                continue;
            }
            let base = a.string(key);
            let is_word = is_js_identifier(a.names.get(base));
            let base = if is_word {
                base
            } else {
                number += 1;
                self.p.ast.names.add(format!("{number}").as_bytes())
            };
            let x = self.g.child(n, base);
            if x != 0 && !self.g.can_collapse(&self.p.ast, x) {
                continue;
            }
            let name = if x == 0 { self.alias(alias, base) } else { self.alias_of(alias, x) };
            let is_constant = self.is_constant(key);
            let p = &mut *self.p;
            let value = p.ast.first(key);
            let mut same = Node::NULL;
            if discard {
                p.ast.detach(key);
                p.ast.detach(value);
            } else {
                same = p.name(name, Color::NULL);
                p.ast.set(same, flag::IS_CONSTANT_NAME, is_constant);
                p.ast.replace(value, same);
            }
            let new = p.name(name, Color::NULL);
            p.ast.set(new, flag::IS_CONSTANT_NAME, is_constant);
            p.ast.add_back(new, value);
            let s = p.node(VAR, &[new]);
            p.missing_at(s, key);
            if after.is_null() { p.ast.insert_before(s, var) } else { p.ast.insert_after(s, after) }
            after = s;
            if is_word && x != 0 {
                if !discard {
                    self.g.add_aliasing_get(&self.p.ast, x, same);
                }
                let r = self.g.name(x).declaration;
                self.g.move_ref(r, new);
                if self.p.ast.token(value) == FUNCTION {
                    self.check_receiver(x, value, self.p.ast.doc(key));
                }
            }
        }
    }

    /// addStubsForUndeclaredProperties.
    fn add_stubs(&mut self, n: u32, alias: Str, mut after: Node) {
        let all: Vec<u32> = self.g.properties(n).collect();
        for x in all {
            if !self.g.needs_stub(&self.p.ast, x) {
                continue;
            }
            let name = self.alias_of(alias, x);
            let first = self.g.refs_of(x).next().expect("a use");
            let is_constant = self.p.ast.has(self.g.at(first).node, flag::IS_CONSTANT_NAME);
            let p = &mut *self.p;
            let name = p.name(name, Color::NULL);
            p.ast.set(name, flag::IS_CONSTANT_NAME, is_constant);
            let s = p.node(VAR, &[name]);
            p.missing_at(s, after);
            p.ast.insert_after(s, after);
            after = s;
        }
    }
}

/// flattenNameRef.
fn flatten_use(p: &mut Program, t: Target, mut n: Node) {
    for _ in 0..t.more {
        n = p.ast.first(n);
    }
    assert!(p.ast.token(n) == GETPROP, "a property");
    let new = p.name(t.alias, p.color(n));
    p.at(new, n);
    p.ast.set(new, flag::IS_CONSTANT_NAME, t.is_constant || p.ast.has(n, flag::IS_CONSTANT_NAME));
    let parent = p.ast.parent(n);
    if matches!(p.ast.token(parent), CALL | OPTCHAIN_CALL) && p.ast.first(parent) == n {
        p.ast.set(parent, flag::FREE_CALL, true);
    }
    p.ast.replace(n, new);
}

fn uses_this(a: &Ast, n: Node) -> bool {
    match a.token(n) {
        THIS | SUPER => true,
        _ => a.children(n).any(|c| !a.is_ordinary_function(c) && uses_this(a, c)),
    }
}

/// isExecutedExactlyOnce.
pub fn is_executed_once(a: &Ast, mut n: Node) -> bool {
    loop {
        let p = a.parent(n);
        match a.token(p) {
            IF | HOOK | AND | OR | COALESCE | ASSIGN_OR | ASSIGN_AND | ASSIGN_COALESCE | OPTCHAIN_GETELEM
            | OPTCHAIN_CALL | DEFAULT_VALUE | FOR
                if a.first(p) != n =>
            {
                return false;
            }
            FOR_IN | FOR_OF | FOR_AWAIT_OF if a.second(p) != n => return false,
            TRY if a.child_count(p) != 3 || a.last(p) != n => return false,
            WHILE | DO | CASE | DEFAULT_CASE => return false,
            SCRIPT | FUNCTION => return true,
            _ => {}
        }
        n = p;
    }
}
