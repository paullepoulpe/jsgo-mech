//! The runtime libraries, which the compiler has as typed trees (RuntimeJsLibManager and
//! ScriptNodeDeserializer). A library is only read when the program needs it.
use crate::colors::Color;
use crate::jsdoc::{Doc, bit, prop};
use crate::names::Str;
use crate::node::{Ast, File, Node, flag};
use crate::program::Program;
use crate::proto::{Field, fields};
use crate::token::Token::{self, *};
use rustc_hash::{FxHashMap, FxHashSet};

/// The typed trees of the runtime libraries, as Java's compiler has them.
pub static TREES: &[u8] = include_bytes!("../data/runtime_libs.typedast");
/// Which library declares which name after $jscomp.
static FIELDS: &str = include_str!("../data/transpilation_libs.txt");

struct Shard {
    strings: Vec<&'static [u8]>,
    /// By the numbers in the trees.
    colors: Vec<Color>,
    files: Vec<&'static str>,
}

#[derive(Default)]
pub struct Libraries {
    shards: Vec<Shard>,
    /// The tree of a library by its name, and its shard.
    trees: FxHashMap<&'static str, (usize, &'static [u8])>,
    injected: FxHashSet<&'static str>,
    /// The last statement of the libraries in the program.
    last: Node,
}

const DIRECTORY: &str = "src/com/google/javascript/jscomp/js/";

impl Libraries {
    /// `colors` are the ones of each shard.
    pub fn new(colors: Vec<Vec<Color>>) -> Libraries {
        let mut l = Libraries::default();
        for ((_, ast), colors) in fields(TREES).filter(|f| f.0 == 1).zip(colors) {
            let mut shard = Shard { strings: vec![b""], colors, files: vec![""] };
            let mut trees = vec![];
            for (k, v) in fields(ast.bytes()) {
                match k {
                    2 => shard.strings.extend(all(v.bytes(), 1)),
                    3 | 4 => trees.push(v.bytes()),
                    5 => shard.files.extend(all(v.bytes(), 1).map(|f| {
                        let name = all(f, 1).next().expect("a name");
                        std::str::from_utf8(name).expect("UTF-8")
                    })),
                    _ => {}
                }
            }
            for t in trees {
                let (mut script, mut file) = (&[][..], 0);
                for (k, v) in fields(t) {
                    match k {
                        1 => script = v.bytes(),
                        2 => file = v.number() as usize,
                        _ => {}
                    }
                }
                let name = shard.files[file];
                if let Some(name) = name.strip_prefix(DIRECTORY).and_then(|n| n.strip_suffix(".js")) {
                    l.trees.entry(name).or_insert((l.shards.len(), script));
                }
            }
            l.shards.push(shard);
        }
        l
    }
}

fn all(b: &'static [u8], field: u64) -> impl Iterator<Item = &'static [u8]> {
    fields(b).filter(move |f| f.0 == field).map(|f| f.1.bytes())
}

impl Program {
    /// injectLibForField: the library with $jscomp.NAME.
    pub fn inject_field(&mut self, name: &str) {
        let name = name.split('.').next().expect("a name");
        let library = FIELDS.lines().filter_map(|l| l.split_once(',')).find(|l| l.0 == name);
        self.inject(library.expect("a library").1);
    }

    /// ensureLibraryInjected.
    pub fn inject(&mut self, library: &'static str) {
        if !self.libraries.injected.insert(library) {
            return;
        }
        let script = self.read_library(library);
        loop {
            let a = &self.ast;
            let n = a.first(script);
            if n.is_null() {
                return;
            }
            let s = a.first(n);
            if a.token(n) != EXPR_RESULT || a.token(s) != STRINGLIT {
                break;
            }
            let directive = a.names.get(a.string(s));
            let needs = directive.strip_prefix(b"require ").map(|l| {
                let l = std::str::from_utf8(l).expect("UTF-8");
                *self.libraries.trees.get_key_value(l).expect("a library").0
            });
            if let Some(l) = needs {
                self.inject(l);
            }
            self.ast.detach(n);
        }
        let a = &mut self.ast;
        let mut last = self.libraries.last;
        loop {
            let n = a.first(script);
            if n.is_null() {
                break;
            }
            a.detach(n);
            if last.is_null() {
                let first = a.first(self.js);
                let front = a.first(first);
                if front.is_null() { a.add_back(first, n) } else { a.insert_before(n, front) }
            } else {
                a.insert_after(n, last);
            }
            last = n;
        }
        self.libraries.last = last;
    }

    fn read_library(&mut self, name: &str) -> Node {
        let &(shard, tree) = self.libraries.trees.get(name).expect("a library");
        let shard = &self.libraries.shards[shard];
        let base = self.ast.files.last().map_or(0, File::end);
        self.ast.files.push(File::with_lines(format!("{DIRECTORY}{name}.js"), base));
        let mut r = Reader { a: &mut self.ast, shard, base, line: 0, column: 0, colors: vec![], end: base };
        let n = r.node(tree);
        let (colors, end) = (r.colors, r.end);
        self.ast.files.last_mut().expect("the file").set_end(end);
        for (n, c) in colors {
            self.set_color(n, c);
        }
        n
    }
}

struct Reader<'a> {
    a: &'a mut Ast,
    shard: &'a Shard,
    base: u32,
    /// The place of the node before.
    line: i64,
    column: i64,
    colors: Vec<(Node, Color)>,
    end: u32,
}

