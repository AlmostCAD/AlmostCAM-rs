//! The QR symbol a label carries (model 2): one segment in the tightest
//! mode the text allows, the smallest version at error level M, the level raised while
//! the version holds, the mask with the lowest penalty. The same modules the Python
//! engine's labels draw.
//!
//! Not built: the Micro QR symbol (a text short enough for one is refused by name - every
//! label's QR record is far longer), the kanji mode and text outside Latin-1 (the
//! label's QR record is JSON with every other character escaped).

use crate::qr_tables::{ALIGNMENT, BLOCKS, CAPACITY, FORMAT_INFO, VERSION_INFO};

/// Error levels in table order.
const L: usize = 0;
const M: usize = 1;
const Q: usize = 2;
const H: usize = 3;

const ALNUM: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Numeric,
    Alnum,
    Byte,
}

impl Mode {
    fn indicator(self) -> u32 {
        match self {
            Mode::Numeric => 1,
            Mode::Alnum => 2,
            Mode::Byte => 4,
        }
    }
    /// Character-count bits for a version.
    fn count_bits(self, version: usize) -> usize {
        let r = if version < 10 { 0 } else if version < 27 { 1 } else { 2 };
        match self {
            Mode::Numeric => [10, 12, 14][r],
            Mode::Alnum => [9, 11, 13][r],
            Mode::Byte => [8, 16, 16][r],
        }
    }
}

struct Bits(Vec<u8>);

impl Bits {
    fn push(&mut self, val: u32, len: usize) {
        for i in (0..len).rev() {
            self.0.push(((val >> i) & 1) as u8);
        }
    }
}

/// The text as the symbol's bytes (Latin-1); `None` for a text outside it.
fn text_bytes(text: &str) -> Option<Vec<u8>> {
    text.chars().all(|c| (c as u32) < 0x100).then(|| text.chars().map(|c| c as u8).collect())
}

fn is_kanji(data: &[u8]) -> bool {
    !data.is_empty()
        && data.len().is_multiple_of(2)
        && data.chunks(2).all(|p| {
            let code = (p[0] as u32) << 8 | p[1] as u32;
            (0x8140..=0x9ffc).contains(&code) || (0xe040..=0xebbf).contains(&code)
        })
}

/// The micro symbols' data bits at level M (M2, M3, M4) with their mode / count widths.
fn fits_micro(mode: Mode, chars: usize, bits: usize) -> bool {
    // (capacity bits, mode bits, count bits numeric / alnum / byte)
    let micro = [(32, 1, [4, 3, 0]), (68, 2, [5, 4, 4]), (112, 3, [6, 5, 5])];
    let _ = chars;
    micro.iter().any(|&(cap, mb, cc)| {
        let c = match mode {
            Mode::Numeric => cc[0],
            Mode::Alnum => cc[1],
            Mode::Byte => cc[2],
        };
        c > 0 && cap >= mb + c + bits
    })
}

