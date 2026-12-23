//! farmhashna::Hash64, Guava's farmHashFingerprint64. The ids of colors are such hashes, also in
//! the file with the runtime libraries.
const K0: u64 = 0xc3a5_c85c_97cb_3127;
const K1: u64 = 0xb492_b66f_be98_f273;
const K2: u64 = 0x9ae1_6a3b_2f90_404f;

fn at(s: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(s[i..i + 8].try_into().expect("8 bytes"))
}
fn at32(s: &[u8], i: usize) -> u64 {
    u32::from_le_bytes(s[i..i + 4].try_into().expect("4 bytes")) as u64
}
fn shift_mix(v: u64) -> u64 {
    v ^ v >> 47
}
fn hash16(u: u64, v: u64, mul: u64) -> u64 {
    let a = shift_mix((u ^ v).wrapping_mul(mul));
    shift_mix((v ^ a).wrapping_mul(mul)).wrapping_mul(mul)
}
fn weak32(s: &[u8], i: usize, a: u64, b: u64) -> [u64; 2] {
    let last = at(s, i + 24);
    let a = a.wrapping_add(at(s, i));
    let b = b.wrapping_add(a).wrapping_add(last).rotate_right(21);
    let c = a;
    let a = a.wrapping_add(at(s, i + 8)).wrapping_add(at(s, i + 16));
    [a.wrapping_add(last), b.wrapping_add(a.rotate_right(44)).wrapping_add(c)]
}

pub fn hash(s: &[u8]) -> u64 {
    let n = s.len();
    let mul = K2.wrapping_add(n as u64 * 2);
    match n {
        0 => K2,
        1..=3 => {
            let y = s[0] as u64 + ((s[n >> 1] as u64) << 8);
            let z = n as u64 + ((s[n - 1] as u64) << 2);
            shift_mix(y.wrapping_mul(K2) ^ z.wrapping_mul(K0)).wrapping_mul(K2)
        }
        4..=7 => hash16(n as u64 + (at32(s, 0) << 3), at32(s, n - 4), mul),
        8..=16 => {
            let a = at(s, 0).wrapping_add(K2);
            let b = at(s, n - 8);
            let c = b.rotate_right(37).wrapping_mul(mul).wrapping_add(a);
            let d = a.rotate_right(25).wrapping_add(b).wrapping_mul(mul);
            hash16(c, d, mul)
        }
        17..=32 => {
            let a = at(s, 0).wrapping_mul(K1);
            let b = at(s, 8);
            let c = at(s, n - 8).wrapping_mul(mul);
            let d = at(s, n - 16).wrapping_mul(K2);
            hash16(
                a.wrapping_add(b).rotate_right(43).wrapping_add(c.rotate_right(30)).wrapping_add(d),
                a.wrapping_add(b.wrapping_add(K2).rotate_right(18)).wrapping_add(c),
                mul,
            )
        }
        33..=64 => {
            let a = at(s, 0).wrapping_mul(K2);
            let b = at(s, 8);
            let c = at(s, n - 8).wrapping_mul(mul);
            let d = at(s, n - 16).wrapping_mul(K2);
            let y = a.wrapping_add(b).rotate_right(43).wrapping_add(c.rotate_right(30)).wrapping_add(d);
            let z = hash16(y, a.wrapping_add(b.wrapping_add(K2).rotate_right(18)).wrapping_add(c), mul);
            let e = at(s, 16).wrapping_mul(mul);
            let f = at(s, 24);
            let g = y.wrapping_add(at(s, n - 32)).wrapping_mul(mul);
            let h = z.wrapping_add(at(s, n - 24)).wrapping_mul(mul);
            hash16(
                e.wrapping_add(f).rotate_right(43).wrapping_add(g.rotate_right(30)).wrapping_add(h),
                e.wrapping_add(f.wrapping_add(a).rotate_right(18)).wrapping_add(g),
                mul,
            )
        }
        _ => long(s),
    }
}

fn long(s: &[u8]) -> u64 {
    const SEED: u64 = 81;
    let mut y = SEED.wrapping_mul(K1).wrapping_add(113);
    let mut z = shift_mix(y.wrapping_mul(K2).wrapping_add(113)).wrapping_mul(K2);
    let (mut v, mut w) = ([0u64; 2], [0u64; 2]);
    let mut x = SEED.wrapping_mul(K2).wrapping_add(at(s, 0));
    let rest = (s.len() - 1) & 63;
    let end = s.len() - 1 - rest;
    let mut i = 0;
    let mut round = |i: usize, mul: u64, [k0, k1]: [u64; 2], v: &mut [u64; 2], w: &mut [u64; 2]| {
        x = x.wrapping_add(y).wrapping_add(v[0]).wrapping_add(at(s, i + 8)).rotate_right(37).wrapping_mul(mul);
        y = y.wrapping_add(v[1]).wrapping_add(at(s, i + 48)).rotate_right(42).wrapping_mul(mul);
        x ^= w[1].wrapping_mul(k0);
        y = y.wrapping_add(v[0].wrapping_mul(k1)).wrapping_add(at(s, i + 40));
        z = z.wrapping_add(w[0]).rotate_right(33).wrapping_mul(mul);
        *v = weak32(s, i, v[1].wrapping_mul(mul), x.wrapping_add(w[0]));
        *w = weak32(s, i + 32, z.wrapping_add(w[1]), y.wrapping_add(at(s, i + 16)));
        std::mem::swap(&mut z, &mut x);
        [x, y, z]
    };
    let mut last = [0; 3];
    while i != end {
        last = round(i, K1, [1, 1], &mut v, &mut w);
        i += 64;
    }
    let mul = K1.wrapping_add((last[2] & 0xff) << 1);
    w[0] = w[0].wrapping_add(rest as u64);
    v[0] = v[0].wrapping_add(w[0]);
    w[0] = w[0].wrapping_add(v[0]);
    let [x, y, z] = round(end + rest - 63, mul, [9, 9], &mut v, &mut w);
    hash16(
        hash16(v[0], w[0], mul).wrapping_add(shift_mix(y).wrapping_mul(K0)).wrapping_add(z),
        hash16(v[1], w[1], mul).wrapping_add(x),
        mul,
    )
}
