//! The printer: com.google.javascript.jscomp.CodeGenerator, CodeConsumer and the
//! CompactCodePrinter of CodePrinter. It writes into one buffer; nothing is allocated for a node.
//!
//! Not here yet: pretty printing, types, comments, licenses, source maps.
use crate::names::Str;
use crate::node::{Ast, Node, flag};
use crate::token::Token::{self, *};

#[derive(Clone)]
pub struct Options {
    /// CompilerOptions.lineLengthThreshold: a line is cut once it is longer.
    pub line_length: usize,
    pub line_break: bool,
    pub prefer_single_quotes: bool,
    pub trusted_strings: bool,
    /// Only the length counts, see `cost`.
    pub estimate: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { line_length: 500, line_break: false, prefer_single_quotes: false, trusted_strings: true, estimate: false }
    }
}

/// The source of a tree: CodePrinter.Builder.build.
pub fn print(ast: &Ast, n: Node, options: &Options) -> Vec<u8> {
    let mut out = Vec::new();
    print_to(ast, n, options, &mut out);
    out
}

/// The same, into a buffer, which has to be empty.
pub fn print_to(ast: &Ast, n: Node, options: &Options, out: &mut Vec<u8>) {
    debug_assert!(out.is_empty());
    let mut p = Printer {
        a: ast,
        o: Options { line_length: if options.line_length == 0 { usize::MAX } else { options.line_length }, ..*options },
        out: Out { code: std::mem::take(out), ..Out::default() },
    };
    p.node(n, Context::Other);
    *out = p.out.code;
}

/// InlineCostEstimator.getCost: how long a tree is about, where a name has two characters and a
/// constant one.
pub fn cost(ast: &Ast, n: Node) -> usize {
    let o = Options { line_length: usize::MAX, estimate: true, ..Options::default() };
    let mut p = Printer { a: ast, o, out: Out::default() };
    p.node(n, Context::Other);
    p.units()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Context {
    Statement,
    BeforeDanglingElse,
    StartOfExpr,
    InForInit,
    StartOfArrowBody,
    StartOfArrowInForInit,
    Other,
}

impl Context {
    fn in_for_init(self) -> bool {
        matches!(self, Context::InForInit | Context::StartOfArrowInForInit)
    }
    fn at_arrow_body(self) -> bool {
        matches!(self, Context::StartOfArrowBody | Context::StartOfArrowInForInit)
    }
    /// getContextForNoInOperator
    fn no_in(self) -> Context {
        if self.in_for_init() { self } else { Context::Other }
    }
    /// getContextForNonEmptyExpression
    fn dangling(self) -> Context {
        if self == Context::BeforeDanglingElse { self } else { Context::Other }
    }
    fn arrow_body(self) -> Context {
        if self.in_for_init() { Context::StartOfArrowInForInit } else { Context::StartOfArrowBody }
    }
}

/// The text so far, and where its lines may be cut. Columns count UTF-16 units, as in Java: only
/// a template can have other characters than ASCII, `wide` is how many more bytes than units.
#[derive(Default)]
struct Out {
    code: Vec<u8>,
    wide: usize,
    line_start: usize,             // in units
    preferred_break: (usize, usize), // units, bytes
    needs_end: bool,               // statementNeedsEnded
    started: bool,                 // statementStarted
    saw_function: bool,
    templates: u32,
    template_subs: u32,
}

fn is_word(c: u8) -> bool {
    c == b'_' || c == b'$' || c.is_ascii_alphanumeric()
}

struct Printer<'a> {
    a: &'a Ast,
    o: Options,
    out: Out,
}

/// Bytes that a string literal may not have as they are, or has to look at.
const SPECIAL: [bool; 256] = {
    let mut t = [false; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = i < 0x20 || i >= 0x7F || matches!(i as u8, b'\\' | b'"' | b'\'' | b'=' | b'&' | b'<' | b'>');
        i += 1;
    }
    t
};

/// The character at the start of WTF-8 bytes, and its length.
fn decode(b: &[u8]) -> (u32, usize) {
    let at = |i: usize| b[i] as u32 & 0x3F;
    match b[0] as u32 {
        c @ 0..0x80 => (c, 1),
        c @ 0x80..0xE0 => ((c & 0x1F) << 6 | at(1), 2),
        c @ 0xE0..0xF0 => ((c & 0x0F) << 12 | at(1) << 6 | at(2), 3),
        c => ((c & 0x07) << 18 | at(1) << 12 | at(2) << 6 | at(3), 4),
    }
}

/// Util.appendHexJavaScriptRepresentation
fn push_hex(out: &mut Vec<u8>, c: u32) {
    if c >= 0x10000 {
        push_hex(out, 0xD800 + ((c - 0x10000) >> 10));
        push_hex(out, 0xDC00 + ((c - 0x10000) & 0x3FF));
        return;
    }
    out.extend_from_slice(b"\\u");
    for shift in [12, 8, 4, 0] {
        out.push(b"0123456789abcdef"[(c >> shift & 15) as usize]);
    }
}

/// TokenStream.isJSIdentifier of a string of only ASCII.
fn is_ascii_identifier(s: &[u8]) -> bool {
    !s.is_empty() && !s[0].is_ascii_digit() && s.iter().all(|&c| is_word(c))
}

/// getSimpleNumber
fn simple_number(s: &[u8]) -> Option<f64> {
    if s.is_empty() || s.len() > 16 || !s.iter().all(u8::is_ascii_digit) || (s.len() > 1 && s[0] == b'0') {
        return None;
    }
    let v = s.iter().fold(0u64, |v, d| v * 10 + (d - b'0') as u64);
    (v < 1 << 53).then_some(v as f64)
}

