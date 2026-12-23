//! PeepholeReplaceKnownMethods: calls of methods of the language whose result is known.
use super::fold::power;
use crate::colors::Color;
use crate::node::{Ast, Node};
use crate::print::{cost, java_string};
use crate::program::Program;
use crate::token::Token::*;
use crate::values::{TWO_POW_53, from_units, is_space, join, text_to_number, to_int32, trim_space, units};
use num_bigint::BigInt;

/// String.indexOf.
fn index_of(s: &[u16], what: &[u16], from: i32) -> Option<usize> {
    let from = from.max(0) as usize;
    if what.is_empty() {
        return Some(from.min(s.len()));
    }
    (from..(s.len() + 1).saturating_sub(what.len())).find(|&i| s[i..].starts_with(what))
}
/// String.lastIndexOf.
fn last_index_of(s: &[u16], what: &[u16], from: i32) -> Option<usize> {
    let last = s.len().checked_sub(what.len())?.min(usize::try_from(from).ok()?);
    (0..=last).rev().find(|&i| s[i..].starts_with(what))
}
/// Changes the letters of a text; halves of characters stay.
fn map_letters(s: &[u8], f: fn(&str) -> String) -> Vec<u8> {
    let mut out = vec![];
    for c in s.utf8_chunks() {
        out.extend(f(c.valid()).bytes());
        out.extend(c.invalid());
    }
    out
}
/// normalizeNumericString.
fn normalized(s: &[u8]) -> &[u8] {
    let start = s.iter().take_while(|&&c| c == b'0').count();
    let mut end = s.len();
    if s.contains(&b'.') {
        while end > 0 && s[end - 1] == b'0' {
            end -= 1;
        }
        if end > 0 && s[end - 1] == b'.' {
            end -= 1;
        }
    }
    if start + 1 >= end { s } else { &s[start..end] }
}

impl Ast {
    /// The three parts of `x.concat(…)` where x is an array for sure (createConcatFunctionCallForNode).
    fn is_array(&self, n: Node) -> bool {
        self.token(n) == ARRAYLIT || self.token(n) == CALL && !self.concat_receiver(n).is_null()
    }
    fn concat_receiver(&self, n: Node) -> Node {
        let f = self.first(n);
        let is = self.token(f) == GETPROP && self.names.get(self.string(f)) == b"concat" && self.is_array(self.first(f));
        if is { self.first(f) } else { Node::NULL }
    }
}

impl Program {
    pub(super) fn known_methods(&mut self, n: Node, late: bool) -> Node {
        let a = &self.ast;
        if a.token(n) != CALL {
            return n;
        }
        if late {
            let f = a.first(n);
            let is = a.token(f) == NAME && a.names.get(a.string(f)) == b"goog$weakUsage"
                || a.token(f) == GETPROP && a.names.get(a.string(f)) == b"weakUsage" && {
                    let g = a.first(f);
                    a.token(g) == NAME && a.names.get(a.string(g)) == b"goog"
                };
            if is {
                let name = a.next(f);
                self.ast.detach(name);
                return self.put(n, name);
            }
        }
        let n = self.fold_join(n);
        if self.ast.token(n) != CALL {
            return n;
        }
        let n = self.fold_concat(n);
        let a = &self.ast;
        let f = a.first(n);
        let is_number_function = |s: &[u8]| s == b"parseInt" || s == b"parseFloat";
        match a.token(f) {
            GETPROP => {
                let owner = a.first(f);
                if self.normalized && a.token(owner) == NAME {
                    match a.names.get(a.string(owner)) {
                        b"Array" => return self.fold_array_function(n, f),
                        b"Math" => return self.fold_math(n, f),
                        b"Number" => return self.fold_number_function(n, f),
                        _ => {}
                    }
                }
                self.fold_string_method(n, f)
            }
            NAME if self.normalized && is_number_function(a.names.get(a.string(f))) => {
                let argument = a.next(f);
                if argument.is_null() || a.token(argument) != STRINGLIT && !a.is_number_like(argument) {
                    return n;
                }
                self.fold_parse(n, f, argument)
            }
            _ => n,
        }
    }

    fn put_text(&mut self, n: Node, s: &[u8]) -> Node {
        let new = self.text(s);
        self.put(n, new)
    }
    fn put_boolean(&mut self, n: Node, v: bool) -> Node {
        let new = self.plain_boolean(v);
        self.put(n, new)
    }
    fn put_number(&mut self, n: Node, v: f64) -> Node {
        let new = self.number_node(v, n);
        self.put(n, new)
    }

