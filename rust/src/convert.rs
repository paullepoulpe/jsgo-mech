//! From oxc's tree to the compiler's: what com.google.javascript.jscomp.parsing.IRFactory makes
//! of the tree of Closure's own parser. The nodes, their properties and their positions are the
//! same. Not here yet: features, errors, @closureUnaware.
//!
//! oxc's tree has no trailing commas, no parentheses around a target of an assignment, and no
//! place for what is left out (`for (;;)`, `[,a]`): those are read from the text.
use crate::jsdoc::{Builder, Doc, Parser as DocParser, Scratch, prop};
use crate::names::Str;
use crate::node::{Ast, File, NOWHERE, Node, flag};
use crate::token::Token::{self, *};
use oxc_ast::ast::*;
use oxc_span::{GetSpan, Span};

pub fn convert(ast: &mut Ast, file: File, program: &Program) -> Node {
    let base = file.base;
    ast.files.push(file);
    Convert::new(ast, base, program).program(program)
}

/// The tree of the expression of a `@template T := expression =:`. Its places mean nothing.
pub(crate) fn type_transformation(ast: &mut Ast, text: &[u8]) -> Option<Node> {
    let text = str::from_utf8(text).ok()?;
    let allocator = oxc_allocator::Allocator::default();
    let p = oxc_parser::Parser::new(&allocator, text, oxc_span::SourceType::script()).parse();
    p.diagnostics.is_empty().then(|| Convert::new(ast, 0, &p.program).program(&p.program))
}

/// A `/** */` or `/*! */` comment.
struct Comment {
    start: u32,
    end: u32,
    important: bool,
    parsed: bool,
}

struct Convert<'x> {
    ast: &'x mut Ast,
    base: u32,
    text: &'x [u8],
    comments: Vec<Comment>,
    /// The next JSDoc comment that has no node yet, and where it ends (IRFactory.CommentTracker).
    pending: usize,
    pending_end: u32,
    scratch: Scratch,
    /// What the file says about itself (firstFileoverview, licenseBuilder).
    overview: Option<Builder>,
    licenses: Vec<Str>,
}

fn sp(start: u32, end: u32) -> Span {
    Span::new(start, end)
}

/// A number as JavaScript writes it (DToA.numberToString), as in keys: `{1.50: x}` has the key 1.5.
pub fn number_to_string(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v < 0.0 {
        return format!("-{}", number_to_string(-v));
    }
    if v == 0.0 {
        return "0".into();
    }
    if v.is_infinite() {
        return "Infinity".into();
    }
    let e = format!("{v:e}");
    let (mantissa, exp) = e.split_once('e').unwrap();
    let digits = mantissa.replace('.', "");
    let (k, n) = (digits.len() as i32, exp.parse::<i32>().unwrap() + 1);
    if k <= n && n <= 21 {
        digits + &"0".repeat((n - k) as usize)
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{}", "0".repeat(-n as usize), digits)
    } else {
        let point = if k > 1 { "." } else { "" };
        format!("{}{point}{}e{}{}", &digits[..1], &digits[1..], if n > 0 { "+" } else { "" }, n - 1)
    }
}

impl<'x> Convert<'x> {
    fn new(ast: &'x mut Ast, base: u32, program: &Program<'x>) -> Self {
        let text = program.source_text.as_bytes();
        let comments = program
            .comments
            .iter()
            .filter(|c| c.is_block() && c.span.end - c.span.start > 4)
            .filter(|c| matches!(text[c.span.start as usize + 2], b'*' | b'!'))
            .map(|c| Comment {
                start: c.span.start,
                end: c.span.end,
                important: text[c.span.start as usize + 2] == b'!',
                parsed: false,
            })
            .collect();
        let mut c = Convert {
            ast,
            base,
            text,
            comments,
            pending: 0,
            pending_end: 0,
            scratch: Scratch::default(),
            overview: None,
            licenses: Vec::new(),
        };
        c.pend(0);
        c
    }

    // --- JSDoc

    fn pend(&mut self, mut i: usize) {
        while self.comments.get(i).is_some_and(|c| c.important) {
            i += 1;
        }
        self.pending = i;
        self.pending_end = self.comments.get(i).map_or(u32::MAX, |c| c.end);
    }

    /// The JSDoc of what starts at p: the last comment before it that nothing has taken
    /// (IRFactory.parseJSDocInfoOnToken).
    fn doc(&mut self, p: u32) -> Option<Doc> {
        if self.pending_end > p { None } else { self.take_doc(p, false) }
    }
    /// The same where a comment may be only a type (parseInlineJSDocAt).
    fn inline_doc(&mut self, p: u32) -> Option<Doc> {
        if self.pending_end > p { None } else { self.take_doc(p, true) }
    }
    #[cold]
    fn take_doc(&mut self, p: u32, inline: bool) -> Option<Doc> {
        let mut i = self.pending;
        while self.pending_end <= p {
            i = self.pending;
            self.pend(i + 1);
        }
        let c = &mut self.comments[i];
        if inline && !self.text[c.start as usize..c.end as usize].contains(&b'@') {
            c.parsed = true;
            let (from, to) = (c.start + 3, c.end);
            DocParser::new(self.ast, &mut self.scratch, self.text, from, to, self.base).parse_inline();
            return self.scratch.info.populated.then(|| self.scratch.info.build(&mut self.ast.docs));
        }
        let of_a_node = self.parse_comment(i) && self.scratch.info.populated;
        of_a_node.then(|| self.scratch.info.build(&mut self.ast.docs))
    }

    /// False: the comment was about the file (handlePossibleFileOverviewJsDoc).
    fn parse_comment(&mut self, i: usize) -> bool {
        let c = &mut self.comments[i];
        c.parsed = true;
        let (from, to, important) = (c.start + 3, c.end, c.important);
        let mut p = DocParser::new(self.ast, &mut self.scratch, self.text, from, to, self.base);
        if important {
            p.parse_important();
        } else {
            p.parse();
        }
        if let Some(l) = self.scratch.license
            && !self.licenses.contains(&l)
        {
            self.licenses.push(l);
        }
        if self.scratch.is_overview {
            match &mut self.overview {
                Some(o) => o.merge(&self.scratch.info),
                None => self.overview = Some(std::mem::take(&mut self.scratch.info)),
            }
        }
        !self.scratch.is_overview
    }

    /// The comments no node took can still be about the file. Then the file has its JSDoc.
    fn file_doc(&mut self, script: Node) {
        for i in 0..self.comments.len() {
            if !self.comments[i].parsed {
                let len = self.ast.len();
                if self.parse_comment(i) {
                    self.ast.truncate(len);
                }
            }
        }
        if self.overview.is_none() && self.licenses.is_empty() {
            return;
        }
        let mut b = self.overview.take().unwrap_or_default();
        if !self.licenses.is_empty() {
            let mut all = Vec::new();
            for &l in &self.licenses {
                all.extend_from_slice(self.ast.names.get(l));
            }
            b.license(self.ast.names.add(&all));
        }
        let d = b.build(&mut self.ast.docs);
        self.ast.set_doc(script, d);
    }

    fn documented(&mut self, n: Node, d: Option<Doc>) -> Node {
        if let Some(d) = d {
            self.ast.set_doc(n, d);
        }
        n
    }
    /// The same for an expression in parentheses: one with a type is a cast.
    fn cast(&mut self, mut n: Node, d: Option<Doc>, s: Span) -> Node {
        if d.is_some_and(|d| self.ast.docs.get(d, prop::TYPE).is_some()) {
            n = self.with(CAST, s, &[n]);
        }
        self.documented(n, d)
    }

