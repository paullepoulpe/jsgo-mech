# Steps 563-571: fewer allocations and better code after the eighth flip (2026-12-22)

Branch `lean`: the eighth flip's list with the corrected tool of step 555 (valplain: 44 value
classes instead of 20), steps 556-562 replayed, then steps 563-571 of steps.txt. No Go runtime
setting is changed, and step 426's `MemProfileRate = 0` is gone. No profile-guided build.

## Gate

    byte comparisons against the stock release: checks MATCH (952 inputs), bundle MATCH (3),
        downlevel MATCH (2094), advanced MATCH (848)
    go test ./closure: ok, with new tests rt_tmapfast_test.go (flat index against a Go map: random
        operations, iteration order, six key types; slabs; small lists)
    tests of the tools: iife, sink, htabbase, lastview, slabs, inlinefld (also -objs)
    steps 563-571 replayed from the end of step 562: go/ identical to the committed tree

The translator self-test does not apply to a post-flip tree (REFLIP8.md section 5); the translator
is unchanged. Steps 1-562 were not replayed again with the corrected 555 from the flip commit: the
branch starts from the eighth flip's own replay at step 554 and replays 555-562.

## Time

googleapis-bench, first 800 and 3500 files of the flag file, one compiler thread, three stages (CHECKS,
OPTIMIZATIONS, FINALIZATIONS), a 4-core container (Xeon 2.3 GHz, 16 GB), no swap, runs
interleaved, same output from all three.

    800 files, median of 3 rounds     wall     CPU
    this tree                         22.63    26.67
    eighth flip                       24.33    28.77
    pre-flip Java                     30.54    85.03

    3500 files, 1 round               wall     CPU      CHECKS   OPT     FIN
    this tree                         87.23   102.55     44.19  34.94    8.10
    eighth flip                       92.19   108.80     46.57  36.90    8.73
    pre-flip Java                     79.15   161.52     34.23  34.22   10.70

Java/Go (larger is better) is 1.35 on 800 files and 0.91 on 3500 (eighth flip: 1.26 and 0.86). The
3500-file line is one round, and Java varies from run to run there (86.85 s in an earlier
round). The full benchmark was not run: its last measurement is the eighth flip's 0.76, on another
machine.

## What the profile says now

CHECKS on 3500 files, before steps 570-571: translated code 22% of the samples, background garbage
collection 19%, typed containers 12%, node store 12%, allocation 8%, JSType predicates 7%. No function
holds more than 5% of the main thread. As a diagnosis only, collecting a quarter as often makes
CHECKS on 1800 files 7% faster (one run each): about what allocating less can still give there.

## Tried and taken back

Blocks (slabs) for all 36 classes made in bulk: OPTIMIZATIONS kept a third more memory (720 -> 960
MB), because a block lives as long as any of its objects, and was no faster.

## Upstream

The pin is v20261104; the latest release is v20261216. Changes after the pin that bear on the
hottest part of CHECKS (building and joining union types, at least 3.6-6.7 s of 52 s here):
3879a0125 (an unchanged UnionType is not allocated again), c921833fb (UnionType.Builder removes
duplicates), 4ce366282 (TemplatizedType and UnionType are interned), 17db1536d and 7cbb1ee7e
(compact storage of a scope's variables). They are Java changes: as gated prep patches, or by
moving the pin, they need a new flip.