/// The symbol's dark modules, row by row (`true` = dark), with no quiet zone.
pub fn matrix(text: &str) -> Result<Vec<Vec<bool>>, String> {
    let data = text_bytes(text).ok_or_else(|| format!("QR: the text '{text}' holds a character outside Latin-1, which this build does not encode"))?;
    let mode = if !data.is_empty() && data.iter().all(u8::is_ascii_digit) {
        Mode::Numeric
    } else if !data.is_empty() && data.iter().all(|b| ALNUM.contains(b)) {
        Mode::Alnum
    } else if is_kanji(&data) {
        return Err(format!("QR: the text '{text}' would take the kanji mode, which this build does not write"));
    } else {
        Mode::Byte
    };
    let mut seg = Bits(Vec::new());
    match mode {
        Mode::Numeric => {
            for c in data.chunks(3) {
                let v: u32 = std::str::from_utf8(c).unwrap().parse().unwrap();
                seg.push(v, c.len() * 3 + 1);
            }
        }
        Mode::Alnum => {
            let at = |b: u8| ALNUM.iter().position(|x| *x == b).unwrap() as u32;
            for c in data.chunks(2) {
                if c.len() > 1 { seg.push(at(c[0]) * 45 + at(c[1]), 11) } else { seg.push(at(c[0]), 6) }
            }
        }
        Mode::Byte => {
            for b in &data {
                seg.push(*b as u32, 8);
            }
        }
    }
    if fits_micro(mode, data.len(), seg.0.len()) {
        return Err(format!("QR: the text '{text}' is short enough for a Micro QR symbol, which this build does not draw"));
    }
    let need = |v: usize| (4 + mode.count_bits(v) + seg.0.len()) as u32;
    let version = (1..=40).find(|&v| CAPACITY[v - 1][M] >= need(v)).ok_or_else(|| "QR: the text is too long for any QR symbol".to_string())?;
    let mut level = M;
    for lv in [Q, H] {
        if CAPACITY[version - 1][lv] >= need(version) {
            level = lv;
        } else {
            break;
        }
    }
    let cap = CAPACITY[version - 1][level] as usize;
    let mut buf = Bits(Vec::new());
    buf.push(mode.indicator(), 4);
    buf.push(data.len() as u32, mode.count_bits(version));
    buf.0.extend(&seg.0);
    let term = cap.saturating_sub(buf.0.len()).min(4);
    buf.0.extend(std::iter::repeat_n(0, term));
    let pad = 8 - buf.0.len() % 8;
    buf.0.extend(std::iter::repeat_n(0, pad));
    let n_pad = (cap / 8) as i64 - (buf.0.len() / 8) as i64;
    for i in 0..n_pad.max(0) {
        buf.push(if i % 2 == 0 { 0xec } else { 0x11 }, 8);
    }
    let words: Vec<u8> = buf.0.chunks(8).filter(|c| c.len() == 8).map(|c| c.iter().fold(0u8, |a, b| a << 1 | b)).collect();
    let final_bits = final_message(version, level, &words);
    let size = version * 4 + 17;
    let mut m = base_matrix(size, true);
    add_finders(&mut m);
    add_alignment(&mut m, version);
    add_codewords(&mut m, &final_bits);
    let mut func = base_matrix(size, true);
    add_finders(&mut func);
    add_alignment(&mut func, version);
    func[size - 8][8] = 1;
    let mut best: Option<(u32, usize, Vec<Vec<u8>>)> = None;
    for mask in 0..8 {
        let mut t = m.clone();
        for i in 0..size {
            for j in 0..size {
                if func[i][j] > 1 && mask_bit(mask, i, j) {
                    t[i][j] ^= 1;
                }
            }
        }
        let score = penalty(&t);
        if best.as_ref().is_none_or(|b| score < b.0) {
            best = Some((score, mask, t));
        }
    }
    let (_, mask, mut m) = best.unwrap();
    add_format(&mut m, level, mask);
    add_version(&mut m, version);
    Ok(m.into_iter().map(|r| r.into_iter().map(|v| v == 1).collect()).collect())
}

fn mask_bit(mask: usize, i: usize, j: usize) -> bool {
    match mask {
        0 => (i + j) & 1 == 0,
        1 => i & 1 == 0,
        2 => j.is_multiple_of(3),
        3 => (i + j).is_multiple_of(3),
        4 => (i / 2 + j / 3) & 1 == 0,
        5 => (i * j) & 1 == 0 && (i * j).is_multiple_of(3),
        6 => (((i * j) & 1) + (i * j) % 3) & 1 == 0,
        _ => ((((i + j) & 1) + (i * j) % 3) & 1) == 0,
    }
}

/// GF(256) exp / log tables (x^8 + x^4 + x^3 + x^2 + 1), exp doubled for sums of logs.
fn galois() -> ([u8; 512], [u8; 256]) {
    let (mut exp, mut log) = ([0u8; 512], [0u8; 256]);
    let mut x: u32 = 1;
    for (i, e) in exp.iter_mut().enumerate().take(255) {
        *e = x as u8;
        log[x as usize] = i as u8;
        x <<= 1;
        if x & 0x100 != 0 {
            x ^= 0x11d;
        }
    }
    for i in 255..512 {
        exp[i] = exp[i - 255];
    }
    (exp, log)
}

/// The generator polynomial of `n` error words, as logs, leading term left out.
fn generator(n: usize, exp: &[u8; 512], log: &[u8; 256]) -> Vec<usize> {
    let mut g: Vec<u8> = vec![1];
    for i in 0..n {
        let mut next = vec![0u8; g.len() + 1];
        for (k, c) in g.iter().enumerate() {
            next[k] ^= c;
            if *c != 0 {
                next[k + 1] ^= exp[(log[*c as usize] as usize + i) % 255];
            }
        }
        g = next;
    }
    g[1..].iter().map(|c| log[*c as usize] as usize).collect()
}

