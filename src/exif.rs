//! What a photo says about itself, for a smaller copy of it: a fresh, small EXIF block with the date, the camera and
//! its settings. The place it was taken is left out unless asked for. Nothing else is carried over (previews, maker
//! notes, serial numbers), and no orientation: the copy's pixels are already upright.

const ROOT: &[u16] = &[0x010f, 0x0110, 0x0132, 0x013b, 0x8298];
const PHOTO: &[u16] = &[
    0x829a, 0x829d, 0x8827, 0x9003, 0x9004, 0x9010, 0x9011, 0x9012, 0x9204, 0x9209, 0x920a, 0x9290,
    0x9291, 0x9292, 0xa405, 0xa433, 0xa434,
];
const PHOTO_IFD: u16 = 0x8769;
const PLACE_IFD: u16 = 0x8825;
const LONG: u16 = 4;

struct Entry {
    tag: u16,
    kind: u16,
    count: u32,
    data: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Order(bool);

impl Order {
    fn r16(self, b: &[u8], at: usize) -> Option<u16> {
        let x: [u8; 2] = b.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.0 {
            u16::from_le_bytes(x)
        } else {
            u16::from_be_bytes(x)
        })
    }
    fn r32(self, b: &[u8], at: usize) -> Option<u32> {
        let x: [u8; 4] = b.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.0 {
            u32::from_le_bytes(x)
        } else {
            u32::from_be_bytes(x)
        })
    }
    fn w16(self, v: u16) -> [u8; 2] {
        if self.0 {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        }
    }
    fn w32(self, v: u32) -> [u8; 4] {
        if self.0 {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        }
    }
}

fn entries(o: Order, b: &[u8], at: usize, want: impl Fn(u16) -> bool) -> Option<Vec<Entry>> {
    let mut out = Vec::new();
    for i in 0..usize::from(o.r16(b, at)?).min(200) {
        let e = at + 2 + i * 12;
        let (Some(tag), Some(kind), Some(count)) = (o.r16(b, e), o.r16(b, e + 2), o.r32(b, e + 4))
        else {
            break;
        };
        if !want(tag) {
            continue;
        }
        let unit = match kind {
            1 | 2 | 6 | 7 => 1,
            3 | 8 => 2,
            4 | 9 | 11 => 4,
            5 | 10 | 12 => 8,
            _ => continue,
        };
        let len = (count as usize).saturating_mul(unit);
        if len == 0 || len > 1024 {
            continue;
        }
        let from = if len <= 4 {
            e + 8
        } else {
            o.r32(b, e + 8)? as usize
        };
        if let Some(data) = from.checked_add(len).and_then(|to| b.get(from..to)) {
            out.push(Entry {
                tag,
                kind,
                count,
                data: data.to_vec(),
            });
        }
    }
    out.sort_by_key(|e| e.tag);
    out.dedup_by_key(|e| e.tag);
    Some(out)
}

fn directory(o: Order, es: &[Entry], base: usize) -> Vec<u8> {
    let mut far = base + 2 + es.len() * 12 + 4;
    let (mut head, mut tail) = (o.w16(es.len() as u16).to_vec(), Vec::new());
    for e in es {
        head.extend(o.w16(e.tag));
        head.extend(o.w16(e.kind));
        head.extend(o.w32(e.count));
        if e.data.len() <= 4 {
            let mut d = e.data.clone();
            d.resize(4, 0);
            head.extend(d);
        } else {
            head.extend(o.w32(far as u32));
            tail.extend(&e.data);
            if e.data.len() % 2 == 1 {
                tail.push(0);
            }
            far = base + 2 + es.len() * 12 + 4 + tail.len();
        }
    }
    head.extend([0; 4]); // no second picture
    head.extend(tail);
    head
}

/// A new block with only what is worth keeping, or None if there is nothing.
pub fn keep(b: &[u8], place: bool) -> Option<Vec<u8>> {
    let o = match b.get(..4)? {
        b"II*\0" => Order(true),
        b"MM\0*" => Order(false),
        _ => return None,
    };
    let at = o.r32(b, 4)? as usize;
    let mut root = entries(o, b, at, |t| {
        ROOT.contains(&t) || t == PHOTO_IFD || t == PLACE_IFD
    })?;
    let mut subs = Vec::new();
    for tag in [PHOTO_IFD, PLACE_IFD] {
        let Some(i) = root.iter().position(|e| e.tag == tag) else {
            continue;
        };
        let e = root.remove(i);
        if tag == PLACE_IFD && !place {
            continue;
        }
        let sub = o.r32(&e.data, 0).and_then(|at| {
            entries(o, b, at as usize, |t| {
                tag == PLACE_IFD && t <= 0x1f || tag == PHOTO_IFD && PHOTO.contains(&t)
            })
        });
        if let Some(sub) = sub.filter(|s| !s.is_empty()) {
            subs.push((tag, sub));
        }
    }
    if root.is_empty() && subs.is_empty() {
        return None;
    }
    for (tag, _) in &subs {
        root.push(Entry {
            tag: *tag,
            kind: LONG,
            count: 1,
            data: vec![0; 4],
        });
    }
    root.sort_by_key(|e| e.tag);
    let mut next = 8 + directory(o, &root, 8).len();
    let mut tail = Vec::new();
    for (tag, sub) in &subs {
        let e = root.iter_mut().find(|e| e.tag == *tag).expect("just added");
        e.data = o.w32(next as u32).to_vec();
        let d = directory(o, sub, next);
        next += d.len();
        tail.extend(d);
    }
    let mut out = b[..4].to_vec();
    out.extend(o.w32(8));
    out.extend(directory(o, &root, 8));
    out.extend(tail);
    Some(out)
}