/// The flags of a node by the numbers in the file (NodeProperty).
const FLAGS: [(u32, u32); 28] = [
    (1, flag::IS_PARENTHESIZED),
    (3, flag::SYNTHETIC),
    (4, flag::ADDED_BLOCK),
    (6, flag::IS_CONSTANT_NAME),
    (7, flag::IS_NAMESPACE),
    (9, flag::DIRECT_EVAL),
    (10, flag::FREE_CALL),
    (12, flag::REFLECTED),
    (13, flag::STATIC_MEMBER),
    (14, flag::GENERATOR_FN),
    (15, flag::ARROW_FN),
    (16, flag::ASYNC_FN),
    (17, flag::YIELD_ALL),
    (18, flag::EXPORT_DEFAULT),
    (19, flag::EXPORT_ALL_FROM),
    (23, flag::COMPUTED_PROP_METHOD),
    (24, flag::COMPUTED_PROP_GETTER),
    (25, flag::COMPUTED_PROP_SETTER),
    (28, flag::COLOR_FROM_CAST),
    (30, flag::GOOG_MODULE),
    (39, flag::IS_SHORTHAND_PROPERTY),
    (40, flag::ES6_MODULE),
    (41, flag::START_OF_OPT_CHAIN),
    (42, flag::TRAILING_COMMA),
    (43, flag::INFERRED_CONST),
    (44, flag::INFERRED_CONST),
    (51, flag::PRIVATE_IDENTIFIER),
    (0, 0),
];

/// sint32.
fn signed(v: Field) -> i64 {
    let n = v.number() as i64;
    n >> 1 ^ -(n & 1)
}