    /// Whether a comment before x is for something in parentheses that x starts with
    /// (IRFactory.findNearestNode).
    fn starts_with_paren(&self, mut x: &Expression) -> bool {
        loop {
            x = match x {
                Expression::ParenthesizedExpression(_) => return true,
                Expression::CallExpression(c) => &c.callee,
                Expression::BinaryExpression(b) => &b.left,
                Expression::LogicalExpression(b) => &b.left,
                Expression::ConditionalExpression(c) => &c.test,
                Expression::StaticMemberExpression(m) => &m.object,
                Expression::ComputedMemberExpression(m) => &m.object,
                Expression::PrivateFieldExpression(m) => &m.object,
                Expression::SequenceExpression(s) => &s.expressions[0],
                Expression::AssignmentExpression(a) => {
                    return a.span.start < a.left.span().start || self.target_starts_with_paren(&a.left);
                }
                Expression::UpdateExpression(u) => {
                    let place = if u.prefix { self.skip(u.span.start + 2) } else { u.span.start };
                    return place < u.argument.span().start || self.simple_starts_with_paren(&u.argument);
                }
                _ => return false,
            }
        }
    }
    fn target_starts_with_paren(&self, t: &AssignmentTarget) -> bool {
        t.as_simple_assignment_target().is_some_and(|t| self.simple_starts_with_paren(t))
    }
    fn simple_starts_with_paren(&self, t: &SimpleAssignmentTarget) -> bool {
        t.as_member_expression().is_some_and(|m| self.member_starts_with_paren(m))
    }
    fn member_starts_with_paren(&self, m: &MemberExpression) -> bool {
        let object = m.object();
        self.starts_with_paren(object)
    }

    // --- nodes