/// The data and error words interleaved block by block, as bits, plus the remainder.
fn final_message(version: usize, level: usize, words: &[u8]) -> Vec<u8> {
    let (exp, log) = galois();
    let mut data_blocks: Vec<Vec<u8>> = Vec::new();
    let mut ec_blocks: Vec<Vec<u8>> = Vec::new();
    let mut at = 0;
    for &(n, total, nd) in BLOCKS[version - 1][level] {
        let ne = (total - nd) as usize;
        let gen_ = generator(ne, &exp, &log);
        for _ in 0..n {
            let end = (at + nd as usize).min(words.len());
            let block = words[at..end].to_vec();
            at = end;
            let mut eb = block.clone();
            eb.extend(std::iter::repeat_n(0, ne));
            for k in 0..block.len() {
                let coef = eb[k];
                if coef != 0 {
                    let lc = log[coef as usize] as usize;
                    for (nn, g) in gen_.iter().enumerate() {
                        eb[k + nn + 1] ^= exp[lc + g];
                    }
                }
            }
            ec_blocks.push(eb[block.len()..].to_vec());
            data_blocks.push(block);
        }
    }
    let mut bits = Bits(Vec::new());
    for blocks in [&data_blocks, &ec_blocks] {
        let longest = blocks.iter().map(Vec::len).max().unwrap_or(0);
        for i in 0..longest {
            for b in blocks.iter() {
                if let Some(w) = b.get(i) {
                    bits.push(*w as u32, 8);
                }
            }
        }
    }
    let rem = match version {
        2..=6 => 7,
        14..=20 | 28..=34 => 3,
        21..=27 => 4,
        _ => 0,
    };
    bits.0.extend(std::iter::repeat_n(0, rem));
    bits.0
}

/// A size x size matrix of 2 (unset), version and format areas reserved (0), timing.
fn base_matrix(size: usize, reserve: bool) -> Vec<Vec<u8>> {
    let mut m = vec![vec![2u8; size]; size];
    if reserve {
        if size > 41 {
            for (i, k) in (0..6).flat_map(|i| [(i, 11), (i, 10), (i, 9)]) {
                m[i][size - k] = 0;
                m[size - k][i] = 0;
            }
        }
        for i in 0..9 {
            m[i][8] = 0;
            m[8][i] = 0;
            m[(size - i) % size][8] = 0;
            m[8][(size - i) % size] = 0;
        }
    }
    for (n, i) in (8..size - 8).enumerate() {
        let bit = (n % 2 == 0) as u8;
        m[i][6] = bit;
        m[6][i] = bit;
    }
    m
}

const FINDER: [[u8; 9]; 9] = [
    [0, 0, 0, 0, 0, 0, 0, 0, 0],
    [0, 1, 1, 1, 1, 1, 1, 1, 0],
    [0, 1, 0, 0, 0, 0, 0, 1, 0],
    [0, 1, 0, 1, 1, 1, 0, 1, 0],
    [0, 1, 0, 1, 1, 1, 0, 1, 0],
    [0, 1, 0, 1, 1, 1, 0, 1, 0],
    [0, 1, 0, 0, 0, 0, 0, 1, 0],
    [0, 1, 1, 1, 1, 1, 1, 1, 0],
    [0, 0, 0, 0, 0, 0, 0, 0, 0],
];

fn add_finders(m: &mut [Vec<u8>]) {
    let size = m.len();
    for (i, j, off, sep) in [(0, 0, 1, 1), (0, size - 8, 1, 0), (size - 8, 0, 0, 1)] {
        for r in 0..8 {
            m[i + r][j..j + 8].copy_from_slice(&FINDER[off + r][sep..sep + 8]);
        }
    }
}

fn add_alignment(m: &mut [Vec<u8>], version: usize) {
    if version < 2 {
        return;
    }
    let pos = ALIGNMENT[version - 2];
    let (lo, hi) = (pos[0], pos[pos.len() - 1]);
    for &x in pos {
        for &y in pos {
            if [(lo, lo), (lo, hi), (hi, lo)].contains(&(x, y)) {
                continue;
            }
            for r in 0..5 {
                for c in 0..5 {
                    let edge = r == 0 || r == 4 || c == 0 || c == 4;
                    m[x - 2 + r][y - 2 + c] = (edge || (r == 2 && c == 2)) as u8;
                }
            }
        }
    }
}

