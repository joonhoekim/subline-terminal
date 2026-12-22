//! Where a picture was taken, removed from its file. A phone writes the place into the pictures
//! and videos it takes, and whoever is given one to look at has no use for it.
//!
//! JPEG, PNG and WebP are written again without what describes the picture; its pixels, its
//! colours and which way up it is stay as they are. HEIC, AVIF, TIFF (and raw formats built on
//! it), MP4 and MOV keep their layout: the place is overwritten where it stands.

/// The most bytes of one value in a list of coordinates: more is no coordinate.
const VALUE: usize = 64 * 1024;
/// The most TIFF structures looked into in one file: more are there to keep this busy.
const STRUCTURES: usize = 256;

/// What was done with a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cleaned {
    /// A picture or a video, without the place now.
    Picture(Vec<u8>),
    /// No picture of a kind known here: the bytes as they came.
    Other(Vec<u8>),
}

/// `bytes` of a file without the place it was taken, whatever its name says it is. An error when
/// it begins as a picture and cannot be read as one: then nobody knows what is in it.
pub fn without_place(mut bytes: Vec<u8>) -> Result<Cleaned, &'static str> {
    let broken = "the picture is damaged, so where it was taken cannot be removed from it";
    let written = if bytes.starts_with(b"\xff\xd8\xff") {
        jpeg(&bytes)
    } else if bytes.starts_with(PNG) {
        png(&bytes)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        webp(&bytes)
    } else if bytes.get(4..12) == Some(b"ftypcrx ") {
        // A camera's raw format, which has its place where the others have none.
        return Ok(Cleaned::Other(bytes));
    } else if bytes.get(4..8) == Some(b"ftyp") || tiff_order(&bytes).is_some() {
        overwrite(&mut bytes).map(|()| bytes)
    } else {
        return Ok(Cleaned::Other(bytes));
    };
    written.map(Cleaned::Picture).ok_or(broken)
}

/* JPEG */

