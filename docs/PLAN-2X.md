# Plan: 2x Java on googleapis-bench, in incremental gated steps

Status 2026-12-23, measured after step 630, 1,800 files, wall time, one compiler thread: **2.05x the stock release, 1.81x
pre-flip Java. The goal, 2x in every stage, is not reached.** CHECKS decides: 1.76x stock and 1.54x pre-flip Java
(section 4c). The Go work is paused since 23 December; an
experiment in Rust, with oxc's parser, is in `rust/`: so far parser, nodes, JSDoc,
printer, scopes, the types, the typed scopes, type inference, the type check, the passes before the types that the benchmark needs and most checks after them and the rewriting of `goog.module`, exports, the checks of `@define` and the table of global names, not yet `goog.provide` and the optimizations (see `rust/README.md`). Sections 2 and 3 are from the start of the work and explain where the gap was.

## 0. To continue from here

**The state.** Branch `lean`. `java/` is the pre-flip tree with preps 1 to 42, each a commit that passed gate 0.
`go/` is the eighth flip's output (Java with preps 1 to 20) with the steps of `tools/postflip/reflip/steps.txt`
applied, 1 to 634. **The gate of 634 was not run** (the Go work was stopped on 23 December): same output
on the benchmark and the types check, no more. Run `tools/perf/gate.sh` before building on it. Preps 21 to 42 are in `go/` as ports made by hand, recorded as patches.

**It can be replayed.** On 2026-12-23 the whole list, 342 commits from the frozen output of the eighth flip, was replayed
by `tools/perf/replay-all.sh`, with a type check after each commit: no patch had to be changed, and `go/` is identical
to the committed tree. It was not one run. The first stopped after 31 commits, out of memory in a compiler
started by a step while other work ran (that compile is a type check now). The second went on to the end and
found one test file that no step made; with it recorded as 571b, the list was run again from step 571. A replay takes
about an hour.

**How to make a step** (find, decide, check, record, gate, time): `tools/perf/README.md`, with a script for each.

**What is missing, in order:**

 1. CHECKS: 13.3 s, and 2x needs 11.8 s against stock Java, 10.3 s against pre-flip Java. Its profile is flat, no
    function is above 6%. By kind: type inference 18%, parsing 15%, checkTypes 9%, saving 15%. The next objects
    to remove are listed at the end of section 4c, by bytes.
 2. A ninth flip. It translates preps 21 to 42 itself, so their hand-made ports go away, and with them most of what is
    not made by a tool. **This is the largest open risk of the plan:** no flip has been made since prep 21, so nobody
    knows yet how many of the later patches apply to the new text. `reflip/REFLIP8.md` says how the last one was made.
 3. The full benchmark (44,983 files), last run with the eighth flip (0.76x, another machine), before all of this.

## 1. Target

Wall time of the three stages, one compiler thread, output byte-identical, Java measured in the same
interleaved rounds. Goal: Java/Go >= 2.0 on 3,500 files, then on the full benchmark.
Java's time varies a lot between rounds in the 4-core container (79, 87 and 97 s on the same 3,500
files), so a milestone needs at least 5 interleaved rounds and the median of the per-round ratios;
the figures below are single rounds unless they say otherwise.

"Java" is the pre-flip tree. Report stock v20261104 beside it: a prep patch that speeds Java up
must not hide in the ratio.

## 2. Where we are, and what is possible on this machine

    1,800 files, one round (s)        CHECKS   OPT    FIN    total   CPU     Java/Go
    pre-flip Java                      21.5    22.3    6.5    50.4   122.6
    this tree (6492a6bbd)              22.3    18.5    4.1    44.8    52.9    1.13
    hand port, 1 thread, caches off     9.4     7.8    1.2    18.4    19.3    2.74

    3,500 files, one round (s)
    pre-flip Java                      43.3    42.3   11.0    96.6   195.6
    this tree                          45.5    37.5    8.5    91.4   108.0    1.06  (0.91 in another round)
    hand port, 1 thread, caches off    20.3    17.9    3.0    41.1    42.9    2.35

All outputs are identical. The hand port is origin/main f152f61a of jsgo, built with -pgo=off, run with
JSGO_PROPINDEX=0 JSGO_RUC_INCR=0 JSGO_INLINE_FN_CACHE=0 JSGO_AST_COMPACT=0; its code sets no GC knob.
So 2x needs neither parallel passes, nor PGO, nor a GC setting.

**Is it structure or skipped work? Mostly structure.** The hand port was rebuilt so that every visit its
traversal filters skip costs a call that returns at once, and without its early exit in type
equality (scratch build, output identical, 1,800 files, median of 2 rounds):

    hand port, 1 thread, caches off                       18.8 s
    + skipped visits paid for                             19.7 s
    + no early exit in type equality                      20.0 s     2.5x Java

