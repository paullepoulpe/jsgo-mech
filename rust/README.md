# Closure Compiler in Rust

An experiment: how much faster is the compiler in Rust, with [oxc](https://oxc.rs) for what oxc has?
The output has to stay the same, byte for byte, as with the Go version.

| part | from |
|---|---|
| scanner, parser, arena | oxc 0.158.0 (the last version for Rust 1.97) |
| nodes (`node.rs`, `names.rs`) | new: columns of numbers, one table of strings |
| oxc's tree to nodes (`convert.rs`) | port of `IRFactory`, same nodes, properties and positions |
| JSDoc, scopes, checks, types, optimizations, printer | to be ported; oxc's own make other choices |

## State

`check/check.sh JAR FLAGFILE WORK` compares the trees with those of the Java compiler (v20261104), node by
node: kind, position, length, 26 boolean properties, value. All 4,319 files of the benchmark (3,102,460
nodes) are the same, and so are the 12 files in `check/js`, which have the rarer syntax.
CAST nodes are left out of the comparison: they come from JSDoc.

`parsebench FLAGFILE ROUNDS`, one thread, 4,319 files, 43.3 MB:

| | Rust | Go, step 630 |
|---|---|---|
| parser | 0.10 s | 0.73 s |
| nodes | 0.16 s | about 0.7 s |

The Go figures are from a CPU profile of a whole CHECKS run, not from a run beside the Rust one, and are
without garbage collection; 0.35 s for JSDoc is subtracted from the 1.01 s of `IRFactory`. The Rust side
does not do yet: JSDoc, the features of a file, the errors and warnings of `IRFactory`.
Parser and nodes together are 13% of the CPU time of CHECKS in Go, so this says little about the whole.

A node has 33 bytes (Go: 46), without what the columns have in reserve while they grow.

## Next

1. JSDoc: `JsDocInfoParser`, `JSDocInfo`, and the place of each comment in the tree; CAST nodes.
2. Features, errors and warnings of `Parser` and `IRFactory`. oxc's messages are not Closure's: a file that
   oxc rejects needs Closure's message. A few things oxc accepts and Closure does not (`export {a as "b"}`).
3. The printer (`CodeGenerator`): then a file goes in and comes out, and can be compared with `WHITESPACE_ONLY`.
4. Scopes, then the passes in the order of the compiler, each compared with Java after it runs.
