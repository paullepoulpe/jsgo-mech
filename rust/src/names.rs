//! Every string of the program once. Two equal strings have the same `Str`, so a comparison of
//! names compares two numbers. The bytes are WTF-8: UTF-8 in which a lone surrogate, which Java
//! and JavaScript strings can hold, is three bytes.
use hashbrown::HashTable;
use rustc_hash::FxHasher;
use std::hash::Hasher;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub struct Str(pub u32);

pub struct Names {
    table: HashTable<(u32, u32)>, // hash, index
    ends: Vec<u32>,               // string i is bytes[ends[i]..ends[i + 1]]
    bytes: Vec<u8>,
    /// Of a.b.c, by its number: 0 if it was not split yet, 1 if it has no dot, else 2 more than
    /// its place in `parts`.
    split: Vec<u32>,
    parts: Vec<Parts>,
    joined: rustc_hash::FxHashMap<(u32, u32), u32>,
}

/// a.b.c: a.b, c and a.
#[derive(Clone, Copy)]
pub struct Parts {
    pub owner: Str,
    pub last: Str,
    pub root: Str,
}

fn hash(s: &[u8]) -> u32 {
    let mut h = FxHasher::default();
    h.write(s);
    let x = h.finish();
    (x ^ (x >> 32)) as u32
}

/// The table uses the low bits for the place and the top 7 for a tag: spread 32 bits over 64.
fn spread(h: u32) -> u64 {
    (h as u64) << 32 | h as u64
}

impl Default for Names {
    fn default() -> Self {
        let mut n = Names { table: HashTable::new(), ends: vec![0], bytes: Vec::new(), ..Names::none() };
        for (i, s) in ["", "this", "super", "prototype"].into_iter().enumerate() {
            assert!(n.add(s.as_bytes()) == Str(i as u32));
        }
        n
    }
}

impl Names {
    pub const EMPTY: Str = Str(0);
    pub const THIS: Str = Str(1);
    pub const SUPER: Str = Str(2);
    pub const PROTOTYPE: Str = Str(3);

    fn none() -> Names {
        Names {
            table: HashTable::new(),
            ends: Vec::new(),
            bytes: Vec::new(),
            split: Vec::new(),
            parts: Vec::new(),
            joined: Default::default(),
        }
    }

    /// owner.last
    pub fn join(&mut self, owner: Str, last: Str) -> Str {
        if let Some(&s) = self.joined.get(&(owner.0, last.0)) {
            return Str(s);
        }
        let mut s = self.get(owner).to_vec();
        s.push(b'.');
        s.extend_from_slice(self.get(last));
        let r = self.add(&s);
        self.joined.insert((owner.0, last.0), r.0);
        r
    }
    /// The parts of a name with dots, split at the last one.
    pub fn parts(&mut self, s: Str) -> Option<Parts> {
        let i = s.0 as usize;
        if i >= self.split.len() {
            self.split.resize(self.len(), 0);
        }
        if self.split[i] == 0 {
            let t = self.get(s);
            self.split[i] = match t.iter().rposition(|&c| c == b'.') {
                None => 1,
                Some(dot) => {
                    let first = t.iter().position(|&c| c == b'.').unwrap_or(dot);
                    let (owner, last, root) = (t[..dot].to_vec(), t[dot + 1..].to_vec(), t[..first].to_vec());
                    let p = Parts { owner: self.add(&owner), last: self.add(&last), root: self.add(&root) };
                    self.joined.insert((p.owner.0, p.last.0), s.0);
                    self.parts.push(p);
                    self.parts.len() as u32 + 1
                }
            };
        }
        self.split[i].checked_sub(2).map(|p| self.parts[p as usize])
    }

    pub fn add(&mut self, s: &[u8]) -> Str {
        let Names { table, ends, bytes, .. } = self;
        let h = hash(s);
        let eq = |&(g, i): &(u32, u32)| {
            g == h && bytes[ends[i as usize] as usize..ends[i as usize + 1] as usize] == *s
        };
        if let Some(&(_, i)) = table.find(spread(h), eq) {
            return Str(i);
        }
        let i = (ends.len() - 1) as u32;
        bytes.extend_from_slice(s);
        ends.push(u32::try_from(bytes.len()).expect("4 GB of names"));
        table.insert_unique(spread(h), (h, i), |&(g, _)| spread(g));
        Str(i)
    }

    /// The name, if something has it.
    pub fn find(&self, s: &[u8]) -> Option<Str> {
        let h = hash(s);
        let eq = |&(g, i): &(u32, u32)| g == h && self.get(Str(i)) == s;
        self.table.find(spread(h), eq).map(|&(_, i)| Str(i))
    }

    /// How many bytes it has in a file.
    pub fn utf8_len(&self, s: Str) -> u32 {
        self.get(s).len() as u32
    }
    pub fn get(&self, s: Str) -> &[u8] {
        &self.bytes[self.ends[s.0 as usize] as usize..self.ends[s.0 as usize + 1] as usize]
    }

    /// For messages.
    pub fn text(&self, s: Str) -> String {
        String::from_utf8_lossy(self.get(s)).into_owned()
    }

    pub fn len(&self) -> usize {
        self.ends.len() - 1
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn memory(&self) -> usize {
        self.table.allocation_size()
            + (self.ends.capacity() + self.split.capacity()) * 4
            + self.bytes.capacity()
            + self.parts.capacity() * size_of::<Parts>()
            + self.joined.capacity() * 13
    }
}
