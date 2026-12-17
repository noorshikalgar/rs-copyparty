//! A small streaming zip writer: stored entries with data descriptors (the CRC is known only after the data),
//! zip64 where sizes or offsets need it. Readers use the central directory at the end, so local headers carry zeros.

use std::io::{self, Read, Write};

const Z64: u64 = 0xFFFF_FFFF;
const BUF: usize = 256 * 1024;

struct Entry {
    name: String,
    /// MS-DOS (time, date).
    when: (u16, u16),
    crc: u32,
    size: u64,
    offset: u64,
    dir: bool,
    z64: bool,
}

pub struct ZipOut<W: Write> {
    w: W,
    pos: u64,
    entries: Vec<Entry>,
}

fn le16(h: &mut Vec<u8>, v: u16) {
    h.extend(v.to_le_bytes());
}
fn le32(h: &mut Vec<u8>, v: u32) {
    h.extend(v.to_le_bytes());
}
fn le64(h: &mut Vec<u8>, v: u64) {
    h.extend(v.to_le_bytes());
}

impl<W: Write> ZipOut<W> {
    pub fn new(w: W) -> Self {
        Self {
            w,
            pos: 0,
            entries: Vec::new(),
        }
    }

    fn put(&mut self, b: &[u8]) -> io::Result<()> {
        self.w.write_all(b)?;
        self.pos += b.len() as u64;
        Ok(())
    }

    fn local(&mut self, e: &Entry) -> io::Result<()> {
        let mut h = Vec::with_capacity(64 + e.name.len());
        le32(&mut h, 0x0403_4b50);
        le16(&mut h, if e.z64 { 45 } else { 20 });
        le16(&mut h, if e.dir { 0x0800 } else { 0x0808 }); // UTF-8 names; files: data descriptor follows
        le16(&mut h, 0); // stored
        le16(&mut h, e.when.0);
        le16(&mut h, e.when.1);
        le32(&mut h, 0); // crc: in the descriptor
        let sz = if e.z64 { u32::MAX } else { 0 };
        le32(&mut h, sz);
        le32(&mut h, sz);
        le16(&mut h, e.name.len() as u16);
        le16(&mut h, if e.z64 { 20 } else { 0 });
        h.extend(e.name.as_bytes());
        if e.z64 {
            le16(&mut h, 1);
            le16(&mut h, 16);
            le64(&mut h, 0);
            le64(&mut h, 0);
        }
        self.put(&h)
    }

    pub fn dir(&mut self, name: &str, when: (u16, u16)) -> io::Result<()> {
        let e = Entry {
            name: name.into(),
            when,
            crc: 0,
            size: 0,
            offset: self.pos,
            dir: true,
            z64: false,
        };
        self.local(&e)?;
        self.entries.push(e);
        Ok(())
    }

