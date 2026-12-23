//! What a call says about types: InvocationTemplateTypeMatcher, TypeTransformation, Promises and
//! JsIterables, and the parts of TypeInference that deal with the arguments.
use super::flow::Flow;
use super::*;
use crate::types::{Class, FunctionBuilder, List};

/// The parameters of a function that `matches` pairs with what a call has.
struct Matcher {
    found: Vec<(Type, Type)>,
    seen: Vec<Type>,
}

/// TypeTransformation: the type variables and names it can see, the last one first.
struct Transform {
    scope: Scope,
    types: Vec<(Str, Type)>,
    names: Vec<(Str, Str)>,
}

impl Typed {
    // --- arguments

    /// getInvocationArgsAsIterable: the first argument, then the one after `n`. Null: no more.
    pub(super) fn first_arg(&self, call: Node) -> Node {
        let a = &self.t.ast;
        if a.token(call) != TAGGED_TEMPLATELIT {
            return a.second(call);
        }
        self.substitution(a.first(a.last(call)))
    }
    pub(super) fn next_arg(&self, call: Node, arg: Node) -> Node {
        let a = &self.t.ast;
        if a.token(call) != TAGGED_TEMPLATELIT {
            return a.next(arg);
        }
        self.substitution(a.next(a.parent(arg)))
    }
    fn substitution(&self, mut n: Node) -> Node {
        let a = &self.t.ast;
        while !n.is_null() && a.token(n) != TEMPLATELIT_SUB {
            n = a.next(n);
        }
        if n.is_null() { n } else { a.first(n) }
    }

    pub(super) fn infer_from_call(&mut self, n: Node, f: Type, flow: Flow) {
        let callee = self.t.ast.first(n);
        let f = if self.infer_templates(n, f, flow) { self.t.function(self.t.node_type(callee)) } else { f };
        self.infer_arguments(n, f);
        self.infer_bind(n);
    }

    /// updateBind, with describeFunctionBind.
    fn infer_bind(&mut self, n: Node) {
        let a = &self.t.ast;
        if a.token(n) != CALL {
            return;
        }
        let callee = a.first(n);
        let k = &self.infer_names;
        let first = a.next(callee);
        let after = |n: Node| if n.is_null() { n } else { a.next(n) };
        let last = if a.has_string(callee) { a.string(callee) } else { Str(0) };
        let is_global = |s| a.is_name_of(callee, s);
        let binds = |s| a.token(callee) == GETPROP && last == s && a.is_name_of(a.first(callee), self.words.goog);
        let (target, this, params) = if binds(k.bind)
            || is_global(k.goog_bind)
            || (last == k.call && a.is_qualified_as(callee, &[k.call, k.bind, crate::names::Names::PROTOTYPE, k.function]))
        {
            (first, after(first), after(after(first)))
        } else if binds(k.partial) || is_global(k.goog_partial) {
            (first, Node::NULL, after(first))
        } else if a.token(callee) == GETPROP && last == k.bind {
            (a.first(callee), first, after(first))
        } else {
            return;
        };
        if target.is_null() {
            return;
        }
        let count = if params.is_null() {
            0
        } else {
            let mut c = 0;
            let mut p = params;
            while !p.is_null() {
                c += 1;
                p = a.next(p);
            }
            c
        };
        let ty = self.type_of(target);
        let ty = self.t.restrict_not_null_or_undefined(ty);
        let mut f = self.t.function(ty);
        if f.is_null() {
            return;
        }
        if !this.is_null() && self.t.ast.token(target) == FUNCTION {
            let this = self.type_of(this);
            let this = self.t.to_object(this);
            let of = self.t.type_of_this(f);
            if !this.is_null() && !self.t.is_unknown(this) && self.t.is_unknown(of) {
                let mut b = FunctionBuilder::of(&mut self.t, f);
                (b.this, b.source) = (this, Node::NULL);
                f = b.build(&mut self.t);
                self.t.set_node_type(target, f);
            }
        }
        let ret = self.t.bind_return_type(f, count + 1);
        let of = self.type_of(callee);
        let of = self.t.function(of);
        if !of.is_null() && callee != target {
            let mut b = FunctionBuilder::of(&mut self.t, of);
            (b.ret, b.source) = (ret, Node::NULL);
            let of = b.build(&mut self.t);
            self.t.set_node_type(callee, of);
        }
        self.t.set_node_type(n, ret);
    }

