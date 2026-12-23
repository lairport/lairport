//! What a photo or video is, from its first bytes, so a name or type from the page can't pass
//! another file off as one.

/// How many of a file's first bytes `of` needs.
pub const START: usize = 512;

/// The type of the photo or video that starts with `start`, or `None` for any other file.
pub fn of(start: &[u8]) -> Option<&'static str> {
    if start.starts_with(b"\xFF\xD8\xFF") {
        return Some("image/jpeg");
    }
    if start.starts_with(b"\x89PNG\r\n\x1A\n") {
        return Some("image/png");
    }
    if start.starts_with(b"GIF87a") || start.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if start.starts_with(b"RIFF") && start.get(8..12) == Some(b"WEBP") {
        return Some("image/webp");
    }
    if start.starts_with(b"\x1A\x45\xDF\xA3") {
        // Matroska, of which the photo library takes only WebM.
        let head = &start[..start.len().min(64)];
        return head.windows(4).any(|word| word == b"webm").then_some("video/webm");
    }
    match start.get(4..8)? {
        b"ftyp" => of_brands(start),
        // A QuickTime movie from before files had brands.
        b"moov" | b"mdat" | b"wide" => Some("video/quicktime"),
        _ => None,
    }
}

/// The type from the brands in an `ftyp` box: the file's own, then those it is compatible with.
fn of_brands(start: &[u8]) -> Option<&'static str> {
    let length = u32::from_be_bytes(start.get(..4)?.try_into().ok()?) as usize;
    let brands = start.get(8..length.min(start.len()))?;
    let own = brands.first_chunk::<4>()?;

    // Sound, and Canon's raw photos, also say they are compatible with MP4.
    if matches!(own, b"M4A " | b"M4B " | b"M4P " | b"crx ") {
        return None;
    }

    // The 4 bytes after the file's own brand are its version.
    let (compatible, _) = brands.get(8..).unwrap_or_default().as_chunks::<4>();
    let any_heif = matches!(own, b"mif1" | b"msf1");
    std::iter::once(own).chain(compatible).find_map(of_brand).or(any_heif.then_some("image/heif"))
}

fn of_brand(brand: &[u8; 4]) -> Option<&'static str> {
    Some(match brand {
        b"avif" | b"avis" => "image/avif",
        b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" => "image/heic",
        b"qt  " => "video/quicktime",
        b"M4V " | b"M4VH" | b"M4VP" => "video/x-m4v",
        [b'3', b'g', b'p', _] => "video/3gpp",
        b"isom" | b"mp41" | b"mp42" | b"avc1" | b"dash" | b"MSNV" => "video/mp4",
        [b'i', b's', b'o', b'2'..=b'9'] => "video/mp4",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::of;

    /// A file that starts with an `ftyp` box of these brands, the first its own.
    fn branded(brands: &[&[u8; 4]]) -> Vec<u8> {
        let mut file = (12 + 4 * brands.len() as u32).to_be_bytes().to_vec();
        file.extend(b"ftyp");
        file.extend(brands[0]);
        file.extend([0; 4]);
        brands[1..].iter().for_each(|brand| file.extend(*brand));
        // What follows the box is not a brand.
        file.extend(b"\0\0\0\x08mp42");
        file
    }

    #[test]
    fn knows_each_fixture() {
        assert_eq!(of(include_bytes!("../tests/fixtures/sideways.jpg")), Some("image/jpeg"));
        assert_eq!(of(include_bytes!("../tests/fixtures/square.jpg")), Some("image/jpeg"));
        assert_eq!(of(include_bytes!("../tests/fixtures/clip.mp4")), Some("video/mp4"));
    }

    #[test]
    fn knows_photos_and_webm_by_their_first_bytes() {
        assert_eq!(of(b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR"), Some("image/png"));
        assert_eq!(of(b"GIF89a\x01\0"), Some("image/gif"));
        assert_eq!(of(b"RIFF\x24\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(of(b"\x1A\x45\xDF\xA3\x9F\x42\x86\x81\x01\x42\x82\x84webm"), Some("video/webm"));
    }

    #[test]
    fn knows_the_brands_of_photos_and_videos() {
        for (brands, mime) in [
            (&[b"heic", b"mif1"][..], "image/heic"),
            (&[b"mif1", b"heic"], "image/heic"),
            (&[b"mif1", b"miaf"], "image/heif"),
            (&[b"avif", b"mif1"], "image/avif"),
            (&[b"mif1", b"avif"], "image/avif"),
            (&[b"mp42", b"isom"], "video/mp4"),
            (&[b"XAVC", b"mp42"], "video/mp4"),
            (&[b"qt  "], "video/quicktime"),
            (&[b"M4V ", b"mp42"], "video/x-m4v"),
            (&[b"3gp4", b"isom"], "video/3gpp"),
        ] {
            assert_eq!(of(&branded(brands)), Some(mime), "{brands:?}");
        }
        assert_eq!(of(b"\0\0\0\x08wide\0\0\0\0mdat"), Some("video/quicktime"));
    }

    #[test]
    fn knows_no_other_file() {
        for file in [
            &b""[..],
            b"GIF",
            b"SQLite format 3\0",
            b"%PDF-1.4",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
            b"RIFF\x24\0\0\0WAVEfmt ",
            b"\x1A\x45\xDF\xA3\x42\x82\x88matroska",
            b"\0\0\0\x04ftyp",
            b"\0\0\0\x18ftypmp",
        ] {
            assert_eq!(of(file), None, "{file:?}");
        }
        assert_eq!(of(&branded(&[b"M4A ", b"mp42", b"isom"])), None);
        assert_eq!(of(&branded(&[b"crx ", b"isom"])), None);
        assert_eq!(of(&branded(&[b"jp2 "])), None);
    }
}