    /// `len` is the expected size (picks zip64); the real size is what `r` yields.
    pub fn file(
        &mut self,
        name: &str,
        when: (u16, u16),
        len: u64,
        mut r: impl Read,
    ) -> io::Result<()> {
        let mut e = Entry {
            name: name.into(),
            when,
            crc: 0,
            size: 0,
            offset: self.pos,
            dir: false,
            z64: len >= Z64,
        };
        self.local(&e)?;
        let mut crc = crc32fast::Hasher::new();
        let mut buf = vec![0u8; BUF];
        loop {
            let n = r.read(&mut buf)?;
            if n == 0 {
                break;
            }
            crc.update(&buf[..n]);
            self.put(&buf[..n])?;
            e.size += n as u64;
        }
        if !e.z64 && e.size >= Z64 {
            return Err(io::Error::other("file grew past 4 GiB while being zipped"));
        }
        e.crc = crc.finalize();
        let mut d = Vec::with_capacity(24);
        le32(&mut d, 0x0807_4b50);
        le32(&mut d, e.crc);
        if e.z64 {
            le64(&mut d, e.size);
            le64(&mut d, e.size);
        } else {
            le32(&mut d, e.size as u32);
            le32(&mut d, e.size as u32);
        }
        self.put(&d)?;
        self.entries.push(e);
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<W> {
        let start = self.pos;
        let entries = std::mem::take(&mut self.entries);
        for e in &entries {
            let big = e.z64 || e.offset >= Z64;
            let mut h = Vec::with_capacity(80 + e.name.len());
            le32(&mut h, 0x0201_4b50);
            le16(&mut h, 45); // made by 4.5, MS-DOS attributes
            le16(&mut h, if big { 45 } else { 20 });
            le16(&mut h, if e.dir { 0x0800 } else { 0x0808 });
            le16(&mut h, 0);
            le16(&mut h, e.when.0);
            le16(&mut h, e.when.1);
            le32(&mut h, e.crc);
            let (sz, off) = if big {
                (u32::MAX, u32::MAX)
            } else {
                (e.size as u32, e.offset as u32)
            };
            le32(&mut h, sz);
            le32(&mut h, sz);
            le16(&mut h, e.name.len() as u16);
            le16(&mut h, if big { 28 } else { 0 });
            le16(&mut h, 0); // comment
            le16(&mut h, 0); // disk
            le16(&mut h, 0); // internal attributes
            le32(&mut h, if e.dir { 0x10 } else { 0 });
            le32(&mut h, off);
            h.extend(e.name.as_bytes());
            if big {
                le16(&mut h, 1);
                le16(&mut h, 24);
                le64(&mut h, e.size);
                le64(&mut h, e.size);
                le64(&mut h, e.offset);
            }
            self.put(&h)?;
        }
        let (n, size) = (entries.len() as u64, self.pos - start);
        if n >= 0xFFFF || start >= Z64 || size >= Z64 {
            let at = self.pos;
            let mut h = Vec::with_capacity(76);
            le32(&mut h, 0x0606_4b50);
            le64(&mut h, 44);
            le16(&mut h, 45);
            le16(&mut h, 45);
            le32(&mut h, 0);
            le32(&mut h, 0);
            le64(&mut h, n);
            le64(&mut h, n);
            le64(&mut h, size);
            le64(&mut h, start);
            le32(&mut h, 0x0706_4b50);
            le32(&mut h, 0);
            le64(&mut h, at);
            le32(&mut h, 1);
            self.put(&h)?;
        }
        let mut h = Vec::with_capacity(22);
        le32(&mut h, 0x0605_4b50);
        le32(&mut h, 0);
        le16(&mut h, n.min(0xFFFF) as u16);
        le16(&mut h, n.min(0xFFFF) as u16);
        le32(&mut h, size.min(Z64) as u32);
        le32(&mut h, start.min(Z64) as u32);
        le16(&mut h, 0);
        self.put(&h)?;
        Ok(self.w)
    }
}

/// MS-DOS (time, date) from a unix time, in UTC (no tz database in the binary).
pub fn dos_time(secs: i64) -> (u16, u16) {
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil from days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    if y < 1980 {
        return (0, (1 << 5) | 1); // 1980-01-01, the earliest a zip can say
    }
    let time = (((rem / 3600) << 11) | ((rem % 3600 / 60) << 5) | ((rem % 60) / 2)) as u16;
    let date = (((y.min(2107) - 1980) << 9) | (m << 5) | d) as u16;
    (time, date)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dos_dates() {
        // 2026-12-17 19:42:10 UTC
        let (t, d) = dos_time(1_797_536_530);
        assert_eq!((d >> 9) + 1980, 2026);
        assert_eq!((d >> 5) & 15, 12);
        assert_eq!(d & 31, 17);
        assert_eq!(t >> 11, 19);
        assert_eq!((t >> 5) & 63, 42);
        assert_eq!(dos_time(0), (0, 33));
    }
}