    fn fold_array_function(&mut self, n: Node, f: Node) -> Node {
        let a = &self.ast;
        let x = a.next(f);
        match a.names.get(a.string(f)) {
            b"of" => {
                self.ast.detach(f);
                let new = self.ast.make(ARRAYLIT);
                self.ast.move_children(n, new);
                self.put(n, new)
            }
            b"isArray" if x.is_null() => self.put_boolean(n, false),
            b"isArray" if a.next(x).is_null() && !self.may_do(x) => {
                let is_array = a.token(x) == ARRAYLIT;
                if !is_array && !a.is_immutable(x) && !matches!(a.token(x), OBJECTLIT | REGEXP | FUNCTION | CLASS) {
                    return n;
                }
                self.put_boolean(n, is_array)
            }
            _ => n,
        }
    }

    fn fold_number_function(&mut self, n: Node, f: Node) -> Node {
        let a = &self.ast;
        let name = a.names.get(a.string(f));
        let x = a.next(f);
        if name == b"parseInt" || name == b"parseFloat" {
            if x.is_null() || a.token(x) != STRINGLIT && !a.is_number_like(x) {
                return n;
            }
            return self.fold_parse(n, f, x);
        }
        if x.is_null() || !a.next(x).is_null() || !matches!(name, b"isFinite" | b"isNaN" | b"isSafeInteger") || self.may_do(x)
        {
            return n;
        }
        let v = match a.number_of(x, false) {
            Some(v) => match name {
                b"isFinite" => v.is_finite(),
                b"isNaN" => v.is_nan(),
                _ => v.abs() < TWO_POW_53 && v.trunc() == v,
            },
            None if a.is_literal_value(x, false) => false,
            None => return n,
        };
        self.put_boolean(n, v)
    }

    fn fold_math(&mut self, n: Node, f: Node) -> Node {
        let a = &self.ast;
        let mut all = vec![];
        for x in a.children(n).skip(1) {
            let Some(v) = self.effects().number(x) else { return n };
            all.push(v);
        }
        let name = a.names.get(a.string(f));
        let one = if let [x] = all[..] {
            match name {
                b"abs" => Some(x.abs()),
                b"ceil" => Some(x.ceil()),
                b"floor" => Some(x.floor()),
                b"fround" => (x.is_nan() || x as f32 as f64 == x).then_some(x),
                b"round" => Some(match x {
                    x if !x.is_finite() || x == x.floor() => x,
                    -0.5..0.0 => -0.0,
                    x if x - x.floor() >= 0.5 => x.floor() + 1.0,
                    x => x.floor(),
                }),
                b"sign" => Some(if x == 0.0 || x.is_nan() { x } else { x.signum() }),
                b"trunc" => Some(x.trunc()),
                b"clz32" => Some((to_int32(x) as u32).leading_zeros() as f64),
                _ => None,
            }
        } else {
            None
        };
        // Zero is more than minus zero here.
        let more = |x: f64, y: f64| x.is_nan() || !y.is_nan() && (x > y || x == y && y.is_sign_negative());
        let v = match name {
            _ if one.is_some() => one.unwrap(),
            b"max" => all.iter().fold(f64::NEG_INFINITY, |x, &y| if more(x, y) { x } else { y }),
            b"min" => -all.iter().fold(f64::NEG_INFINITY, |x, &y| if more(x, -y) { x } else { -y }),
            b"imul" if all.len() < 2 => 0.0,
            b"imul" => to_int32(all[0]).wrapping_mul(to_int32(all[1])) as f64,
            b"pow" if all.len() == 2 => power(all[0], all[1]),
            _ => return n,
        };
        self.put_number(n, v)
    }