fn add_codewords(m: &mut [Vec<u8>], bits: &[u8]) {
    let size = m.len();
    let mut idx = 0;
    let mut right = size as i64 - 1;
    while right > 0 {
        let r = if right <= 6 { right - 1 } else { right };
        for vertical in 0..size {
            for z in 0..2 {
                let j = (r - z) as usize;
                let upwards = (r & 2 == 0) ^ (j < 6);
                let i = if upwards { size - 1 - vertical } else { vertical };
                if m[i][j] == 2 && idx < bits.len() {
                    m[i][j] = bits[idx];
                    idx += 1;
                }
            }
        }
        right -= 2;
    }
}

/// The 1:1:3:1:1 finder-like runs of a row or column, 40 points each.
fn n3(seq: &[u8]) -> u32 {
    let pat = [1u8, 0, 1, 1, 1, 0, 1];
    let size = seq.len();
    let find = |from: usize| (from..size.saturating_sub(6)).find(|&i| seq[i..i + 7] == pat);
    let mut count = 0;
    let mut idx = find(0);
    while let Some(i) = idx {
        let mut offset = i + 7;
        let before = &seq[i.saturating_sub(4)..i.min(size)];
        let after = &seq[offset.min(size)..(offset + 4).min(size)];
        if i == 0 || i == size - 7 || !before.iter().any(|v| *v != 0) || !after.iter().any(|v| *v != 0) {
            count += 40;
        } else {
            offset = i + 4;
        }
        idx = find(offset);
    }
    count
}

fn penalty(m: &[Vec<u8>]) -> u32 {
    let size = m.len();
    let (mut n1, mut n2, mut n3s) = (0u32, 0u32, 0u32);
    let mut dark: u64 = 0;
    let mut col = vec![0u8; size];
    for i in 0..size {
        let row = &m[i];
        let (mut rp, mut cp): (i32, i32) = (-1, -1);
        let (mut rc, mut cc) = (0u32, 0u32);
        for j in 0..size {
            let (r, c) = (row[j] as i32, m[j][i] as i32);
            col[j] = m[j][i];
            dark += row[j] as u64;
            if r == rp {
                rc += 1;
            } else {
                if rc >= 5 {
                    n1 += rc - 2;
                }
                rc = 1;
            }
            if c == cp {
                cc += 1;
            } else {
                if cc >= 5 {
                    n1 += cc - 2;
                }
                cc = 1;
            }
            if i > 0 && j > 0 && r == rp && rp == m[i - 1][j] as i32 && m[i - 1][j] == m[i - 1][j - 1] {
                n2 += 3;
            }
            rp = r;
            cp = c;
        }
        n3s += n3(row) + n3(&col);
        if rc >= 5 {
            n1 += rc - 2;
        }
        if cc >= 5 {
            n1 += cc - 2;
        }
    }
    let pct = dark as f64 / (size * size) as f64;
    let n4 = 10 * (((pct * 100.0 - 50.0).abs() / 5.0) as u32);
    n1 + n2 + n3s + n4
}

fn add_format(m: &mut [Vec<u8>], level: usize, mask: usize) {
    let size = m.len();
    let fmt = mask
        + match level {
            L => 0x08,
            H => 0x10,
            Q => 0x18,
            _ => 0,
        };
    let info = FORMAT_INFO[fmt];
    let (mut voff, mut hoff) = (0, 0);
    for i in 0..8 {
        let vbit = ((info >> i) & 1) as u8;
        let hbit = ((info >> (14 - i)) & 1) as u8;
        if i == 6 {
            voff += 1;
            hoff = 1;
        }
        m[i + voff][8] = vbit;
        m[8][i + hoff] = hbit;
        m[8][size - 1 - i] = vbit;
        m[size - 1 - i][8] = hbit;
    }
    m[size - 8][8] = 1;
}

fn add_version(m: &mut [Vec<u8>], version: usize) {
    if version < 7 {
        return;
    }
    let size = m.len();
    let info = VERSION_INFO[version - 7];
    for (i, k, off) in (0..6).flat_map(|i| [(i, 0, 11), (i, 1, 10), (i, 2, 9)]) {
        {
            let bit = ((info >> (i * 3 + k)) & 1) as u8;
            m[size - off][i] = bit;
            m[i][size - off] = bit;
        }
    }
}