Shortcuts inside single passes (inlining of object literals, defines, reuse of graphs, early exits in the
control-flow checks) are still in the 20.0 s; jsgo's own ladder puts its serial shortcuts at roughly 14 s of the
128.7 s of its structure-only build on the full benchmark (another machine).

**It is the main thread's own code, not the collector.** CPU seconds, 1,800 files:

                                CHECKS             OPTIMIZATIONS
                              this   hand          this   hand
    compiled code             18.1    8.1          13.8    6.9
    allocation                 3.0    0.3           2.5    0.3
    collector, other cores     5.2    0.6           1.9    0.2
    all                       27.5   10.4          19.9    8.4

Without any collection (diagnosis only, 800 files) CHECKS takes 11.7 s instead of 12.0. The excess in compiled code
is spread evenly: parsing, type checks, inference and saving are each about twice the hand port, and the
ten most expensive functions are only 3.4 of 19.4 s.

What differs, CHECKS on 1,800 files:

                              this tree     hand port
    objects allocated         99.9 M        5.2 M
    bytes allocated           6.9 GB        1.25 GB
    collections               31            16
    live heap at the last GC  662 MB        328 MB

What does not differ: the node store's accessors and the traversal loop compile from nearly the
same code in both. The AST is not where the time is.

## 3. The gap by pass (ms, 1,800 files, tracer, one run each)

    CHECKS                  this   hand   Java  |  OPTIMIZATIONS                 this   hand   Java
    inferTypes              9359   3656   7021  |  removeUnusedCode              2782   1170   2813
    parseInputs             3757   1538   4480  |  deserializeCompilerState      1791    640   1750
    checkControlFlow        1694    149    994  |  inlineAndCollapseProperties   2249   1144   2040
    checkTypes              2042   1075   1558  |  inlineVariables               1780    831   1357
    serializeTypedAst       1806   1061   1850  |  flowSensitiveInlineVariables   907     44    662
    processDefines           604    288    630  |  inlineFunctions               1424    683   1870
    all passes             22747   9793  21804  |  all passes                   19171   8029  20403

2x on this input is 25.2 s: 19.6 of the 26.4 s between this tree and the hand port. inferTypes,
parseInputs, checkControlFlow and checkTypes are 10.4 s of it, the six OPT passes above 6.4 s.

## 4. Steps

Each step is one commit: a tool run (or gated Java prep patch), its test, its line in steps.txt, and
its numbers against the previous binary. Budgets come from sections 2 and 3; they are not predictions.
The order is by time in compiled code first and allocation second, because that is where the time is.

**Phase S. Code structure, post-flip tools (no new flip).**

 S1  soleimpl: an interface with one implementing class becomes that class. First the graph nodes and
     edges: control-flow graphs, worklists and joins are about 2.0 s of type inference against 0.3.
 S2  Sets and maps whose key class has no equals: compared by address, no hash code call.
 S3  Class tests and casts on types (self(), is_X, to_X, isUnionType() through toMaybeUnionType()): a
     class number in the base object, tested directly. About 1.5 s in both stages.
 S4  Strings: a name goes from node to id to string to hash to comparison at each lookup. Keep the hash
     beside the id. Map lookups by string are about 0.8 s a stage, hashing 0.2 and 0.6 s.
 S5  Lookup in sorted maps (TreeMap): 0.3 s in CHECKS is comparison in UTF-16 order.
 S6  Scope creation and type inference proper (2.65 and 1.97 s against 1.30 and 0.96), after S1-S5.

**Phase A. Allocation, post-flip tools (no new flip).** 100 M + 92 M objects in the two large
stages; 99 and 86 functions make 80% of them, so tools by pattern rather than by site:

 A1  Throwaway views and boxes: tlistView_.boxed, splitPieces_, toSlice_, strobj_, mapAs_, entryOut_,
     getDirectedSuccNodes building a list to loop over it once. A result that only feeds a loop
     becomes the loop.
 A2  Iterators and their closures: Iterables_*.func1, iterator_t, AncestorIterable, cursor.
 A3  Functions passed down and called at once (LinkedFlowScope_join, HamtPMap reconcile: about 6.5 M
     closures and results a stage): the callee specialised by the literal, as iife does in place.
 A4  Collections that stay empty or hold 1-2 elements: the header by value (inlinefld), storage on
     first add (newTSet_, newTMapN_, initTListN_, ImmutableList_Builder).
 A5  Objects that never leave a method (NodeTraversal_Builder, FunctionType_Builder, SimpleSetMultimap,
     verifiers without state): on the stack, once A3 no longer makes them escape.
 A6  iife for conditions (37 left) and for captured variables; self().(X) assertions (157).
 Budget: under 60 M objects in total.