impl Reader<'_> {
    fn string(&mut self, i: u64) -> Str {
        self.a.names.add(self.shard.strings[i as usize])
    }

    fn node(&mut self, b: &'static [u8]) -> Node {
        let (mut kind, mut value, mut template, mut properties, mut color) = (0, 0, &[][..], 0, None);
        let mut doc = &[][..];
        for (k, v) in fields(b) {
            match k {
                1 => kind = v.number(),
                3 | 4 => value = v.number(),
                5 => self.line += signed(v),
                6 => self.column += signed(v),
                7 => doc = v.bytes(),
                8 => template = v.bytes(),
                14 => properties = v.number(),
                15 => color = Some(self.shard.colors[v.number() as usize]),
                16 => panic!("a node of another file"),
                _ => {}
            }
        }
        let token = token_of(kind);
        let n = match token {
            NUMBER => self.a.make_number(f64::from_bits(value)),
            TEMPLATELIT_STRING => {
                let mut parts = [0; 2];
                fields(template).for_each(|(k, v)| parts[k as usize - 1] = v.number() as i32);
                let raw = self.string(parts[0] as u64);
                let cooked = (parts[1] != -1).then(|| self.string(parts[1] as u64));
                self.a.make_template_string(raw, cooked)
            }
            _ => self.a.make(token),
        };
        if self.a.has_string(n) {
            let s = self.string(value);
            self.a.set_string(n, s);
        }
        let mut flags = match kind {
            262 | 264 => flag::INCRDECR,
            608 | 629 | 631 => flag::QUOTED,
            _ => 0,
        };
        flags |= FLAGS.iter().filter(|f| f.0 != 0 && properties >> f.0 & 1 != 0).fold(0, |all, f| all | f.1);
        self.a.set(n, flags, true);
        if !doc.is_empty() {
            let d = self.doc(doc);
            self.a.set_doc(n, d);
        }
        let place = self.base + File::offset(self.line as u32, self.column as u32);
        self.end = self.end.max(place);
        self.a.set_place(n, [place, 0]);
        if let Some(c) = color {
            self.colors.push((n, c));
        }
        for (_, v) in fields(b).filter(|f| f.0 == 2) {
            let c = self.node(v.bytes());
            self.a.add_back(n, c);
        }
        n
    }

    /// JSDocSerializer.deserializeJsdoc.
    fn doc(&mut self, b: &'static [u8]) -> Doc {
        let (mut bits, mut values, mut modifies, mut suppressions) = (0, vec![], vec![], vec![]);
        for (k, v) in fields(b) {
            let key = match k {
                2 => prop::LICENSE,
                3 => prop::DESCRIPTION,
                4 => prop::MEANING,
                5 => prop::ALTERNATE_MESSAGE_ID,
                1 => {
                    for tag in v.numbers() {
                        bits |= match tag {
                            1 => bit::NOINLINE,
                            2 => {
                                values.push((prop::TYPE, 0));
                                bit::DEFINE
                            }
                            7 => bit::NOSIDEEFFECTS,
                            8 => bit::CONSTRUCTOR,
                            9 => bit::INTERFACE,
                            11 => bit::NOCOLLAPSE,
                            13 => bit::CONST,
                            19 => bit::ABSTRACT,
                            24 => bit::PURE_OR_BREAK_MY_CODE,
                            25 => bit::COLLAPSIBLE_OR_BREAK_MY_CODE,
                            26 => bit::FILEOVERVIEW,
                            31 => bit::PROVIDE_GOOG,
                            32 => bit::TYPE_SUMMARY,
                            33 => bit::PROVIDE_ALREADY_PROVIDED,
                            34 => bit::SASS_GENERATED_CSS_TS,
                            37 => bit::NOCOVERAGE,
                            38 => bit::REQUIRE_INLINING,
                            39 => bit::USED_VIA_DOT_CONSTRUCTOR,
                            40 => bit::ENCOURAGE_INLINING,
                            _ => {
                                match tag {
                                    3 => modifies.push("this"),
                                    4 => modifies.push("arguments"),
                                    6 => values.push((prop::THROWS_ANNOTATIONS, 1)),
                                    10 => values.push((prop::ENUM_PARAMETER_TYPE, 0)),
                                    12 => values.push((prop::THIS_TYPE, 0)),
                                    // JSDocInfo.IdGenerator.
                                    18 => values.push((prop::ID_GENERATOR, 0)),
                                    14 => values.push((prop::ID_GENERATOR, 1)),
                                    15 => values.push((prop::ID_GENERATOR, 2)),
                                    16 => values.push((prop::ID_GENERATOR, 3)),
                                    17 => values.push((prop::ID_GENERATOR, 4)),
                                    22 => suppressions.push("messageConventions"),
                                    23 => suppressions.push("partialAlias"),
                                    36 => suppressions.push("untranspilableFeatures"),
                                    t => panic!("tag {t}"),
                                }
                                0
                            }
                        };
                    }
                    continue;
                }
                k => panic!("field {k} of a comment"),
            };
            let s = self.string(v.number());
            values.push((key, s.0));
        }
        let names = &mut self.a.names;
        let mut list = |mut l: Vec<&str>| {
            l.sort_unstable();
            l.iter().map(|s| names.add(s.as_bytes()).0).collect::<Vec<_>>()
        };
        let (modifies, suppressions) = (list(modifies), list(suppressions));
        self.a.docs.of_parts(bits, values, &modifies, &suppressions)
    }
}

