//! A template's logo: the PNG reader (8-bit grey / grey + alpha / RGB / RGBA / palette,
//! every row filter, alpha laid on white), the inflate it needs, the plain RGB writer and
//! the base64 the template stores the PNG in.

// --- inflate (RFC 1950 / 1951) -------------------------------------------------------

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    bit: u32,
    nbits: u32,
}

impl Bits<'_> {
    fn need(&mut self, n: u32) -> Result<(), ()> {
        while self.nbits < n {
            let b = *self.data.get(self.pos).ok_or(())?;
            self.pos += 1;
            self.bit |= (b as u32) << self.nbits;
            self.nbits += 8;
        }
        Ok(())
    }
    fn get(&mut self, n: u32) -> Result<u32, ()> {
        if n == 0 {
            return Ok(0);
        }
        self.need(n)?;
        let v = self.bit & ((1u32 << n) - 1);
        self.bit >>= n;
        self.nbits -= n;
        Ok(v)
    }
    fn align(&mut self) {
        self.bit = 0;
        self.nbits = 0;
    }
}

/// A canonical Huffman code: the count of codes of each length and the symbols in
/// code order.
struct Huff {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huff {
    fn new(lengths: &[u8]) -> Result<Self, ()> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        let mut left: i32 = 1;
        for &c in &counts[1..] {
            left = (left << 1) - c as i32;
            if left < 0 {
                return Err(());
            }
        }
        let mut offs = [0u16; 16];
        for l in 1..15 {
            offs[l + 1] = offs[l] + counts[l];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbols[offs[l as usize] as usize] = s as u16;
                offs[l as usize] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }
    fn decode(&self, b: &mut Bits) -> Result<u16, ()> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= b.get(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return self.symbols.get((index + (code - first)) as usize).copied().ok_or(());
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err(())
    }
}

const LEN_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DIST_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

fn codes(b: &mut Bits, out: &mut Vec<u8>, lit: &Huff, dist: &Huff) -> Result<(), ()> {
    loop {
        let s = lit.decode(b)? as usize;
        if s < 256 {
            out.push(s as u8);
        } else if s == 256 {
            return Ok(());
        } else {
            let i = s - 257;
            if i >= 29 {
                return Err(());
            }
            let len = LEN_BASE[i] as usize + b.get(LEN_EXTRA[i] as u32)? as usize;
            let d = dist.decode(b)? as usize;
            if d >= 30 {
                return Err(());
            }
            let back = DIST_BASE[d] as usize + b.get(DIST_EXTRA[d] as u32)? as usize;
            if back > out.len() {
                return Err(());
            }
            let start = out.len() - back;
            for k in 0..len {
                out.push(out[start + k]);
            }
        }
    }
}

/// A raw deflate stream, inflated; `None` when it is damaged or cut short. Also the
/// count of bytes it took.
pub fn inflate_raw(data: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut b = Bits { data, pos: 0, bit: 0, nbits: 0 };
    let mut out = Vec::new();
    loop {
        let last = b.get(1).ok()?;
        match b.get(2).ok()? {
            0 => {
                b.align();
                let h = data.get(b.pos..b.pos + 4)?;
                let len = u16::from_le_bytes([h[0], h[1]]);
                if len != !u16::from_le_bytes([h[2], h[3]]) {
                    return None;
                }
                b.pos += 4;
                out.extend_from_slice(data.get(b.pos..b.pos + len as usize)?);
                b.pos += len as usize;
            }
            1 => {
                let mut l = [8u8; 288];
                l[144..256].fill(9);
                l[256..280].fill(7);
                let lit = Huff::new(&l).ok()?;
                let dist = Huff::new(&[5u8; 30]).ok()?;
                codes(&mut b, &mut out, &lit, &dist).ok()?;
            }
            2 => {
                let nlen = b.get(5).ok()? as usize + 257;
                let ndist = b.get(5).ok()? as usize + 1;
                let ncode = b.get(4).ok()? as usize + 4;
                if nlen > 286 || ndist > 30 {
                    return None;
                }
                const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                let mut cl = [0u8; 19];
                for &o in &ORDER[..ncode] {
                    cl[o] = b.get(3).ok()? as u8;
                }
                let clh = Huff::new(&cl).ok()?;
                let mut lens = Vec::with_capacity(nlen + ndist);
                while lens.len() < nlen + ndist {
                    let s = clh.decode(&mut b).ok()?;
                    match s {
                        0..=15 => lens.push(s as u8),
                        16 => {
                            let prev = *lens.last()?;
                            let n = 3 + b.get(2).ok()? as usize;
                            lens.extend(std::iter::repeat_n(prev, n));
                        }
                        17 => {
                            let n = 3 + b.get(3).ok()? as usize;
                            lens.extend(std::iter::repeat_n(0, n));
                        }
                        _ => {
                            let n = 11 + b.get(7).ok()? as usize;
                            lens.extend(std::iter::repeat_n(0, n));
                        }
                    }
                }
                if lens.len() > nlen + ndist || lens[256] == 0 {
                    return None;
                }
                let lit = Huff::new(&lens[..nlen]).ok()?;
                let dist = Huff::new(&lens[nlen..]).ok()?;
                codes(&mut b, &mut out, &lit, &dist).ok()?;
            }
            _ => return None,
        }
        if last == 1 {
            return Some((out, b.pos));
        }
    }
}

/// Adler-32 of the bytes.
pub fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// A zlib stream (header, deflate data, Adler-32), inflated; `None` when it is damaged
/// or cut short.
pub fn zlib_decompress(data: &[u8]) -> Option<Vec<u8>> {
    let (cmf, flg) = (*data.first()?, *data.get(1)?);
    if cmf & 0x0f != 8 || cmf >> 4 > 7 || !(cmf as u32 * 256 + flg as u32).is_multiple_of(31) || flg & 0x20 != 0 {
        return None;
    }
    let (out, used) = inflate_raw(&data[2..])?;
    let sum = data.get(2 + used..2 + used + 4)?;
    (u32::from_be_bytes([sum[0], sum[1], sum[2], sum[3]]) == adler32(&out)).then_some(out)
}

// --- CRC-32 and base64 ----------------------------------------------------------------

/// CRC-32 (the PNG chunk check).
pub fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &x in data {
        c ^= x as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding.
pub fn b64encode(data: &[u8]) -> String {
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                s.push(B64[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// Base64 read the forgiving way Python reads it without `validate`: characters outside
/// the alphabet are skipped, enough padding ends the data; `None` on a text that is not
/// ASCII or whose data stops part way through a group.
pub fn b64decode(s: &str) -> Option<Vec<u8>> {
    if !s.is_ascii() {
        return None;
    }
    let mut out = Vec::new();
    let (mut quad, mut left, mut pads) = (0u8, 0u32, 0u8);
    for &ch in s.as_bytes() {
        if ch == b'=' {
            if quad >= 2 {
                pads += 1;
                if quad + pads >= 4 {
                    return Some(out);
                }
            }
            continue;
        }
        let Some(v) = B64.iter().position(|&c| c == ch) else { continue };
        let v = v as u32;
        pads = 0;
        match quad {
            0 => {
                quad = 1;
                left = v;
            }
            1 => {
                quad = 2;
                out.push(((left << 2) | (v >> 4)) as u8);
                left = v & 0x0f;
            }
            2 => {
                quad = 3;
                out.push(((left << 4) | (v >> 2)) as u8);
                left = v & 0x03;
            }
            _ => {
                quad = 0;
                out.push(((left << 6) | v) as u8);
                left = 0;
            }
        }
    }
    (quad == 0).then_some(out)
}

// --- PNG -------------------------------------------------------------------------------

/// A logo read: (width, height, RGB bytes) with any alpha laid on white; or the
/// sentence naming what is wrong with the file.
pub fn png_decode(data: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("not a PNG file".into());
    }
    let (mut pos, mut idat, mut plte, mut trns) = (8usize, Vec::new(), Vec::new(), Vec::new());
    let mut hdr: Option<(u32, u32, u8, u8, u8)> = None;
    while pos + 8 <= data.len() {
        let ln = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let typ = &data[pos + 4..pos + 8];
        let body = &data[(pos + 8).min(data.len())..(pos + 8).saturating_add(ln).min(data.len())];
        pos = pos.saturating_add(12).saturating_add(ln);
        match typ {
            b"IHDR" => {
                if body.len() != 13 {
                    return Err("the PNG has no header".into());
                }
                let be = |i: usize| u32::from_be_bytes([body[i], body[i + 1], body[i + 2], body[i + 3]]);
                hdr = Some((be(0), be(4), body[8], body[9], body[12]));
            }
            b"IDAT" => idat.extend_from_slice(body),
            b"PLTE" => plte = body.to_vec(),
            b"tRNS" => trns = body.to_vec(),
            b"IEND" => break,
            _ => {}
        }
    }
    let Some((w, h, depth, ctype, interlace)) = hdr.filter(|h| h.0 != 0 && h.1 != 0) else {
        return Err("the PNG has no header".into());
    };
    if depth != 8 || interlace != 0 {
        return Err("use an 8-bit, non-interlaced PNG".into());
    }
    let chans: usize = match ctype {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return Err("unknown PNG colour type".into()),
    };
    let (w, h) = (w as usize, h as usize);
    if (w as u64) * (h as u64) > 4_000_000 {
        return Err("the logo is too large (over 4 megapixels)".into());
    }
    let raw = zlib_decompress(&idat).ok_or("the PNG data is damaged")?;
    let stride = w * chans;
    if raw.len() < h * (stride + 1) {
        return Err("the PNG data is short".into());
    }
    let mut out = Vec::with_capacity(w * h * 3);
    let mut prev = vec![0u8; stride];
    let mut p = 0;
    for _ in 0..h {
        let ft = raw[p];
        let mut line = raw[p + 1..p + 1 + stride].to_vec();
        p += stride + 1;
        for i in 0..stride {
            let a = if i >= chans { line[i - chans] as i32 } else { 0 };
            let b = prev[i] as i32;
            let c = if i >= chans { prev[i - chans] as i32 } else { 0 };
            let add = match ft {
                1 => a,
                2 => b,
                3 => (a + b) >> 1,
                4 => {
                    let (pa, pb, pc) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
                    if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    }
                }
                _ => 0,
            };
            line[i] = (line[i] as i32 + add) as u8;
        }
        for x in 0..w {
            let px = &line[x * chans..(x + 1) * chans];
            let (r, g, bl, al): (u32, u32, u32, u32) = match ctype {
                0 => (px[0] as u32, px[0] as u32, px[0] as u32, 255),
                4 => (px[0] as u32, px[0] as u32, px[0] as u32, px[1] as u32),
                2 => (px[0] as u32, px[1] as u32, px[2] as u32, 255),
                6 => (px[0] as u32, px[1] as u32, px[2] as u32, px[3] as u32),
                _ => {
                    let k = px[0] as usize;
                    let (r, g, bl) = if 3 * k + 3 <= plte.len() { (plte[3 * k] as u32, plte[3 * k + 1] as u32, plte[3 * k + 2] as u32) } else { (0, 0, 0) };
                    (r, g, bl, trns.get(k).map_or(255, |&t| t as u32))
                }
            };
            let lay = |v: u32| if al < 255 { (v * al + 255 * (255 - al)) / 255 } else { v };
            out.extend([lay(r) as u8, lay(g) as u8, lay(bl) as u8]);
        }
        prev = line;
    }
    Ok((w, h, out))
}

fn chunk(t: &[u8], b: &[u8]) -> Vec<u8> {
    let mut c = (b.len() as u32).to_be_bytes().to_vec();
    c.extend_from_slice(t);
    c.extend_from_slice(b);
    let mut tb = t.to_vec();
    tb.extend_from_slice(b);
    c.extend(crc32(&tb).to_be_bytes());
    c
}

/// A plain RGB PNG (rows unfiltered, the data in stored deflate blocks).
pub fn png_encode_rgb(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
    let mut rows = Vec::with_capacity(h * (3 * w + 1));
    for y in 0..h {
        rows.push(0);
        rows.extend_from_slice(&rgb[y * w * 3..(y + 1) * w * 3]);
    }
    let mut ihdr = (w as u32).to_be_bytes().to_vec();
    ihdr.extend((h as u32).to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &ihdr));
    out.extend(chunk(b"IDAT", &crate::pdf::zlib_stored(&rows)));
    out.extend(chunk(b"IEND", b""));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let rgb: Vec<u8> = (0..5 * 3 * 3).map(|i| (i * 17 % 256) as u8).collect();
        let png = png_encode_rgb(5, 3, &rgb);
        assert_eq!(png_decode(&png).unwrap(), (5, 3, rgb));
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
        for s in [&b""[..], b"a", b"ab", b"abc", b"abcd\xff\x00"] {
            assert_eq!(b64decode(&b64encode(s)).unwrap(), s);
        }
        assert_eq!(b64encode(b"ab"), "YWI=");
        assert_eq!(b64decode("Y W\nI=zz").unwrap(), b"ab");
        assert_eq!(b64decode("YWJ"), None);
        assert_eq!(b64decode("Y"), None);
        assert_eq!(b64decode("\u{e9}"), None);
        // fixed-Huffman "hello hello hello" (a back reference)
        let z = [0x78, 0x9c, 0xcb, 0x48, 0xcd, 0xc9, 0xc9, 0x57, 0xc8, 0x40, 0x90, 0x00, 0x3a, 0x2e, 0x06, 0x7d];
        assert_eq!(zlib_decompress(&z).unwrap(), b"hello hello hello");
        assert_eq!(zlib_decompress(&z[..z.len() - 1]), None);
    }
}