**Phase B. Translator and runtime.**
 B1  Strings: strBuilderCap_/getQualifiedName (6.4 M objects): build in one buffer, intern once.
 B2  Protobuf messages (6.3 M objects in OPT): messages of one parent in one block, since they die
     together. deserialize is 1.8 s against 0.64.
 B3  JSDocInfo's TreeMap (3.2 M): a small sorted slice behind the same interface, as a gated Java
     prep patch.
 B4  Maps of identity keys: an interface key whose classes all lack equals is hashed by address.

**Phase C. Flip again** with the prep patches B3 and D that passed, replaying steps.txt.

**Phase D. Less work, only as gated Java prep patches.** checkControlFlow (149 ms against 1694) and
flowSensitiveInlineVariables (44 against 907) are faster in the hand port because it does less: it
leaves functions with nothing to find early, and reuses one graph between passes. This cannot be
translated from today's Java. Each such patch changes an algorithm, so each needs the owner's
agreement; none is written in Go.

## 4a. Progress (2026-12-22)

Each line: against the binary before it, 1,800 files, interleaved, median; output identical; all gates of
section 5 passed; replay identical.

    steps     what                                                        wall     CPU     rounds
    572-573   S1 soleimpl; typed priority queue and work lists            -4.9%    -5.1%   3
    574-575   typed views declared as what they hold (concret); string    -2.8%    -2.0%   3
              hash by address (part of S4); first edges in the node
    576-577   S3 constbits: constant answers from a bit mask; empty       -1.5%    -2.2%   8, CHECKS only
              map without the lock

    578       fewer objects: JSDoc builder map, AST message blocks,       -4.5%    -5.0%   5 (faster in every round)
              function instead of reconciler object, string keys
    579-580   PMap is its class (soleimpl); small collections are one     -5.0%    -4.9%   4 (faster in every round)
              object with their storage; scope stacks, references,
              flow states and name priorities in place or in arrays
    581       qualified names and decompressed input at their exact        -4.4%    -5.6%   6 (median of per-round ratios; wall
              size; property lookup without a pair object; interned                         faster in 4 of 6, CPU in 5 of 6,
              strings unboxed                                                               on a noisy host)
    582-586   fewer objects: maps, sets, lattices and flow graphs in      none      about    8 (586 against 581; per-round wall
              one object or with their first room; records in blocks;     (ratio    -1%      ratios 0.79 to 1.12, a noisy host)
              repeated strings, scratch sets and analyses kept             1.00)

Objects allocated, all three stages, 1,800 files (exact counts, from the Go runtime):

                          CHECKS    OPTIMIZATIONS   FINALIZATIONS   total      bytes
    after step 577        92.7 M    90.0 M          28.5 M          211.2 M    14.5 GB
    after step 580        63.9 M    53.6 M          17.6 M          135.2 M    13.2 GB
    after step 581        60.5 M    48.8 M          16.2 M          125.5 M    12.5 GB
    after step 582        54.4 M    43.6 M          14.9 M          112.9 M    12.2 GB
    after step 584        47.3 M    34.6 M          13.9 M          95.8 M     11.9 GB
    after step 585        39.9 M    30.8 M          13.5 M          84.2 M     11.7 GB
    after step 586        35.9 M    29.8 M          12.8 M          78.5 M     11.4 GB
    change since 577      -61%      -67%            -55%            -63%       -21%

The objects removed were small ones, so bytes fell much less than the count, and so did the number of
collections (72 to 59). Steps 582-586 took away 37% of the objects left after 581 and no measurable time:
small objects that die at once are cheap to make. (This text went on to say that counts are "not a way to
2x". The later steps say otherwise: from step 586 to 630, 78.5 to 7.3 M objects, 1.27x to 1.81x pre-flip Java, though
these steps also skip work and pack objects, and nobody measured the parts on their own.)

What is left after step 586 is the compiler's own data (scopes, variables, persistent maps, flow scopes) and
a long tail: the largest single place has 5% of CHECKS and 12% of OPTIMIZATIONS (making a child scope), and
all but a few of the others have under 2%. Going on means not creating the objects, which changes
algorithms: phase D. The owner agreed to that on 2026-12-22, one gated Java prep patch at a time, each
measured before the next.

Milestone after step 586, 3 rounds with Java: 98.93 against 74.93 s wall (medians), CPU 243.2 against
82.1 s. Java/Go per round 1.11, 1.27, 1.32: **median 1.27** (after step 581: 1.26).

Milestone after step 581, 3 rounds with Java: 71.93 against 56.18 s wall (medians), CPU 177.8 against
62.8 s. Java/Go per round 1.20, 1.35, 1.26: **median 1.26** (after step 578: 1.16).

Milestone after step 578, 4 rounds with Java: 60.90 against 52.09 s wall (medians), CPU 152.5 against
59.4 s. Java/Go per round 1.20, 1.05, 1.29, 1.13: **median 1.16**. The spread is that of a noisy host.