/// CodeConsumer.formatNumber
fn format_number(x: f64) -> String {
    let value = x as i64;
    if value as f64 != x {
        return java_double(x);
    }
    let (mut mantissa, mut exp) = (value, 0);
    if x >= 100.0 {
        while mantissa % 10 == 0 {
            mantissa /= 10;
            exp += 1;
        }
    }
    if exp > 2 {
        return format!("{mantissa}E{exp}");
    }
    let decimal = value.to_string();
    if value > 1_000_000_000_000 {
        let hex = format!("0x{value:x}");
        if hex.len() < decimal.len() {
            return hex;
        }
    }
    decimal
}

/// Double.toString, for a number that is no long, without the zero of 0.5 and of 1.0E30.
fn java_double(x: f64) -> String {
    if x.is_infinite() {
        return "Infinity".into();
    }
    if (1e-3..1e7).contains(&x) {
        let s = x.to_string();
        return if x < 1.0 { s[1..].into() } else { s };
    }
    let s = format!("{x:E}");
    if s.as_bytes()[1] == b'E' {
        // Where one digit is enough, Java takes the closest number of two: 4.9E-324, not 5E-324.
        return format!("{x:.1E}").replace(".0E", "E");
    }
    s
}

/// String.valueOf of a double.
pub fn java_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_sign_negative() {
        return format!("-{}", java_string(-x));
    }
    if x == 0.0 || (1e-3..1e7).contains(&x) {
        return format!("{x:?}");
    }
    let s = java_double(x);
    if x.is_infinite() || s.contains('.') { s } else { s.replace('E', ".0E") }
}

/// A decimal integer in base 16, if that is shorter in a program.
fn shorter_hex(decimal: &[u8]) -> Option<String> {
    let mut limbs: Vec<u32> = Vec::new();
    for d in decimal {
        let mut carry = (d - b'0') as u64;
        for l in &mut limbs {
            carry += *l as u64 * 10;
            *l = carry as u32;
            carry >>= 32;
        }
        if carry > 0 {
            limbs.push(carry as u32);
        }
    }
    let mut s = String::from("0x");
    for (i, l) in limbs.iter().rev().enumerate() {
        s += &if i == 0 { format!("{l:x}") } else { format!("{l:08x}") };
    }
    (limbs.is_empty() || s.len() < decimal.len()).then_some(s).filter(|_| !limbs.is_empty())
}

/// NodeUtil.precedence
pub fn precedence(t: Token) -> i32 {
    match t {
        COMMA => 0,
        YIELD => 2,
        HOOK => 3,
        OR => 4,
        AND => 5,
        COALESCE => 6,
        BITOR => 7,
        BITXOR => 8,
        BITAND => 9,
        EQ | NE | SHEQ | SHNE => 10,
        LT | GT | LE | GE | INSTANCEOF | IN => 11,
        LSH | RSH | URSH => 12,
        SUB | ADD => 13,
        MUL | MOD | DIV => 14,
        EXPONENT => 15,
        AWAIT | NEW | DELPROP | TYPEOF | VOID | NOT | BITNOT | POS | NEG => 16,
        INC | DEC => 17,
        t if is_assignment(t) => 1,
        _ => 18,
    }
}

fn is_assignment(t: Token) -> bool {
    matches!(
        t,
        ASSIGN | ASSIGN_BITOR | ASSIGN_BITXOR | ASSIGN_BITAND | ASSIGN_LSH | ASSIGN_RSH | ASSIGN_URSH
            | ASSIGN_ADD | ASSIGN_SUB | ASSIGN_MUL | ASSIGN_EXPONENT | ASSIGN_DIV | ASSIGN_MOD
            | ASSIGN_OR | ASSIGN_AND | ASSIGN_COALESCE
    )
}

fn is_unary(t: Token) -> bool {
    matches!(t, DELPROP | VOID | TYPEOF | POS | NEG | BITNOT | NOT)
}

/// NodeUtil.opToStr; empty if there is none.
fn operator(t: Token) -> &'static [u8] {
    match t {
        COALESCE => b"??",
        BITOR => b"|",
        OR => b"||",
        BITXOR => b"^",
        AND => b"&&",
        BITAND => b"&",
        SHEQ => b"===",
        EQ => b"==",
        NOT => b"!",
        NE => b"!=",
        SHNE => b"!==",
        LSH => b"<<",
        IN => b"in",
        LE => b"<=",
        LT => b"<",
        URSH => b">>>",
        RSH => b">>",
        GE => b">=",
        GT => b">",
        MUL => b"*",
        DIV => b"/",
        MOD => b"%",
        EXPONENT => b"**",
        BITNOT => b"~",
        ADD | POS => b"+",
        SUB | NEG => b"-",
        ASSIGN => b"=",
        ASSIGN_BITOR => b"|=",
        ASSIGN_BITXOR => b"^=",
        ASSIGN_BITAND => b"&=",
        ASSIGN_LSH => b"<<=",
        ASSIGN_RSH => b">>=",
        ASSIGN_URSH => b">>>=",
        ASSIGN_ADD => b"+=",
        ASSIGN_SUB => b"-=",
        ASSIGN_MUL => b"*=",
        ASSIGN_EXPONENT => b"**=",
        ASSIGN_DIV => b"/=",
        ASSIGN_MOD => b"%=",
        ASSIGN_OR => b"||=",
        ASSIGN_AND => b"&&=",
        ASSIGN_COALESCE => b"??=",
        VOID => b"void",
        TYPEOF => b"typeof",
        INSTANCEOF => b"instanceof",
        _ => b"",
    }
}

fn is_opt_chain(t: Token) -> bool {
    matches!(t, OPTCHAIN_GETPROP | OPTCHAIN_GETELEM | OPTCHAIN_CALL)
}

fn is_get(t: Token) -> bool {
    matches!(t, GETPROP | GETELEM | OPTCHAIN_GETPROP | OPTCHAIN_GETELEM)
}