    /// updateTypeOfArguments.
    fn infer_arguments(&mut self, n: Node, f: Type) {
        let params = self.t.params(f);
        let mut i = (self.t.ast.token(n) == TAGGED_TEMPLATELIT) as usize;
        let mut arg = self.first_arg(n);
        while i < params.len() && !arg.is_null() {
            let ty = self.type_of(arg);
            let p = self.t.param(params, i).ty;
            self.t.match_constraint(ty, p);
            if self.t.ast.token(arg) == FUNCTION && self.t.is_function(ty) {
                let u = self.t.union(p);
                let expected = if u.is_null() {
                    self.t.function(p)
                } else {
                    let l = self.t.alternates(u);
                    let mut all = (0..l.len()).map(|i| self.t.function(self.t.at(l, i)));
                    all.find(|f| !f.is_null()).unwrap_or(Type::NULL)
                };
                if !expected.is_null() {
                    let to = self.match_function(expected, self.t.function(ty), arg);
                    self.t.set_node_type(arg, to);
                }
            }
            i += 1;
            arg = self.next_arg(n, arg);
        }
    }
    fn match_function(&mut self, expected: Type, f: Type, node: Node) -> Type {
        let a = &self.t.ast;
        let says = |n: Node| {
            a.doc(n).is_some_and(|d| {
                a.docs.has(d, super::infer::DECLARES | bit::CONST) || a.docs.keys(d) & super::infer::DECLARES_BY != 0
            })
        };
        let has = |n: Node| a.doc(n).is_some();
        let declared = says(node) || has(a.first(node)) || a.children(a.second(node)).any(has);
        if !declared {
            return if self.t.max_arity(f) <= self.t.max_arity(expected) { expected } else { f };
        }
        let (this, that) = (self.t.type_of_this(f), self.t.type_of_this(expected));
        if self.t.is_unknown(this) && !self.t.is_unknown(that) {
            let mut b = FunctionBuilder::of(&mut self.t, f);
            b.this = that;
            return b.build(&mut self.t);
        }
        f
    }

    // --- templates

    /// inferTemplatedTypesForCall.
    fn infer_templates(&mut self, n: Node, f: Type, flow: Flow) -> bool {
        let mut keys = vec![];
        self.t.template_keys(f, &mut keys);
        if keys.is_empty() {
            return false;
        }
        for i in (1..keys.len()).rev() {
            if keys[..i].contains(&keys[i]) {
                keys.remove(i);
            }
        }
        let found = self.match_templates(n, f, flow);
        let mut values = Vec::with_capacity(keys.len());
        let mut transforms = false;
        for &k in &keys {
            let v = found.iter().find(|x| x.0 == k).map_or(self.t.native(Native::Unknown), |x| x.1);
            let bound = self.t.bound(k);
            values.push(if self.t.is_subtype(v, bound) { v } else { bound });
            transforms = transforms || !self.t.transformation(k).is_null();
        }
        if transforms {
            let mut x = Transform { scope: flow.scope, types: vec![], names: vec![] };
            for (&k, &v) in keys.iter().zip(&values) {
                if self.t.transformation(k).is_null() {
                    x.types.push((self.t.reference_name(k).expect("a template type has a name"), v));
                }
            }
            for i in 0..keys.len() {
                let made = self.t.transformation(keys[i]);
                if !made.is_null() {
                    let ty = self.transform(&mut x, made);
                    let ty = if self.t.is_empty_type(ty) { self.t.native(Native::Unknown) } else { ty };
                    values[i] = ty;
                    x.types.push((self.t.reference_name(keys[i]).expect("a template type has a name"), ty));
                }
            }
        }
        let (keys, values) = (self.t.list_of(&keys), self.t.list_of(&values));
        let (to, replaced) = self.t.replace_inferred(keys, values, f);
        let to = self.t.function(to);
        self.t.set_node_type(self.t.ast.first(n), to);
        self.t.set_node_type(n, self.t.return_type(to));
        replaced
    }

