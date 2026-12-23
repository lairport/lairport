//! What a photo or video is, from its bytes, so a name or type from the page can't pass another
//! file off as one.

use std::io::{ErrorKind, Read, Result, Seek, SeekFrom};

/// How many of a file's first bytes `of_start` needs.
const START: u64 = 512;

/// How many boxes of an MP4 file `has_picture` reads before it gives up. A real one has far fewer
/// before the end of its track list.
const MOST_BOXES: u32 = 4096;

/// The type of the photo or video in `file`, or `None` for any other file. An MP4 file with only
/// sound starts as a video does, so its tracks are looked at too.
pub fn of(file: &mut (impl Read + Seek)) -> Result<Option<&'static str>> {
    let mut start = Vec::new();
    file.by_ref().take(START).read_to_end(&mut start)?;

    let mime = of_start(&start);
    let boxes = start.get(4..8) == Some(b"ftyp") && mime.is_some_and(|mime| mime.starts_with("video/"));
    // A file whose boxes can't be read is no video either.
    Ok(mime.filter(|_| !boxes || has_picture(file).unwrap_or(false)))
}

/// Whether an MP4 file has a track with a picture. The track list may be at the end, after all of
/// the video, so this goes from box to box rather than read the file.
fn has_picture(file: &mut (impl Read + Seek)) -> Result<bool> {
    let end = file.seek(SeekFrom::End(0))?;
    let mut left = MOST_BOXES;
    has_video_handler(file, 0, end, &[b"moov", b"trak", b"mdia", b"hdlr"], &mut left)
}

/// Whether the boxes from `at` to `end` hold one at `path` that says its track is a video. Fails
/// when a box doesn't fit in the one around it, or when `left` boxes were read.
fn has_video_handler(
    file: &mut (impl Read + Seek),
    mut at: u64,
    end: u64,
    path: &[&[u8; 4]],
    left: &mut u32,
) -> Result<bool> {
    let Some((name, inner)) = path.split_first() else { return Ok(false) };

    while at < end {
        *left = left.checked_sub(1).ok_or(ErrorKind::InvalidData)?;
        file.seek(SeekFrom::Start(at))?;
        let [size, kind] = [read(file)?, read(file)?];
        let (header, size) = match u32::from_be_bytes(size) {
            // The last box, which goes on to the end.
            0 => (8, end - at),
            1 => (16, u64::from_be_bytes(read(file)?)),
            size => (8, size.into()),
        };
        if size < header || size > end - at {
            return Err(ErrorKind::InvalidData.into());
        }

        if kind == **name {
            let found = if inner.is_empty() {
                // The kind of track is after the version and one more field, of 4 bytes each.
                let fields: [u8; 12] = read(file)?;
                size >= header + 12 && fields.ends_with(b"vide")
            } else {
                has_video_handler(file, at + header, at + size, inner, left)?
            };
            if found {
                return Ok(true);
            }
        }
        at += size;
    }
    Ok(false)
}

fn read<const SIZE: usize>(file: &mut impl Read) -> Result<[u8; SIZE]> {
    let mut bytes = [0; SIZE];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// The type of the photo or video that starts with `start`, or `None` for any other file.
fn of_start(start: &[u8]) -> Option<&'static str> {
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
    use std::io::Cursor;

    use super::{of_start, MOST_BOXES};

    const CLIP: &[u8] = include_bytes!("../tests/fixtures/clip.mp4");

    fn of(file: &[u8]) -> Option<&'static str> {
        super::of(&mut Cursor::new(file)).unwrap()
    }

    fn sized(kind: &[u8; 4], inside: &[u8]) -> Vec<u8> {
        [&(8 + inside.len() as u32).to_be_bytes(), &kind[..], inside].concat()
    }

    /// A track of the kind that `handler` names.
    fn track(handler: &[u8; 4]) -> Vec<u8> {
        let hdlr = sized(b"hdlr", &[&[0; 8], &handler[..], &[0; 13]].concat());
        sized(b"trak", &[sized(b"tkhd", &[0; 84]), sized(b"mdia", &hdlr)].concat())
    }

    /// An MP4 file with these boxes after its brands.
    fn mp4(boxes: &[Vec<u8>]) -> Vec<u8> {
        [sized(b"ftyp", b"mp42\0\0\0\0isommp42"), boxes.concat()].concat()
    }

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
        assert_eq!(of(CLIP), Some("video/mp4"));
    }

    #[test]
    fn finds_the_picture_of_an_mp4_wherever_its_tracks_are() {
        let (sound, video) = (track(b"soun"), track(b"vide"));
        let media = sized(b"mdat", &[7; 5000]);
        let both = sized(b"moov", &[sound.clone(), video].concat());

        assert_eq!(of(&mp4(&[both.clone(), media.clone()])), Some("video/mp4"));
        assert_eq!(of(&mp4(&[media.clone(), both.clone()])), Some("video/mp4"));
        // A video over 4 GB gives its size in 8 more bytes, and the last box may give none.
        let long = [&1u32.to_be_bytes()[..], b"mdat", &5016u64.to_be_bytes(), &[7; 5000]].concat();
        let last = [&[0; 4], &both[4..]].concat();
        assert_eq!(of(&mp4(&[long, last])), Some("video/mp4"));

        assert_eq!(of(&mp4(&[media.clone(), sized(b"moov", &sound)])), None);
        assert_eq!(of(&mp4(&[media])), None);
    }

    #[test]
    fn refuses_an_mp4_whose_boxes_can_not_be_read() {
        let moov = sized(b"moov", &track(b"vide"));
        let wrong = |size: &[u8]| [size, b"free", &[0; 8]].concat();
        for size in [[0, 0, 0, 7], [0, 0, 1, 0], [255; 4], [0, 0, 0, 1]] {
            assert_eq!(of(&mp4(&[wrong(&size), moov.clone()])), None, "{size:?}");
        }
        // Larger than the box around it, though not than the file.
        let mut track = track(b"vide");
        track[..4].copy_from_slice(&500u32.to_be_bytes());
        assert_eq!(of(&mp4(&[sized(b"moov", &track), sized(b"mdat", &[0; 900])])), None);
        // Cut short, in the head of a box and in the handler.
        assert_eq!(of(&mp4(&[b"\0\0\0".to_vec()])), None);
        assert_eq!(of(&mp4(&[sized(b"moov", &sized(b"trak", &sized(b"mdia", &sized(b"hdlr", b"vide"))))])), None);
        // Far more boxes than a video has.
        let many = sized(b"free", b"").repeat(MOST_BOXES as usize);
        assert_eq!(of(&mp4(&[many, moov])), None);
    }

    #[test]
    fn tells_the_sound_and_video_that_ffmpeg_writes_apart() {
        let sound = include_bytes!("../tests/fixtures/sound.mp4");
        // Its first bytes are those of a video.
        assert_eq!(of_start(sound), Some("video/mp4"));
        assert_eq!(of(sound), None);
        assert_eq!(of(include_bytes!("../tests/fixtures/moov-last.mp4")), Some("video/mp4"));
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
            assert_eq!(of_start(&branded(brands)), Some(mime), "{brands:?}");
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
        assert_eq!(of_start(&branded(&[b"M4A ", b"mp42", b"isom"])), None);
        assert_eq!(of_start(&branded(&[b"crx ", b"isom"])), None);
        assert_eq!(of_start(&branded(&[b"jp2 "])), None);
    }
}