Milestone, 3 rounds with Java, the binary before step 572 and the one after step 577 in each (median of
the per-round ratios):

    Java/Go before step 572: 0.96      after step 577: 1.02      (after against before: 1.06)

This was measured after the container moved to a slower host (Xeon 2.1 GHz; the same binary went from 40 to
54 s). On the first host the tree after step 573 measured 1.09. Ratios from the two hosts must not be mixed.

**What this says about the plan.** The gain per step is falling (5, 3, 2%). 2x needs the Go time halved;
at 2% a step that is about 35 more steps, at 3% about 23. The time in translated code is spread over 591
functions; the top 100 have 10.8 of 17.4 s in both large stages. No single remaining item in section 4
is budgeted above about 5%. So Phases S and A alone are not shown to reach 2x, and the claim that
they can rests on the hand port, whose code was written, not produced by steps like these.

**The limit of allocation work.** CPU time by kind after step 577 (CHECKS + OPTIMIZATIONS; FINALIZATIONS from
the profile after step 573, on the faster host): compiled code 24.2 + 17.1 + 2.8 = 44 s; malloc 7.7 s;
background collection 9.0 s, which mostly runs beside the main thread. If every allocation and collection
were free, the compiled code alone would still take 44 s, against 61 s for Java: at most about 1.4x. 2x is
30 s. So at least 14 s of compiled code has to go as well, and steps 572-578 took it down by a few percent.

**No large pattern is left** (self time by line, profile after step 577, CHECKS + OPTIMIZATIONS, 59.5 s of CPU):

    reading a node from its store (Node.ns_)            3.2 s   mostly memory access; the hand port reads
                                                                its nodes through a chunk table too
    reading a string by its id (idTable_.at)            0.9 s   the same
    JSType.toObjectType, the largest class test         0.4 s   CHECKS; a class bit can answer it (S3)
    everything else                                     at most 0.3 s a line

The largest pattern a tool could still remove is worth under 1%. The stop condition of section 6 therefore
applies: more steps of this kind are worth taking for their own sake, but they do not lead to 2x. That
needs a change to what a step may do (phase D, or passes restructured by hand), which is the owner's decision.

Still open in Phase S: S2, S4 (the rest), S5, S6. The stop condition of section 6 (compiled code in CHECKS
under 13 s) is not reached; it has to be measured again on one host, both trees in the same rounds.

## 4b. Progress, steps 587 to 612: not creating the objects (2026-12-22)

Phase D as agreed: a Java prep patch that passes gate 0 (all JUnit suites, four byte comparisons), then its
port to Go, method for method, as a recorded step; the next flip translates the patch itself.

    preps     what the compiler no longer does
    21, 22    create a scope that declares nothing; compute a join of two types twice in one scope
    23, 24    build control-flow graphs for functions without branches, or without a candidate to inline
    25, 26    look up names that hold no object literal; traverse with scopes to find misplaced defines
    27        compare the structure of a type with itself
    28 - 33   repeated lookups in the J2CL checks and in edge creation; statements without candidates;
              scopes for searches that need none; strings of JSDoc tokens nobody reads; two passes per name
    34, 35    make an AstNode message for each node of a saved AST, to load it and to save it
    36        copy a flow scope or a map in a join whose result is one of the inputs

    steps     post-flip, beside the ports
    589       a token holds its file once
    590, 592, a name stays the id its node has: scopes, types' properties, flow scopes, references,
    593-598   functions to inline and qualified names are tables by id, not by string
    598       one word in a scope says that it does not declare a name; one JSDoc parser per file
    599       a source range is 16 bytes (was 32): lines are looked up by offset; a graph node is 88 bytes
              (was 152): two edges in place
    600       a source position is a file and an offset, 16 bytes (was 24)
    601       scopes and their variables come from blocks that their root scope owns; a node of a
              persistent map is 32 bytes (was 48); the edges of a graph are read without a list
    602       a scope chains its variables and has no table up to 8 of them; a scope and a variable are
              64 bytes; what InlineVariables remembers as Boolean is a bool
    603       not made: pairs of types, lists of comment zones, sets of names (to list, hash or check
              them), a list per call and per summary, items to set a node's property, the set of a
              work queue, a feature set equal to the old one, names of references not replaced
    604       smaller: parser trees and tokens without the pointer to themselves. Not made: tokens
              that are only checked (one is reused), a traversal per walk, traversal contexts,
              lists of type nodes, sets of few names, template maps that change nothing;
              lattices and union-find nodes in blocks; property maps inside their type
    605       more of the same kinds in CHECKS and OPTIMIZATIONS
    606       measuring only: the allocation profile had missed all that followed the last GC cycle
    607       fieldorder: the fields of 54 structs stand in the order that wastes no room
    608       slabs run again: 40 more constructors take their objects from blocks
    609       small lists, sets and maps come from blocks, for the element types listed below
    610       inlinefld -slices: 105 lists of 72 classes are kept in the object, not behind a pointer
    611       a control flow graph is built in the memory of one that is done; open blocks are dropped
              after each parsed file
    612       not made per function: the inference object, its lists, its work queue and comparator, a
              module resolver equal to the scope creator's