    /// InvocationTemplateTypeMatcher.match.
    fn match_templates(&mut self, n: Node, f: Type, flow: Flow) -> Vec<(Type, Type)> {
        let mut m = Matcher { found: vec![], seen: vec![] };
        let callee = self.t.ast.first(n);
        if matches!(self.t.ast.token(callee), GETPROP | GETELEM) {
            let of = self.t.ast.first(callee);
            let this = if self.t.ast.token(of) == SUPER { self.t.scope_this(flow.scope) } else { self.type_of(of) };
            let this = self.t.restrict_not_null_or_undefined(this);
            self.match_type(&mut m, self.t.type_of_this(f), this);
        }
        let params = self.t.params(f);
        let mut i = 0;
        if self.t.ast.token(n) == TAGGED_TEMPLATELIT {
            if params.is_empty() {
                return m.found;
            }
            self.match_type(&mut m, self.t.param(params, 0).ty, self.t.native(Native::ITemplateArray));
            i = 1;
        }
        let mut arg = self.first_arg(n);
        while i < params.len() && !arg.is_null() {
            let p = self.t.param(params, i);
            loop {
                let ty = self.type_of(arg);
                self.match_type(&mut m, p.ty, ty);
                arg = self.next_arg(n, arg);
                if !p.variadic || arg.is_null() {
                    break;
                }
            }
            i += 1;
        }
        m.found
    }
    fn match_params(&mut self, m: &mut Matcher, params: List, args: List) {
        let (mut i, mut k) = (0, 0);
        while i < params.len() && k < args.len() {
            let p = self.t.param(params, i);
            loop {
                self.match_type(m, p.ty, self.t.param(args, k).ty);
                k += 1;
                if !p.variadic || k == args.len() {
                    break;
                }
            }
            i += 1;
        }
    }
    /// matchTemplateTypesRecursive.
    fn match_type(&mut self, m: &mut Matcher, p: Type, arg: Type) {
        let key = self.t.template(p);
        if !key.is_null() {
            if self.t.is_unknown(arg) {
                return;
            }
            match m.found.iter().position(|x| x.0 == key) {
                Some(i) => m.found[i].1 = self.t.join(m.found[i].1, arg),
                None => m.found.push((key, arg)),
            }
            return;
        }
        let u = self.t.union(p);
        if !u.is_null() {
            let l = self.t.alternates(u);
            for i in 0..l.len() {
                self.match_type(m, self.t.at(l, i), arg);
            }
            return;
        }
        // Most parameters have no template type in them, but Java looks at these too: nothing
        // comes of it.
        if !self.t.has_templates(p) {
            return;
        }
        let u = self.t.union(arg);
        if !u.is_null() {
            let l = self.t.alternates(u);
            for i in 0..l.len() {
                self.match_type(m, p, self.t.at(l, i));
            }
            return;
        }
        let f = self.t.function(p);
        if !f.is_null() {
            let g = self.t.restrict_not_null_or_undefined(arg);
            let g = self.t.collapse_union(g);
            let g = self.t.function(g);
            if !g.is_null() && self.t.is_subtype(g, p) {
                self.match_type(m, self.t.type_of_this(f), self.t.type_of_this(g));
                self.match_type(m, self.t.return_type(f), self.t.return_type(g));
                self.match_params(m, self.t.params(f), self.t.params(g));
            }
        } else if self.t.is_record(p) && !self.t.is_nominal(p) {
            if m.seen.contains(&p) {
                return;
            }
            m.seen.push(p);
            let record = self.t.to_object(p);
            let o = self.t.restrict_not_null_or_undefined(arg);
            let o = self.t.to_object(o);
            if !o.is_null() && !self.t.is_unknown(o) && !self.t.is_empty_type(o) {
                for k in self.t.own_keys(record) {
                    if k.as_str().is_some() && self.t.has_property(o, k) {
                        let (x, y) = (self.t.property_type(record, k), self.t.property_type(o, k));
                        self.match_type(m, x, y);
                    }
                }
            }
            m.seen.pop();
        } else {
            let of = self.t.templatized(p);
            if of.is_null() {
                return;
            }
            let count = self.t.template_types(of).len();
            if count == 0 {
                return;
            }
            let o = self.t.restrict_not_null_or_undefined(arg);
            let o = self.t.collapse_union(o);
            let mut keys = vec![];
            self.t.template_keys(p, &mut keys);
            for &k in &keys[keys.len() - count..] {
                let (x, y) = (self.t.resolved_template(p, k), self.t.resolved_template(o, k));
                self.match_type(m, x, y);
            }
        }
    }