/// The segments a picture is drawn with, and the way up. What follows its end goes too: phones
/// put a second picture or a video there.
fn jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = bytes[..2].to_vec();
    let mut at = 2;
    let mut turned = false;
    loop {
        if *bytes.get(at)? != 0xff {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        match marker {
            // Filled up before a marker.
            0xff => {
                at += 1;
                continue;
            }
            0xd9 => {
                out.extend(b"\xff\xd9");
                return Some(out);
            }
            0x01 | 0xd0..=0xd7 => {
                out.extend(&bytes[at..at + 2]);
                at += 2;
                continue;
            }
            _ => {}
        }
        let len = usize::from(u16::from_be_bytes([*bytes.get(at + 2)?, *bytes.get(at + 3)?]));
        let segment = bytes.get(at..at + 2 + len).filter(|_| len >= 2)?;
        let content = &segment[4..];
        at += segment.len();
        match marker {
            0xe1 if !turned => {
                if let Some(way) = content.strip_prefix(b"Exif\0\0").and_then(way_up) {
                    out.extend(b"\xff\xe1\x00\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
                    out.extend([way, 0, 0, 0, 0, 0, 0]);
                    turned = true;
                }
            }
            0xe2 if !content.starts_with(b"ICC_PROFILE\0") => {}
            // Descriptions of other kinds, and a comment. JFIF (e0) and Adobe's (ee) say how
            // the colours are to be read.
            0xe1 | 0xe3..=0xed | 0xef | 0xfe => {}
            _ => out.extend(segment),
        }
        if marker == 0xda {
            let data = drawn(&bytes[at..]);
            out.extend(&bytes[at..at + data]);
            at += data;
            // Cut off while it was drawn: what there is of it can still be seen.
            if at + 1 >= bytes.len() {
                return Some(out);
            }
        }
    }
}

/// How long the compressed pixels are that `bytes` begins with.
fn drawn(bytes: &[u8]) -> usize {
    let mut at = 0;
    while at + 1 < bytes.len() {
        if bytes[at] == 0xff && !matches!(bytes[at + 1], 0 | 0xd0..=0xd7) {
            return at;
        }
        at += 1;
    }
    bytes.len()
}

/// Which way up the picture is, when it is not as its pixels are.
fn way_up(tiff: &[u8]) -> Option<u8> {
    let order = tiff_order(tiff)?;
    let entry = entries(tiff, order, order.u32(tiff, 4)? as usize)?.find(|e| order.u16(tiff, *e) == Some(0x0112))?;
    u8::try_from(order.u16(tiff, entry + 8)?).ok().filter(|way| (2..=8).contains(way))
}

/* PNG and WebP */

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

fn png(bytes: &[u8]) -> Option<Vec<u8>> {
    /// Beside what a picture cannot be drawn without, which begins with a capital.
    const KEPT: &[&[u8]] =
        &[b"tRNS", b"cHRM", b"gAMA", b"iCCP", b"sBIT", b"sRGB", b"cICP", b"mDCV", b"cLLI", b"bKGD", b"hIST", b"pHYs", b"sPLT", b"acTL", b"fcTL", b"fdAT"];
    let mut out = PNG.to_vec();
    let mut at = PNG.len();
    loop {
        let len = u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize;
        let chunk = bytes.get(at..at.checked_add(len)?.checked_add(12)?)?;
        let kind = &chunk[4..8];
        if kind[0].is_ascii_uppercase() || KEPT.contains(&kind) {
            out.extend(chunk);
        }
        if kind == b"IEND" {
            return Some(out);
        }
        at += chunk.len();
    }
}

fn webp(bytes: &[u8]) -> Option<Vec<u8>> {
    const KEPT: &[&[u8]] = &[b"VP8 ", b"VP8L", b"VP8X", b"ALPH", b"ANIM", b"ANMF", b"ICCP"];
    let end = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?) as usize + 8;
    let bytes = bytes.get(..end)?;
    let mut out = bytes[..12].to_vec();
    let mut at = 12;
    while at < bytes.len() {
        let len = u32::from_le_bytes(bytes.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        // The last one's filling is left out by some.
        let whole = bytes.get(at..at + 8 + len)?;
        if KEPT.contains(&&whole[..4]) {
            let start = out.len();
            out.extend(whole);
            out.resize(start + 8 + len.next_multiple_of(2), 0);
            if whole.starts_with(b"VP8X") {
                // It says which descriptions follow (Exif, XMP).
                *out.get_mut(start + 8)? &= !0x0c;
            }
        }
        at += 8 + len.next_multiple_of(2);
    }
    let size = u32::try_from(out.len() - 8).ok()?;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Some(out)
}

/* What keeps its layout */

/// The coordinates in every Exif, XMP and video description found (the box `loci`, and text of
/// ISO 6709), overwritten.
fn overwrite(bytes: &mut [u8]) -> Option<()> {
    let mut structures = 0;
    for at in 0..bytes.len().saturating_sub(8) {
        match bytes[at] {
            b'I' | b'M' if tiff_order(&bytes[at..]).is_some() => {
                structures += 1;
                if structures > STRUCTURES {
                    return None;
                }
                no_gps(&mut bytes[at..]);
            }
            b'<' if bytes[at..].starts_with(b"<x:xmpmeta") => {
                let end = find(&bytes[at..], b"</x:xmpmeta>")?;
                bytes[at..at + end + b"</x:xmpmeta>".len()].fill(b' ');
            }
            b'l' if at >= 4 && bytes[at..].starts_with(b"loci") => {
                // Its size stands before its name; the place comes after its version and language.
                let size = Order::Big.u32(bytes, at - 4)? as usize;
                if let Some(place) = bytes.get_mut(at + 10..(at - 4).saturating_add(size.min(VALUE))) {
                    place.fill(0);
                }
            }
            b'+' | b'-' => {
                if let Some(len) = coordinates(&bytes[at..]) {
                    bytes[at..at + len].iter_mut().filter(|b| b.is_ascii_digit()).for_each(|b| *b = b'0');
                }
            }
            _ => {}
        }
    }
    Some(())
}

fn find(bytes: &[u8], what: &[u8]) -> Option<usize> {
    bytes.windows(what.len()).position(|w| w == what)
}

/// The length of a place as videos have it (ISO 6709: `+37.5665+126.9780+038.0/`).
fn coordinates(bytes: &[u8]) -> Option<usize> {
    let mut at = 0;
    for part in 0..3 {
        if part == 2 && bytes.get(at) == Some(&b'/') {
            break;
        }
        if !matches!(bytes.get(at)?, b'+' | b'-') {
            return None;
        }
        let digits = |from: usize| bytes[from..].iter().take(12).take_while(|b| b.is_ascii_digit()).count();
        let whole = digits(at + 1);
        at += 1 + whole;
        let mut fraction = 0;
        if bytes.get(at) == Some(&b'.') {
            fraction = digits(at + 1);
            at += 1 + fraction;
        }
        if whole == 0 || (part < 2 && fraction == 0) {
            return None;
        }
    }
    (bytes.get(at) == Some(&b'/')).then_some(at)
}

#[derive(Clone, Copy)]
enum Order {
    Little,
    Big,
}

impl Order {
    fn u16(self, bytes: &[u8], at: usize) -> Option<u16> {
        let two = bytes.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(match self {
            Self::Little => u16::from_le_bytes(two),
            Self::Big => u16::from_be_bytes(two),
        })
    }

    fn u32(self, bytes: &[u8], at: usize) -> Option<u32> {
        let four = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(match self {
            Self::Little => u32::from_le_bytes(four),
            Self::Big => u32::from_be_bytes(four),
        })
    }
}

/// How the numbers of the TIFF structure that begins here are written, which Exif is too.
fn tiff_order(bytes: &[u8]) -> Option<Order> {
    match bytes.get(..4)? {
        b"II\x2a\0" => Some(Order::Little),
        b"MM\0\x2a" => Some(Order::Big),
        _ => None,
    }
}

/// Where the entries of the directory at `at` are.
fn entries(tiff: &[u8], order: Order, at: usize) -> Option<impl Iterator<Item = usize> + use<>> {
    let count = usize::from(order.u16(tiff, at)?);
    tiff.get(at..at.checked_add(2 + count * 12)?)?;
    Some((0..count).map(move |i| at + 2 + i * 12))
}

/// The words of IPTC in a TIFF, which can name the place, and Photoshop's block that has them too.
const WORDS: [u16; 2] = [0x83bb, 0x8649];

/// Overwrites the coordinates the TIFF structure `tiff` points to, and its [`WORDS`].
fn no_gps(tiff: &mut [u8]) {
    let Some(order) = tiff_order(tiff) else { return };
    let mut directory = order.u32(tiff, 4);
    // One for each picture in the file; they could point in a circle.
    for _ in 0..16 {
        let Some(at) = directory.map(|at| at as usize).filter(|at| *at != 0) else { return };
        let Some(all) = entries(tiff, order, at) else { return };
        let all: Vec<usize> = all.collect();
        for entry in &all {
            if order.u16(tiff, *entry) == Some(0x8825)
                && let Some(gps) = order.u32(tiff, entry + 8)
            {
                forget(tiff, order, gps as usize);
            }
            if order.u16(tiff, *entry).is_some_and(|tag| WORDS.contains(&tag)) {
                erase(tiff, order, *entry);
            }
        }
        directory = order.u32(tiff, at + 2 + all.len() * 12);
    }
}

/// Overwrites what the entry at `entry` points to, when that is not in the entry itself.
fn erase(tiff: &mut [u8], order: Order, entry: usize) {
    let size = match order.u16(tiff, entry + 2) {
        Some(3 | 8) => 2,
        Some(4 | 9 | 11) => 4,
        Some(5 | 10 | 12) => 8,
        _ => 1,
    };
    let len = order.u32(tiff, entry + 4).map_or(0, |count| (count as usize).saturating_mul(size));
    if (5..=VALUE).contains(&len)
        && let Some(value) = order.u32(tiff, entry + 8).map(|at| at as usize)
        && let Some(value) = value.checked_add(len).and_then(|end| tiff.get_mut(value..end))
    {
        value.fill(0);
    }
}

/// Overwrites a directory and what its entries point to.
fn forget(tiff: &mut [u8], order: Order, at: usize) {
    let Some(all) = entries(tiff, order, at) else { return };
    for entry in all.collect::<Vec<_>>() {
        erase(tiff, order, entry);
        tiff[entry..entry + 12].fill(0);
    }
    // A directory with nothing in it is an error to some readers: it says its version alone.
    if let Some(first) = tiff.get_mut(at..at + 14).filter(|first| first[..2] != [0, 0]) {
        first[2..].copy_from_slice(match order {
            Order::Little => b"\0\0\x01\0\x04\0\0\0\x02\x03\0\0",
            Order::Big => b"\0\0\0\x01\0\0\0\x04\x02\x03\0\0",
        });
        first[..2].copy_from_slice(match order {
            Order::Little => b"\x01\0",
            Order::Big => b"\0\x01",
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATITUDE: [u8; 8] = [0, 0, 0, 37, 0, 0, 0, 1];

    /// Exif as a phone writes it: turned a quarter, and a place.
    fn exif() -> Vec<u8> {
        let mut tiff = b"MM\0\x2a\0\0\0\x08\0\x02".to_vec();
        tiff.extend(b"\x01\x12\0\x03\0\0\0\x01\0\x06\0\0");
        tiff.extend(b"\x88\x25\0\x04\0\0\0\x01\0\0\0\x26\0\0\0\0");
        assert_eq!(tiff.len(), 0x26);
        tiff.extend(b"\0\x01\0\x02\0\x05\0\0\0\x01\0\0\0\x38\0\0\0\0");
        tiff.extend(LATITUDE);
        tiff
    }

    fn segment(marker: u8, content: &[u8]) -> Vec<u8> {
        [&[0xff, marker][..], &(content.len() as u16 + 2).to_be_bytes(), content].concat()
    }

    fn cleaned(bytes: &[u8]) -> Vec<u8> {
        match without_place(bytes.to_vec()) {
            Ok(Cleaned::Picture(out)) => out,
            other => panic!("{other:?}"),
        }
    }

    fn has(bytes: &[u8], what: &[u8]) -> bool {
        find(bytes, what).is_some()
    }

    #[test]
    fn a_jpeg_keeps_its_pixels_colours_and_way_up_only() {
        let head = b"\xff\xd8".to_vec();
        let drawn = [segment(0xda, b"scan"), b"\x12\xff\0\xff\xd0\x34".to_vec()].concat();
        let kept = [segment(0xe0, b"JFIF\0"), segment(0xe2, b"ICC_PROFILE\0colours"), segment(0xdb, b"table")].concat();
        let told = [
            segment(0xe1, &[b"Exif\0\0", &exif()[..]].concat()),
            segment(0xe1, b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta exif:GPSLatitude='37'/>"),
            segment(0xe2, b"MPF\0"),
            segment(0xed, b"Photoshop 3.0\0Seoul"),
            segment(0xfe, b"at home"),
        ]
        .concat();
        // Drawn in two goes, and a second picture with a place behind its end.
        let whole = [&head, &kept, &told, &drawn, &drawn, &b"\xff\xd9"[..], &head, &told].concat();
        let out = cleaned(&whole);
        for gone in [&LATITUDE[..], b"GPS", b"Seoul", b"home", b"MPF"] {
            assert!(!has(&out, gone), "{gone:?}");
        }
        let turned = segment(0xe1, b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0");
        assert_eq!(out, [&head, &kept, &turned, &drawn, &drawn, &b"\xff\xd9"[..]].concat());
        assert_eq!(cleaned(&out), out, "once is enough");
        // Cut off while it was drawn it is a picture still; before that nobody knows what is in it.
        assert!(!has(&cleaned(&whole[..head.len() + kept.len() + told.len() + 8]), &LATITUDE));
        assert!(without_place(whole[..head.len() + kept.len() + 9].to_vec()).is_err());
        assert!(without_place(b"\xff\xd8\xff\xe1\0\x01".to_vec()).is_err());
    }

    #[test]
    fn a_png_and_a_webp_lose_their_descriptions() {
        let chunk = |kind: &[u8], data: &[u8]| [&(data.len() as u32).to_be_bytes(), kind, data, b"sum."].concat();
        let (ihdr, idat, iend) = (chunk(b"IHDR", b"size"), chunk(b"IDAT", b"pixels"), chunk(b"IEND", b""));
        let whole = [PNG, &ihdr, &chunk(b"eXIf", &exif()), &chunk(b"iTXt", b"GPS"), &idat, &iend, b"GPS"].concat();
        assert_eq!(cleaned(&whole), [PNG, &ihdr, &idat, &iend].concat());
        assert!(without_place(whole[..whole.len() - 8].to_vec()).is_err());

        let chunk = |kind: &[u8], data: &[u8]| {
            let filled = if data.len() % 2 == 1 { &b"\0"[..] } else { b"" };
            [kind, &(data.len() as u32).to_le_bytes(), data, filled].concat()
        };
        let riff = |chunks: &[Vec<u8>]| {
            let all = chunks.concat();
            [b"RIFF", &(all.len() as u32 + 4).to_le_bytes()[..], b"WEBP", &all].concat()
        };
        let whole = riff(&[chunk(b"VP8X", b"\x2c123"), chunk(b"VP8 ", b"odd"), chunk(b"EXIF", &exif()), chunk(b"XMP ", b"GPS")]);
        assert_eq!(cleaned(&whole), riff(&[chunk(b"VP8X", b"\x20123"), chunk(b"VP8 ", b"odd")]));
        assert!(without_place(whole[..whole.len() - 2].to_vec()).is_err());
    }

    #[test]
    fn what_keeps_its_layout_has_its_place_overwritten() {
        let video = b"\xa9xyz\0\x15\x15\xc7+37.5665+126.9780+038.000/".to_vec();
        let xmp = b"<x:xmpmeta><exif:GPSLatitude>37,33N</exif:GPSLatitude></x:xmpmeta>".to_vec();
        let loci = [&b"\0\0\0\x20loci\0\0\0\0\x15\xc7Seoul\0\0"[..], &LATITUDE, b"\0"].concat();
        assert_eq!(loci.len(), 30);
        let loci = [loci, b"\0\0".to_vec()].concat();
        let whole = [&b"\0\0\0\x18ftypheic"[..], &exif(), &video, &loci, &xmp, b"pixels+1-2/"].concat();
        let out = cleaned(&whole);
        assert_eq!(out.len(), whole.len());
        for gone in [&LATITUDE[..], b"37", b"126", b"GPS", b"Seoul"] {
            assert!(!has(&out, gone), "{gone:?}");
        }
        assert!(has(&out, b"+00.0000+000.0000+000.000/") && out.ends_with(b"pixels+1-2/"));
        assert_eq!(way_up(&out[12..]), Some(6), "the rest of what Exif says stays");
        // A TIFF is the same structure, and its directory of the place is not left empty.
        let tiff = cleaned(&exif());
        assert!(!has(&tiff, &LATITUDE) && has(&tiff, b"\0\x01\0\0\0\x01\0\0\0\x04\x02\x03\0\0"));
    }

    #[test]
    fn a_tiff_loses_the_words_that_can_name_the_place() {
        for tag in WORDS {
            let mut tiff = b"MM\0\x2a\0\0\0\x08\0\x01".to_vec();
            tiff.extend(tag.to_be_bytes());
            tiff.extend(b"\0\x07\0\0\0\x05\0\0\0\x1a\0\0\0\0Seoulpixels");
            let out = cleaned(&tiff);
            assert!(!has(&out, b"Seoul") && out.ends_with(b"\0\0\0\0\0pixels"), "{tag:x}");
        }
    }

    #[test]
    fn a_file_made_to_mislead_ends_in_an_answer() {
        // Directories that point at themselves, past the end, and at more than there is.
        for second in [&b"\0\0\0\x08"[..], b"\xff\xff\xff\xff", b"\0\0\0\x0a"] {
            let circle = [&b"MM\0\x2a"[..], second, b"\0\x01\x88\x25\0\x04\0\0\0\x01", second, second].concat();
            let _ = without_place(circle);
        }
        let many = [&b"\0\0\0\x18ftypheic"[..], &b"MM\0\x2a".repeat(STRUCTURES + 1), b"12345678"].concat();
        assert!(without_place(many).is_err());
        for (at, byte) in exif().into_iter().enumerate() {
            let mut one = exif();
            one[at] = byte.wrapping_add(0x7f);
            let _ = without_place(one);
        }
    }

    #[test]
    fn a_file_of_another_kind_stays_as_it_is() {
        for other in [&b""[..], b"text +37.5665+126.9780/", b"GIF89a", b"\xff\xd8", b"RIFF1234WAVE", b"\0\0\0\x18ftypcrx \0\0\0\x01"] {
            assert_eq!(without_place(other.to_vec()), Ok(Cleaned::Other(other.to_vec())));
        }
    }
}
