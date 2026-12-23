//! The whole compiler: from the flags to the program after the last pass that there is.
use crate::accessors;
use crate::checks::{self, Warning, check_jsdoc, check_names, check_references, declare_on_window, metadata, protect};
use crate::chunks::Chunks;
use crate::collapse::inline_and_collapse;
use crate::consts::infer_consts;
use crate::convert::convert;
use crate::flow_inline;
use crate::globals::Globals;
use crate::order::sort;
use crate::es5;
use crate::defines::{replace_css_names, replace_defines};
use crate::liveness::remove_dead_assignments;
use crate::inline_functions::inline_functions;
use crate::members::{inline_properties, inline_simple_methods, remove_dead_writes};
use crate::parameters::optimize_calls;
use crate::motion::move_code;
use crate::normalize::normalize;
use crate::objects::split_objects;
use crate::node::{Ast, File, Node, flag};
use crate::peephole::Peepholes;
use crate::polyfills::{inject_for_transpilation, inject_polyfills};
use crate::program::Program;
use crate::provides::rewrite_provides;
use crate::removal::{gather_extern_properties, primitives, remove_closure_code, replace_id_generators};
use crate::token::Token::*;
use crate::typed::create;
use crate::devirtualize::devirtualize;
use crate::disambiguate::disambiguate;
use crate::purity::mark_pure_functions;
use crate::unused::remove as remove_unused;
use crate::variables::{infer_constants, inline};
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::time::Instant;

/// What the command line says. Flags that this version does not know are an error.
#[derive(Default)]
pub struct Flags {
    pub externs: Vec<String>,
    pub js: Vec<String>,
    pub chunks: Vec<String>,
    pub defines: Vec<(String, Option<String>)>,
    pub generate_exports: bool,
    pub local_exports: bool,
    pub static_inheritance: bool,
    /// For the comparisons: the pass to stop after.
    pub stop_after: Option<String>,
    pub trace: bool,
    /// Prints how long each step took.
    pub times: bool,
}

impl Flags {
    pub fn parse(args: Vec<String>) -> Result<Flags, String> {
        let mut f = Flags { generate_exports: true, local_exports: true, ..Flags::default() };
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let (key, value) = match arg.split_once('=') {
                Some((k, v)) if arg.starts_with("--") => (k.to_string(), Some(v.to_string())),
                _ => (arg.clone(), None),
            };
            let is_on = value.as_deref() != Some("false");
            let mut text = || value.clone().or_else(|| args.next()).ok_or(format!("{arg} needs a value"));
            match &*key {
                "--js" => f.js.push(text()?),
                "--externs" => f.externs.push(text()?),
                "--chunk" => f.chunks.push(text()?),
                "--flagfile" => {
                    let path = text()?;
                    let list = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
                    let words = list.split_whitespace().map(|s| s.trim_matches(['"', '\'']).to_string());
                    let more = Flags::parse(words.collect())?;
                    f.externs.extend(more.externs);
                    f.js.extend(more.js);
                    f.chunks.extend(more.chunks);
                    f.defines.extend(more.defines);
                    f.generate_exports &= more.generate_exports;
                    f.local_exports &= more.local_exports;
                    f.static_inheritance |= more.static_inheritance;
                }
                "-D" | "--define" => {
                    let d = text()?;
                    f.defines.push(match d.split_once('=') {
                        Some((k, v)) => (k.into(), Some(v.into())),
                        None => (d, None),
                    });
                }
                "--generate_exports" => f.generate_exports = is_on,
                "--export_local_property_definitions" => {
                    f.local_exports = is_on;
                }
                "--assume_static_inheritance_is_not_used" => f.static_inheritance = !is_on,
                "--trace" => f.trace = true,
                "--stop_after" => f.stop_after = Some(text()?),
                "--times" => f.times = true,
                "--compilation_level" if value.as_deref() == Some("ADVANCED") => {}
                "--language_in" if matches!(value.as_deref(), Some("ECMASCRIPT_2020" | "ECMASCRIPT_NEXT")) => {}
                "--language_out" if value.as_deref() == Some("ECMASCRIPT5") => {}
                "--warning_level" | "--jscomp_off" | "--jscomp_warning" => {}
                "--use_types_for_optimization" if is_on => {}
                "--js_output_file" | "--chunk_output_path_prefix" => {}
                _ => return Err(format!("not a flag of this version: {arg}")),
            }
        }
        Ok(f)
    }
}