    /// traverseInstantiation.
    pub(super) fn instantiate(&mut self, n: Node, class: Type, flow: Flow) {
        let unknown = self.t.native(Native::Unknown);
        self.t.set_node_type(n, unknown);
        if class.is_null() || self.t.is_unknown(class) {
            return;
        }
        let f = self.t.restrict_not_null_or_undefined(class);
        let f = self.t.function(f);
        if f.is_null() || !self.t.is_constructor(f) {
            return;
        }
        self.infer_from_call(n, f, flow);
        let mut i = self.t.instance_type(f);
        if f != self.t.native(Native::ObjectFunction) && self.t.has_templates(f) {
            let of = self.t.templatized(i);
            if !of.is_null() {
                i = self.t.referenced(of);
            }
            let found = self.match_templates(n, f, flow);
            let types: Vec<Type> = self
                .t
                .own_template_keys(i)
                .iter()
                .map(|k| found.iter().find(|x| x.0 == *k).map_or(unknown, |x| x.1))
                .collect();
            let l = self.t.list_of(&types);
            i = self.t.templatize(i, l);
        }
        self.t.set_node_type(n, if i.is_null() { unknown } else { i });
    }

    // --- promises and iterables

    /// Promises.getResolvedType.
    pub(super) fn awaited(&mut self, ty: Type) -> Type {
        if self.t.is_unknown(ty) {
            return ty;
        }
        let u = self.t.union(ty);
        if !u.is_null() {
            let l = self.t.alternates(u);
            let all: Vec<Type> = (0..l.len()).map(|i| self.awaited(self.t.at(l, i))).collect();
            return self.t.join_all(&all);
        }
        let key = self.t.keys().thenable;
        if self.t.has_template_key(ty, key) {
            let of = self.t.resolved_template(ty, key);
            return self.awaited(of);
        }
        let thenable = self.t.native(Native::Thenable);
        if self.t.is_subtype(ty, thenable) { self.t.native(Native::Unknown) } else { ty }
    }
    /// maybeBoxIterableOrAsyncIterable: the type of the elements.
    pub(super) fn elements_if_iterable(&mut self, ty: Type) -> Option<Type> {
        let u = self.t.union(ty);
        let l = if u.is_null() { self.t.list_of(&[ty]) } else { self.t.alternates(u) };
        let mut all = Vec::with_capacity(l.len());
        for i in 0..l.len() {
            let x = self.t.at(l, i);
            let boxed = self.t.autoboxes_to(x);
            let x = if boxed.is_null() { x } else { boxed };
            let keys = self.t.keys();
            let (key, other) = (keys.iterable[0], keys.async_iterable[0]);
            let key = if self.t.is_subtype(x, self.t.native(Native::AsyncIterable)) {
                other
            } else if self.t.is_subtype(x, self.t.native(Native::Iterable)) {
                key
            } else {
                return None;
            };
            all.push(self.t.resolved_template(x, key));
        }
        Some(self.t.join_all(&all))
    }
    pub(super) fn elements_of(&mut self, ty: Type) -> Type {
        self.elements_if_iterable(ty).unwrap_or(self.t.native(Native::Unknown))
    }
    /// getReturnElementType.
    pub(super) fn returned_by(&mut self, iterable: Type) -> Type {
        let o = self.t.autobox(iterable);
        let k = self.t.keys();
        let keys = [k.iterable[1], k.iterator[1], k.iterator_like[1], k.async_iterable[1], k.async_iterator[1]];
        match keys.into_iter().find(|&k| self.t.has_template_key(o, k)) {
            Some(k) => self.t.resolved_template(o, k),
            None => self.t.native(Native::Unknown),
        }
    }

