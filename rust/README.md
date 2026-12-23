# Closure Compiler in Rust

An experiment: how much faster is the compiler in Rust, with [oxc](https://oxc.rs) for what oxc has?
The output has to stay the same, byte for byte, as with the Go version.

| part | from |
|---|---|
| scanner, parser, arena | oxc 0.158.0 (the last version for Rust 1.97) |
| nodes (`node.rs`, `names.rs`) | new: columns of numbers, one table of strings |
| oxc's tree to nodes (`convert.rs`) | port of `IRFactory`, same nodes, properties and positions |
| printer (`print.rs`) | port of `CodeGenerator` and the compact `CodePrinter`; oxc's prints other text |
| JSDoc, scopes, checks, types, optimizations | to be ported; oxc's own make other choices |

## State

`check/check.sh JAR FLAGFILE WORK` compares the trees with those of the Java compiler (v20261104), node by
node: kind, position, length, 26 boolean properties, value. All 4,319 files of the benchmark (3,102,460
nodes) are the same, and so are the 12 files in `check/js`, which have the rarer syntax.
CAST nodes are left out of the comparison: they come from JSDoc.

`check/print.sh JAR FLAGFILE WORK` compares what the two printers write, with the options of the command line
and with all of them changed (lines of 80, line breaks, single quotes, strings not trusted). It is the same
for all files of the benchmark (21.5 MB) and for `check/js`.

`parsebench FLAGFILE ROUNDS`, one thread, 4,319 files, 43.3 MB, and the same work in Java v20261104 (serial
collector, 8 GB heap), one after the other on the same machine, 23 December:

| | Rust, every round | Java, first round | Java, after 5 rounds |
|---|---|---|---|
| parser | 0.10 s | | |
| nodes | 0.15 to 0.18 s | | |
| parser and nodes | **0.27 s** | 3.3 s | 1.5 to 2.0 s |
| printer | **0.08 s** | 0.87 s | 0.28 to 0.73 s |

Java's parser also reads JSDoc and records the features of a file and its errors; the Rust one does not yet.
Go was not measured beside them. In a CPU profile of a CHECKS run (step 630) its parser had 0.73 s and
`IRFactory` 1.01 s, of which 0.35 s for JSDoc. Parser and nodes are 13% of the CPU time of CHECKS there, so
this says little about the whole compiler.

A node has 33 bytes (Go: 46), without what the columns have in reserve while they grow.

## Next

1. JSDoc: `JsDocInfoParser`, `JSDocInfo`, and the place of each comment in the tree; CAST nodes.
2. Features, errors and warnings of `Parser` and `IRFactory`. oxc's messages are not Closure's: a file that
   oxc rejects needs Closure's message. A few things oxc accepts and Closure does not (`export {a as "b"}`).
3. Scopes, then the passes in the order of the compiler, each compared with Java after it runs.
4. The rest of the printer: pretty printing, licenses, source maps.