struct Clock {
    on: bool,
    last: Instant,
}
impl Clock {
    fn lap(&mut self, what: &str) {
        if self.on {
            eprintln!("{:9.1} ms {what}", self.last.elapsed().as_secs_f64() * 1e3);
            self.last = Instant::now();
        }
    }
}

/// A pass by the name that Java has for it.
type Pass = (&'static str, fn(&mut Program));

/// The pass to stop after, as `name` or `name#2` for the second time that it runs.
struct Stop<'a> {
    name: &'a str,
    times: u32,
}
impl<'a> Stop<'a> {
    fn new(s: &'a str) -> Stop<'a> {
        let (name, times) = s.split_once('#').unwrap_or((s, "1"));
        Stop { name, times: times.parse().expect("a number after #") }
    }
}

struct Run<'a> {
    p: Program,
    clock: Clock,
    stop: Option<Stop<'a>>,
    /// Prints the passes that run, to compare with Java.
    trace: bool,
}
impl Run<'_> {
    /// None if the compiler stops here.
    fn pass(&mut self, &(name, run): &Pass) -> Option<()> {
        let before = self.p.changes.count;
        run(&mut self.p);
        self.clock.lap(name);
        if self.trace {
            println!("{name}{}", if self.p.changes.count == before { "" } else { " changed" });
        }
        if let Some(s) = self.stop.as_mut().filter(|s| s.name == name) {
            s.times -= 1;
            return (s.times > 0).then_some(());
        }
        Some(())
    }
    fn once(&mut self, passes: &[Pass]) -> Option<()> {
        passes.iter().try_for_each(|x| self.pass(x))
    }

    /// PhaseOptimizer.Loop: the passes run until none changes anything, those that did nothing the
    /// last time wait for the others.
    fn repeat(&mut self, passes: &[Pass]) -> Option<()> {
        #[derive(Clone, Copy, Default)]
        struct State {
            made_changes: bool,
            ran: bool,
            made_none: bool,
        }
        let mut all = vec![State::default(); passes.len()];
        self.p.changes.enter_loop();
        // Whether the passes run that made changes, or those that did not run.
        let mut of_changes = false;
        let mut size = self.p.ast.tree_size(self.p.js);
        let removes_code = passes.iter().any(|x| x.0 == "peepholeOptimizations");
        let mut small_changes = 0;
        for _ in 0..100 {
            let mut is_changed = false;
            for (i, x) in passes.iter().enumerate() {
                let s = all[i];
                if !(if of_changes { s.made_changes } else { !s.ran && !s.made_none }) {
                    all[i].ran = false;
                    continue;
                }
                let before = self.p.changes.count;
                self.pass(x)?;
                self.p.changes.ran(x.0);
                all[i].ran = true;
                all[i].made_changes = self.p.changes.count != before;
                if all[i].made_changes {
                    all.iter_mut().for_each(|s| s.made_none = false);
                    is_changed = true;
                } else {
                    all[i].made_none = true;
                }
            }
            let old = std::mem::replace(&mut size, self.p.ast.tree_size(self.p.js));
            let mut goes_on = |s: usize| {
                let percent = 100.0 * (s.abs_diff(old) as f32 / old as f32);
                small_changes = if percent < 0.05 { small_changes + 1 } else { 0 };
                !removes_code || small_changes < 2
            };
            if !of_changes {
                if !is_changed || !goes_on(size) {
                    self.p.changes.leave_loop();
                    return Some(());
                }
                of_changes = true;
            } else if !is_changed || !goes_on(size) {
                of_changes = false;
            }
        }
        panic!("Fixed point loop exceeded the maximum number of iterations.")
    }
}