    fn at(&mut self, n: Node, s: Span) -> Node {
        if self.ast.place(n)[0] == NOWHERE {
            self.put(n, s);
        }
        n
    }
    fn put(&mut self, n: Node, mut s: Span) {
        // In Closure's scanner a template starts after its backquote, and so does every tree
        // that starts with one.
        if self.byte(s.start) == b'`' && self.ast.token(n) != TEMPLATELIT_STRING {
            s.start += 1;
        }
        self.ast.set_place(n, [self.base + s.start, s.end.saturating_sub(s.start)]);
    }
    fn node(&mut self, t: Token, s: Span) -> Node {
        let n = self.ast.make(t);
        self.put(n, s);
        n
    }
    fn with(&mut self, t: Token, s: Span, children: &[Node]) -> Node {
        let n = self.node(t, s);
        for &c in children {
            self.ast.add_back(n, c);
        }
        n
    }
    fn str_node(&mut self, t: Token, text: &[u8], s: Span) -> Node {
        let v = self.ast.names.add(text);
        self.str_node_of(t, v, s)
    }
    fn str_node_of(&mut self, t: Token, v: Str, s: Span) -> Node {
        let n = self.ast.make_string(t, v);
        self.put(n, s);
        n
    }
    fn on(&mut self, n: Node, f: u32) {
        self.ast.set(n, f, true);
    }
    fn src(&self, s: Span) -> &'x [u8] {
        &self.text[s.start as usize..s.end as usize]
    }
    fn like(&mut self, n: Node, other: Node) -> Node {
        let p = self.ast.place(other);
        self.ast.set_place(n, p);
        n
    }

    // --- the text between the parts oxc keeps

    /// The offset of the next token at or after p.
    fn skip(&self, p: u32) -> u32 {
        let t = self.text;
        let mut i = p as usize;
        loop {
            match t.get(i) {
                Some(b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C) => i += 1,
                Some(b'/') if t.get(i + 1) == Some(&b'/') => {
                    while i < t.len() && t[i] != b'\n' && t[i] != b'\r' && !self.separator(i) {
                        i += 1;
                    }
                }
                Some(b'/') if t.get(i + 1) == Some(&b'*') => {
                    i += 2;
                    while !t[i..].starts_with(b"*/") {
                        i += 1;
                    }
                    i += 2;
                }
                Some(0xC2) if t[i + 1] == 0xA0 => i += 2,
                Some(0xE3) if t[i + 1] == 0x80 && t[i + 2] == 0x80 => i += 3,
                Some(0xEF) if t[i + 1] == 0xBB && t[i + 2] == 0xBF => i += 3,
                Some(0xE2) if self.separator(i) => i += 3,
                _ => return i as u32,
            }
        }
    }
    fn separator(&self, i: usize) -> bool {
        matches!(self.text.get(i..i + 3), Some([0xE2, 0x80, 0xA8 | 0xA9]))
    }
    fn byte(&self, p: u32) -> u8 {
        self.text.get(p as usize).copied().unwrap_or(0)
    }
    /// The offset of the comma after what ends at p, if there is one.
    fn comma(&self, mut p: u32) -> Option<u32> {
        loop {
            p = self.skip(p);
            match self.byte(p) {
                b')' => p += 1, // of a target whose parentheses oxc drops
                b',' => return Some(p),
                _ => return None,
            }
        }
    }
    fn trailing_comma(&mut self, n: Node, last_end: Option<u32>) {
        if let Some(e) = last_end {
            let p = self.skip(e);
            if self.byte(p) == b',' {
                self.on(n, flag::TRAILING_COMMA);
            }
        }
    }
    /// A target of an assignment, whose tree starts at or after `place`; oxc drops parentheses
    /// around one. `under`: its own start is one of something in parentheses.
    fn target_at(
        &mut self,
        place: u32,
        s: Span,
        inline: bool,
        under: bool,
        make: &mut dyn FnMut(&mut Self) -> Node,
    ) -> (Node, u32) {
        let open = self.skip(place);
        if open < s.start && self.byte(open) == b'(' {
            let d = if inline { self.inline_doc(open) } else { self.doc(open) };
            let (n, end) = self.target_at(open + 1, s, false, under, make);
            self.on(n, flag::IS_PARENTHESIZED);
            let close = self.skip(end) + 1;
            let n = if inline { self.documented(n, d) } else { self.cast(n, d, sp(open, close)) };
            return (n, close);
        }
        let d = match (inline, under) {
            (true, _) => self.inline_doc(s.start),
            (_, true) => None,
            _ => self.doc(s.start),
        };
        let n = make(self);
        (self.documented(n, d), s.end)
    }
    fn target(&mut self, place: u32, t: &AssignmentTarget, inline: bool) -> Node {
        let under = self.pending_end != u32::MAX && self.target_starts_with_paren(t);
        self.target_at(place, t.span(), inline, under, &mut |c| c.bare_target(t)).0
    }

    // --- program, statements

    fn program(&mut self, p: &Program) -> Node {
        let all = sp(0, self.text.len() as u32);
        let script = self.node(SCRIPT, all);
        self.directives(script, &p.directives);
        for s in &p.body {
            let n = self.statement(s);
            self.ast.add_back(script, n);
        }
        self.use_strict(script);
        let goog = self.is_goog_module(script);
        let es6 = p.body.iter().any(|s| s.is_module_declaration()) || self.has_import_meta(script);
        if goog || es6 {
            let body = self.node(MODULE_BODY, all);
            self.ast.move_children(script, body);
            self.ast.add_back(script, body);
            self.on(script, if goog { flag::GOOG_MODULE } else { flag::ES6_MODULE });
        }
        self.file_doc(script);
        script
    }

    fn has_import_meta(&self, script: Node) -> bool {
        (script.0 as usize..self.ast.len()).any(|i| self.ast.token(Node(i as u32)) == IMPORT_META)
    }

    fn is_goog_module(&self, script: Node) -> bool {
        let a = &*self.ast;
        let statement = a.first(script);
        if statement.is_null() || a.token(statement) != EXPR_RESULT {
            return false;
        }
        let call = a.first(statement);
        if a.token(call) != CALL {
            return false;
        }
        let callee = a.first(call);
        let arg = a.next(callee);
        a.token(callee) == GETPROP
            && a.names.get(a.string(callee)) == b"module"
            && a.token(a.first(callee)) == NAME
            && a.names.get(a.string(a.first(callee))) == b"goog"
            && !arg.is_null()
            && a.next(arg).is_null()
            && a.token(arg) == STRINGLIT
    }

    fn directives(&mut self, parent: Node, list: &[Directive]) {
        for d in list {
            let doc = self.doc(d.expression.span.start);
            let s = self.string_literal(&d.expression);
            self.documented(s, doc);
            let n = self.with(EXPR_RESULT, d.span, &[s]);
            self.ast.add_back(parent, n);
        }
    }

    /// IRFactory.parseDirectives
    fn use_strict(&mut self, n: Node) {
        loop {
            let s = self.ast.first(n);
            if s.is_null() || self.ast.token(s) != EXPR_RESULT {
                return;
            }
            let d = self.ast.first(s);
            if self.ast.token(d) != STRINGLIT || self.ast.names.get(self.ast.string(d)) != b"use strict" {
                return;
            }
            self.ast.detach(s);
            self.on(n, flag::USE_STRICT);
        }
    }

    fn statements(&mut self, parent: Node, list: &[Statement]) {
        for s in list {
            let n = self.statement(s);
            self.ast.add_back(parent, n);
        }
    }

    fn doc_block(&mut self, b: &BlockStatement) -> Node {
        let d = self.doc(b.span.start);
        let n = self.block(b);
        self.documented(n, d)
    }
    fn block(&mut self, b: &BlockStatement) -> Node {
        let n = self.node(BLOCK, b.span);
        self.statements(n, &b.body);
        n
    }

    /// IRFactory.transformBlock
    fn body(&mut self, s: &Statement) -> Node {
        let n = self.statement(s);
        if self.ast.token(n) == BLOCK {
            return n;
        }
        let b = self.ast.make(BLOCK);
        self.like(b, n);
        if self.ast.token(n) != EMPTY {
            self.ast.add_back(b, n);
        }
        self.on(b, flag::ADDED_BLOCK);
        b
    }

    fn label(&mut self, l: &LabelIdentifier) -> Node {
        self.str_node(LABEL_NAME, l.name.as_bytes(), l.span)
    }

    fn empty(&mut self, start: u32, end: u32) -> Node {
        self.node(EMPTY, sp(start, end))
    }

    fn statement(&mut self, s: &Statement) -> Node {
        let d = match s {
            Statement::ExpressionStatement(_)
            | Statement::LabeledStatement(_)
            | Statement::ExportAllDeclaration(_)
            | Statement::ExportDefaultDeclaration(_)
            | Statement::ExportDeclaration(_)
            | Statement::ExportNamedDeclaration(_)
            | Statement::ExportFromDeclaration(_) => None,
            s => self.doc(s.span().start),
        };
        let n = self.bare_statement(s);
        self.documented(n, d)
    }

    fn bare_statement(&mut self, s: &Statement) -> Node {
        match s {
            Statement::BlockStatement(b) => self.block(b),
            Statement::BreakStatement(b) => {
                let l = b.label.as_ref().map(|l| self.label(l));
                self.with(BREAK, b.span, l.as_slice())
            }
            Statement::ContinueStatement(b) => {
                let l = b.label.as_ref().map(|l| self.label(l));
                self.with(CONTINUE, b.span, l.as_slice())
            }
            Statement::DebuggerStatement(d) => self.node(DEBUGGER, d.span),
            Statement::DoWhileStatement(d) => {
                let body = self.body(&d.body);
                let test = self.expr(&d.test);
                self.with(DO, d.span, &[body, test])
            }
            Statement::EmptyStatement(e) => self.node(EMPTY, e.span),
            Statement::ExpressionStatement(e) => {
                let x = self.expr(&e.expression);
                self.with(EXPR_RESULT, e.span, &[x])
            }
            Statement::ForInStatement(f) => {
                let left = self.for_left(&f.left, f.span.start + 3);
                let right = self.expr(&f.right);
                let body = self.body(&f.body);
                self.with(FOR_IN, f.span, &[left, right, body])
            }
            Statement::ForOfStatement(f) => {
                let mut open = self.skip(f.span.start + 3);
                if f.r#await {
                    open = self.skip(open + 5);
                }
                let left = self.for_left(&f.left, open);
                let right = self.expr(&f.right);
                let body = self.body(&f.body);
                self.with(if f.r#await { FOR_AWAIT_OF } else { FOR_OF }, f.span, &[left, right, body])
            }
            Statement::ForStatement(f) => self.for_loop(f),
            Statement::IfStatement(i) => {
                let test = self.expr(&i.test);
                let then = self.body(&i.consequent);
                let n = self.with(IF, i.span, &[test, then]);
                if let Some(e) = &i.alternate {
                    let e = self.body(e);
                    self.ast.add_back(n, e);
                }
                n
            }
            Statement::LabeledStatement(l) => {
                let name = self.label(&l.label);
                let body = self.statement(&l.body);
                if self.ast.token(body) == FUNCTION {
                    return body; // An error in Closure, which goes on without the label.
                }
                // Closure takes the place before it parses the statement.
                let colon = self.skip(l.label.span.end) + 1;
                self.with(LABEL, sp(l.span.start, colon), &[name, body])
            }
            Statement::ReturnStatement(r) => {
                let x = r.argument.as_ref().map(|x| self.expr(x));
                self.with(RETURN, r.span, x.as_slice())
            }
            Statement::SwitchStatement(s) => {
                let x = self.expr(&s.discriminant);
                let body = self.node(SWITCH_BODY, s.span);
                for c in &s.cases {
                    let d = self.doc(c.span.start);
                    let mut span = c.span;
                    if c.test.is_none() {
                        // Closure takes the place before it parses the statements.
                        span.end = self.skip(span.start + 7) + 1;
                    }
                    let b = self.node(BLOCK, span);
                    self.on(b, flag::ADDED_BLOCK);
                    let n = match &c.test {
                        Some(t) => {
                            let t = self.expr(t);
                            self.with(CASE, span, &[t, b])
                        }
                        None => self.with(DEFAULT_CASE, span, &[b]),
                    };
                    self.statements(b, &c.consequent);
                    self.documented(n, d);
                    self.ast.add_back(body, n);
                }
                self.with(SWITCH, s.span, &[x, body])
            }
            Statement::ThrowStatement(t) => {
                let x = self.expr(&t.argument);
                self.with(THROW, t.span, &[x])
            }
            Statement::TryStatement(t) => self.try_statement(t),
            Statement::WhileStatement(w) => {
                let test = self.expr(&w.test);
                let body = self.body(&w.body);
                self.with(WHILE, w.span, &[test, body])
            }
            Statement::WithStatement(w) => {
                let x = self.expr(&w.object);
                let body = self.body(&w.body);
                self.with(WITH, w.span, &[x, body])
            }
            Statement::VariableDeclaration(d) => self.variables(d),
            Statement::FunctionDeclaration(f) => self.function(f),
            Statement::ClassDeclaration(c) => self.class(c),
            Statement::ImportDeclaration(i) => self.import(i),
            Statement::ExportAllDeclaration(e) => {
                let none = self.node(EMPTY, e.span);
                let from = self.string_literal(&e.source);
                let n = self.with(EXPORT, e.span, &[none, from]);
                self.on(n, flag::EXPORT_ALL_FROM);
                n
            }
            Statement::ExportDefaultDeclaration(e) => {
                let d = match &e.declaration {
                    ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
                        let d = self.doc(f.span.start);
                        let n = self.function(f);
                        self.documented(n, d)
                    }
                    ExportDefaultDeclarationKind::ClassDeclaration(c) => {
                        let d = self.doc(c.span.start);
                        let n = self.class(c);
                        self.documented(n, d)
                    }
                    x => self.expr(x.to_expression()),
                };
                let n = self.with(EXPORT, e.span, &[d]);
                self.on(n, flag::EXPORT_DEFAULT);
                n
            }
            Statement::ExportDeclaration(e) => {
                let doc = self.doc(e.declaration.span().start);
                let d = match &e.declaration {
                    Declaration::VariableDeclaration(d) => {
                        let n = self.variables(d);
                        // The semicolon belongs to the export.
                        let end = d.declarations.last().unwrap().span.end;
                        self.put(n, sp(d.span.start, end));
                        n
                    }
                    Declaration::FunctionDeclaration(f) => self.function(f),
                    Declaration::ClassDeclaration(c) => self.class(c),
                    d => panic!("not JavaScript: {:?}", d.span()),
                };
                self.documented(d, doc);
                self.with(EXPORT, e.span, &[d])
            }
            Statement::ExportNamedDeclaration(e) => {
                let specs = self.export_specs(&e.specifiers, e.span);
                self.with(EXPORT, e.span, &[specs])
            }
            Statement::ExportFromDeclaration(e) => {
                let specs = self.export_specs(&e.specifiers, e.span);
                let from = self.string_literal(&e.source);
                self.with(EXPORT, e.span, &[specs, from])
            }
            s => panic!("not JavaScript: {:?}", s.span()),
        }
    }

    fn export_name(&mut self, m: &ModuleExportName) -> Node {
        let d = self.doc(m.span().start);
        let n = match m {
            ModuleExportName::IdentifierName(i) => self.str_node(NAME, i.name.as_bytes(), i.span),
            ModuleExportName::IdentifierReference(i) => self.str_node(NAME, i.name.as_bytes(), i.span),
            ModuleExportName::StringLiteral(s) => self.string_literal(s),
        };
        self.documented(n, d)
    }

    fn export_specs(&mut self, list: &[ExportSpecifier], span: Span) -> Node {
        let specs = self.node(EXPORT_SPECS, span);
        for s in list {
            let d = self.doc(s.span.start);
            let local = self.export_name(&s.local);
            let exported = self.export_name(&s.exported);
            let n = self.with(EXPORT_SPEC, s.span, &[local, exported]);
            if s.local.span() == s.exported.span() {
                self.on(n, flag::IS_SHORTHAND_PROPERTY);
            }
            self.documented(n, d);
            self.ast.add_back(specs, n);
        }
        specs
    }

    fn import(&mut self, i: &ImportDeclaration) -> Node {
        let mut default = None;
        let mut second = None;
        let mut specs = Vec::new();
        for s in i.specifiers.iter().flatten() {
            match s {
                ImportDeclarationSpecifier::ImportDefaultSpecifier(d) => {
                    default = Some(self.binding_name(&d.local));
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(d) => {
                    second = Some(self.str_node(IMPORT_STAR, d.local.name.as_bytes(), d.local.span));
                }
                ImportDeclarationSpecifier::ImportSpecifier(s) => {
                    let d = self.doc(s.span.start);
                    let imported = self.export_name(&s.imported);
                    let local = self.binding_name(&s.local);
                    let n = self.with(IMPORT_SPEC, s.span, &[imported, local]);
                    if s.imported.span() == s.local.span {
                        self.on(n, flag::IS_SHORTHAND_PROPERTY);
                    }
                    specs.push(self.documented(n, d));
                }
            }
        }
        let default = default.unwrap_or_else(|| self.node(EMPTY, i.span));
        let second = second.unwrap_or_else(|| {
            let t = if specs.is_empty() { EMPTY } else { IMPORT_SPECS };
            self.with(t, i.span, &specs)
        });
        let from = self.string_literal(&i.source);
        self.with(IMPORT, i.span, &[default, second, from])
    }

    /// Where something is left out, the place is from the end of the token before to the start of
    /// the token after.
    fn for_loop(&mut self, f: &ForStatement) -> Node {
        let open = self.skip(f.span.start + 3) + 1;
        let (init, end) = match &f.init {
            Some(ForStatementInit::VariableDeclaration(d)) => (self.doc_variables(d), d.span.end),
            Some(x) => {
                let x = x.to_expression();
                (self.expr(x), x.span().end)
            }
            None => {
                let next = self.skip(open);
                (self.empty(open, next), open)
            }
        };
        let semi = self.skip(end) + 1;
        let (test, end) = match &f.test {
            Some(x) => (self.expr(x), x.span().end),
            None => {
                let next = self.skip(semi);
                (self.empty(semi, next), semi)
            }
        };
        let semi = self.skip(end) + 1;
        let update = match &f.update {
            Some(x) => self.expr(x),
            None => {
                let next = self.skip(semi);
                self.empty(semi, next)
            }
        };
        let body = self.body(&f.body);
        self.with(FOR, f.span, &[init, test, update, body])
    }

    fn for_left(&mut self, l: &ForStatementLeft, open: u32) -> Node {
        match l {
            ForStatementLeft::VariableDeclaration(d) => self.doc_variables(d),
            t => self.target(self.skip(open) + 1, t.to_assignment_target(), false),
        }
    }

    fn try_statement(&mut self, t: &TryStatement) -> Node {
        let body = self.doc_block(&t.block);
        let block = self.ast.make(BLOCK);
        let mut end = t.block.span.end;
        if let Some(c) = &t.handler {
            end = c.span.end;
            let d = self.doc(c.span.start);
            let name = match &c.param {
                Some(p) => {
                    let d = self.doc(p.pattern.span().start);
                    let n = self.pattern(&p.pattern);
                    self.documented(n, d)
                }
                None => {
                    let e = c.span.start + 5;
                    let next = self.skip(e);
                    self.empty(e, next)
                }
            };
            let b = self.doc_block(&c.body);
            let n = self.with(CATCH, c.span, &[name, b]);
            self.documented(n, d);
            self.put(block, c.span);
            self.ast.add_back(block, n);
        }
        let n = self.with(TRY, t.span, &[body, block]);
        if let Some(f) = &t.finalizer {
            let start = self.skip(end);
            let d = self.doc(start);
            let b = self.doc_block(f);
            self.documented(b, d);
            self.ast.add_back(n, b);
            self.at(block, sp(start, f.span.end));
        }
        n
    }

    fn doc_variables(&mut self, v: &VariableDeclaration) -> Node {
        let d = self.doc(v.span.start);
        let n = self.variables(v);
        self.documented(n, d)
    }
    fn variables(&mut self, d: &VariableDeclaration) -> Node {
        let t = match d.kind {
            VariableDeclarationKind::Var => VAR,
            VariableDeclarationKind::Let => LET,
            VariableDeclarationKind::Const => CONST,
            _ => panic!("`using` is not supported: {:?}", d.span),
        };
        let n = self.node(t, d.span);
        for v in &d.declarations {
            let doc = self.inline_doc(v.span.start);
            let mut lhs = self.binding(&v.id);
            if !matches!(v.id, BindingPattern::BindingIdentifier(_)) {
                lhs = self.with(DESTRUCTURING_LHS, v.span, &[lhs]);
            }
            if let Some(x) = &v.init {
                let x = self.expr(x);
                self.ast.add_back(lhs, x);
                self.put(lhs, v.span);
            }
            self.documented(lhs, doc);
            self.ast.add_back(n, lhs);
        }
        n
    }

    // --- functions, classes

    fn doc_params(&mut self, p: &FormalParameters) -> Node {
        let d = self.doc(p.span.start);
        let n = self.params(p);
        self.documented(n, d)
    }
    fn params(&mut self, p: &FormalParameters) -> Node {
        let n = self.node(PARAM_LIST, p.span);
        let mut end = None;
        for i in &p.items {
            let mut x = self.binding(&i.pattern);
            if let Some(v) = &i.initializer {
                let v = self.expr(v);
                x = self.with(DEFAULT_VALUE, i.span, &[x, v]);
            }
            self.ast.add_back(n, x);
            end = Some(i.span.end);
        }
        if let Some(r) = &p.rest {
            let d = self.inline_doc(r.rest.span.start);
            let x = self.binding(&r.rest.argument);
            let x = self.with(ITER_REST, r.rest.span, &[x]);
            self.documented(x, d);
            self.ast.add_back(n, x);
            end = None;
        }
        self.trailing_comma(n, end);
        n
    }

    fn function_body(&mut self, b: &FunctionBody) -> Node {
        let d = self.doc(b.span.start);
        let n = self.node(BLOCK, b.span);
        self.documented(n, d);
        self.directives(n, &b.directives);
        self.statements(n, &b.statements);
        self.use_strict(n);
        n
    }

    fn function_as(&mut self, f: &Function, name: Node, span: Span) -> Node {
        // An accessor's parameters are not looked at as a tree of their own.
        let accessor = span == f.body.as_ref().expect("a body").span;
        let params = if accessor { self.params(&f.params) } else { self.doc_params(&f.params) };
        let body = self.function_body(f.body.as_ref().expect("a body"));
        let n = self.with(FUNCTION, span, &[name, params, body]);
        self.ast.set(n, flag::GENERATOR_FN, f.generator);
        self.ast.set(n, flag::ASYNC_FN, f.r#async);
        n
    }

    fn function(&mut self, f: &Function) -> Node {
        let name = match &f.id {
            Some(i) => {
                let d = self.inline_doc(i.span.start);
                let n = self.str_node(NAME, i.name.as_bytes(), i.span);
                self.documented(n, d)
            }
            None => self.str_node(NAME, b"", f.span),
        };
        self.function_as(f, name, f.span)
    }

    fn arrow(&mut self, f: &ArrowFunctionExpression) -> Node {
        let name = self.str_node(NAME, b"", f.span);
        let params = self.doc_params(&f.params);
        let body = match &f.body {
            ArrowFunctionBody::FunctionBody(b) => self.function_body(b),
            x => self.expr(x.to_expression()),
        };
        let n = self.with(FUNCTION, f.span, &[name, params, body]);
        self.on(n, flag::ARROW_FN);
        self.ast.set(n, flag::ASYNC_FN, f.r#async);
        n
    }

    /// The node of a key that is not computed: IRFactory.processObjectLitKey.
    fn key(&mut self, t: Token, k: &PropertyKey) -> Node {
        let named = matches!(k, PropertyKey::StaticIdentifier(_) | PropertyKey::PrivateIdentifier(_));
        let d = if named { None } else { self.doc(k.span().start) };
        let (n, quoted) = match k {
            PropertyKey::StaticIdentifier(i) => (self.str_node(t, i.name.as_bytes(), i.span), false),
            PropertyKey::PrivateIdentifier(i) => {
                let n = self.str_node(t, self.src(i.span), i.span);
                self.on(n, flag::PRIVATE_IDENTIFIER);
                (n, false)
            }
            PropertyKey::StringLiteral(s) => (self.str_node(t, s.value.as_bytes(), s.span), true),
            PropertyKey::NumericLiteral(v) => {
                (self.str_node(t, number_to_string(v.value).as_bytes(), v.span), true)
            }
            PropertyKey::BigIntLiteral(v) => (self.str_node(t, v.value.as_bytes(), v.span), true),
            k => panic!("a computed key: {:?}", k.span()),
        };
        self.ast.set(n, flag::QUOTED, quoted);
        self.documented(n, d)
    }

    /// A method, getter or setter of an object literal or a class.
    fn method(&mut self, kind: MethodDefinitionKind, key: &PropertyKey, computed: bool, f: &Function, span: Span) -> Node {
        let method = !matches!(kind, MethodDefinitionKind::Get | MethodDefinitionKind::Set);
        let d = self.doc(if method && f.r#async { key.span().start } else { span.start });
        let n = self.bare_method(kind, key, computed, f, span);
        self.documented(n, d)
    }
    fn bare_method(&mut self, kind: MethodDefinitionKind, key: &PropertyKey, computed: bool, f: &Function, span: Span) -> Node {
        let named = matches!(key, PropertyKey::StaticIdentifier(_) | PropertyKey::PrivateIdentifier(_));
        let body = f.body.as_ref().expect("a body").span;
        match kind {
            MethodDefinitionKind::Get | MethodDefinitionKind::Set => {
                let get = kind == MethodDefinitionKind::Get;
                let (n, name_at) = if computed {
                    let k = self.expr(key.to_expression());
                    let n = self.with(COMPUTED_PROP, span, &[k]);
                    self.on(n, if get { flag::COMPUTED_PROP_GETTER } else { flag::COMPUTED_PROP_SETTER });
                    (n, body)
                } else {
                    let n = self.key(if get { GETTER_DEF } else { SETTER_DEF }, key);
                    (n, if get { body } else { key.span() })
                };
                let name = self.str_node(NAME, b"", name_at);
                let value = self.function_as(f, name, body);
                if get {
                    let params = self.ast.next(name);
                    self.put(params, body);
                }
                self.ast.add_back(n, value);
                n
            }
            _ if named => {
                let start = if f.r#async { key.span().start } else { span.start };
                let d = self.inline_doc(key.span().start);
                let name = self.str_node(NAME, b"", key.span());
                self.documented(name, d);
                let value = self.function_as(f, name, sp(start, span.end));
                let n = self.key(MEMBER_FUNCTION_DEF, key);
                if self.ast.has(n, flag::PRIVATE_IDENTIFIER) {
                    self.on(name, flag::PRIVATE_IDENTIFIER);
                }
                self.ast.add_back(n, value);
                n
            }
            _ => {
                let k = self.expr(key.to_expression());
                let start = if f.r#async { key.span().start } else { span.start };
                let at = sp(start, span.end);
                let name = self.str_node(NAME, b"", at);
                let value = self.function_as(f, name, at);
                let n = self.with(COMPUTED_PROP, at, &[k, value]);
                self.on(n, flag::COMPUTED_PROP_METHOD);
                n
            }
        }
    }

    fn class(&mut self, c: &Class) -> Node {
        let name = match &c.id {
            Some(i) => self.binding_name(i),
            None => self.node(EMPTY, c.span),
        };
        let parent = match &c.heritage {
            Some(h) => self.expr(&h.expression),
            None => self.node(EMPTY, c.span),
        };
        let members = self.node(CLASS_MEMBERS, c.span);
        for e in &c.body.body {
            let (n, is_static) = match e {
                ClassElement::StaticBlock(b) => {
                    let d = self.doc(b.span.start);
                    let start = self.skip(b.span.start + 6);
                    let n = self.node(BLOCK, sp(start, b.span.end));
                    self.statements(n, &b.body);
                    (self.documented(n, d), false)
                }
                ClassElement::MethodDefinition(m) => {
                    (self.method(m.kind, &m.key, m.computed, &m.value, m.span), m.r#static)
                }
                ClassElement::PropertyDefinition(p) => {
                    let d = self.doc(p.span.start);
                    let n = match &p.key {
                        PropertyKey::StaticIdentifier(_) | PropertyKey::PrivateIdentifier(_) => {
                            let n = self.key(MEMBER_FIELD_DEF, &p.key);
                            self.put(n, p.span);
                            n
                        }
                        k => {
                            let k = self.expr(k.to_expression());
                            self.with(COMPUTED_FIELD_DEF, p.span, &[k])
                        }
                    };
                    if let Some(v) = &p.value {
                        let v = self.expr(v);
                        self.ast.add_back(n, v);
                    }
                    (self.documented(n, d), p.r#static)
                }
                e => panic!("not JavaScript: {:?}", e.span()),
            };
            self.ast.set(n, flag::STATIC_MEMBER, is_static);
            self.ast.add_back(members, n);
        }
        self.with(CLASS, c.span, &[name, parent, members])
    }

    // --- patterns

    /// A name IRFactory.processName makes.
    fn binding_name(&mut self, i: &BindingIdentifier) -> Node {
        let d = self.doc(i.span.start);
        let n = self.str_node(NAME, i.name.as_bytes(), i.span);
        self.documented(n, d)
    }
    /// A pattern that may have a type before it (transformNodeWithInlineComments).
    fn binding(&mut self, p: &BindingPattern) -> Node {
        if matches!(p, BindingPattern::AssignmentPattern(_)) {
            return self.pattern(p);
        }
        let d = self.inline_doc(p.span().start);
        let n = self.pattern(p);
        self.documented(n, d)
    }
    fn pattern(&mut self, p: &BindingPattern) -> Node {
        match p {
            BindingPattern::BindingIdentifier(i) => self.str_node(NAME, i.name.as_bytes(), i.span),
            BindingPattern::AssignmentPattern(a) => {
                let l = self.binding(&a.left);
                let r = self.expr(&a.right);
                self.with(DEFAULT_VALUE, a.span, &[l, r])
            }
            BindingPattern::ArrayPattern(a) => {
                let n = self.node(ARRAY_PATTERN, a.span);
                let mut p = a.span.start + 1;
                for e in &a.elements {
                    let x = e.as_ref().map(|e| (self.binding(e), e.span().end));
                    p = self.element(n, p, x);
                }
                if let Some(r) = &a.rest {
                    let d = self.inline_doc(r.span.start);
                    let x = self.binding(&r.argument);
                    let x = self.with(ITER_REST, r.span, &[x]);
                    self.documented(x, d);
                    self.ast.add_back(n, x);
                }
                n
            }
            BindingPattern::ObjectPattern(o) => {
                let n = self.node(OBJECT_PATTERN, o.span);
                for p in &o.properties {
                    let k = if p.computed {
                        let k = self.expr(p.key.to_expression());
                        self.with(COMPUTED_PROP, p.span, &[k])
                    } else {
                        self.key(STRING_KEY, &p.key)
                    };
                    self.ast.set(k, flag::IS_SHORTHAND_PROPERTY, p.shorthand);
                    let v = self.binding(&p.value);
                    self.ast.add_back(k, v);
                    self.ast.add_back(n, k);
                }
                if let Some(r) = &o.rest {
                    let x = self.binding(&r.argument);
                    let x = self.with(OBJECT_REST, r.span, &[x]);
                    self.ast.add_back(n, x);
                }
                n
            }
        }
    }

    /// Adds an element of an array pattern, or what stands for one that is left out (whose
    /// place is its comma). p is where it starts; the result is where the next one does.
    fn element(&mut self, pattern: Node, p: u32, x: Option<(Node, u32)>) -> u32 {
        let (n, end) = x.unwrap_or_else(|| {
            let comma = self.skip(p);
            let d = self.inline_doc(comma);
            let n = self.empty(comma, comma + 1);
            (self.documented(n, d), comma)
        });
        self.ast.add_back(pattern, n);
        self.comma(end).map_or(end, |c| c + 1)
    }

    fn bare_target(&mut self, t: &AssignmentTarget) -> Node {
        match t {
            AssignmentTarget::ArrayAssignmentTarget(a) => {
                let n = self.node(ARRAY_PATTERN, a.span);
                let mut p = a.span.start + 1;
                for e in &a.elements {
                    let x = e.as_ref().map(|e| (self.target_or_default(e, p), e.span().end));
                    p = self.element(n, p, x);
                }
                if let Some(r) = &a.rest {
                    let d = self.inline_doc(r.span.start);
                    let x = self.target(r.span.start + 3, &r.target, true);
                    let x = self.with(ITER_REST, r.span, &[x]);
                    self.documented(x, d);
                    self.ast.add_back(n, x);
                }
                n
            }
            AssignmentTarget::ObjectAssignmentTarget(o) => {
                let n = self.node(OBJECT_PATTERN, o.span);
                for p in &o.properties {
                    let k = match p {
                        AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(i) => {
                            let k = self.str_node(STRING_KEY, i.binding.name.as_bytes(), i.binding.span);
                            self.on(k, flag::IS_SHORTHAND_PROPERTY);
                            let d = self.inline_doc(i.binding.span.start);
                            let mut v = self.name(&i.binding);
                            self.documented(v, d);
                            if let Some(d) = &i.init {
                                let d = self.expr(d);
                                v = self.with(DEFAULT_VALUE, i.span, &[v, d]);
                            }
                            self.ast.add_back(k, v);
                            k
                        }
                        AssignmentTargetProperty::AssignmentTargetPropertyProperty(p) => {
                            let mut colon = p.name.span().end;
                            let k = if p.computed {
                                let k = self.expr(p.name.to_expression());
                                colon = self.skip(colon) + 1;
                                self.with(COMPUTED_PROP, p.span, &[k])
                            } else {
                                self.key(STRING_KEY, &p.name)
                            };
                            let v = self.target_or_default(&p.binding, self.skip(colon) + 1);
                            self.ast.add_back(k, v);
                            k
                        }
                    };
                    self.ast.add_back(n, k);
                }
                if let Some(r) = &o.rest {
                    let x = self.target(r.span.start + 3, &r.target, true);
                    let x = self.with(OBJECT_REST, r.span, &[x]);
                    self.ast.add_back(n, x);
                }
                n
            }
            t => self.simple_target(t.to_simple_assignment_target()),
        }
    }

    fn target_or_default(&mut self, t: &AssignmentTargetMaybeDefault, place: u32) -> Node {
        match t {
            AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(d) => {
                let l = self.target(d.span.start, &d.binding, true);
                let r = self.expr(&d.init);
                self.with(DEFAULT_VALUE, d.span, &[l, r])
            }
            t => self.target(place, t.to_assignment_target(), true),
        }
    }

    fn simple_target(&mut self, t: &SimpleAssignmentTarget) -> Node {
        match t {
            SimpleAssignmentTarget::AssignmentTargetIdentifier(i) => self.name(i),
            t => self.member(t.to_member_expression()).0,
        }
    }

    // --- expressions

    fn name(&mut self, i: &IdentifierReference) -> Node {
        self.str_node(NAME, i.name.as_bytes(), i.span)
    }

    fn string_literal(&mut self, s: &StringLiteral) -> Node {
        self.str_node(STRINGLIT, s.value.as_bytes(), s.span)
    }

    /// a.b, a[b], a.#b, and whether it is part of an optional chain.
    fn member(&mut self, m: &MemberExpression) -> (Node, bool) {
        match m {
            MemberExpression::ComputedMemberExpression(m) => self.get_elem(m),
            MemberExpression::StaticMemberExpression(m) => self.get_prop(m),
            MemberExpression::PrivateFieldExpression(m) => self.get_private(m),
        }
    }
    fn get_elem(&mut self, m: &ComputedMemberExpression) -> (Node, bool) {
        let (x, chain) = self.link(&m.object);
        let i = self.expr(&m.expression);
        let chain = chain || m.optional;
        let n = self.with(if chain { OPTCHAIN_GETELEM } else { GETELEM }, m.span, &[x, i]);
        self.ast.set(n, flag::START_OF_OPT_CHAIN, m.optional);
        (n, chain)
    }
    fn get_prop(&mut self, m: &StaticMemberExpression) -> (Node, bool) {
        let (x, chain) = self.link(&m.object);
        let chain = chain || m.optional;
        let t = if chain { OPTCHAIN_GETPROP } else { GETPROP };
        let n = self.str_node(t, m.property.name.as_bytes(), m.property.span);
        self.ast.add_back(n, x);
        self.ast.set(n, flag::START_OF_OPT_CHAIN, m.optional);
        (n, chain)
    }
    fn get_private(&mut self, m: &PrivateFieldExpression) -> (Node, bool) {
        let (x, chain) = self.link(&m.object);
        let chain = chain || m.optional;
        let t = if chain { OPTCHAIN_GETPROP } else { GETPROP };
        let n = self.str_node(t, self.src(m.field.span), m.field.span);
        self.ast.add_back(n, x);
        self.ast.set(n, flag::START_OF_OPT_CHAIN, m.optional);
        self.on(n, flag::PRIVATE_IDENTIFIER);
        (n, chain)
    }

    /// The object of a member access or the callee of a call.
    fn link(&mut self, x: &Expression) -> (Node, bool) {
        match x {
            Expression::ComputedMemberExpression(m) => self.get_elem(m),
            Expression::StaticMemberExpression(m) => self.get_prop(m),
            Expression::PrivateFieldExpression(m) => self.get_private(m),
            Expression::CallExpression(c) => self.call(c),
            x => (self.expr(x), false),
        }
    }

    fn spread(&mut self, s: &SpreadElement, t: Token) -> Node {
        let d = self.doc(s.span.start);
        let x = self.expr(&s.argument);
        let n = self.with(t, s.span, &[x]);
        self.documented(n, d)
    }

    fn arguments(&mut self, n: Node, list: &[Argument]) {
        for a in list {
            let x = match a {
                Argument::SpreadElement(s) => self.spread(s, ITER_SPREAD),
                a => self.expr(a.to_expression()),
            };
            self.ast.add_back(n, x);
        }
        self.trailing_comma(n, list.last().map(|a| a.span().end));
    }

    fn call(&mut self, c: &CallExpression) -> (Node, bool) {
        let (x, chain) = self.link(&c.callee);
        let chain = chain || c.optional;
        let n = self.with(if chain { OPTCHAIN_CALL } else { CALL }, c.span, &[x]);
        self.arguments(n, &c.arguments);
        self.ast.set(n, flag::START_OF_OPT_CHAIN, c.optional);
        self.annotate_call(n);
        (n, chain)
    }

    /// IRFactory.annotateCalls
    fn annotate_call(&mut self, n: Node) {
        let mut callee = self.ast.first(n);
        while self.ast.token(callee) == CAST {
            callee = self.ast.first(callee);
        }
        match self.ast.token(callee) {
            GETPROP | GETELEM | OPTCHAIN_GETPROP | OPTCHAIN_GETELEM => return,
            NAME if self.ast.names.get(self.ast.string(callee)) == b"eval" => {
                self.on(callee, flag::DIRECT_EVAL);
            }
            COMMA if self.ast.token(self.ast.first(callee)) == NUMBER => {
                let real = self.ast.next(self.ast.first(callee));
                self.ast.detach(real);
                self.ast.replace(callee, real);
            }
            _ => {}
        }
        self.on(n, flag::FREE_CALL);
    }

    fn template(&mut self, t: &TemplateLiteral) -> Node {
        let n = self.node(TEMPLATELIT, t.span);
        for (i, q) in t.quasis.iter().enumerate() {
            // The token has the delimiter that ends it.
            let start = if i == 0 {
                t.span.start + 1
            } else {
                self.skip(t.expressions[i - 1].span().end) + 1
            };
            let end = match t.expressions.get(i) {
                Some(_) => self.end_of_portion(start) + 2,
                None => t.span.end,
            };
            // Not q.value.raw, which has no carriage returns.
            let text_end = end - if i < t.expressions.len() { 2 } else { 1 };
            let d = self.doc(start);
            let raw = self.ast.names.add(self.src(sp(start, text_end)));
            let cooked = q.value.cooked.map(|c| self.ast.names.add(c.as_bytes()));
            let s = self.ast.make_template_string(raw, cooked);
            self.put(s, sp(start, end));
            self.documented(s, d);
            self.ast.add_back(n, s);
            if let Some(x) = t.expressions.get(i) {
                let e = self.expr(x);
                let e = self.with(TEMPLATELIT_SUB, x.span(), &[e]);
                self.ast.add_back(n, e);
            }
        }
        n
    }

    /// The offset of the `${` that ends the piece of a template that starts at p.
    fn end_of_portion(&self, p: u32) -> u32 {
        let mut i = p as usize;
        loop {
            match self.text[i] {
                b'\\' => i += 2,
                b'$' if self.text[i + 1] == b'{' => return i as u32,
                _ => i += 1,
            }
        }
    }

    /// IRFactory.normalizeRegex: without the escapes that mean nothing.
    fn regexp(&mut self, r: &RegExpLiteral) -> Node {
        let raw = self.src(r.span);
        let slash = raw.iter().rposition(|&b| b == b'/').unwrap();
        let mut text = Vec::with_capacity(slash);
        let mut i = 1;
        while i < slash {
            if raw[i] == b'\\' {
                i += 1;
                if b"^$\\/.*+?()[]{}|-bBcdDfnkpPrsStuvwWx0123456789".contains(&raw[i]) {
                    text.push(b'\\');
                }
            }
            text.push(raw[i]);
            i += 1;
        }
        let s = self.str_node(STRINGLIT, &text, r.span);
        let n = self.with(REGEXP, r.span, &[s]);
        if slash + 1 < raw.len() {
            let f = self.str_node(STRINGLIT, &raw[slash + 1..], r.span);
            self.ast.add_back(n, f);
        }
        n
    }

    fn object(&mut self, o: &ObjectExpression) -> Node {
        let n = self.node(OBJECTLIT, o.span);
        for p in &o.properties {
            let k = match p {
                ObjectPropertyKind::SpreadProperty(s) => self.spread(s, OBJECT_SPREAD),
                ObjectPropertyKind::ObjectProperty(p) => match (&p.value, p.kind) {
                    (Expression::FunctionExpression(f), PropertyKind::Get) => {
                        self.method(MethodDefinitionKind::Get, &p.key, p.computed, f, p.span)
                    }
                    (Expression::FunctionExpression(f), PropertyKind::Set) => {
                        self.method(MethodDefinitionKind::Set, &p.key, p.computed, f, p.span)
                    }
                    (Expression::FunctionExpression(f), _) if p.method => {
                        self.method(MethodDefinitionKind::Method, &p.key, p.computed, f, p.span)
                    }
                    (v, _) => {
                        let d = self.doc(p.span.start);
                        let k = if p.computed {
                            let k = self.expr(p.key.to_expression());
                            self.with(COMPUTED_PROP, p.span, &[k])
                        } else {
                            self.key(STRING_KEY, &p.key)
                        };
                        self.ast.set(k, flag::IS_SHORTHAND_PROPERTY, p.shorthand);
                        let v = self.expr(v);
                        self.ast.add_back(k, v);
                        self.documented(k, d)
                    }
                },
            };
            self.ast.add_back(n, k);
        }
        self.trailing_comma(n, o.properties.last().map(|p| p.span().end));
        n
    }

    fn array(&mut self, a: &ArrayExpression) -> Node {
        let n = self.node(ARRAYLIT, a.span);
        for e in &a.elements {
            let x = match e {
                ArrayExpressionElement::SpreadElement(s) => self.spread(s, ITER_SPREAD),
                ArrayExpressionElement::Elision(e) => {
                    let d = self.doc(e.span.start);
                    let n = self.empty(e.span.start, e.span.start);
                    self.documented(n, d)
                }
                e => self.expr(e.to_expression()),
            };
            self.ast.add_back(n, x);
        }
        match a.elements.last() {
            Some(ArrayExpressionElement::Elision(_)) => self.on(n, flag::TRAILING_COMMA),
            last => self.trailing_comma(n, last.map(|e| e.span().end)),
        }
        n
    }

    /// a + b + c ... is deep on the left: a loop goes down that side.
    fn binary(&mut self, x: &Expression) -> Node {
        let mut spine = Vec::new();
        let mut x = x;
        loop {
            let (t, left, right, span) = match x {
                Expression::BinaryExpression(b) => (binary_token(b.operator), &b.left, &b.right, b.span),
                Expression::LogicalExpression(b) => (logical_token(b.operator), &b.left, &b.right, b.span),
                _ => break,
            };
            spine.push((t, right, span));
            x = left;
        }
        let mut n = self.expr(x);
        for (t, right, span) in spine.into_iter().rev() {
            let r = self.expr(right);
            n = self.with(t, span, &[n, r]);
        }
        n
    }

    fn expr(&mut self, x: &Expression) -> Node {
        let start = x.span().start;
        if self.pending_end > start {
            return self.bare_expr(x);
        }
        if let Expression::ParenthesizedExpression(p) = x {
            let d = self.doc(start);
            let n = self.bare_expr(x);
            return self.cast(n, d, p.span);
        }
        let d = if self.starts_with_paren(x) { None } else { self.doc(start) };
        let n = self.bare_expr(x);
        self.documented(n, d)
    }

    fn bare_expr(&mut self, x: &Expression) -> Node {
        match x {
            Expression::BooleanLiteral(b) => self.node(if b.value { TRUE } else { FALSE }, b.span),
            Expression::NullLiteral(l) => self.node(NULL, l.span),
            Expression::NumericLiteral(v) => {
                let n = self.ast.make_number(v.value);
                self.at(n, v.span)
            }
            Expression::BigIntLiteral(v) => self.str_node(BIGINT, v.value.as_bytes(), v.span),
            Expression::RegExpLiteral(r) => self.regexp(r),
            Expression::StringLiteral(s) => self.string_literal(s),
            Expression::TemplateLiteral(t) => self.template(t),
            Expression::Identifier(i) => self.name(i),
            Expression::Super(s) => self.node(SUPER, s.span),
            Expression::ArrayExpression(a) => self.array(a),
            Expression::ArrowFunctionExpression(f) => self.arrow(f),
            Expression::AssignmentExpression(a) => {
                let l = self.target(a.span.start, &a.left, false);
                let r = self.expr(&a.right);
                self.with(assign_token(a.operator), a.span, &[l, r])
            }
            Expression::AwaitExpression(a) => {
                let v = self.expr(&a.argument);
                self.with(AWAIT, a.span, &[v])
            }
            Expression::BinaryExpression(_) | Expression::LogicalExpression(_) => self.binary(x),
            Expression::CallExpression(c) => self.call(c).0,
            Expression::ChainExpression(c) => match &c.expression {
                ChainElement::CallExpression(c) => self.call(c).0,
                m => self.member(m.to_member_expression()).0,
            },
            Expression::ClassExpression(c) => self.class(c),
            Expression::ConditionalExpression(c) => {
                let a = self.expr(&c.test);
                let b = self.expr(&c.consequent);
                let d = self.expr(&c.alternate);
                self.with(HOOK, c.span, &[a, b, d])
            }
            Expression::FunctionExpression(f) => self.function(f),
            Expression::ImportExpression(i) => {
                let v = self.expr(&i.source);
                self.with(DYNAMIC_IMPORT, i.span, &[v])
            }
            Expression::NewExpression(e) => {
                let c = self.expr(&e.callee);
                let n = self.with(NEW, e.span, &[c]);
                self.arguments(n, &e.arguments);
                n
            }
            Expression::ObjectExpression(o) => self.object(o),
            Expression::ParenthesizedExpression(p) => {
                let n = self.expr(&p.expression);
                self.on(n, flag::IS_PARENTHESIZED);
                n
            }
            Expression::SequenceExpression(s) => {
                let start = s.expressions[0].span().start;
                let mut n = self.expr(&s.expressions[0]);
                for x in &s.expressions[1..] {
                    let r = self.expr(x);
                    n = self.with(COMMA, sp(start, x.span().end), &[n, r]);
                }
                n
            }
            Expression::TaggedTemplateExpression(t) => {
                let tag = self.expr(&t.tag);
                let quasi = self.template(&t.quasi);
                self.put(quasi, t.span);
                let n = self.with(TAGGED_TEMPLATELIT, t.span, &[tag, quasi]);
                self.annotate_call(n);
                n
            }
            Expression::ThisExpression(t) => self.node(THIS, t.span),
            Expression::UnaryExpression(u) => {
                let v = self.expr(&u.argument);
                self.with(unary_token(u.operator), u.span, &[v])
            }
            Expression::UpdateExpression(u) => {
                let place = if u.prefix { u.span.start + 2 } else { u.span.start };
                let under = self.simple_starts_with_paren(&u.argument);
                let v = self.target_at(place, u.argument.span(), false, under, &mut |c| c.simple_target(&u.argument)).0;
                let t = if u.operator == UpdateOperator::Increment { INC } else { DEC };
                let n = self.with(t, u.span, &[v]);
                self.ast.set(n, flag::INCRDECR, !u.prefix);
                n
            }
            Expression::YieldExpression(y) => {
                let v = y.argument.as_ref().map(|v| self.expr(v));
                let n = self.with(YIELD, y.span, v.as_slice());
                self.ast.set(n, flag::YIELD_ALL, y.delegate);
                n
            }
            Expression::PrivateInExpression(p) => {
                let l = self.str_node(NAME, self.src(p.left.span), p.left.span);
                self.on(l, flag::PRIVATE_IDENTIFIER);
                let r = self.expr(&p.right);
                self.with(IN, p.span, &[l, r])
            }
            Expression::ImportMeta(m) => self.node(IMPORT_META, m.span),
            Expression::NewTarget(m) => self.node(NEW_TARGET, m.span),
            Expression::ComputedMemberExpression(m) => self.get_elem(m).0,
            Expression::StaticMemberExpression(m) => self.get_prop(m).0,
            Expression::PrivateFieldExpression(m) => self.get_private(m).0,
            x => panic!("not JavaScript: {:?}", x.span()),
        }
    }
}

fn binary_token(o: BinaryOperator) -> Token {
    use BinaryOperator::*;
    match o {
        Equality => EQ,
        Inequality => NE,
        StrictEquality => SHEQ,
        StrictInequality => SHNE,
        LessThan => LT,
        LessEqualThan => LE,
        GreaterThan => GT,
        GreaterEqualThan => GE,
        Addition => ADD,
        Subtraction => SUB,
        Multiplication => MUL,
        Division => DIV,
        Remainder => MOD,
        Exponential => EXPONENT,
        ShiftLeft => LSH,
        ShiftRight => RSH,
        ShiftRightZeroFill => URSH,
        BitwiseOR => BITOR,
        BitwiseXOR => BITXOR,
        BitwiseAnd => BITAND,
        In => IN,
        Instanceof => INSTANCEOF,
    }
}

fn logical_token(o: LogicalOperator) -> Token {
    match o {
        LogicalOperator::Or => OR,
        LogicalOperator::And => AND,
        LogicalOperator::Coalesce => COALESCE,
    }
}

fn assign_token(o: AssignmentOperator) -> Token {
    use AssignmentOperator::*;
    match o {
        Assign => ASSIGN,
        Addition => ASSIGN_ADD,
        Subtraction => ASSIGN_SUB,
        Multiplication => ASSIGN_MUL,
        Division => ASSIGN_DIV,
        Remainder => ASSIGN_MOD,
        Exponential => ASSIGN_EXPONENT,
        ShiftLeft => ASSIGN_LSH,
        ShiftRight => ASSIGN_RSH,
        ShiftRightZeroFill => ASSIGN_URSH,
        BitwiseOR => ASSIGN_BITOR,
        BitwiseXOR => ASSIGN_BITXOR,
        BitwiseAnd => ASSIGN_BITAND,
        LogicalOr => ASSIGN_OR,
        LogicalAnd => ASSIGN_AND,
        LogicalNullish => ASSIGN_COALESCE,
    }
}

fn unary_token(o: UnaryOperator) -> Token {
    match o {
        UnaryOperator::UnaryPlus => POS,
        UnaryOperator::UnaryNegation => NEG,
        UnaryOperator::LogicalNot => NOT,
        UnaryOperator::BitwiseNot => BITNOT,
        UnaryOperator::Typeof => TYPEOF,
        UnaryOperator::Void => VOID,
        UnaryOperator::Delete => DELPROP,
    }
}