/// The block inside a HEIC or AVIF file. They keep it as a plain run of bytes; this finds it by its start.
pub fn find(file: &[u8]) -> Option<&[u8]> {
    let mark = b"Exif\0\0";
    file.windows(mark.len() + 4)
        .position(|w| {
            w.starts_with(mark) && (&w[mark.len()..] == b"II*\0" || &w[mark.len()..] == b"MM\0*")
        })
        .map(|i| &file[i + mark.len()..])
        .or_else(|| {
            file.windows(8)
                .position(|w| w == b"II*\0\x08\0\0\0" || w == b"MM\0*\0\0\0\x08")
                .map(|i| &file[i..])
        })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A block like a phone's: camera, orientation, date, place and a maker note.
    pub fn sample(little: bool) -> Vec<u8> {
        let o = Order(little);
        let text = |tag, s: &str| Entry {
            tag,
            kind: 2,
            count: s.len() as u32 + 1,
            data: [s.as_bytes(), &[0]].concat(),
        };
        let long = |tag, v: u32| Entry {
            tag,
            kind: LONG,
            count: 1,
            data: o.w32(v).to_vec(),
        };
        let photo = [
            text(0x9003, "2026:07:14 18:30:05"),
            Entry {
                tag: 0x927c,
                kind: 7,
                count: 600,
                data: vec![b'S'; 600],
            },
        ];
        let place = [Entry {
            tag: 2,
            kind: 5,
            count: 3,
            data: b"LATITUDE-HERE-24-BYTES!!".to_vec(),
        }];
        let root = |a, b| {
            vec![
                text(0x010f, "Fotofon"),
                text(0x0110, "F1"),
                Entry {
                    tag: 0x0112,
                    kind: 3,
                    count: 1,
                    data: o.w16(6).to_vec(),
                },
                long(PHOTO_IFD, a),
                long(PLACE_IFD, b),
            ]
        };
        let a = 8 + directory(o, &root(0, 0), 8).len();
        let pa = directory(o, &photo, a);
        let b = a + pa.len();
        let mut out = if little { *b"II*\0" } else { *b"MM\0*" }.to_vec();
        out.extend(o.w32(8));
        out.extend(directory(o, &root(a as u32, b as u32), 8));
        out.extend(pa);
        out.extend(directory(o, &place, b));
        out
    }

    fn has(b: &[u8], s: &[u8]) -> bool {
        b.windows(s.len()).any(|w| w == s)
    }

    #[test]
    fn keeps_date_and_camera_and_the_place_only_when_asked() {
        for little in [true, false] {
            let full = sample(little);
            assert!(has(&full, b"LATITUDE") && has(&full, b"SSSS"));
            let k = keep(&full, false).unwrap();
            assert!(has(&k, b"Fotofon\0") && has(&k, b"2026:07:14 18:30:05"));
            assert!(!has(&k, b"LATITUDE") && !has(&k, b"SSSS"));
            let o = Order(little);
            assert!(
                entries(o, &k, 8, |t| t == 0x0112 || t == PLACE_IFD)
                    .unwrap()
                    .is_empty(),
                "no orientation, no trace of a place"
            );
            let k = keep(&full, true).unwrap();
            assert!(has(&k, b"LATITUDE-HERE-24-BYTES!!"));
            // What comes out can be read again, to the same bytes.
            assert_eq!(keep(&k, true).unwrap(), k);
            let mut heic = b"ftypheic....Exif\0\0".to_vec();
            heic.extend(&full);
            assert_eq!(keep(find(&heic).unwrap(), true).unwrap(), k);
        }
    }

    #[test]
    fn nonsense_is_no_problem() {
        assert!(keep(b"", true).is_none());
        assert!(keep(b"II*\0\xff\xff\xff\xff", true).is_none());
        let full = sample(true);
        for cut in 0..full.len() {
            let _ = keep(&full[..cut], true);
        }
        for i in 0..full.len() {
            let mut b = full.clone();
            b[i] = 0xff;
            let _ = keep(&b, true);
        }
    }
}