    // --- type transformations

    fn cannot(&mut self, code: &'static str, n: Node, text: String) -> Type {
        self.t.warn(code, n, text);
        self.t.native(Native::Unknown)
    }
    fn name_text(&self, s: Str) -> String {
        self.t.ast.names.text(s)
    }
    fn keyword(&self, call: Node) -> &[u8] {
        let a = &self.t.ast;
        a.names.get(a.string(a.first(call)))
    }
    fn args(&self, call: Node) -> Vec<Node> {
        self.t.ast.children(call).skip(1).collect()
    }
    fn type_var(x: &Transform, name: Str) -> Option<Type> {
        x.types.iter().rev().find(|v| v.0 == name).map(|v| v.1)
    }
    fn name_var(x: &Transform, name: Str) -> Option<Str> {
        x.names.iter().rev().find(|v| v.0 == name).map(|v| v.1)
    }
    /// evalInternal.
    fn transform(&mut self, x: &mut Transform, n: Node) -> Type {
        match self.t.ast.token(n) {
            STRINGLIT => {
                let name = self.t.ast.string(n);
                let ty = self.type_for_transform(x, name);
                if !ty.is_null() {
                    return ty;
                }
                let text = format!("Reference to an unknown type name {}", self.name_text(name));
                return self.cannot("TYPENAME_UNDEFINED", n, text);
            }
            NAME => {
                let name = self.t.ast.string(n);
                return Self::type_var(x, name).unwrap_or_else(|| {
                    let text = format!("Reference to an unknown type variable {}", self.name_text(name));
                    self.cannot("TYPEVAR_UNDEFINED", n, text)
                });
            }
            _ => {}
        }
        let args = self.args(n);
        match self.keyword(n) {
            b"none" => self.t.native(Native::No),
            b"all" => self.t.native(Native::All),
            b"unknown" => self.t.native(Native::Unknown),
            b"type" => {
                let base = self.transform(x, args[0]);
                if !self.t.is_raw_templatized(base) {
                    let text = format!("The type {} cannot be templatized", self.t.text(base));
                    return self.cannot("BASETYPE_INVALID", n, text);
                }
                let types: Vec<Type> = args[1..].iter().map(|&a| self.transform(x, a)).collect();
                let base = self.t.to_object(base);
                self.t.templatized_with(base, &types)
            }
            b"union" => {
                let types: Vec<Type> = args.iter().map(|&a| self.transform(x, a)).collect();
                self.t.join_all(&types)
            }
            b"rawTypeOf" => {
                let ty = self.transform(x, args[0]);
                let of = self.t.templatized(ty);
                if of.is_null() {
                    let text = format!("Expected templatized type in rawTypeOf found {}", self.t.text(ty));
                    return self.cannot("TEMPTYPE_INVALID", n, text);
                }
                self.t.referenced(of)
            }
            b"templateTypeOf" => {
                let ty = self.transform(x, args[0]);
                let of = self.t.templatized(ty);
                if of.is_null() {
                    let text = format!("Expected templatized type in templateTypeOf found {}", self.t.text(ty));
                    return self.cannot("TEMPTYPE_INVALID", n, text);
                }
                let (i, l) = (self.t.ast.number(args[1]) as i32, self.t.template_types(of));
                if i as usize >= l.len() {
                    let text = format!(
                        "Index out of bounds in templateTypeOf: expected a number less than {}, found {i}",
                        l.len()
                    );
                    return self.cannot("INDEX_OUTOFBOUNDS", n, text);
                }
                self.t.at(l, i as usize)
            }
            b"record" => self.transform_record(x, n, &args),
            b"typeExpr" => self.t.from_doc(args[0], x.scope),
            b"cond" => {
                let i = if self.holds(x, args[0]) { 1 } else { 2 };
                self.transform(x, args[i])
            }
            b"mapunion" => self.map_union(x, n, args[0], args[1]),
            b"maprecord" => self.map_record(x, n, args[0], args[1]),
            b"typeOfVar" => {
                let name = self.t.ast.string(args[0]);
                let v = self.t.find(x.scope, name);
                if v != 0 && !self.t.var(v).ty.is_null() {
                    return self.t.var(v).ty;
                }
                let text = format!("Variable {} is undefined in the scope", self.name_text(name));
                self.cannot("VAR_UNDEFINED", n, text)
            }
            b"instanceOf" => {
                let ty = self.transform(x, args[0]);
                if self.t.is_unknown(ty) || !self.t.is_constructor(ty) {
                    let shown = self.t.display_name(ty).unwrap_or_else(|| "null".into());
                    return self.cannot("INVALID_CTOR", n, format!("Expected a constructor type, found {shown}"));
                }
                self.t.instance_type(self.t.function(ty))
            }
            b"printType" => {
                let ty = self.transform(x, args[1]);
                println!("{}{}", self.name_text(self.t.ast.string(args[0])), self.t.text(ty));
                ty
            }
            b"propType" => {
                let ty = self.transform(x, args[1]);
                let o = self.t.to_object(ty);
                if o.is_null() {
                    let text = format!("Expected object type, found {}", self.t.text(ty));
                    return self.cannot("PROPTYPE_INVALID", n, text);
                }
                self.t.property_type(o, self.t.ast.string(args[0]).into())
            }
            _ => unreachable!("the parser of the comment has checked the names"),
        }
    }
    /// getType.
    fn type_for_transform(&mut self, x: &Transform, name: Str) -> Type {
        let ty = self.t.type_by_name(x.scope, name);
        if !ty.is_null() {
            return ty;
        }
        let v = self.t.find(x.scope, name);
        if v == 0 {
            return Type::NULL;
        }
        let (ty, node) = (self.t.var(v).ty, self.t.var(v).node);
        if !ty.is_null() {
            if self.t.is_constructor(ty) || self.t.is_interface(ty) {
                let i = self.t.instance_type(self.t.function(ty));
                let of = self.t.templatized(i);
                return if of.is_null() { i } else { self.t.referenced(of) };
            }
            let e = self.t.enum_element(ty);
            return if e.is_null() { ty } else { self.t.primitive(e) };
        }
        let d = if node.is_null() { None } else { self.t.ast.best_doc(node) };
        match d {
            Some(d) if self.t.ast.docs.get(d, prop::TYPEDEF_TYPE).is_some() => {
                self.t.evaluate(self.t.ast.docs.ty(d, prop::TYPEDEF_TYPE), x.scope)
            }
            _ => Type::NULL,
        }
    }
    /// evalBoolean.
    fn holds(&mut self, x: &mut Transform, n: Node) -> bool {
        let (a, b) = (self.t.ast.first(n), self.t.ast.last(n));
        match self.t.ast.token(n) {
            NOT => return !self.holds(x, a),
            AND => return self.holds(x, a) && self.holds(x, b),
            OR => return self.holds(x, a) || self.holds(x, b),
            _ => {}
        }
        let args = self.args(n);
        match self.keyword(n) {
            b"streq" => {
                let s = [args[0], args[1]].map(|n| {
                    let name = self.t.ast.string(n);
                    if self.t.ast.token(n) != NAME {
                        return name;
                    }
                    Self::name_var(x, name).unwrap_or_else(|| {
                        let text = format!("Reference to an unknown string variable {}", self.name_text(name));
                        self.cannot("UNKNOWN_STRVAR", n, text);
                        Str(0)
                    })
                });
                return s[0] != Str(0) && s[0] == s[1];
            }
            b"isDefined" => return Self::type_var(x, self.t.ast.string(args[0])).is_some(),
            _ => {}
        }
        let types: Vec<Type> = args.iter().map(|&a| self.transform(x, a)).collect();
        let ty = types[0];
        match self.keyword(n) {
            b"eq" => self.t.equal(ty, types[1]),
            b"sub" => self.t.is_subtype(ty, types[1]),
            b"isCtor" => self.t.is_constructor(ty),
            b"isTemplatized" => self.t.is_templatized(ty),
            b"isRecord" => self.t.is_record(ty),
            b"isUnknown" => self.t.is_unknown(ty),
            _ => unreachable!("the parser of the comment has checked the names"),
        }
    }
    fn fields(&mut self, of: Type) -> Vec<(Str, Type, Node)> {
        let keys = self.t.own_keys(of);
        keys.into_iter()
            .filter_map(|k| Some((k.as_str()?, self.t.property_type(of, k), Node::NULL)))
            .collect()
    }
    /// putNewPropInPropertyMap.
    fn put_field(&mut self, all: &mut Vec<(Str, Type, Node)>, f: (Str, Type, Node)) {
        let Some(i) = all.iter().position(|x| x.0 == f.0) else {
            all.push(f);
            return;
        };
        let both = self.t.is_record(f.1) && self.t.is_record(all[i].1);
        all[i].1 = if both { self.join_records(&[all[i].1, f.1]) } else { f.1 };
    }
    fn join_records(&mut self, records: &[Type]) -> Type {
        let mut all = vec![];
        for &r in records {
            for f in self.fields(r) {
                self.put_field(&mut all, f);
            }
        }
        self.t.make_record(all, true)
    }
    /// evalRecordType.
    fn transform_record(&mut self, x: &mut Transform, n: Node, args: &[Node]) -> Type {
        let mut records = vec![];
        for &a in args {
            let ty = if self.t.ast.token(a) == OBJECTLIT { self.literal_record(x, a) } else { self.transform(x, a) };
            let o = self.t.to_object(ty);
            if o.is_null() || self.t.is_unknown(o) {
                let text = format!("Expected a record type, found {}", self.t.text(ty));
                return self.cannot("RECPARAM_INVALID", n, text);
            }
            let r = self.t.record(o);
            if !r.is_null() {
                records.push(r);
                continue;
            }
            let fields = self.fields(o);
            if !fields.is_empty() {
                records.push(self.t.make_record(fields, true));
            }
        }
        self.join_records(&records)
    }
    /// evalRecord.
    fn literal_record(&mut self, x: &mut Transform, n: Node) -> Type {
        let mut all: Vec<(Str, Type, Node)> = vec![];
        for p in self.t.ast.children(n).collect::<Vec<_>>() {
            let a = &self.t.ast;
            let (name, value) = if a.token(p) == COMPUTED_PROP {
                let v = a.string(a.first(p));
                let Some(name) = Self::name_var(x, v) else {
                    let text = format!("Reference to an unknown name variable {}", self.name_text(v));
                    return self.cannot("UNKNOWN_NAMEVAR", n, text);
                };
                (name, a.second(p))
            } else {
                (a.string(p), a.first(p))
            };
            let ty = self.transform(x, value);
            match all.iter_mut().find(|f| f.0 == name) {
                Some(f) => f.1 = ty,
                None => all.push((name, ty, Node::NULL)),
            }
        }
        self.t.make_record(all, true)
    }
    fn param_name(&self, f: Node, i: usize) -> Str {
        let a = &self.t.ast;
        a.children(a.second(f)).nth(i).map_or(Str(0), |p| a.string(p))
    }
    fn taken(&mut self, n: Node, name: Str) -> Type {
        let text = format!("The variable {} is already defined", self.name_text(name));
        self.cannot("DUPLICATE_VARIABLE", n, text)
    }
    fn map_union(&mut self, x: &mut Transform, n: Node, of: Node, f: Node) -> Type {
        let (name, body) = (self.param_name(f, 0), self.t.ast.last(f));
        if Self::type_var(x, name).is_some() {
            return self.taken(n, name);
        }
        let ty = self.transform(x, of);
        let u = self.t.union(ty);
        let l = if u.is_null() { self.t.list_of(&[ty]) } else { self.t.alternates(u) };
        let mut all = vec![];
        for i in 0..l.len() {
            x.types.push((name, self.t.at(l, i)));
            all.push(self.transform(x, body));
            x.types.pop();
        }
        if u.is_null() { all[0] } else { self.t.join_all(&all) }
    }
    fn map_record(&mut self, x: &mut Transform, n: Node, of: Node, f: Node) -> Type {
        let object = self.t.native(Native::Object);
        let ty = self.transform(x, of);
        if self.t.equal(ty, object) {
            return object;
        }
        if !self.t.is_record(ty) {
            let text = format!("The first parameter of a maprecord must be a record type, found {}", self.t.text(ty));
            return self.cannot("RECTYPE_INVALID", of, text);
        }
        let (key, value, body) = (self.param_name(f, 0), self.param_name(f, 1), self.t.ast.last(f));
        if Self::name_var(x, key).is_some() {
            return self.taken(n, key);
        }
        if Self::type_var(x, value).is_some() {
            return self.taken(n, value);
        }
        let mut all = vec![];
        for (name, ty, _) in self.fields(self.t.to_object(ty)) {
            x.types.push((value, ty));
            x.names.push((key, name));
            let to = self.transform(x, body);
            x.types.pop();
            x.names.pop();
            if self.t.is_unknown(to) {
                return self.t.native(Native::Unknown);
            }
            if self.t.is_empty_type(to) || self.t.equal(to, object) {
                continue;
            }
            if !self.t.is_record(to) {
                let text = format!(
                    "The body of a maprecord function must evaluate to a record type or a no type, found {}",
                    self.t.text(to)
                );
                return self.cannot("MAPRECORD_BODY_INVALID", n, text);
            }
            for f in self.fields(self.t.to_object(to)) {
                self.put_field(&mut all, f);
            }
        }
        self.t.make_record(all, true)
    }

