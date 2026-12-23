//! JSType.toString and toAnnotationString.
use super::*;

/// MAX_PRETTY_PRINTED_PROPERTIES.
const MAX_SHOWN: usize = 10;

struct Text {
    /// WTF-8.
    out: Vec<u8>,
    annotation: bool,
    indent: usize,
}

impl Text {
    fn push(&mut self, s: &str) {
        self.out.extend_from_slice(s.as_bytes());
    }
    fn line(&mut self) {
        self.out.push(b'\n');
        self.out.extend(std::iter::repeat_n(b' ', 2 * self.indent));
    }
}

impl Types {
    pub fn text(&mut self, t: Type) -> String {
        String::from_utf8_lossy(&self.text_bytes(t)).into_owned()
    }
    pub fn text_bytes(&mut self, t: Type) -> Vec<u8> {
        let mut x = Text { out: Vec::new(), annotation: false, indent: 0 };
        self.write(&mut x, t);
        x.out
    }
    /// getDisplayName.
    pub fn display_name(&mut self, t: Type) -> Option<String> {
        match self.class(t) {
            Class::Unknown => return Some("Unknown".into()),
            Class::All => return Some("<Any Type>".into()),
            _ if self.is_value(t) => return Some(self.text(t)),
            Class::Enum => return self.display_name(self.elements_type(t)),
            _ if !self.is_object_class(t) => return None,
            _ => {}
        }
        let name = self.reference_name(t)?;
        let mut s = self.ast.names.text(name);
        if let Some(from) = s.find('(') {
            let to = s.rfind(')').map_or(0, |i| i + 1);
            s = s[..from].to_string() + &s[to..];
        }
        Some(s)
    }
    pub fn annotation(&mut self, t: Type, explicit: bool) -> Vec<u8> {
        let mut x = Text { out: Vec::new(), annotation: true, indent: 0 };
        if explicit { self.write_non_null(&mut x, t) } else { self.write(&mut x, t) }
        x.out
    }

    fn write(&mut self, x: &mut Text, t: Type) {
        match self.class(t) {
            Class::Boolean => x.push("boolean"),
            Class::Null => x.push("null"),
            Class::Number => x.push("number"),
            Class::BigInt => x.push("bigint"),
            Class::String => x.push("string"),
            Class::Symbol => x.push("symbol"),
            Class::KnownSymbol => self.write_name(x, Some(Str(self.rec(t).data))),
            Class::Void => x.push("undefined"),
            Class::All => x.push("*"),
            Class::Unknown => x.push(if self.has(t, bit::CHECKED) { "??" } else { "?" }),
            Class::No => x.push(if x.annotation { "?" } else { "None" }),
            Class::NoObject => x.push(if x.annotation { "?" } else { "NoObject" }),
            Class::NoResolved => {
                if x.annotation {
                    return x.push("?");
                }
                x.push("NoResolvedType<");
                let n = self.reference_name(t);
                self.write_name(x, n);
                x.push(">");
            }
            Class::Union => {
                let l = self.unions[self.rec(t).data as usize].list;
                let mut parts: Vec<Vec<u8>> = (0..l.len())
                    .map(|i| {
                        let mut part = Text { out: Vec::new(), ..*x };
                        self.write(&mut part, self.at(l, i));
                        part.out
                    })
                    .collect();
                parts.sort_by(|a, b| compare_strings(a, b));
                x.push("(");
                x.out.extend(parts.join(&b'|'));
                x.push(")");
            }
            Class::EnumElement => {
                if x.annotation {
                    return self.write(x, self.link(t));
                }
                self.write_name(x, self.obj_name(t));
                x.push("<");
                self.write(x, self.link(t));
                x.push(">");
            }
            Class::Enum => {
                if x.annotation {
                    return x.push("!Object");
                }
                self.write_name(x, self.obj_name(t));
            }
            Class::Named => {
                if self.is_resolved(t) && !self.is_no_resolved(t) {
                    return self.write(x, self.link(t));
                }
                let n = self.reference_name(t);
                self.write_name(x, n);
            }
            Class::Template => {
                let n = self.reference_name(t);
                self.write_name(x, n);
                if self.link(t) != self.native(Native::Unknown) {
                    x.push(" extends ");
                    self.write(x, self.link(t));
                }
            }
            Class::Templatized => {
                self.write(x, self.link(t));
                let l = self.template_types(t);
                for i in 0..l.len() {
                    x.push(if i == 0 { "<" } else { "," });
                    self.write(x, self.at(l, i));
                }
                if !l.is_empty() {
                    x.push(">");
                }
            }
            Class::Instance => {
                let c = self.link(t);
                let name = self.reference_name(c);
                if name.is_none() {
                    return self.write_object(x, t);
                }
                if x.annotation {
                    return self.write_normalized(x, name);
                }
                if name == Some(Str(0)) {
                    let n = self.fun(c).source;
                    let (file, line) = if n.is_null() {
                        ("unknown", 0)
                    } else {
                        let p = self.ast.place(n)[0];
                        let f = self.ast.file_of(p);
                        (&*f.name, f.line_column(p - f.base).0)
                    };
                    x.push(&format!("<anonymous@{file}:{line}>"));
                }
                self.write_name(x, name);
            }
            Class::Prototype | Class::Record => self.write_object(x, t),
            Class::Function => self.write_function(x, t),
            Class::None => x.push("null"),
        }
    }
    fn write_name(&self, x: &mut Text, n: Option<Str>) {
        x.out.extend_from_slice(n.map_or(b"null", |n| self.ast.names.get(n)));
    }
    /// getNormalizedReferenceName: without the part in parentheses that a delegate has.
    fn write_normalized(&self, x: &mut Text, n: Option<Str>) {
        let s = self.ast.names.get(n.expect("a name"));
        match s.iter().position(|&c| c == b'(') {
            None => x.out.extend_from_slice(s),
            Some(from) => {
                let to = s.iter().rposition(|&c| c == b')').map_or(0, |i| i + 1);
                x.out.extend_from_slice(&s[..from]);
                x.out.extend_from_slice(&s[to..]);
            }
        }
    }
    fn write_non_null(&mut self, x: &mut Text, t: Type) {
        if x.annotation
            && self.is_object(t)
            && !self.is_unknown(t)
            && !self.is_template(t)
            && !self.is_record(t)
            && !self.is_function(t)
            && !self.is_union(t)
            && !self.is_literal_object(t)
        {
            x.push("!");
        }
        self.write(x, t);
    }

