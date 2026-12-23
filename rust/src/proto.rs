//! Reads the wire format of protocol buffers in place.
#[derive(Clone, Copy)]
pub enum Field<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}
impl<'a> Field<'a> {
    pub fn number(self) -> u64 {
        match self {
            Field::Number(n) => n,
            Field::Bytes(_) => panic!("a number"),
        }
    }
    pub fn bytes(self) -> &'a [u8] {
        match self {
            Field::Bytes(b) => b,
            Field::Number(_) => panic!("bytes"),
        }
    }
    /// The numbers of a repeated field, packed or not.
    pub fn numbers(self) -> impl Iterator<Item = u64> + 'a {
        let (mut one, mut rest) = match self {
            Field::Number(n) => (Some(n), &[][..]),
            Field::Bytes(b) => (None, b),
        };
        std::iter::from_fn(move || one.take().or_else(|| (!rest.is_empty()).then(|| varint(&mut rest))))
    }
}

pub fn varint(b: &mut &[u8]) -> u64 {
    let (mut n, mut shift) = (0, 0);
    loop {
        let x = b[0];
        *b = &b[1..];
        n |= ((x & 127) as u64) << shift;
        if x < 128 {
            return n;
        }
        shift += 7;
    }
}

/// The fields of a message with their numbers.
pub fn fields(mut b: &[u8]) -> impl Iterator<Item = (u64, Field<'_>)> {
    std::iter::from_fn(move || {
        if b.is_empty() {
            return None;
        }
        let tag = varint(&mut b);
        let value = match tag & 7 {
            0 => Field::Number(varint(&mut b)),
            1 => {
                let (n, rest) = b.split_at(8);
                b = rest;
                Field::Number(u64::from_le_bytes(n.try_into().expect("8 bytes")))
            }
            2 => {
                let n = varint(&mut b) as usize;
                let (s, rest) = b.split_at(n);
                b = rest;
                Field::Bytes(s)
            }
            t => panic!("wire type {t}"),
        };
        Some((tag >> 3, value))
    })
}
