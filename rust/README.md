# Closure Compiler in Rust

An experiment: how much faster is the compiler in Rust, with [oxc](https://oxc.rs) for what oxc has?
The output has to stay the same, byte for byte, as with the Go version.

| part | from |
|---|---|
| scanner, parser, arena | oxc 0.158.0 (the last version for Rust 1.97) |
| nodes (`node.rs`, `names.rs`) | new: columns of numbers, one table of strings |
| oxc's tree to nodes (`convert.rs`) | port of `IRFactory`, same nodes, properties and positions |
| JSDoc (`jsdoc.rs`) | port of `JsDocInfoParser`, `JSDocInfo`, `TypeTransformationParser`; oxc only finds the comments |
| printer (`print.rs`) | port of `CodeGenerator` and the compact `CodePrinter`; oxc's prints other text |
| scopes (`walk.rs`) | port of `NodeTraversal`, `SyntacticScopeCreator`, `Scope`, `Var`, with one table for all names |
| types (`types/`) | port of `rhino.jstype` and `TypedScope`: a type is a number, its fields are in a few arrays |
| typed scopes (`consts.rs`, `typed/`) | port of `InferConsts`, `TypedScopeCreator`, `FunctionTypeBuilder`, `ModuleMapCreator` |
| type inference (`cfg.rs`, `typed/infer.rs`, `flow.rs`, `reverse.rs`, `calls.rs`) | port of `ControlFlowAnalysis`, `DataFlowAnalysis`, `TypeInference`, the reverse interpreters, `TypeTransformation`; a flow state is two numbers |
| type check (`typed/check.rs`, `validate.rs`) | port of `TypeCheck`, `TypeValidator`, `TypeMismatch`, `InferJSDocInfo`, in one walk |
| checks before the types (`checks/`, `effects.rs`) | port of `VariableReferenceCheck`, `VarCheck`, `StrictModeCheck`, `CheckSuper`, `CheckSideEffects`, `CheckRegExp`, `CheckTypeImportCodeReferences`, `GatherGetterAndSetterProperties`, `GatherModuleMetadata`, `CheckJSDoc`, `Es6CheckModule`, `CheckClosureImports`, `ClosureCheckModule`, `DeclaredGlobalExternsOnWindow`, `ProcessClosurePrimitives`: 15 passes with a walk or two each in Java; here two walks and two looks at the array of nodes |
| checks after the types (`typed/after.rs`, `value.rs`) | port of `CheckSuspiciousCode`, `CheckDuplicateCase`, `CheckGlobalThis`, `CheckUnreachableCode`, `CheckMissingReturn`, `ConstCheck`, `J2clChecksPass`: one look at the array of nodes, and a walk for the constants; a control flow graph only for a function that can have something to report |
| `goog.module` (`typed/rewrite.rs`) | port of `ClosureRewriteModule`: one look at the calls and at the type names in comments; only files that are a `goog.module` are walked through. Not in it: `goog.requireDynamic`, weak files, the original names of renamed nodes, the warning for a needless `'use strict'` (off by default) |
| exports, caller locations, names in extern types (`typed/export.rs`) | port of `GenerateExports`, `FindExportableNodes`, `RewriteCallerCodeLocation`, `GatherExternProperties` (before the optimizations): each starts from the array of nodes; only scripts with an `@export` are gone through, and the program only if a function has a `goog.callerLocation()` parameter |
| global names (`globals.rs`) | port of `GlobalNamespace` with `calculateInlinability`, `canCollapse` and what they ask: a name is a parent and one word, so no strings `a.b.c` are made; 64 bytes a name, 16 a use, both in one array. Without names of modules, several chunks and type summaries |
| `@define` (`typed/defines.rs`) | port of the checks of `ProcessDefines`: starts from the comments with `@define`; other names are only looked at when the value of one uses them. Putting in the values from flags comes with the optimizations |
| other checks, optimizations | to be ported; oxc's own make other choices |

## State

`check/check.sh JAR FLAGFILE WORK` compares the trees with those of the Java compiler (v20261104), node by
node: kind, position, length, 26 boolean properties, value, and the JSDoc: its bits, its properties, the trees
of its types; then the warnings about JSDoc. All 4,319 files of the benchmark (113,895 JSDoc comments on nodes
or files) are the same, and so are the 18 files in `check/js`, which have the rarer syntax.

`check/fuzz.py` makes copies of real files with damaged comments, for the errors. Of 9,500 such files 8 are not
the same, in the place of a type that is itself an error: Java can give a column after the end of the line,
which a position in the text cannot. Also not the same: the length of a type name that has an invisible
character in it, or that goes on in the next line with two dots.

`check/print.sh JAR FLAGFILE WORK` compares what the two printers write, with the options of the command line
and with all of them changed (lines of 80, line breaks, single quotes, strings not trusted). It is the same
for all files of the benchmark (21.5 MB) and for `check/js`.

`check/scopes.sh JAR FLAGFILE WORK` compares the scopes: all files are one program, and each scope, its
variables in their order, the variable of every name and every second declaration have to be Java's, in the
order of the walk. They are the same for the benchmark (192,674 scopes, 595,683 names, 9,747 second
declarations) and for `check/js`.

`check/types.sh JAR FLAGFILE WORK MOST PAIRS` compares the type system. It evaluates the type expressions in the
JSDoc of the files (those of the benchmark: 11,163 different ones, half of them before the names are declared, half
after). For the names in them (the first 3,000 of 6,054) it makes up classes, interfaces, records and enums, with
superclasses, template types and properties that the hash of the name chooses. Then each type is printed and asked
40 things, 12 of them about properties, and 60,000 random pairs are compared: equality, subtypes, casts, joins, meets,
and what `==`, `!=` and `!==` leave of both sides. All answers and all warnings are Java's.

`check/typed_scopes.sh JAR FLAGFILE WORK` compares what `TypedScopeCreator` makes of the files together with the
built-in externs: each scope with its variables, the type of every variable, node, typedef and property of a class
or namespace, constants, and the warnings. Then the same again after `TypeInference`, and after `TypeCheck` with
the comments it attaches to types and properties, the mismatches it keeps for disambiguation, and how many
expressions have a type. All warnings are compared, also those that are off by default. All three are the same for the
benchmark (202,728 scopes; 1,006,130, 3,149,400 and 3,162,640 lines; 49 warnings) and for `check/typed`, wrong
programs with 600 warnings: each one that the Rust check can give, but `JSC_INTERFACE_EXTENDS_LOOP`, which Java
did not give for a loop either, since it reports the cycle before. `TypeCheck` declares a few more. Those with "Did you
mean" are never given, since the open-source version does not look for a similar name. `JSC_UNKNOWN_EXPR_TYPE` is not
in Rust yet: it needs the option to report unknown types.

At the end of the last part are the warnings of the checks after the types, in the order of the program. They are the
same for the benchmark and the real program, which have none, and for `check/after`, wrong programs with 151. Java runs
these checks after it has rewritten the modules; `check/rewrite.sh JAR LIST WORK` compares that order: the tree after
the rewriting of `goog.module` with the type and the comment of every node, and the warnings of these checks after it.
Then come `goog.callerLocation`, the global names with every use and what may be done with them, `@define`, `@export` and
the names in the types of the externs. The benchmark (6,631,865 lines), a real program (1,038,506) and `check/rewrite`
(235,172, and 235,209 with `--export_local_property_definitions` and
`--assume_static_inheritance_is_not_used=false`) are the same, with 28 kinds of warnings in the last (`nogoog.js` is compared on its own, without `goog`). Java stops at some wrong programs, so they are not in it: a `[a] = x` to a
name of a module, two `goog.require` in one `let` or `const`, and a class from `goog.requireType` used before its file.
`ConstCheck` stops in Java at a name that is not declared; the comparison leaves its warnings out then.

`check/checks.sh JAR FLAGFILE WORK` compares the checks before the types: every warning, also those that are off by
default, and what they leave for later passes: names added to the externs, double namespaces taken out of them,
protected expressions, getters and setters, the use of `RegExp`, the kind of each file and namespace, and at the end
a checksum of the whole tree of each file (`TREE=5` writes the one of file 5). The same for the benchmark (10,728
warnings), for a real program (825) and for `check/checks`, wrong programs with 915 warnings. Not in Rust yet: `JSC_MALFORMED_REGEXP`,
which needs Closure's parser of regular expressions; several chunks; weak sources; files with `@externs` among the
sources, which Java moves to the externs. `goog.scope`
(the benchmark has none) and CommonJS modules are not in it, the names that VarCheck adds to the externs are only
listed, two messages leave out a node or a file that Java prints in them, and a module of toggles is followed by name, not by variable. oxc rejects `if (a) let b` and a `super` alone, for which Closure has warnings.

`parsebench FLAGFILE ROUNDS`, one thread, 4,319 files, 43.3 MB, and the same work in Java v20261104 (serial
collector, 8 GB heap), one after the other on the same machine, 23 December:

| | Rust, every round | Java, first round | Java, after 5 rounds |
|---|---|---|---|
| parser | 0.10 s | | |
| nodes and JSDoc | 0.26 to 0.31 s | | |
| parser, nodes and JSDoc | **0.36 to 0.43 s** | 3.7 s | 2.2 s |
| printer | **0.08 s** | 0.69 s | 0.28 to 0.34 s |

JSDoc is about 0.11 s of it. Java also records the features of a file and the errors that are not about JSDoc;
the Rust one does not yet.
Go was not measured beside them. In a CPU profile of a CHECKS run (step 630) its parser had 0.73 s and
`IRFactory` 1.01 s, of which 0.35 s for JSDoc. Parser and nodes are 13% of the CPU time of CHECKS there, so
this says little about the whole compiler.

A node has 33 bytes (Go: 46), without what the columns have in reserve while they grow. What a comment says is
24 bytes and a number for each property; its types are nodes in the same columns. A node with JSDoc has a bit
for it, so the table of nodes with JSDoc is only read for those. Names, numbers and JSDoc of all files have 9 MB.

A walk through the whole program that looks up the variable of every name (`scopes FLAGFILE ROUNDS`; Java:
`DumpScopes FLAGFILE ROUNDS`), 23 December:

| | Rust, every round | Java, first round | Java, after 2 rounds |
|---|---|---|---|
| walk with scopes | **36 to 38 ms** | 248 ms | 106 to 122 ms |

The checks before the types (`checks FLAGFILE ROUNDS EXTERNS`; Java: `DumpChecks` with the same arguments, default
collector, 10 GB), 23 December:

| | Rust, all rounds | Java, first round | Java, after 1 round |
|---|---|---|---|
| variable references | **0.10 to 0.11 s** | not taken apart | 0.32 to 0.41 s |
| kinds of files and namespaces | **0.02 s** | 0.22 s | 0.16 to 0.19 s |
| JSDoc (and, in Java, imports) | **0.03 to 0.04 s** | 0.43 s | 0.32 to 0.41 s |
| externs on `window` | **0.002 to 0.003 s** | 0.012 s | 0.006 to 0.009 s |
| the other ten and imports | **0.10 to 0.17 s** (once 0.23 s) | not taken apart | 1.6 to 2.1 s |
| together | **0.27 to 0.47 s** | 3.4 s | 2.5 to 3.7 s |

The machine was unsteady: the same binary took 0.27 s and 0.45 s within a minute. Large memory pages
(`GLIBC_TUNABLES=glibc.malloc.hugetlb=1`) made no difference beyond that.

Java's column has every pass with its own walk, as the compiler runs them. Java keeps a list of the references of each
variable; here a variable has 16 bytes that say what matters of them.

A scope has no map. An array says for each name which variable it means at the moment, and a variable has the one
it hides. So a look-up does not depend on the depth, and scopes and variables are in two arrays, 16 bytes and 20
bytes each, instead of objects and maps.

The same questions to 500,000 random pairs of those types (`types FLAGFILE ROUNDS 6000 500000`; Java: `DumpTypes`
with the same arguments; equality, subtypes both ways, cast, join, meet), 23 December:

| | Rust | Java, first round | Java, after 2 rounds |
|---|---|---|---|
| questions to types | **0.54 to 0.66 s** | 1.84 s | 1.45 to 1.59 s |

This is the smallest difference so far, about 2.5 times, and random pairs are not what the compiler asks: only the checks will tell.
The Rust version gets slower with the rounds, because nothing frees the types that a join makes: a round makes 520,000 of
them, 75 bytes each. In type inference most joins are the same few, see below.

Types of the benchmark with the built-in externs (`typed_scopes FLAGFILE ROUNDS EXTERNS check`; Java:
`DumpTypedScopes` with the same arguments), 23 December. Java with its default collector, which has threads of its
own, and 10 GB; and with the serial one and 8 GB, as above:

| | Rust, all rounds | Java, first round | Java, after 1 round | Java, serial, after 1 round |
|---|---|---|---|---|
| `InferConsts` | **0.06 to 0.08 s** | 0.46 s | 0.24 to 0.43 s | 0.22 to 0.40 s |
| typed scopes | **0.59 to 0.77 s** | 3.3 s | 1.9 to 2.8 s | 1.6 to 4.1 s |
| type inference | **0.62 to 0.99 s** | 4.7 s | 2.8 to 3.4 s | 4.2 to 6.5 s |
| type check | **0.23 to 0.33 s**, once 0.55 s | 1.9 s | 0.93 to 1.2 s | 1.3 to 4.6 s |
| checks after the types | **0.10 s** | 1.80 s | 1.56 to 1.71 s | not measured |
| rewriting `goog.module` (22 of the 4,319 files are one) | **0.05 s** | 0.40 s | 0.32 to 0.45 s | not measured |
| caller locations, exports, names in extern types | **0.02 s** | 0.26 s | 0.24 to 0.41 s | not measured |
| global names | **0.08 s** | 0.55 s | 0.36 to 0.58 s | not measured |
| `@define` | **0.02 s** | 0.39 s | 0.25 to 0.37 s | not measured |

The times of both vary with what else the machine does. The first runs of this table had only the serial collector and
so made Java look slower than it can be.

The 304,847 types with their scopes have 54 MB. The time goes to cache misses in many small look-ups, first those
that look for a property or a name. The check asks at each property whether the object can be null: its class says so
almost always, without a question to the subtype relation. That made the check a quarter faster.

A flow state is two numbers, 8 bytes: the scope, and the block with the types that differ from the declared ones.
Blocks have eight places, 32 bytes, and never change, so states share them, and equal numbers are equal states without
a look at the types. The columns for blocks and edges are used again for the next function. What two types join to is
remembered in a table of 64 kB until some property gets another type. Before, the inference took 1.23 to 1.48 s and made
64,000 more types: almost half of the time went to joining the same types again.

What most questions need of a type is in 20 bytes: its class, its flags and the one type it leads to. All
properties of all objects are in one array, 24 bytes each, found by object and name in one table; 64 bits in the
object say which names it can not have.

The global names of the benchmark, 50,111 with 287,931 uses, have 7.6 MB. With a string for each `a.b.c` the table took
0.15 s, and half of that went to making and finding strings; as a tree of words it takes 0.08 s.

## Next

1. Features, errors and the other warnings of `Parser` and `IRFactory`. oxc's messages are not Closure's: a file that
   oxc rejects needs Closure's message. A few things oxc accepts and Closure does not (`export {a as "b"}`).
2. The other passes in the order of the compiler, each compared with Java after it runs: next what is
   rewritten after the types (`goog.provide`; `goog.module`, exports and the checks of `@define` are done), then the optimizations. `goog.scope` when a program needs it. A warning
   that no option asks for should not get a text; `Checked::all_warnings` is the switch for it.
3. The rest of the printer: pretty printing, licenses, source maps.
4. `@closureUnaware`, and the errors in the text of a `@template T := ... =:`.