**What a block may hold.** A block lives as long as any object in it, and a dead neighbour keeps all that it
points to. The first version of 609 gave every collection a block: a third fewer objects, but 45 to 80% more
peak memory and about 10% more CPU. It was not committed. Rules since then:

- a shared block holds only what refers to nothing (strings, numbers, node handles), or objects that live
  equally long (types, colors, the parse trees of one file);
- a block that is still open is dropped at the end of each pass and of each parsed file. Without the second,
  files kept each other's parse trees: 902 MB alive in CHECKS where step 606 had 551;
- peak memory is compared beside the object count for each step that adds blocks.

Allocated in all three stages, 1,800 files:

    after step 586        78.5 M objects    11.4 GB
    after step 597        69.3 M             9.86 GB
    after step 598        68.4 M             9.13 GB
    after step 599        68.8 M             8.93 GB
    after step 600        66.1 M             8.40 GB
    after step 601        54.1 M             8.08 GB
    after step 602        53.6 M             7.65 GB
    after step 603        49.4 M             7.35 GB
    after step 604        44.6 M             6.83 GB
    after step 606        37.5 M             6.70 GB
    after step 610        27.0 M             6.67 GB
    after step 611        26.5 M             6.36 GB
    after step 612        25.7 M             6.31 GB

Time against the binary before it, 1,800 files, interleaved, median of the per-round ratios:

    step 594 against 592     wall 0.97   CPU 0.97    4 rounds (ratio of medians)
    step 597 against 594     wall 0.96   CPU 0.96    4 rounds (ratio of medians)
    step 598 against 597     wall 0.92   CPU 0.92    5 rounds; slower in one of them, a noisy host
    step 599 against 598     wall 0.99   CPU 0.99    5 rounds: no measurable change; kept for its memory
                                                     (timed before the spilled edge list became one object)
    step 600 against 599     wall 0.93   CPU 0.92    3 rounds, faster in each (2 more overlapped a test run)
    step 601 against 600     wall 1.00   CPU 0.99    5 rounds, 0.94 to 1.05: 18% fewer objects, no measured gain
    step 602 against 601     wall 0.94   CPU 0.93    5 rounds: 0.90 to 0.96 in four, 1.17 in the last one, for
                                                     which there is no explanation; OPTIMIZATIONS 0.87
    step 603 against 602     wall 0.95   CPU 0.95    5 rounds, 0.92 to 1.11 (slower in two)
    step 604 against 603     wall 0.94   CPU 0.95    5 rounds, 0.92 to 1.05 (slower in one)
    step 605 against 604     wall 1.00   CPU 1.00    5 rounds, 0.94 to 1.03: 16% fewer objects, no measured gain
    step 611 against 606     wall 0.95   CPU 0.94    5 rounds, 0.91 to 1.05 (slower in two): a noisy host;
                                                     peak memory, medians: CHECKS 1290 MB (was 1289),
                                                     OPTIMIZATIONS 1061 (1112), FINALIZATIONS 344 (328)
    step 612 against 611     wall 1.00   CPU 1.00    5 rounds, 0.92 to 1.04: no measured gain; memory the same

Milestone after step 599, 5 rounds with Java on a quiet host, wall s (medians):

                                    CHECKS   OPT     FIN    total   CPU
    Java with preps 1 to 20 only    26.8     24.3    8.4    59.3    146.4
    pre-flip Java, preps 1 to 34    25.1     23.0    7.8    55.8    140.2
    this tree                       19.8     14.1    3.3    36.8     40.8
    pre-flip Java / this tree       1.26     1.63    2.38

Per round, pre-flip Java / this tree: 1.45, 1.61, 1.52, 1.55, 1.51: **median 1.52** (after step 586: 1.27).
Java with preps 1 to 20 only / this tree: 1.61, 1.52, 1.56, 1.71, 1.60: median 1.60.

Stock release v20261104, 3 more rounds: 60.8 against 36.8 s (medians). Stock / this tree: 1.58, 1.65, 1.54:
**median 1.58**; pre-flip Java / this tree in the same rounds 1.55, 1.57, 1.48.

2x is **not reached**: it needs 27.9 s here, 24% less than now. FINALIZATIONS is past 2x, OPTIMIZATIONS needs
19% less, CHECKS 37% less: CHECKS decides.

