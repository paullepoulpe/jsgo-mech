//! JSChunkGraph: what chunk a file is in, and which chunks come before another.
//! Not in it: weak files, so the chunk for them is always empty and is left out.
use hashbrown::HashMap;
use rustc_hash::FxBuildHasher;

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct Chunk(pub u32);

pub struct Chunks {
    pub names: Vec<String>,
    /// By file; of the externs the last number there is.
    of: Vec<Chunk>,
    depths: Vec<u32>,
    /// For each chunk a row of bits: itself and all it depends on.
    before: Vec<u64>,
    words: usize,
    /// How many chunks depend on it, with itself.
    sizes: Vec<u32>,
}

impl Chunks {
    pub const NONE: Chunk = Chunk(u32::MAX);

    /// From the values of --chunk, `name:count:dependency,dependency`; the files are in their order.
    pub fn new(flags: &[&str], externs: usize, files: usize) -> Chunks {
        let one = [&*format!("$strong$:{files}")];
        let flags = if flags.is_empty() { &one[..] } else { flags };
        let words = flags.len().div_ceil(64);
        let mut c = Chunks {
            names: vec![],
            of: vec![Self::NONE; externs],
            depths: vec![0; flags.len()],
            before: vec![0; words * flags.len()],
            words,
            sizes: vec![0; flags.len()],
        };
        let mut by_name: HashMap<&str, usize, FxBuildHasher> = HashMap::default();
        for (i, f) in flags.iter().enumerate() {
            let mut parts = f.split(':');
            let name = parts.next().expect("a name");
            let count: usize = parts.next().and_then(|n| n.parse().ok()).expect("the number of files of a chunk");
            for d in parts.next().unwrap_or("").split(',').filter(|d| !d.is_empty()) {
                let d = *by_name.get(d).unwrap_or_else(|| panic!("no chunk {d} before {name}"));
                for w in 0..words {
                    c.before[i * words + w] |= c.before[d * words + w];
                }
                c.depths[i] = c.depths[i].max(c.depths[d] + 1);
            }
            c.before[i * words + i / 64] |= 1 << (i % 64);
            for d in 0..=i {
                c.sizes[d] += c.has(Chunk(i as u32), Chunk(d as u32)) as u32;
            }
            c.of.extend(std::iter::repeat_n(Chunk(i as u32), count));
            c.names.push(name.into());
            by_name.insert(name, i);
        }
        assert_eq!(c.of.len(), externs + files, "the files of the chunks");
        c
    }
    /// Other files, in the order of the chunks, after the first `externs` ones.
    pub fn set_files(&mut self, externs: usize, of: &[Chunk]) {
        self.of.truncate(externs);
        self.of.extend(of);
    }
    pub fn len(&self) -> usize {
        self.names.len()
    }
    pub fn is_empty(&self) -> bool {
        false
    }
    pub fn of_file(&self, file: usize) -> Chunk {
        self.of.get(file).copied().unwrap_or(Self::NONE)
    }
    fn has(&self, c: Chunk, x: Chunk) -> bool {
        self.before[c.0 as usize * self.words + x.0 as usize / 64] >> (x.0 % 64) & 1 != 0
    }
    pub fn depends_on(&self, c: Chunk, x: Chunk) -> bool {
        c != x && self.has(c, x)
    }
    /// getSmallestCoveringSubtree: the chunk that all in the set `of` depend on and that itself
    /// depends on `root`, with the fewest that depend on it.
    pub fn smallest_tree(&self, root: Chunk, of: &[u64]) -> Chunk {
        let row = |c: usize| &self.before[c * self.words..][..self.words];
        let mut all = vec![u64::MAX; self.words];
        let mut first = usize::MAX;
        for (w, &bits) in of.iter().enumerate() {
            let mut bits = bits;
            while bits != 0 {
                let i = w * 64 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                first = first.min(i);
                all.iter_mut().zip(row(i)).for_each(|(x, y)| *x &= y);
            }
        }
        let mut best = root.0 as usize;
        for i in (0..=first).rev() {
            if all[i / 64] >> (i % 64) & 1 != 0 && self.has(Chunk(i as u32), root) {
                all.iter_mut().zip(row(i)).for_each(|(x, y)| *x &= !y);
                if self.sizes[i] < self.sizes[best] {
                    best = i;
                }
            }
        }
        Chunk(best as u32)
    }
    /// getDeepestCommonDependencyInclusive.
    pub fn common(&self, c: Chunk, x: Chunk) -> Chunk {
        if self.has(x, c) {
            return c;
        }
        if self.has(c, x) {
            return x;
        }
        let row = |c: Chunk| &self.before[c.0 as usize * self.words..][..self.words];
        let mut best = Self::NONE;
        for (w, (a, b)) in row(c).iter().zip(row(x)).enumerate() {
            let mut both = a & b;
            while both != 0 {
                let i = w as u32 * 64 + both.trailing_zeros();
                both &= both - 1;
                if best == Self::NONE || self.depths[i as usize] >= self.depths[best.0 as usize] {
                    best = Chunk(i);
                }
            }
        }
        best
    }
}