/// The trees of the files. The program borrows the texts, the files keep them.
fn parse(files: Vec<(String, String)>, externs: usize) -> (Ast, Node, u32) {
    let mut arena = Allocator::default();
    let mut ast = Ast::new();
    let root = ast.make(ROOT);
    let roots = [ast.make(ROOT), ast.make(ROOT)];
    ast.add_back(root, roots[0]);
    ast.add_back(root, roots[1]);
    let (mut base, mut end) = (0, 0);
    for (i, (path, text)) in files.into_iter().enumerate() {
        let mut p = Parser::new(&arena, &text, SourceType::script()).parse();
        if !p.diagnostics.is_empty() {
            p = Parser::new(&arena, &text, SourceType::mjs()).parse();
            assert!(p.diagnostics.is_empty(), "{path}: {:?}", p.diagnostics);
        }
        let file = File::new(path, text.clone(), base);
        base = file.end();
        let script = convert(&mut ast, file, &p.program);
        ast.add_back(roots[(i >= externs) as usize], script);
        if i < externs {
            end = base;
        }
        drop(p);
        arena.reset();
    }
    (ast, root, end)
}

fn read(path: &String) -> (String, String) {
    (path.clone(), std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}")))
}

pub struct Compiled {
    pub program: Program,
    pub warnings: Vec<Warning>,
}