    /// tryFoldParseNumber.
    fn fold_parse(&mut self, n: Node, f: Node, x: Node) -> Node {
        let a = &self.ast;
        let is_int = a.names.get(a.string(f)) == b"parseInt";
        let second = a.next(x);
        let mut radix = 0;
        if !second.is_null() {
            if !is_int || !a.next(second).is_null() || a.token(second) != NUMBER {
                return n;
            }
            let v = a.number(second);
            if v.trunc() != v || v == 1.0 || !(0.0..=36.0).contains(&v) {
                return n;
            }
            radix = v as u32;
        }
        if !is_int && a.is_number_like(x) {
            let v = a.number_value(x).expect("a number");
            return self.put_number(n, v);
        }
        let Some(all) = self.effects().text(x) else { return n };
        let mut s = trim_space(&all);
        if !is_int {
            if text_to_number(&all).is_none() || s.is_empty() {
                return n;
            }
            if s == b"0" {
                let new = self.ast.make_number(0.0);
                return self.put(n, new);
            }
            let Some(v) = std::str::from_utf8(s).ok().and_then(|s| s.trim().parse::<f64>().ok()) else { return n };
            if normalized(s) != normalized(java_string(v).as_bytes()) {
                return n;
            }
            return self.put_number(n, v);
        }
        let is_negative = s.first() == Some(&b'-');
        if is_negative || s.first() == Some(&b'+') {
            s = &s[1..];
        }
        if (radix == 0 || radix == 16) && s.len() > 1 && s[..2].eq_ignore_ascii_case(b"0x") {
            radix = 16;
            s = &s[2..];
        } else if radix == 0 {
            radix = 10;
        }
        let end = s.iter().take_while(|&&c| (c as char).is_digit(radix)).count();
        if end == 0 {
            return n;
        }
        let v: f64 = BigInt::parse_bytes(&s[..end], radix).expect("digits").to_string().parse().expect("a number");
        self.put_number(n, if is_negative { -v } else { v })
    }

    fn fold_string_method(&mut self, n: Node, f: Node) -> Node {
        let a = &self.ast;
        let of = a.first(f);
        let is_literal = a.token(of) == STRINGLIT;
        if !is_literal && self.color(of) != Color::STRING {
            return n;
        }
        let x = a.next(f);
        let y = if x.is_null() { x } else { a.next(x) };
        let is_last = !y.is_null() && a.next(y).is_null();
        let method = a.names.get(a.string(f));
        let e = self.effects();
        let int = |n: Node| e.number(n).map(|v| v as i32);
        if is_literal {
            if method == b"split" {
                return self.fold_split(n, of, x, y);
            }
            let text = a.names.get(a.string(of));
            if x.is_null() {
                let s = match method {
                    b"toLowerCase" => map_letters(text, str::to_lowercase),
                    b"toUpperCase" => map_letters(text, str::to_uppercase),
                    b"trim" | b"trimStart" | b"trimLeft" | b"trimEnd" | b"trimRight" => {
                        let mut s = &units(text)[..];
                        let space = |c: Option<&u16>| c.is_some_and(|&c| c == 0x0B || is_space(c as u32));
                        while !method.ends_with(b"End") && !method.ends_with(b"Right") && space(s.first()) {
                            s = &s[1..];
                        }
                        while !method.ends_with(b"Start") && !method.ends_with(b"Left") && space(s.last()) {
                            s = &s[..s.len() - 1];
                        }
                        from_units(s)
                    }
                    b"at" => return self.fold_at(n, of, x),
                    _ => return n,
                };
                return self.put_text(n, &s);
            }
            if a.is_immutable(x) {
                match method {
                    b"indexOf" | b"lastIndexOf" | b"includes" | b"startsWith" | b"endsWith" => {
                        return self.fold_search(n, of, x, y);
                    }
                    b"at" => return self.fold_at(n, of, x),
                    b"substr" | b"substring" | b"slice" => {
                        let s = units(text);
                        let len = s.len() as i64;
                        let Some(start) = int(x) else { return n };
                        let start = start as i64;
                        let mut end = len;
                        if !y.is_null() {
                            let Some(v) = int(y).filter(|_| is_last) else { return n };
                            end = if method == b"substr" { start + v as i64 } else { v as i64 };
                        }
                        if start < 0 || end > len || start > end {
                            return n;
                        }
                        return self.put_text(n, &from_units(&s[start as usize..end as usize]));
                    }
                    b"charAt" | b"charCodeAt" => {
                        if a.token(x) != NUMBER || !y.is_null() {
                            return n;
                        }
                        let i = a.number(x) as i32;
                        let s = units(text);
                        let Some(&c) = usize::try_from(i).ok().and_then(|i| s.get(i)) else { return n };
                        if method == b"charAt" {
                            return self.put_text(n, &from_units(&[c]));
                        }
                        let new = self.ast.make_number(c as f64);
                        return self.put(n, new);
                    }
                    b"replace" | b"replaceAll" => {
                        if !is_last || a.token(x) != STRINGLIT || a.token(y) != STRINGLIT {
                            return n;
                        }
                        let new = a.names.get(a.string(y));
                        if new.contains(&b'$') {
                            return n;
                        }
                        let (s, what, new) = (units(text), units(a.names.get(a.string(x))), units(new));
                        let is_first = method == b"replace";
                        let mut out = vec![];
                        let mut from = 0;
                        while let Some(i) = index_of(&s, &what, from as i32) {
                            out.extend_from_slice(&s[from..i]);
                            out.extend_from_slice(&new);
                            from = i + what.len();
                            if is_first || from >= s.len() && what.is_empty() {
                                break;
                            }
                            if what.is_empty() {
                                out.push(s[from]);
                                from += 1;
                            }
                        }
                        if is_first && out.is_empty() && index_of(&s, &what, 0).is_none() {
                            return n;
                        }
                        out.extend_from_slice(&s[from..]);
                        let new = self.text(&from_units(&out));
                        self.at(new, of);
                        return self.put(n, new);
                    }
                    _ => {}
                }
            }
        }
        // One character of a string: charAt is shorter.
        if is_last
            && matches!(method, b"substr" | b"substring" | b"slice")
            && let (Some(start), Some(v)) = (int(x), int(y))
            && start >= 0
            && (if method == b"substr" { v } else { v.wrapping_sub(start) }) == 1
        {
            let s = self.ast.names.add(b"charAt");
            self.ast.set_string(f, s);
            self.ast.detach(y);
            self.changed(n);
        }
        n
    }