fn token_of(kind: u64) -> Token {
    match kind {
        201 => NUMBER, 202 => STRINGLIT, 203 => BIGINT, 204 => TRUE, 205 => FALSE, 206 => NULL, 207 => REGEXP,
        208 => ARRAYLIT, 209 => OBJECTLIT, 210 => TEMPLATELIT, 211 => TAGGED_TEMPLATELIT, 214 => NAME,
        215 => THIS, 216 => ASSIGN, 217 => COMMA, 218 => CALL, 219 => NEW, 220 => YIELD, 221 => AWAIT,
        223 => OR, 224 => AND, 225 => HOOK, 226 => GETPROP, 227 => GETELEM, 228 => LT, 229 => LE, 230 => GT,
        231 => GE, 232 => EQ, 233 => SHEQ, 234 => NE, 235 => SHNE, 236 => NOT, 237 => TYPEOF, 238 => INSTANCEOF,
        239 => IN, 240 => LSH, 241 => RSH, 242 => URSH, 243 => ADD, 244 => SUB, 245 => MUL, 246 => DIV,
        247 => MOD, 248 => EXPONENT, 249 => ASSIGN_ADD, 250 => ASSIGN_SUB, 251 => ASSIGN_MUL, 252 => ASSIGN_DIV,
        253 => ASSIGN_MOD, 254 => ASSIGN_EXPONENT, 255 => ASSIGN_BITOR, 256 => ASSIGN_BITAND,
        257 => ASSIGN_BITXOR, 258 => ASSIGN_LSH, 259 => ASSIGN_RSH, 260 => ASSIGN_URSH, 261 => INC, 262 => INC,
        263 => DEC, 264 => DEC, 265 => POS, 266 => NEG, 267 => BITOR, 268 => BITAND, 269 => BITXOR,
        270 => BITNOT, 271 => VOID, 272 => DELPROP, 273 => NEW_TARGET, 274 => COMPUTED_PROP, 275 => IMPORT_META,
        276 => OPTCHAIN_GETPROP, 277 => OPTCHAIN_CALL, 278 => OPTCHAIN_GETELEM, 279 => COALESCE,
        280 => DYNAMIC_IMPORT, 281 => ASSIGN_OR, 282 => ASSIGN_AND, 283 => ASSIGN_COALESCE, 400 => BREAK,
        401 => CONTINUE, 402 => DEBUGGER, 403 => DO, 404 => EXPR_RESULT, 405 => FOR_AWAIT_OF, 406 => FOR_IN,
        407 => FOR_OF, 408 => FOR, 409 => IF, 410 => LABEL, 411 => RETURN, 412 => SWITCH, 413 => THROW,
        414 => TRY, 415 => WHILE, 416 => BLOCK, 417 => EMPTY, 418 => IMPORT, 419 => EXPORT, 420 => WITH,
        500 => VAR, 501 => LET, 502 => CONST, 503 => FUNCTION, 504 => CLASS, 600 => SCRIPT, 601 => CASE,
        602 => DEFAULT_CASE, 603 => CATCH, 604 => CLASS_MEMBERS, 605 => MEMBER_FUNCTION_DEF, 606 => PARAM_LIST,
        607 => STRING_KEY, 608 => STRING_KEY, 609 => LABEL_NAME, 610 => ARRAY_PATTERN, 611 => OBJECT_PATTERN,
        612 => DESTRUCTURING_LHS, 613 => TEMPLATELIT_SUB, 614 => TEMPLATELIT_STRING, 615 => SUPER,
        616 => DEFAULT_VALUE, 619 => IMPORT_SPECS, 620 => IMPORT_SPEC, 621 => IMPORT_STAR, 622 => EXPORT_SPECS,
        623 => EXPORT_SPEC, 624 => ITER_REST, 625 => ITER_SPREAD, 626 => OBJECT_REST, 627 => OBJECT_SPREAD,
        628 => GETTER_DEF, 629 => GETTER_DEF, 630 => SETTER_DEF, 631 => SETTER_DEF, 632 => MODULE_BODY,
        633 => MEMBER_FIELD_DEF, 634 => COMPUTED_FIELD_DEF, 635 => SWITCH_BODY,
        k => panic!("node of the kind {k}"),
    }
}