    /// getBigIntPresence.
    pub(super) fn bigint(&mut self, ty: Type) -> BigInt {
        if self.t.is_only_bigint(ty) {
            return BigInt::All;
        }
        let e = self.t.enum_element(ty);
        if !e.is_null() {
            return self.bigint(self.t.primitive(e));
        }
        let u = self.t.union(ty);
        if u.is_null() {
            return BigInt::None;
        }
        let (mut big, mut number, mut other) = (false, false, false);
        let l = self.t.alternates(u);
        for i in 0..l.len() {
            let x = self.t.at(l, i);
            if self.bigint(x) != BigInt::None {
                big = true;
            } else if self.t.is_number(x) && !self.t.is_unknown(x) {
                number = true;
            } else {
                other = true;
            }
        }
        match (big, number, other) {
            (false, ..) => BigInt::None,
            (_, _, true) => BigInt::OrOther,
            (_, true, _) => BigInt::OrNumber,
            _ => BigInt::All,
        }
    }
    /// The class of the type itself, not of what a name stands for.
    pub(super) fn is_symbol_value(&self, ty: Type) -> bool {
        matches!(self.t.class(ty), Class::Symbol | Class::KnownSymbol)
    }
}

/// BigIntPresence.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BigInt {
    None,
    All,
    OrNumber,
    OrOther,
}