    fn write_object(&mut self, x: &mut Text, t: Type) {
        if self.has_reference_name(t) {
            let n = self.reference_name(t);
            return if x.annotation { self.write_normalized(x, n) } else { self.write_name(x, n) };
        }
        if !self.has(t, bit::PRETTY) {
            return x.push(if x.annotation { "?" } else { "{...}" });
        }
        self.set(t, bit::PRETTY, false);
        let shown = self.shown_properties(t);
        let many = !x.annotation && shown.len() > 1;
        x.push("{");
        x.indent += 1;
        if many {
            x.line();
        }
        for (i, &(k, ty)) in shown.iter().enumerate() {
            if !x.annotation && i == MAX_SHOWN {
                x.push("...");
                break;
            }
            if k.as_symbol().is_some() {
                x.push("[");
                self.write_name(x, Some(self.shown_name(k)));
                x.push("]");
            } else {
                self.write_name(x, k.as_str());
            }
            x.push(": ");
            self.write_non_null(x, ty);
            if i + 1 < shown.len() {
                x.push(",");
                if many { x.line() } else { x.push(" ") }
            }
        }
        x.indent -= 1;
        if many {
            x.line();
        }
        x.push("}");
        self.set(t, bit::PRETTY, true);
    }
    pub fn shown_name(&self, k: Key) -> Str {
        k.as_str().unwrap_or_else(|| Str(self.rec(k.as_symbol().unwrap()).data))
    }
    fn shown_properties(&mut self, t: Type) -> Vec<(Key, Type)> {
        let mut all: Vec<(Key, Type)> = Vec::new();
        let mut o = t;
        while !o.is_null() && !self.is_native_object(o) && all.len() <= MAX_SHOWN {
            for k in self.own_keys(o) {
                let ty = self.property_type(o, k);
                if let Err(i) = self.place_of(&all, k, ty) {
                    all.insert(i, (k, ty));
                }
            }
            o = self.implicit_prototype(o);
        }
        all
    }
    /// Where a property is among the sorted ones, or belongs.
    fn place_of(&mut self, all: &[(Key, Type)], k: Key, ty: Type) -> Result<usize, usize> {
        // The keys of an object come sorted.
        let (mut from, mut to) = (0, all.len());
        while from < to {
            let i = if to == all.len() { to - 1 } else { from.midpoint(to) };
            let (l, u) = all[i];
            let (a, b) = (self.shown_name(k), self.shown_name(l));
            let names = &self.ast.names;
            let mut o = compare_strings(names.get(a), names.get(b));
            if o.is_eq() {
                o = k.as_symbol().is_some().cmp(&l.as_symbol().is_some());
                if o.is_eq() && k.as_symbol().is_some() {
                    let (a, b) = (self.text_bytes(ty), self.text_bytes(u));
                    o = compare_strings(&a, &b);
                }
            }
            match o {
                std::cmp::Ordering::Equal => return Ok(i),
                std::cmp::Ordering::Less => to = i,
                std::cmp::Ordering::Greater => from = i + 1,
            }
        }
        Err(from)
    }

    fn write_function(&mut self, x: &mut Text, f: Type) {
        if !self.has(f, bit::PRETTY) || f == self.native(Native::Function) {
            return x.push(if x.annotation { "!Function" } else { "Function" });
        }
        if self.has_instance_type(f) && !self.fun(f).source.is_null() {
            x.push("(typeof ");
            self.write(x, self.instance_type(f));
            return x.push(")");
        }
        self.set(f, bit::PRETTY, false);
        x.push("function(");
        let this = self.fun(f).this;
        let known = self.class(this) != Class::Unknown;
        if known {
            x.push(if self.is_constructor(f) { "new:" } else { "this:" });
            self.write(x, this);
        }
        let l = self.params(f);
        for i in 0..l.len() {
            if i > 0 || known {
                x.push(", ");
            }
            let p = self.param(l, i);
            if p.variadic {
                x.push("...");
                self.write_non_null(x, p.ty);
            } else if p.optional {
                let u = self.union(p.ty);
                let ty = if u.is_null() { p.ty } else { self.union_without(u, self.native(Native::Void)) };
                self.write_non_null(x, ty);
                x.push("=");
            } else {
                self.write_non_null(x, p.ty);
            }
        }
        x.push("): ");
        self.write_non_null(x, self.fun(f).ret);
        self.set(f, bit::PRETTY, true);
    }
}