Milestone after step 611, 5 rounds, wall s (medians): stock release 74.6, pre-flip Java with preps 1 to 36 69.8,
this tree 40.4. Per round, stock / this tree: 1.98, 2.12, 1.76, 1.72, 1.91: **median 1.91**; pre-flip Java /
this tree: 1.85, 1.57, 1.64, 1.71, 1.67: **median 1.67**, as after step 604. By stage, medians of the per-round
ratios, stock then pre-flip Java: CHECKS 1.67 and 1.43, OPTIMIZATIONS 1.98 and 1.84, FINALIZATIONS 3.15 and 2.66.
Peak memory, medians, MB (stock, pre-flip Java, this tree): CHECKS 2900, 2300, 1262; OPTIMIZATIONS 3847, 3611,
1071; FINALIZATIONS 839, 973, 359. The host drifted (this tree 37.7 to 47.4 s), so only ratios within a round
compare. 2x is not reached; CHECKS is the stage furthest from it.

Milestone after step 604, 5 rounds, wall s (medians): stock release 69.7, pre-flip Java with preps 1 to 36 64.6,
this tree 39.9. Per round, stock / this tree: 2.03, 1.71, 1.75, 1.81, 1.80: **median 1.80**; pre-flip Java /
this tree: 1.55, 1.55, 1.79, 1.67, 1.67: **median 1.67** (CHECKS 1.49, OPTIMIZATIONS 1.65, FINALIZATIONS 2.53,
from the medians; stock / this tree 1.65, 1.78, 2.54). A type check of this package overlapped this tree's
part of round 1 (the second round). From step 600 to 604 a third of the objects went (66.1 to 44.6 M): removing them pays more than
the time of the allocations themselves. 2x is not reached.

Milestone after step 600, 5 rounds, a slower hour of the same host, wall s (medians): stock release 65.5,
pre-flip Java with preps 1 to 35 59.6, this tree 40.8. Per round, stock / this tree: 1.47, 1.55, 1.58, 1.63, 1.61:
**median 1.58**; pre-flip Java / this tree: 1.47, 1.48, 1.39, 1.48, 1.45: **median 1.47** (CHECKS 1.28,
OPTIMIZATIONS 1.49, FINALIZATIONS 2.26). The ratios did not rise with step 600, though it was 7% faster than
step 599 in direct rounds: prep 35 may speed up Java too (not measured on its own), and the same
binary (step 599) gave 1.52 and 1.55 in two runs. 2x against pre-flip Java needs 27% less wall time than this.

**Where the time still is.** CPU ms of a run, this tree after step 597 against the hand port:

    kind of work            CHECKS             OPTIMIZATIONS
                          this    hand          this    hand
    collector             2373     430           783     250
    allocation            1653     333          1043     256
    strings               1573     736          1466     550
    reading nodes         3213    2380          4433    2640
    types                 2850    2016
    the passes            5323    3826          3710    2660
    all                  25723   14453         17776   10870

    pass                          this    hand
    inferTypes                    8298    5939
    parseInputs                   6111    3066
    checkTypes                    2296    1762
    removeUnusedCode              2613    1159
    inlineAndCollapseProperties   2457    1532
    inlineVariables               2040    1443
    inlineFunctions               2009     967
    deserializeCompilerState      1636    1046   before prep 34
    optimizeCalls                  815     253
    deadAssignmentsElimination     585     219
    markPureFunctions              561     211

**Next, by size.** Each is a prep patch or a typed post-flip step, measured on its own:

 1. removeUnusedCode, inlineFunctions, optimizeCalls, markPureFunctions: narrower walks (a pass that
    looks for names only need not have a scope for each node). About 3 s of the gap in OPT.
 2. parseInputs: tokens as values in the scanner's buffer instead of objects. About 3 s.
 3. inferTypes: flow scopes and their persistent maps (3.4 M objects), one table for a scope's slots.
 4. A scope with one variable without a table: a scope and its first variable are 256 bytes.

## 4c. Progress, steps 613 to 630: the long tail, and blocks that kept too much (2026-12-23)

Objects of a run (1,800 files), CHECKS / OPTIMIZATIONS / FINALIZATIONS:

    after step                 objects, M              bytes, GB
    625                     4.6 / 5.5 / 4.1         2.05 / 2.61 / 0.77
    627                     3.2 / 3.6 / 3.3         2.01 / 2.50 / 0.73
    628                     3.1 / 3.5 / 1.8         2.00 / 2.50 / 0.66
    629                     2.7 / 3.0 / 1.8         1.99 / 2.50 / 0.66
    630                     2.5 / 2.9 / 1.8         1.92 / 2.28 / 0.64