    fn fold_search(&mut self, n: Node, of: Node, x: Node, y: Node) -> Node {
        let a = &self.ast;
        let method = a.names.get(a.string(a.first(n)));
        let Some(what) = self.effects().text(x) else { return n };
        let (s, what) = (units(a.names.get(a.string(of))), units(&what));
        let len = s.len();
        if !y.is_null() && !a.next(y).is_null() {
            return n;
        }
        if method == b"indexOf" || method == b"lastIndexOf" {
            let is_first = method == b"indexOf";
            let mut from = if is_first { 0 } else { len as i32 };
            if !y.is_null() {
                if a.token(y) != NUMBER {
                    return n;
                }
                from = a.number(y) as i32;
            }
            let i = if is_first { index_of(&s, &what, from) } else { last_index_of(&s, &what, from) };
            return self.put_number(n, i.map_or(-1.0, |i| i as f64));
        }
        let mut at = if method == b"endsWith" { len } else { 0 };
        if !y.is_null() {
            if self.may_do(y) {
                return n;
            }
            if a.is_number_like(y) {
                at = a.number_value(y).expect("a number").clamp(0.0, len as f64) as usize;
            } else if a.token(y) == NULL {
                at = 0;
            } else if !a.is_undefined(y) {
                return n;
            }
        }
        let v = match method {
            b"includes" => index_of(&s, &what, at as i32).is_some(),
            b"startsWith" => s[at..].starts_with(&what),
            _ => s[..at].ends_with(&what),
        };
        self.put_boolean(n, v)
    }

    fn fold_at(&mut self, n: Node, of: Node, x: Node) -> Node {
        let a = &self.ast;
        let mut at = 0.0;
        if !x.is_null() {
            let Some(v) = self.effects().number(x).filter(|_| a.next(x).is_null()) else { return n };
            at = if v.is_nan() { 0.0 } else { v.trunc() };
        }
        let s = units(a.names.get(a.string(of)));
        if at < 0.0 {
            at += s.len() as f64;
        }
        if at < 0.0 || at >= s.len() as f64 {
            let new = self.void_zero(n);
            return self.put(n, new);
        }
        self.put_text(n, &from_units(&[s[at as usize]]))
    }

    fn fold_split(&mut self, n: Node, of: Node, x: Node, y: Node) -> Node {
        let a = &self.ast;
        let s = units(a.names.get(a.string(of)));
        let mut limit = s.len() + 1;
        let mut by = None;
        if !x.is_null() {
            match a.token(x) {
                STRINGLIT => by = Some(units(a.names.get(a.string(x)))),
                NULL => {}
                _ => return n,
            }
            if !y.is_null() {
                if !a.is_number_like(y) {
                    return n;
                }
                limit = limit.min(to_int32(a.number_value(y).expect("a number")) as u32 as usize);
            }
        }
        let mut parts: Vec<Vec<u8>> = vec![];
        match by {
            _ if limit == 0 => {}
            None => parts.push(from_units(&s)),
            Some(by) if by.is_empty() => parts.extend(s.iter().take(limit).map(|&c| from_units(&[c]))),
            Some(by) => {
                let mut start = 0;
                while parts.len() < limit
                    && let Some(i) = index_of(&s, &by, start as i32)
                {
                    parts.push(from_units(&s[start..i]));
                    start = i + by.len();
                }
                if parts.len() < limit {
                    parts.push(from_units(&s[start..]));
                }
            }
        }
        let new = self.ast.make(ARRAYLIT);
        for s in parts {
            let c = self.text(&s);
            self.at(c, of);
            self.ast.add_back(new, c);
        }
        self.put(n, new)
    }