/// `builtin` are the externs that come with the compiler.
pub fn compile(flags: &Flags, builtin: &[String]) -> Compiled {
    let mut clock = Clock { on: flags.times, last: Instant::now() };
    let mut names = builtin.to_vec();
    names.extend(flags.externs.iter().cloned());
    let externs_count = names.len();
    names.extend(flags.js.iter().cloned());
    let chunks: Vec<&str> = flags.chunks.iter().map(|c| &**c).collect();
    let mut chunks = Chunks::new(&chunks, externs_count, flags.js.len());
    let (mut ast, mut root, mut end) = parse(names.iter().map(read).collect(), externs_count);
    clock.lap("parse");
    let js = ast.last(root);
    if let Some(order) = sort(&mut ast, js, &chunks, externs_count) {
        // The nodes have to be in the order of the program, so again from the beginning.
        let mut files: Vec<_> = names[..externs_count].iter().map(read).collect();
        files.extend(order.files.iter().zip(&order.chunks).map(|(&i, c)| match i {
            u32::MAX => (format!("{}$fillFile", chunks.names[c.0 as usize]), String::new()),
            i => read(&names[externs_count + i as usize]),
        }));
        chunks.set_files(externs_count, &order.chunks);
        (ast, root, end) = parse(files, externs_count);
        clock.lap("parse in another order");
    }

    let mut warnings = vec![];
    let (externs, js) = (ast.first(root), ast.last(root));
    declare_on_window(&mut ast, externs);
    check_references(&mut ast, root, end, false, &mut warnings);
    let meta = metadata::gather(&mut ast, root, &mut warnings);
    check_jsdoc(&mut ast, end, &mut warnings);
    let x = check_names(&mut ast, root, end, &meta, checks::Options { suspicious: true }, &mut warnings);
    for &n in &x.duplicates {
        if !ast.parent(n).is_null() {
            ast.detach(n);
        }
    }
    let pure_regexps = !x.regexp_globals;
    protect(&mut ast, &x.useless);
    let preserve = ast.names.add(b"JSCOMPILER_PRESERVE");
    let mut unfulfilled = vec![];
    let script = ast.synthetic_externs(externs);
    let needs_preserve = (!x.has_preserve && !x.synthesized.iter().any(|s| s.0 == preserve) && !x.useless.is_empty()).then_some((preserve, None));
    for (name, used) in x.synthesized.iter().map(|&(s, u)| (s, Some(u))).chain(needs_preserve) {
        let (var, n) = (ast.make(VAR), ast.make_string(NAME, name));
        ast.set(n, flag::IS_CONSTANT_NAME, used.is_none());
        ast.add_back(var, n);
        ast.add_back(script, var);
        if used == Some(true) {
            unfulfilled.push(var);
        }
    }
    clock.lap("checks before the types");
    infer_consts(&mut ast, js);
    clock.lap("inferConsts");
    let mut x = create(ast, root, end, &x.forward_declared);
    clock.lap("typed scopes");
    x.infer();
    clock.lap("type inference");
    x.check();
    clock.lap("type check");
    warnings.extend(x.rewrite_modules());
    clock.lap("goog.module");
    warnings.extend(x.check_after());
    clock.lap("checks after the types");
    warnings.extend(x.rewrite_caller_locations());
    let mut globals = Globals::new(&mut x.t.ast, root, flags.static_inheritance);
    warnings.extend(x.check_defines(&mut globals));
    drop(globals);
    if flags.generate_exports {
        warnings.extend(x.generate_exports(flags.local_exports));
    }
    x.gather_extern_types();
    clock.lap("defines, exports, extern names");

    let mut p = Program::new(x, root, chunks);
    p.unfulfilled = unfulfilled;
    p.static_inheritance = flags.static_inheritance;
    p.pure_regexps = pure_regexps;
    let compiled = [("COMPILED".to_string(), None)];
    for (name, value) in compiled.iter().chain(&flags.defines) {
        let a = &mut p.ast;
        let n = match value.as_deref() {
            None | Some("true") => a.make(TRUE),
            Some("false") => a.make(FALSE),
            Some(s) => {
                let quoted = ['\'', '"'].iter().find_map(|&q| s.strip_prefix(q)?.strip_suffix(q));
                match s.trim().parse() {
                    Ok(v) if quoted.is_none() => a.make_number(v),
                    _ => {
                        let s = a.names.add(quoted.unwrap_or(s).as_bytes());
                        a.make_string(STRINGLIT, s)
                    }
                }
            }
        };
        let name = a.names.add(name.as_bytes());
        p.defines.insert(name, n);
    }
    clock.lap("typesToColors");
    const PASSES: &[Pass] = &[
        ("removeUnnecessarySyntheticExterns", Program::remove_unnecessary_externs),
        ("es6InjectRuntimeLibraries", inject_for_transpilation),
        ("RewritePolyfills", inject_polyfills),
        ("closureProvidesRequires", rewrite_provides),
        ("closureReplaceGetCssName", replace_css_names),
        ("processDefines_OPTIMIZE", replace_defines),
        ("normalize", |p| {
            normalize(p);
            p.normalized = true;
            accessors::gather(p);
        }),
        ("rewriteGenerators", es5::convert),
        ("gatherExternProperties", gather_extern_properties),
        ("closureCodeRemoval", remove_closure_code),
        ("inlineAndCollapseProperties", inline_and_collapse),
        ("replaceIdGenerators", replace_id_generators),
        ("inferConsts", infer_constants),
        ("earlyInlineVariables", |p| {
            inline(p);
        }),
        ("earlyPeepholeOptimizations", |p| {
            Peepholes::Early.run(p, "earlyPeepholeOptimizations")
        }),
        ("removeUnusedCode", remove_unused),
        ("disambiguateProperties", disambiguate),
        ("markPureFunctions", mark_pure_functions),
    ];
    const EARLY_LOOP: &[Pass] = &[
        ("inlineVariables", |p| {
            inline(p);
        }),
        ("collapseObjectLiterals", split_objects),
        ("removeUnusedCode", remove_unused),
        ("peepholeOptimizations", |p| Peepholes::All.run(p, "peepholeOptimizations")),
    ];
    const MAIN_LOOP: &[Pass] = &[
        ("inlineSimpleMethods", inline_simple_methods),
        ("inlineProperties", inline_properties),
        ("deadPropertyAssignmentElimination", remove_dead_writes),
        ("optimizeCalls", optimize_calls),
        ("inlineFunctions", inline_functions),
        ("inlineVariables", |p| {
            inline(p);
        }),
        ("deadAssignmentsElimination", remove_dead_assignments),
        ("collapseObjectLiterals", split_objects),
        ("removeUnusedCode", remove_unused),
        ("peepholeOptimizations", |p| Peepholes::All.run(p, "peepholeOptimizations")),
    ];
    let mut run = Run { p, clock, trace: flags.trace, stop: flags.stop_after.as_deref().map(Stop::new) };
    if flags.stop_after.as_deref() != Some("typesToColors") {
        let _ = run
            .once(PASSES)
            .and_then(|()| run.repeat(EARLY_LOOP))
            .and_then(|()| run.once(&[("afterEarlyOptimizationLoop", |_| {}), ("closureOptimizePrimitives", primitives)]))
            .and_then(|()| run.repeat(&[("crossChunkCodeMotion", move_code)]))
            .and_then(|()| run.once(&[
                ("devirtualizeMethods", devirtualize),
                ("flowSensitiveInlineVariables", flow_inline::inline),
            ]))
            .and_then(|()| run.repeat(MAIN_LOOP))
            .and_then(|()| run.once(&[("afterMainOptimizations", |_| {})]));
    }
    let mut p = run.p;
    warnings.append(&mut p.warnings);
    Compiled { program: p, warnings }
}