**Milestone after step 630**, 5 rounds with an idle host, one compiler thread, the same output from all three,
medians:

                                    CHECKS   OPT     FIN    total   CPU
    stock release v20261104, s      23.5     22.9    7.4    55.3    135.9
    pre-flip Java, preps 1 to 42    20.6     22.0    6.4    50.1    125.9
    this tree                       13.3     11.7    2.4    27.0     28.4
    stock / this tree               1.76     2.03    3.13   2.05    4.80     (medians of the ratios per round)
    pre-flip Java / this tree       1.54     1.89    2.64   1.81    4.30
    peak MB, stock                  2984     4084    834
    peak MB, pre-flip Java          2296     3299    803
    peak MB, this tree              1026      882    290

Per round, stock / this tree: 2.05, 2.07, 1.90, 1.85, 2.13; pre-flip Java / this tree: 1.98, 1.79, 1.81, 1.67,
1.92. After step 611 they were 1.91 and 1.67. So **2x is reached against the stock release in total, in
OPTIMIZATIONS and in FINALIZATIONS, and not in CHECKS; against pre-flip Java, only in FINALIZATIONS.** For 2x in
CHECKS this tree needs 11.8 s there against stock, 10.3 s against pre-flip Java, from 13.3.

Preps 37 to 42 did not slow Java down: stock / pre-flip Java is 1.11 here (1.03 to 1.16), and was 1.07 (from the
medians) with preps 1 to 36. The two were not timed against each other.

What the steps are: `steps.txt` has one line each. In kind:

 * packing (613, 614, 617, 619, 621, 624): a class is a byte instead of a pointer to itself; fields that few objects
   set are in a record of their own. Scope 40 bytes, Var 48, JSType 40;
 * preps 37 to 42 and their ports (616, 621, 622, 624 to 628): questions answered without making a list, a set, a
   map or a string for them, and nothing printed for a log that nobody reads;
 * blocks (620, 623, 625 to 627): records of a pass, small collections, persistent maps and messages come from
   shared blocks (`tools/postflip/slabs`, `rt_slab.go`, `rt_pools.go`), dropped after each pass and parsed file.

**A block keeps all its objects while one of them lives.** Steps 622 to 627 raised the live memory of
OPTIMIZATIONS from 550 to 750 MB, and the peak from 1040 to 1300, and no test or object count showed it. The
causes, found in a heap dump, all have one form: *something that lives as long as the program was made in, or
pointed into, a block of a pass*:

 * the shared empty set and map of an element type, the default message of a protobuf type, and the empty
   persistent map were elements of blocks. Everything their neighbours reached stayed: the scopes of every pass;
 * blocks kept by converters of strings and nodes, the array block of messages, and the idle control flow
   analysis were not dropped after a pass;
 * 8 byte ids of kept types were views into the unpacked save file (57 MB). Java copies them, and so does step 628.

Rules for whoever adds blocks:

 1. what a package variable keeps (a constant, a cache, a shared empty object) is allocated on its own;
 2. every variable that holds an open block is let go in `dropSlabs_`;
 3. after such a step compare the live heap, not only the allocations: `GODEBUG=gctrace=1` shows it per
    collection, `tools/heapdump` says which root holds what. `rt_keep_test.go` tests the shared empty sets.

**A bug that the smoke run did not find.** Step 622 kept one expression decomposer for a pass, made before the
constant functions were known; the `advanced` project failed (`Call site missed`). Step 626 makes it again. The
smoke run has run `advanced`, `checks` and `bundle` since.

**Does better locality pay by itself?** One neutral test: steps 613 and 614 changed no object count, only bytes.
Time did not change measurably, peak memory in CHECKS fell by 5%. That is one test, not an answer for the
other steps, which change both.

**Bytes fall more slowly than objects.** From step 627 to 629 a quarter of the objects went, and 2% of the bytes:
what is left is small objects in many places, and large tables. By bytes, after step 629 (MB of a run):

    CHECKS                                    OPTIMIZATIONS
    the nodes of the syntax tree        211   the nodes of the syntax tree        315
    tokens and parse trees              200   references of variables             273
    references of variables              83   Var                                 113
    control flow graphs                  74   table of RemoveUnusedCode           108
    scopes                               49   scopes                               97
    the source text                      48   experts of InlineVariables           66

Nearly all nodes are of the program itself (60 bytes each, never traversed by the collector). Step 630 is for three
lines of the right column: a reference has 16 bytes instead of 32 and one pointer instead of three, the largest
tables of passes that run again start at their last size, and experts are used again from scope to scope.

**Next, by bytes:**

 1. a source range without a pointer to its file (tokens 20 bytes instead of 24, and a block of tokens the collector
    need not read). It needs a table of the open files, and a rule for when a file leaves it;
 2. the control flow graph of the whole program in CHECKS, whose tables still grow by doubling;
 3. the references of GlobalNamespace names and of OptimizeCalls, one small map or list for each name.

