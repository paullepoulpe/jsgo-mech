//! Every string of the program once. Two equal strings have the same `Str`, so a comparison of
//! names compares two numbers. The bytes are WTF-8: UTF-8 in which a lone surrogate, which Java
//! and JavaScript strings can hold, is three bytes.
use hashbrown::HashTable;
use rustc_hash::FxHasher;
use std::hash::Hasher;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Str(pub u32);

pub struct Names {
    table: HashTable<(u32, u32)>, // hash, index
    ends: Vec<u32>,               // string i is bytes[ends[i]..ends[i + 1]]
    bytes: Vec<u8>,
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
        let mut n = Names { table: HashTable::new(), ends: vec![0], bytes: Vec::new() };
        assert!(n.add(b"") == Str(0));
        n
    }
}

impl Names {
    pub const EMPTY: Str = Str(0);

    pub fn add(&mut self, s: &[u8]) -> Str {
        let Names { table, ends, bytes } = self;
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

    pub fn get(&self, s: Str) -> &[u8] {
        &self.bytes[self.ends[s.0 as usize] as usize..self.ends[s.0 as usize + 1] as usize]
    }

    pub fn len(&self) -> usize {
        self.ends.len() - 1
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn memory(&self) -> usize {
        self.table.allocation_size() + self.ends.capacity() * 4 + self.bytes.capacity()
    }
}