impl Printer<'_> {
    // --- CodeConsumer and CompactCodePrinter

    fn units(&self) -> usize {
        self.out.code.len() - self.out.wide
    }
    fn last_char(&self) -> u8 {
        self.out.code.last().copied().unwrap_or(0)
    }
    fn append(&mut self, s: &[u8]) {
        self.out.code.extend_from_slice(s);
    }
    /// What add does before the text, which starts with c.
    fn before(&mut self, c: u8) {
        self.end_last_statement();
        let last = self.last_char();
        if ((is_word(c) || c == b'\\') && is_word(last)) || (c == b'/' && (last == b'/' || last == b'<')) {
            self.out.code.push(b' ');
        }
    }
    /// Text without a line feed.
    fn add(&mut self, s: &[u8]) {
        if s.is_empty() {
            return self.end_last_statement();
        }
        self.before(s[0]);
        self.append(s);
    }
    /// maybeEndStatement
    fn end_last_statement(&mut self) {
        if self.out.needs_end {
            self.out.code.push(b';');
            self.maybe_line_break();
            self.out.needs_end = false;
        }
        self.out.started = true;
    }
    fn end_statement(&mut self, semicolon: bool) {
        if semicolon {
            self.out.code.push(b';');
            self.maybe_line_break();
            self.out.needs_end = false;
        } else if self.out.started {
            self.out.needs_end = true;
        }
    }
    fn in_template(&self) -> bool {
        self.out.templates == self.out.template_subs + 1
    }
    fn start_line(&mut self) {
        if self.o.estimate {
            return;
        }
        if self.units() > self.out.line_start || self.in_template() {
            self.out.code.push(b'\n');
            self.out.line_start = self.units();
        }
    }
    fn maybe_line_break(&mut self) {
        if self.o.line_break && self.out.saw_function {
            self.start_line();
            self.out.saw_function = false;
        }
        let len = self.units();
        if self.out.preferred_break.0 + 1 == len && self.last_char() == b';' {
            self.out.preferred_break = (len, self.out.code.len());
        }
        self.maybe_cut();
    }
    fn maybe_cut(&mut self) {
        let len = self.units();
        if len - self.out.line_start <= self.o.line_length {
            return;
        }
        let (at, byte) = self.out.preferred_break;
        if at > self.out.line_start && at < len {
            self.out.code.insert(byte, b'\n');
            self.out.line_start = at + 1;
        } else {
            self.start_line();
        }
    }
    fn begin_block(&mut self) {
        if self.out.needs_end {
            self.out.code.push(b';');
            self.maybe_line_break();
        }
        self.out.code.push(b'{');
        self.out.needs_end = false;
    }
    fn end_block(&mut self) {
        self.out.code.push(b'}');
        self.out.needs_end = false;
    }
    fn separator(&mut self) {
        self.add(b",");
        self.maybe_line_break();
    }
    fn op(&mut self, op: &[u8], binary: bool) {
        self.end_last_statement();
        let (first, prev) = (op[0], self.last_char());
        if (matches!(first, b'+' | b'-') && prev == first)
            || (first.is_ascii_alphabetic() && is_word(prev))
            || (prev == b'-' && first == b'>')
            || (prev == b'<' && first == b'!')
        {
            self.out.code.push(b' ');
        }
        self.append(op);
        if binary {
            self.maybe_cut();
        }
    }

    // --- strings

    fn text(&self, s: Str) -> &[u8] {
        self.a.names.get(s)
    }

    /// addConstant.
    fn constant(&mut self, s: &[u8]) {
        self.add(if self.o.estimate { b"0" } else { s })
    }
    /// addIdentifier: what is not ASCII is escaped.
    fn identifier(&mut self, s: Str) {
        if self.o.estimate {
            return self.add(b"ab");
        }
        let a = self.a;
        let s = a.names.get(s);
        if s.is_ascii() {
            return self.add(s);
        }
        self.before(if s[0] < 0x80 { s[0] } else { b'\\' });
        let mut i = 0;
        while i < s.len() {
            let (c, n) = decode(&s[i..]);
            if c > 0x1F && c < 0x7F {
                self.out.code.push(c as u8);
            } else {
                push_hex(&mut self.out.code, c);
            }
            i += n;
        }
    }

    fn js_string(&mut self, s: Str) {
        let a = self.a;
        let s = a.names.get(s);
        let (mut single, mut double) = (0, 0);
        for c in s {
            single += (*c == b'\'') as usize;
            double += (*c == b'"') as usize;
        }
        let use_single = single < double || (self.o.prefer_single_quotes && single == double);
        let quote = if use_single { b'\'' } else { b'"' };
        self.end_last_statement();
        self.out.code.push(quote);
        self.escape(s, quote);
        self.out.code.push(quote);
    }

    /// strEscape; the quote is '/' for a regular expression.
    fn escape(&mut self, s: &[u8], quote: u8) {
        let regexp = quote == b'/';
        let trusted = self.o.trusted_strings || regexp;
        let out = &mut self.out.code;
        let mut i = 0;
        while i < s.len() {
            let start = i;
            while i < s.len() && !SPECIAL[s[i] as usize] {
                i += 1;
            }
            out.extend_from_slice(&s[start..i]);
            if i == s.len() {
                break;
            }
            let c = s[i];
            let escaped: &[u8] = match c {
                0 => b"\\x00",
                0x0B if regexp => b"\\x0B",
                0x0B => b"\\v",
                0x08 => b"\\b",
                0x0C => b"\\f",
                b'\n' => b"\\n",
                b'\r' => b"\\r",
                b'\t' => b"\\t",
                b'\\' if !regexp => b"\\\\",
                b'"' | b'\'' => {
                    if c == quote {
                        out.push(b'\\');
                    }
                    &s[i..i + 1]
                }
                b'\\' => b"\\",
                b'=' | b'&' | b'<' | b'>' => escape_markup(s, i, trusted),
                _ => {
                    let (c, n) = decode(&s[i..]);
                    push_hex(out, c);
                    i += n;
                    continue;
                }
            };
            out.extend_from_slice(escaped);
            i += 1;
        }
    }

    /// add(escapeUnrecognizedCharacters(raw)), for a piece of a template.
    fn template_text(&mut self, s: Str) {
        let a = self.a;
        let s = a.names.get(s);
        self.end_last_statement();
        let mut i = 0;
        let mut escape: Option<usize> = None; // where the backslash before this character is
        while i < s.len() {
            let start = self.out.code.len();
            let (c, n) = decode(&s[i..]);
            let mut units = 1;
            match c {
                0x0A => self.start_line(),
                0x2028 | 0x2029 => {
                    self.append(&s[i..i + n]);
                    self.out.wide += n - 1;
                }
                0x3C | 0x3D | 0x3E | 0x26 => {
                    let e = escape_markup(s, i, self.o.trusted_strings);
                    self.append(e);
                    units = e.len();
                }
                0x08 | 0x0C | 0x0D | 0x09 | 0x20..0x7F => self.out.code.push(c as u8),
                _ => {
                    push_hex(&mut self.out.code, c);
                    units = 6;
                }
            }
            if let Some(at) = escape.take() {
                if units > 1 {
                    self.out.code.remove(at);
                }
            } else if c == b'\\' as u32 {
                escape = Some(start);
            }
            i += n;
        }
    }

    // --- CodeGenerator

    fn is_indirect_eval(&self, n: Node) -> bool {
        self.a.token(n) == NAME && !self.a.has(n, flag::DIRECT_EVAL) && self.text(self.a.string(n)) == b"eval"
    }

    fn list(&mut self, parent: Node, first: Node) {
        let mut n = first;
        while !n.is_null() {
            if n != first {
                self.op(b",", true);
            }
            self.expr(n, 1, Context::Other);
            n = self.a.next(n);
        }
        let _ = parent; // optionalListSeparator prints nothing here
    }

    fn declaration(&mut self, n: Node, keyword: &[u8], context: Context) {
        self.add(keyword);
        let context = context.no_in();
        let first = self.a.first(n);
        let mut c = first;
        while !c.is_null() {
            if c != first {
                self.op(b",", true);
            }
            self.expr(c, 0, context);
            c = self.a.next(c);
        }
        let parent = self.a.parent(n);
        if parent.is_null() || matches!(self.a.token(parent), SCRIPT | MODULE_BODY | BLOCK | LABEL | ROOT) {
            self.end_statement(false);
        }
    }

    fn array_elements(&mut self, first: Node) {
        let mut n = first;
        let mut last_empty = false;
        while !n.is_null() {
            if n != first {
                self.separator();
            }
            self.expr(n, 1, Context::Other);
            last_empty = self.a.token(n) == EMPTY;
            n = self.a.next(n);
        }
        if last_empty {
            self.separator();
        }
    }

    fn separated(&mut self, first: Node) {
        let mut n = first;
        while !n.is_null() {
            if n != first {
                self.separator();
            }
            self.node(n, Context::Other);
            n = self.a.next(n);
        }
    }

    fn siblings(&mut self, first: Node) {
        let mut n = first;
        while !n.is_null() {
            self.node(n, Context::Other);
            n = self.a.next(n);
        }
    }

    fn unroll(&mut self, n: Node, op: Token, text: &[u8], context: Context, left: i32, right: i32) {
        let a = self.a;
        let mut first = a.first(n);
        while a.token(first) == op {
            first = a.first(first);
        }
        self.expr(first, left, context);
        let mut current = first;
        while current != n {
            current = a.parent(current);
            self.op(text, true);
            self.expr(a.next(a.first(current)), right, context.no_in());
        }
    }

    /// addExpr
    fn expr(&mut self, n: Node, min: i32, context: Context) {
        if self.needs_parens(n, min, context) {
            self.add(b"(");
            self.node(n, Context::Other);
            self.add(b")");
        } else {
            self.node(n, context);
        }
    }

    /// opRequiresParentheses
    fn needs_parens(&self, n: Node, min: i32, context: Context) -> bool {
        let a = self.a;
        let mut t = a.token(n);
        if context.in_for_init() && t == IN {
            return true;
        }
        let parent = a.parent(n);
        let p = if parent.is_null() { EMPTY } else { a.token(parent) };
        if is_unary(t) && p == EXPONENT && a.first(parent) == n {
            return true;
        }
        let assign = t == ASSIGN;
        let mut x = n;
        while t == CAST {
            x = a.first(x);
            t = a.token(x);
        }
        (matches!(t, AND | OR) && p == COALESCE)
            || (t == COALESCE && matches!(p, AND | OR))
            || (assign && p == CLASS)
            || precedence(t) < min
    }

    fn arrow_needs_parens(&self, n: Node) -> bool {
        let a = self.a;
        let (mut x, mut parent) = (n, a.parent(n));
        while !parent.is_null() && a.token(parent) == CAST {
            x = parent;
            parent = a.parent(parent);
        }
        if parent.is_null() {
            return false;
        }
        match a.token(parent) {
            INC | DEC | TAGGED_TEMPLATELIT | GETPROP | OPTCHAIN_GETPROP | AWAIT | YIELD => true,
            GETELEM | CALL | HOOK | OPTCHAIN_GETELEM | OPTCHAIN_CALL | NEW => a.first(parent) == x,
            t => is_unary(t) || (4..=15).contains(&precedence(t)),
        }
    }

    fn function(&mut self, n: Node, context: Context) {
        let a = self.a;
        let name = a.first(n);
        let params = a.next(name);
        let body = a.last(n);
        if a.has(n, flag::ARROW_FN) {
            let parens = self.arrow_needs_parens(n);
            if parens {
                self.add(b"(");
            }
            if a.has(n, flag::ASYNC_FN) {
                self.add(b"async");
            }
            self.node(params, Context::Other);
            self.op(b"=>", true);
            if a.token(body) == BLOCK {
                self.node(body, Context::Other);
            } else {
                self.expr(body, 1, context.arrow_body());
            }
            self.out.saw_function = true;
            if parens {
                self.add(b")");
            }
            return;
        }
        let parens = context == Context::StartOfExpr;
        if parens {
            self.add(b"(");
        }
        self.add(if a.has(n, flag::ASYNC_FN) { b"async function" } else { b"function" });
        if a.has(n, flag::GENERATOR_FN) {
            self.add(b"*");
        }
        self.node(name, Context::Other);
        self.node(params, Context::Other);
        self.node(body, Context::Other);
        self.out.saw_function = true;
        if parens {
            self.add(b")");
        }
    }

    /// addInvocationTarget, and the same part of OPTCHAIN_CALL.
    fn callee(&mut self, n: Node, context: Context) {
        let a = self.a;
        let first = a.first(n);
        let t = a.token(first);
        if self.is_indirect_eval(first) || (a.has(n, flag::FREE_CALL) && is_get(t)) {
            self.add(b"(0,");
            self.expr(first, 0, Context::Other);
            self.add(b")");
            return;
        }
        let parens = is_opt_chain(t) && a.token(n) != OPTCHAIN_CALL;
        self.parens_if(parens, first, 18, context);
    }

    fn parens_if(&mut self, parens: bool, n: Node, min: i32, context: Context) {
        if parens {
            self.add(b"(");
        }
        self.expr(n, min, context);
        if parens {
            self.add(b")");
        }
    }

    /// A key: as it is, as a number or as a string.
    fn key(&mut self, n: Node) {
        let a = self.a;
        let s = a.names.get(a.string(n));
        if a.has(n, flag::PRIVATE_IDENTIFIER) {
            self.identifier(a.string(n));
        } else if !a.has(n, flag::QUOTED) && is_ascii_identifier(s) {
            self.add(s);
        } else if let Some(d) = simple_number(s) {
            self.constant(format_number(d).as_bytes());
        } else {
            self.js_string(a.string(n));
        }
    }

    fn string_key(&mut self, n: Node) {
        let a = self.a;
        let child = a.first(n);
        if a.has(n, flag::IS_SHORTHAND_PROPERTY)
            && !a.has(n, flag::QUOTED)
            && is_ascii_identifier(a.names.get(a.string(n)))
        {
            let name = if a.token(child) == DEFAULT_VALUE { a.first(child) } else { child };
            if a.token(name) == NAME && a.string(name) == a.string(n) {
                return self.node(child, Context::Other);
            }
        }
        self.key(n);
        if !child.is_null() {
            self.add(b":");
            self.expr(child, 1, Context::Other);
        }
    }

    fn count_non_empty(&self, n: Node, max: u32) -> u32 {
        let a = self.a;
        let (mut i, mut c) = (0, a.first(n));
        while !c.is_null() && i < max {
            match a.token(c) {
                BLOCK => i += self.count_non_empty(c, max - i),
                EMPTY => {}
                _ => i += 1,
            }
            c = a.next(c);
        }
        i
    }

    fn first_non_empty(&self, n: Node) -> Node {
        let a = self.a;
        let mut c = a.first(n);
        while !c.is_null() {
            match a.token(c) {
                BLOCK => {
                    let r = self.first_non_empty(c);
                    if !r.is_null() {
                        return r;
                    }
                }
                EMPTY => {}
                _ => return c,
            }
            c = a.next(c);
        }
        c
    }

    fn is_block_decl_or_do(&self, n: Node) -> bool {
        match self.a.token(n) {
            LABEL => {
                let s = self.a.last(n);
                if self.a.token(s) != BLOCK {
                    self.is_block_decl_or_do(s)
                } else {
                    self.count_non_empty(n, 2) == 1 && self.is_block_decl_or_do(self.first_non_empty(n))
                }
            }
            LET | CONST | FUNCTION | CLASS | DO => true,
            _ => false,
        }
    }

    /// addNonEmptyStatement
    fn body(&mut self, n: Node, context: Context) {
        let mut statement = n;
        if self.a.token(n) == BLOCK {
            match self.count_non_empty(n, 2) {
                0 => return self.end_statement(true),
                1 => {
                    let only = self.first_non_empty(n);
                    if self.is_block_decl_or_do(only) {
                        self.begin_block();
                        self.node(only, Context::Statement);
                        self.maybe_line_break();
                        return self.end_block();
                    }
                    statement = only;
                }
                _ => {}
            }
        }
        if self.a.token(statement) == EMPTY {
            self.end_statement(true);
        } else {
            self.node(statement, context);
        }
    }

    fn process_end(&mut self, n: Node, context: Context) {
        match self.a.token(n) {
            CLASS | MEMBER_FUNCTION_DEF | GETTER_DEF | SETTER_DEF => {}
            FUNCTION => self.out.saw_function = true,
            COMPUTED_PROP => {
                if self.a.next(self.a.first(n)).is_null() {
                    self.end_statement(true);
                }
            }
            _ if context == Context::Statement => self.end_statement(false),
            _ => {}
        }
    }

    fn has_call(&self, n: Node) -> bool {
        match self.a.token(n) {
            CALL => true,
            FUNCTION => false,
            _ => {
                let mut c = self.a.first(n);
                while !c.is_null() {
                    if self.has_call(c) {
                        return true;
                    }
                    c = self.a.next(c);
                }
                false
            }
        }
    }

    fn jump(&mut self, keyword: &[u8], label: Node) {
        self.add(keyword);
        if !label.is_null() {
            self.add(b" ");
            self.node(label, Context::Other);
        }
        self.end_statement(false);
    }

    fn for_each(&mut self, n: Node, head: &[u8], of: bool, context: Context) {
        let first = self.a.first(n);
        let second = self.a.next(first);
        self.add(head);
        self.add(b"(");
        self.node(first, Context::Other);
        if of {
            self.add(b"of");
            self.expr(second, 1, Context::Other);
        } else {
            self.add(b"in");
            self.node(second, Context::Other);
        }
        self.add(b")");
        self.body(self.a.last(n), context.dangling());
    }

    /// add(Node, Context)
    fn node(&mut self, n: Node, context: Context) {
        let a = self.a;
        let t = a.token(n);
        let first = a.first(n);
        let second = if first.is_null() { first } else { a.next(first) };
        let other = Context::Other;
        if !second.is_null() {
            let op = operator(t);
            if !op.is_empty() {
                let p = precedence(t);
                let parens = t == ASSIGN
                    && a.token(first) == OBJECT_PATTERN
                    && (context == Context::StartOfExpr || context.at_arrow_body());
                if parens {
                    self.add(b"(");
                }
                if p == 1 || t == EXPONENT {
                    self.expr(first, p + 1, context);
                    self.op(op, true);
                    self.expr(second, p, context.no_in());
                } else {
                    self.unroll(n, t, op, context, p, p + 1);
                }
                if parens {
                    self.add(b")");
                }
                return;
            }
        }
        match t {
            TRY => {
                self.add(b"try");
                self.node(first, other);
                let handler = a.first(second);
                if !handler.is_null() {
                    self.node(handler, other);
                }
                let finally = a.next(second);
                if !finally.is_null() {
                    self.add(b"finally");
                    self.node(finally, other);
                }
            }
            CATCH => {
                self.add(b"catch");
                if a.token(first) != EMPTY {
                    self.add(b"(");
                    self.node(first, other);
                    self.add(b")");
                }
                self.node(second, other);
            }
            THROW => {
                self.add(b"throw");
                self.node(first, other);
                self.end_statement(true);
            }
            RETURN => {
                self.add(b"return");
                if !first.is_null() {
                    self.node(first, other);
                }
                self.end_statement(false);
            }
            VAR => self.declaration(n, b"var ", context),
            CONST => self.declaration(n, b"const ", context),
            LET => self.declaration(n, b"let ", context),
            LABEL_NAME => self.identifier(a.string(n)),
            DESTRUCTURING_LHS => {
                self.node(first, other);
                if !second.is_null() {
                    self.op(b"=", true);
                    self.expr(second, 1, context.no_in());
                }
            }
            NAME => {
                self.identifier(a.string(n));
                if !first.is_null() && a.token(first) != EMPTY {
                    self.op(b"=", true);
                    self.expr(first, 1, context.no_in());
                }
            }
            ARRAYLIT | ARRAY_PATTERN => {
                self.add(b"[");
                self.array_elements(first);
                self.add(b"]");
            }
            PARAM_LIST => {
                if !first.is_null()
                    && second.is_null()
                    && a.token(first) == NAME
                    && a.has(a.parent(n), flag::ARROW_FN)
                {
                    self.node(first, other);
                } else {
                    self.add(b"(");
                    self.list(n, first);
                    self.add(b")");
                }
            }
            DEFAULT_VALUE => {
                self.node(first, other);
                self.op(b"=", true);
                self.expr(second, 1, other);
            }
            COMMA => self.unroll(n, COMMA, b",", context, 0, 0),
            NUMBER => self.constant(format_number(a.number(n)).as_bytes()),
            BIGINT if self.o.estimate => self.constant(b""),
            BIGINT => {
                let s = a.names.get(a.string(n));
                match shorter_hex(s) {
                    Some(hex) => self.add(hex.as_bytes()),
                    None => self.add(s),
                }
                self.out.code.push(b'n');
            }
            TYPEOF | VOID | NOT | BITNOT | POS | NEG => {
                self.op(operator(t), false);
                self.expr(first, precedence(t), other);
            }
            HOOK => {
                let right = context.no_in();
                self.expr(first, 4, context);
                self.op(b"?", true);
                self.expr(second, 1, right);
                self.op(b":", true);
                self.expr(a.next(second), 1, right);
            }
            REGEXP => {
                self.before(b'/');
                self.out.code.push(b'/');
                self.escape(a.names.get(a.string(first)), b'/');
                self.out.code.push(b'/');
                if !second.is_null() {
                    self.append(a.names.get(a.string(second)));
                }
            }
            FUNCTION => self.function(n, context),
            ITER_REST | OBJECT_REST => {
                self.add(b"...");
                self.node(first, other);
            }
            ITER_SPREAD | OBJECT_SPREAD => {
                self.add(b"...");
                // Java asks for the precedence of the spread itself, 18.
                self.expr(first, 18, other);
            }
            EXPORT => {
                self.add(b"export");
                if a.has(n, flag::EXPORT_DEFAULT) {
                    self.add(b"default");
                }
                if a.has(n, flag::EXPORT_ALL_FROM) {
                    self.add(b"*");
                } else {
                    self.node(first, other);
                }
                if !second.is_null() {
                    self.add(b"from");
                    self.node(second, other);
                }
                self.process_end(first, context);
            }
            IMPORT => {
                self.add(b"import");
                let (default, names) = (a.token(first) != EMPTY, a.token(second) != EMPTY);
                if default {
                    self.node(first, other);
                    if names {
                        self.separator();
                    }
                }
                if names {
                    self.node(second, other);
                }
                if default || names {
                    self.add(b"from");
                }
                self.node(a.next(second), other);
                self.end_statement(false);
            }
            EXPORT_SPECS | IMPORT_SPECS | OBJECT_PATTERN => {
                self.add(b"{");
                self.separated(first);
                self.add(b"}");
            }
            EXPORT_SPEC | IMPORT_SPEC => {
                self.node(first, other);
                if !(a.has(n, flag::IS_SHORTHAND_PROPERTY) && a.string(first) == a.string(second)) {
                    self.add(b"as");
                    self.node(second, other);
                }
            }
            IMPORT_STAR => {
                self.add(b"*");
                self.add(b"as");
                self.add(a.names.get(a.string(n)));
            }
            DYNAMIC_IMPORT => {
                self.add(b"import(");
                self.expr(first, 18, context);
                self.add(b")");
            }
            IMPORT_META => self.add(b"import.meta"),
            CLASS => {
                let parens = context == Context::StartOfExpr;
                if parens {
                    self.add(b"(");
                }
                self.add(b"class");
                if a.token(first) != EMPTY {
                    self.node(first, other);
                }
                if a.token(second) != EMPTY {
                    self.add(b"extends");
                    self.expr(second, 1, other);
                }
                self.node(a.next(second), other);
                if parens {
                    self.add(b")");
                }
            }
            CLASS_MEMBERS => {
                self.begin_block();
                let mut c = first;
                while !c.is_null() {
                    self.node(c, other);
                    self.process_end(c, context);
                    c = a.next(c);
                }
                self.end_block();
            }
            GETTER_DEF | SETTER_DEF | MEMBER_FUNCTION_DEF => {
                if a.has(n, flag::STATIC_MEMBER) {
                    self.add(b"static ");
                }
                match t {
                    GETTER_DEF => self.add(b"get "),
                    SETTER_DEF => self.add(b"set "),
                    _ => {
                        if a.has(first, flag::ASYNC_FN) {
                            self.add(b"async ");
                        }
                        if a.has(first, flag::GENERATOR_FN) {
                            self.add(b"*");
                        }
                    }
                }
                self.key(n);
                self.node(a.next(a.first(first)), other);
                self.node(a.last(first), other);
            }
            MEMBER_FIELD_DEF | COMPUTED_FIELD_DEF => {
                if a.has(n, flag::STATIC_MEMBER) {
                    self.add(b"static ");
                }
                let mut init = first;
                if t == MEMBER_FIELD_DEF {
                    self.identifier(a.string(n));
                } else {
                    self.add(b"[");
                    self.expr(first, 1, other);
                    self.add(b"]");
                    init = second;
                }
                if !init.is_null() {
                    self.op(b"=", true);
                    self.expr(init, 1, other);
                }
                self.add(b";");
            }
            SCRIPT | MODULE_BODY | BLOCK | ROOT => {
                let parent = a.parent(n);
                let p = if parent.is_null() { EMPTY } else { a.token(parent) };
                if t == BLOCK && p == CLASS_MEMBERS {
                    self.add(b"static");
                }
                let braces = t == BLOCK && !a.has(n, flag::SYNTHETIC);
                if braces {
                    self.begin_block();
                }
                let prefer = t == SCRIPT || (t == BLOCK && !braces && p == SCRIPT);
                let mut c = first;
                while !c.is_null() {
                    self.node(c, Context::Statement);
                    if matches!(a.token(c), FUNCTION | CLASS) {
                        self.maybe_line_break();
                    }
                    if prefer {
                        self.out.preferred_break = (self.units(), self.out.code.len());
                    }
                    c = a.next(c);
                }
                if braces {
                    self.end_block();
                }
            }
            FOR => {
                self.add(b"for");
                self.add(b"(");
                if matches!(a.token(first), VAR | LET | CONST) {
                    self.node(first, Context::InForInit);
                } else {
                    self.expr(first, 0, Context::InForInit);
                }
                self.add(b";");
                self.node(second, other);
                self.add(b";");
                self.node(a.next(second), other);
                self.add(b")");
                self.body(a.last(n), context.dangling());
            }
            FOR_IN => self.for_each(n, b"for", false, context),
            FOR_OF => self.for_each(n, b"for", true, context),
            FOR_AWAIT_OF => self.for_each(n, b"for await", true, context),
            DO => {
                self.add(b"do");
                self.body(first, other);
                self.add(b"while");
                self.add(b"(");
                self.node(second, other);
                self.add(b")");
                self.end_statement(false);
            }
            WHILE => {
                self.add(b"while");
                self.add(b"(");
                self.node(first, other);
                self.add(b")");
                self.body(second, context.dangling());
            }
            EMPTY => {}
            OPTCHAIN_GETPROP | GETPROP => {
                let ft = a.token(first);
                let parens = t == GETPROP && (ft == NUMBER || is_opt_chain(ft));
                self.parens_if(parens, first, 18, context);
                self.add(if a.has(n, flag::START_OF_OPT_CHAIN) { b"?." } else { b"." });
                self.identifier(a.string(n));
            }
            OPTCHAIN_GETELEM | GETELEM => {
                let parens = t == GETELEM && is_opt_chain(a.token(first));
                self.parens_if(parens, first, 18, context);
                if a.has(n, flag::START_OF_OPT_CHAIN) {
                    self.add(b"?.");
                }
                self.add(b"[");
                self.node(second, other);
                self.add(b"]");
            }
            WITH => {
                self.add(b"with(");
                self.node(first, other);
                self.add(b")");
                self.body(second, context.dangling());
            }
            INC | DEC => {
                let op = if t == INC { b"++" } else { b"--" };
                if a.has(n, flag::INCRDECR) {
                    self.expr(first, 17, context);
                    self.op(op, false);
                } else {
                    self.op(op, false);
                    self.node(first, other);
                }
            }
            CALL | OPTCHAIN_CALL => {
                self.callee(n, context);
                if a.has(n, flag::START_OF_OPT_CHAIN) {
                    self.add(b"?.");
                }
                self.add(b"(");
                self.list(n, second);
                self.add(b")");
            }
            TAGGED_TEMPLATELIT => {
                self.callee(n, context);
                self.node(second, other);
            }
            IF => {
                let otherwise = a.next(second);
                let ambiguous = context == Context::BeforeDanglingElse && otherwise.is_null();
                if ambiguous {
                    self.begin_block();
                }
                self.add(b"if");
                self.add(b"(");
                self.node(first, other);
                self.add(b")");
                if otherwise.is_null() {
                    self.body(second, other);
                } else {
                    self.body(second, Context::BeforeDanglingElse);
                    self.add(b"else");
                    self.body(otherwise, context.dangling());
                }
                if ambiguous {
                    self.end_block();
                }
            }
            NULL => self.constant(b"null"),
            THIS => self.add(b"this"),
            SUPER => self.add(b"super"),
            NEW_TARGET => self.add(b"new.target"),
            FALSE => self.constant(b"false"),
            TRUE => self.constant(b"true"),
            YIELD => {
                self.add(b"yield");
                if a.has(n, flag::YIELD_ALL) {
                    self.add(b"*");
                }
                if !first.is_null() {
                    self.expr(first, 2, other);
                }
            }
            AWAIT => {
                self.add(b"await ");
                self.expr(first, 16, other);
            }
            CONTINUE => self.jump(b"continue", first),
            BREAK => self.jump(b"break", first),
            DEBUGGER => {
                self.add(b"debugger");
                self.end_statement(false);
            }
            EXPR_RESULT => {
                self.node(first, Context::StartOfExpr);
                self.end_statement(false);
            }
            NEW => {
                self.add(b"new ");
                let p = precedence(a.token(first));
                let min = if self.has_call(first) || is_opt_chain(a.token(first)) {
                    p + 1
                } else if p == 16 {
                    17
                } else {
                    16
                };
                self.expr(first, min, other);
                if !second.is_null() {
                    self.add(b"(");
                    self.list(n, second);
                    self.add(b")");
                }
            }
            STRING_KEY => self.string_key(n),
            STRINGLIT => self.js_string(a.string(n)),
            DELPROP => {
                self.add(b"delete ");
                self.node(first, other);
            }
            OBJECTLIT => {
                let parens = context == Context::StartOfExpr || context.at_arrow_body();
                if parens {
                    self.add(b"(");
                }
                self.add(b"{");
                self.separated(first);
                self.add(b"}");
                if parens {
                    self.add(b")");
                }
            }
            COMPUTED_PROP => {
                if a.has(n, flag::STATIC_MEMBER) {
                    self.add(b"static ");
                }
                let method = a.has(n, flag::COMPUTED_PROP_METHOD);
                let accessor = a.has(n, flag::COMPUTED_PROP_GETTER | flag::COMPUTED_PROP_SETTER);
                if a.has(n, flag::COMPUTED_PROP_GETTER) {
                    self.add(b"get ");
                } else if accessor {
                    self.add(b"set ");
                } else if method {
                    if a.has(second, flag::ASYNC_FN) {
                        self.add(b"async");
                    }
                    if a.has(second, flag::GENERATOR_FN) {
                        self.add(b"*");
                    }
                }
                self.add(b"[");
                self.expr(first, 1, other);
                self.add(b"]");
                if method || accessor {
                    self.node(a.next(a.first(second)), other);
                    self.node(a.last(second), other);
                } else {
                    self.add(b":");
                    self.expr(second, 1, other);
                }
            }
            SWITCH => {
                self.add(b"switch(");
                self.node(first, other);
                self.add(b")");
                self.node(second, context);
            }
            SWITCH_BODY => {
                self.begin_block();
                self.siblings(first);
                self.end_block();
            }
            CASE | DEFAULT_CASE => {
                let mut body = first;
                if t == CASE {
                    self.add(b"case ");
                    self.node(first, other);
                    body = second;
                } else {
                    self.add(b"default");
                }
                self.out.code.push(b':');
                self.siblings(a.first(body));
            }
            LABEL => {
                self.node(first, other);
                self.add(b":");
                self.body(second, context.dangling());
            }
            CAST => self.node(first, context),
            TEMPLATELIT => {
                self.end_last_statement();
                self.out.code.push(b'`');
                self.out.templates += 1;
                let mut c = first;
                while !c.is_null() {
                    if a.token(c) == TEMPLATELIT_STRING {
                        self.template_text(a.template(c).0);
                    } else {
                        self.append(b"${");
                        self.out.template_subs += 1;
                        self.node(a.first(c), Context::StartOfExpr);
                        self.append(b"}");
                        self.out.template_subs -= 1;
                    }
                    c = a.next(c);
                }
                self.out.code.push(b'`');
                self.out.templates -= 1;
            }
            t => panic!("unknown token {}", t.name()),
        }
    }
}