**Step 631** (after the milestone): nearly every visit asks a node for its JSDoc, and went to the node's second record to
find none; a byte beside the token, unused until now, answers that. A map that is emptied starts again at the front of
its arrays, and the two tables of the whole program's flow graph start at their last size. 7.2 M objects, 4.84 GB.
**No measured gain in time**: 0.99 of step 630's speed, 8 rounds, 0.89 to 1.08. The profile promised 1.5% of CHECKS, and
this host cannot show that (rounds differ by 10%, and it has no hardware counters). The first version stopped the
`advanced` project: an iterator foresees when a removal moves the entries, and did not know the new case. The smoke run
found it.

**Steps 632 and 633: a node has 48 bytes instead of 60.** The 16 bytes for a node's properties became a 4-byte number:
the 5 million nodes of a run have some 25,000 different combinations, kept once each (`rt_node_props.go`). Bytes
4.84 -> 4.73 GB; peak memory, medians against step 630: CHECKS 1016 -> 964 MB, OPTIMIZATIONS 901 -> 810.

The two steps have the same size and differ only in layout, and that decided the time (each against step 630):

    632   second record of 32 bytes, name included: never across two cache lines    0.98   OPT 0.96   9 rounds
    633   name in its own column; properties and type 8 bytes; the rest 16           1.02   OPT 1.03   12 rounds, 0.91 to 1.06

632 and 633 were not timed against each other. The profile of 632 shows the cause: reading names cost 0.96 s more CPU per run
in OPTIMIZATIONS, because a cache line had 2 names instead of 16. **The rule: put together what one loop reads of many
objects, and keep it dense; "all of one object on one line" is worth less.** It is the first direct evidence here that
locality alone moves the time. Next by this rule: `parent`, which a walk rarely reads, beside `next` and `first`.

**What is left in CHECKS.** 2x needs 11% less time there against stock, 23% against pre-flip Java. The CPU profile names
no single function or call site that large: type inference is 18% of it, parsing 15%, scopes and their types 9%,
checkTypes 9%, saving 8%, each spread over many functions. Two ways are open, and neither has a measured limit:
removing more of the 1.9 GB that CHECKS allocates (the list "Next, by bytes" above), whose effect on cache misses a CPU
profile does not show by cause; and prep patches for work that need not be done. To judge small steps, use a machine with
hardware counters.

**Two lessons for the gates.** A test run killed at its time limit printed nothing, and looked like one that had
passed: the scripts now say `UNIT TESTS PASS` or that there is no result. Two builds at the same time do not fit
in 16 GB: run one after the other.

**Step 634, the layout of the nodes.** One node has 46 bytes in columns. Two layouts were tried against the binary before it, ten
rounds each. In the one that was kept, wall time is 0.99 and CPU time 2% less, faster in 7 of 10 rounds. The other
one took 1.01 and was dropped. The gate was not run (section 0).

## 5. Gates

The scripts are in `tools/perf` (README.md there); `tools/perf/replay-all.sh` replays the whole list from the flip.

 - every step: type check, the tool's golden test (reviewed output, compiles, second run changes
   nothing), output hash of the 800-file run
 - every batch: go test ./closure, the four byte comparisons against the stock release, and a
   replay of the new steps that gives the committed go/ exactly
 - every prep patch: Java's own tests, the byte comparisons, and no slower than before in Java
 - a step that does not lower allocation or time is taken back and listed in LEAN.md

## 6. Milestones and stop conditions

Phase S comes first; M1 and M2 below count it in.

    M1  A1-A3    <= 120 M objects             expected to beat Java on 3,500 files in every round
    M2  A4-B2    <= 60 M objects              Java/Go >= 1.4
    M3  C        after the flip               Java/Go >= 1.6
    M4  D        if agreed                    Java/Go >= 2.0, then the full benchmark

Where they stand after step 630 (1,800 files; 3,500 were not timed again): the objects of M1 and M2 are
reached (7.3 M), and so are the ratios of M2 and M3 (1.81), without the flip of phase C. Phase D was agreed and gave preps
21 to 42. M4 is not reached against pre-flip Java; against the stock release it is in total, not in CHECKS.

The first version of this plan put allocation first and made phase D a likely need. The profiles above
contradict both: allocation and collection together are under 4 s of the 22 s of CHECKS on the main
thread, and the hand port without its two broadest shortcuts still reaches 2.5x.

If Phase S does not bring compiled code in CHECKS under 13 s, stop and measure again before Phase A.

## 7. Ruled out by measurement

 - Upstream's changes since the pin: 11 of the 14 performance changes tried stack cleanly on stock
   (union types without reallocation, interned types, compact scopes, ...). Java, 1,800 files, 2 rounds: 50.40 s
   with them, 50.53 without; same output. Not worth a flip for speed.
 - Slabs for all bulk classes: a third more memory, no faster (LEAN.md).
 - Collecting a quarter as often (diagnosis only): 7% of CHECKS. The collector alone is not the gap.