    /// tryFoldArrayJoin: `["a", "b", x].join("")`.
    fn fold_join(&mut self, n: Node) -> Node {
        let a = &self.ast;
        let f = a.first(n);
        if a.token(f) != GETPROP || a.token(a.first(f)) != ARRAYLIT || a.names.get(a.string(f)) != b"join" {
            return n;
        }
        let array = a.first(f);
        let by = a.next(f);
        if !by.is_null() && (!a.next(by).is_null() || !a.is_immutable(by)) {
            return n;
        }
        let is_comma = |by: Node| a.is_undefined(by) || a.token(by) == STRINGLIT && a.names.get(a.string(by)) == b",";
        let mut text = b",".to_vec();
        if !by.is_null() && !a.is_undefined(by) {
            text = a.string_value(by).unwrap_or(b"null".to_vec());
        }
        if !by.is_null() && is_comma(by) {
            self.ast.detach(by);
            self.changed(n);
            // For Java it still counts below.
        }
        // The new elements: an old one, or a text and the last element that is in it.
        let a = &self.ast;
        let mut all: Vec<Result<Node, (Vec<u8>, Node)>> = vec![];
        for c in a.children(array) {
            if !a.is_immutable(c) && a.token(c) != EMPTY {
                all.push(Ok(c));
                continue;
            }
            let is_none = a.token(c) == EMPTY || a.token(c) == NULL || a.is_undefined(c);
            let Some(s) = (if is_none { Some(vec![]) } else { a.string_value(c) }) else { return n };
            match all.last_mut() {
                Some(Err((before, last))) => {
                    *before = join(&join(before, &text), &s);
                    *last = c;
                }
                _ => all.push(Err((s, c))),
            }
        }
        if all.is_empty() {
            return self.put_text(n, b"");
        }
        let mut size = all.len() - 1;
        for x in &all {
            size += match x {
                Ok(c) => cost(a, *c),
                Err((s, _)) => units(s).len() + 2,
            };
        }
        let old_size = cost(a, n);
        if all.len() == 1 {
            return match all.pop() {
                Some(Err((s, last))) if size <= old_size => {
                    let new = self.text(&s);
                    self.at(new, last);
                    self.put(n, new)
                }
                _ => n,
            };
        }
        size += "[].join()".len() + if by.is_null() { 0 } else { cost(a, by) };
        if a.child_count(array) == all.len() || size > old_size {
            return n;
        }
        self.ast.detach_children(array);
        for x in all {
            let c = match x {
                Ok(c) => c,
                Err((s, last)) => {
                    let c = self.text(&s);
                    self.at(c, last)
                }
            };
            self.ast.add_back(array, c);
        }
        self.changed(array);
        n
    }

    /// tryToFoldArrayConcat: `[].concat(x)` and `x.concat(y).concat(z)`.
    fn fold_concat(&mut self, n: Node) -> Node {
        if !self.normalized {
            return n;
        }
        let a = &self.ast;
        let mut of = a.concat_receiver(n);
        if of.is_null() {
            return n;
        }
        let x = a.second(n);
        if a.token(of) == ARRAYLIT && a.first(of).is_null() && !x.is_null() && a.is_array(x) {
            self.ast.detach(x);
            self.ast.replace(of, x);
            self.changed(n);
            of = x;
        }
        let a = &self.ast;
        if a.token(of) != CALL || a.concat_receiver(of).is_null() || a.children(n).skip(1).any(|c| self.may_do(c)) {
            return n;
        }
        loop {
            let c = self.ast.second(n);
            if c.is_null() {
                break;
            }
            self.ast.detach(c);
            self.ast.add_back(of, c);
        }
        self.ast.detach(of);
        self.put(n, of)
    }
}