/// appendEscapedEq, Amp, Gt and Lt: `=`, `&`, and what could end or open a tag or a comment.
fn escape_markup(s: &[u8], i: usize, trusted: bool) -> &[u8] {
    match s[i] {
        b'=' if !trusted => b"\\x3d",
        b'&' if !trusted => b"\\x26",
        b'>' if !trusted || (i >= 2 && matches!(&s[i - 2..i], b"--" | b"]]")) => b"\\x3e",
        b'<' if !trusted
            || s[i + 1..].starts_with(b"!--")
            || starts_with_ignoring_case(&s[i + 1..], b"/script")
            || starts_with_ignoring_case(&s[i + 1..], b"/style") =>
        {
            b"\\x3c"
        }
        _ => &s[i..i + 1],
    }
}

/// String.regionMatches(true, ...): for Java, three characters that are not ASCII are an i or an s.
fn starts_with_ignoring_case(mut s: &[u8], word: &[u8]) -> bool {
    for w in word {
        let n = match (s, w) {
            ([0xC5, 0xBF, ..], b's') | ([0xC4, 0xB0 | 0xB1, ..], b'i') => 2,
            ([c, ..], w) if c.eq_ignore_ascii_case(w) => 1,
            _ => return false,
        };
        s = &s[n..];
    }
    true
}
