//! What a video's file says of itself: its kind, how large its picture is, how long
//! it runs, and where the browser finds its first frame. Nothing is decoded. What
//! not every browser plays is refused here, where it can still be made anew.

use std::ops::Range;

/// The longest side that phones play.
pub const SIDE: u32 = 4096;
const MP4: &str = "video/mp4";
const WEBM: &str = "video/webm";
/// 4:2:0 with 8 bits: Baseline, Main, Extended and High. What is above them stays
/// black on many a phone.
const PROFILES: [u8; 4] = [66, 77, 88, 100];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// A video, in a kind that does not play everywhere.
    Kind,
    Broken,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Film {
    pub kind: &'static str,
    pub width: u32,
    pub height: u32,
    /// Not every recorder writes it down.
    pub seconds: Option<u64>,
    /// Where its index lies. An MP4 can have it at the end.
    pub index: Range<usize>,
}

/// Whether the first bytes of a file are those of a video. Pictures of the HEIF
/// family begin the same way and are none.
pub fn is(head: &[u8]) -> bool {
    let still =
        |brand: &[u8]| [&b"avif"[..], b"avis", b"heic", b"heix", b"mif1", b"msf1"].contains(&brand);
    head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
        || (head.get(4..8) == Some(b"ftyp") && head.get(8..12).is_some_and(|brand| !still(brand)))
}

pub fn read(data: &[u8]) -> Result<Film, Why> {
    let film = match data.get(4..8) == Some(b"ftyp") {
        true => mp4(data)?,
        false => webm(data)?,
    };
    let sides = [film.width, film.height];
    match sides.iter().all(|side| (1..=SIDE).contains(side)) {
        true => Ok(film),
        false => Err(Why::Kind),
    }
}

fn number(data: &[u8], at: usize, bytes: usize) -> Option<u64> {
    let found = data.get(at..at.checked_add(bytes)?)?;
    Some(
        found
            .iter()
            .fold(0, |sum, byte| sum << 8 | u64::from(*byte)),
    )
}

/// One box of an MP4: its name, and where its content lies in `data`.
fn boxes(data: &[u8]) -> impl Iterator<Item = ([u8; 4], Range<usize>)> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || {
        let name = data.get(at + 4..at + 8)?.try_into().ok()?;
        let (size, head) = match number(data, at, 4)? {
            0 => (data.len() - at, 8), // Up to the end.
            1 => (usize::try_from(number(data, at + 8, 8)?).ok()?, 16),
            size => (usize::try_from(size).ok()?, 8),
        };
        let end = at.checked_add(size).filter(|end| *end <= data.len())?;
        let inside = (size >= head).then_some(at + head..end)?;
        at = end;
        Some((name, inside))
    })
}

fn inner<'a>(data: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(data, |data, name| {
        let (_, found) = boxes(data).find(|(one, _)| one == *name)?;
        data.get(found)
    })
}

fn mp4(data: &[u8]) -> Result<Film, Why> {
    let found = boxes(data).find(|(name, _)| name == b"moov");
    let (_, index) = found.ok_or(Why::Broken)?;
    let moov = &data[index.clone()];
    let handler = |track: &[u8]| {
        inner(track, &[b"mdia", b"hdlr"])?
            .get(8..12)
            .map(<[u8]>::to_vec)
    };
    let track = boxes(moov)
        .filter(|(name, _)| name == b"trak")
        .map(|(_, track)| &moov[track])
        .find(|track| handler(track).as_deref() == Some(b"vide"))
        .ok_or(Why::Kind)?;
    let table = inner(track, &[b"mdia", b"minf", b"stbl", b"stsd"]).ok_or(Why::Broken)?;
    let (codec, sample) = boxes(table.get(8..).ok_or(Why::Broken)?)
        .next()
        .ok_or(Why::Broken)?;
    if ![*b"avc1", *b"avc3"].contains(&codec) {
        return Err(Why::Kind);
    }
    let sample = &table[8..][sample];
    let side = |at| number(sample, at, 2).map(|side| side as u32);
    let (width, height) = side(24).zip(side(26)).ok_or(Why::Broken)?;
    let setup = sample.get(78..).and_then(|rest| inner(rest, &[b"avcC"]));
    let profile = setup.and_then(|setup| setup.get(1)).ok_or(Why::Broken)?;
    if !PROFILES.contains(profile) {
        return Err(Why::Kind);
    }
    let turned = inner(track, &[b"tkhd"]).is_some_and(|head| {
        let at = if head.first() == Some(&1) { 52 } else { 40 };
        number(head, at, 4) == Some(0) && number(head, at + 4, 4).is_some_and(|turn| turn != 0)
    });
    let seconds = inner(moov, &[b"mvhd"]).and_then(|head| {
        let (scale, long) = match head.first() {
            Some(1) => (number(head, 20, 4)?, number(head, 24, 8)?),
            _ => (number(head, 12, 4)?, number(head, 16, 4)?),
        };
        long.checked_div(scale).filter(|_| long > 0)
    });
    let (width, height) = if turned {
        (height, width)
    } else {
        (width, height)
    };
    Ok(Film {
        kind: MP4,
        width,
        height,
        seconds,
        index,
    })
}

/// One element of a WebM: its name, and where its content lies in `data`. One that
/// was recorded live can have no size: then it goes up to the end.
fn elements(data: &[u8]) -> impl Iterator<Item = (u64, Range<usize>)> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || {
        let wide = data.get(at)?.leading_zeros() as usize + 1;
        let name = (wide <= 4).then(|| number(data, at, wide))??;
        let from = at + wide;
        let wide = data.get(from)?.leading_zeros() as usize + 1;
        let size = (wide <= 8).then(|| number(data, from, wide))??;
        let most = (1 << (7 * wide)) - 1;
        let (from, size) = (from + wide, size & most);
        let end = match size == most {
            true => data.len(),
            false => from.checked_add(usize::try_from(size).ok()?)?,
        };
        let inside = (end <= data.len()).then_some(from..end)?;
        at = end;
        Some((name, inside))
    })
}

fn element(data: &[u8], name: u64) -> Option<&[u8]> {
    let (_, found) = elements(data).find(|(one, _)| *one == name)?;
    data.get(found)
}

const DOCTYPE: u64 = 0x4282;
const SEGMENT: u64 = 0x1853_8067;
const INFO: u64 = 0x1549_a966;
const TRACKS: u64 = 0x1654_ae6b;
const TRACK: u64 = 0xae;
const CLUSTER: u64 = 0x1f43_b675;

fn webm(data: &[u8]) -> Result<Film, Why> {
    let mut parts = elements(data);
    let (_, head) = parts.next().ok_or(Why::Broken)?;
    if element(&data[head], DOCTYPE).map(plain) != Some(b"webm") {
        return Err(Why::Kind);
    }
    let segment = parts.find(|(name, _)| *name == SEGMENT);
    let segment = &data[segment.ok_or(Why::Broken)?.1];
    let tracks = element(segment, TRACKS).ok_or(Why::Broken)?;
    let whole = |found: &[u8]| number(found, 0, found.len().min(8));
    let track = elements(tracks)
        .filter(|(name, _)| *name == TRACK)
        .map(|(_, track)| &tracks[track])
        .find(|track| element(track, 0x83).and_then(whole) == Some(1))
        .ok_or(Why::Kind)?;
    let codec = element(track, 0x86).map(plain).ok_or(Why::Broken)?;
    if ![&b"V_VP8"[..], b"V_VP9"].contains(&codec) {
        return Err(Why::Kind);
    }
    let lane = element(track, 0xd7).and_then(whole).ok_or(Why::Broken)?;
    let first = first_frame(segment, lane).ok_or(Why::Broken)?;
    // VP9 says first which colours it has. ffmpeg makes 4:4:4 of pictures here too.
    if codec == b"V_VP9" && first & 0xf0 != 0x80 {
        return Err(Why::Kind);
    }
    let side = |name| {
        let found = element(element(track, 0xe0)?, name).and_then(whole)?;
        u32::try_from(found).ok()
    };
    let (width, height) = side(0xb0).zip(side(0xba)).ok_or(Why::Broken)?;
    let seconds = element(segment, INFO).and_then(|info| {
        let long = element(info, 0x4489)?;
        let long = match long.len() {
            4 => f32::from_be_bytes(long.try_into().ok()?).into(),
            _ => f64::from_be_bytes(long.try_into().ok()?),
        };
        let scale = element(info, 0x002a_d7b1).and_then(whole);
        let long = long * scale.unwrap_or(1_000_000) as f64 / 1e9;
        (long > 0.0 && long < 1e6).then_some(long as u64)
    });
    Ok(Film {
        kind: WEBM,
        width,
        height,
        seconds,
        index: 0..1, // It stands before the first frame.
    })
}

/// How the first frame of a track begins.
fn first_frame(segment: &[u8], lane: u64) -> Option<u8> {
    let clusters = elements(segment).filter(|(name, _)| *name == CLUSTER);
    clusters
        .flat_map(|(_, cluster)| {
            let cluster = &segment[cluster];
            elements(cluster).filter_map(move |(name, block)| match name {
                0xa3 => cluster.get(block),
                0xa0 => element(&cluster[block], 0xa1),
                _ => None,
            })
        })
        .find_map(|block| {
            let wide = block.first()?.leading_zeros() as usize + 1;
            let of = (wide <= 8).then(|| number(block, 0, wide))??;
            // Its time and its marks are between its track and the frame.
            let frame = block.get(wide + 3)?;
            (of & ((1 << (7 * wide)) - 1) == lane).then_some(*frame)
        })
}

/// Its words may be filled up with zeros.
fn plain(found: &[u8]) -> &[u8] {
    found.split(|byte| *byte == 0).next().unwrap_or_default()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn atom(name: &[u8; 4], inside: &[u8]) -> Vec<u8> {
        let size = (inside.len() as u32 + 8).to_be_bytes();
        [&size, &name[..], inside].concat()
    }

    /// As much of an MP4 as is read here, its index at the end as ffmpeg leaves it.
    fn mp4_of(codec: &[u8; 4], profile: u8, turned: bool, filling: usize) -> Vec<u8> {
        let mut sample = vec![0; 78];
        sample[24..28].copy_from_slice(&[2, 128, 1, 104]); // 640 x 360
        sample.extend(atom(b"avcC", &[1, profile, 0, 31]));
        let table = [&[0, 0, 0, 0, 0, 0, 0, 1][..], &atom(codec, &sample)].concat();
        let mut head = vec![0; 84];
        head[if turned { 45 } else { 41 }] = 1;
        let handler = |kind: &[u8]| atom(b"hdlr", &[&[0; 8], kind, &[0; 12]].concat());
        let stored = atom(b"minf", &atom(b"stbl", &atom(b"stsd", &table)));
        let media = atom(b"mdia", &[handler(b"vide"), stored].concat());
        let sound = atom(b"trak", &atom(b"mdia", &handler(b"soun")));
        let track = atom(b"trak", &[atom(b"tkhd", &head), media].concat());
        let mut clock = vec![0; 100];
        clock[12..20].copy_from_slice(&[0, 0, 3, 232, 0, 0, 48, 212]); // 12,500 of 1,000
        let moov = [atom(b"mvhd", &clock), sound, track].concat();
        let kind = atom(b"ftyp", b"isom\0\0\0\0isomavc1");
        [kind, atom(b"mdat", &vec![7; filling]), atom(b"moov", &moov)].concat()
    }

    pub fn mp4_with(filling: usize) -> Vec<u8> {
        mp4_of(b"avc1", 100, false, filling)
    }

    fn part(name: &[u8], inside: &[u8]) -> Vec<u8> {
        let size = (1 << 56 | inside.len() as u64).to_be_bytes();
        [name, &size, inside].concat()
    }

    /// `first` is how its first frame begins.
    fn webm_of(kind: &[u8], codec: &[u8], first: u8, live: bool) -> Vec<u8> {
        let sides = [part(&[0xb0], &[3, 32]), part(&[0xba], &[1, 194])].concat();
        let sound = [part(&[0xd7], &[1]), part(&[0x83], &[2])].concat();
        let sound = part(&[0xae], &sound);
        let track = [
            part(&[0xd7], &[2]),
            part(&[0x83], &[1]),
            part(&[0x86], codec),
            part(&[0xe0], &sides),
        ];
        let tracks = [sound, part(&[0xae], &track.concat())].concat();
        let long = part(&[0x44, 0x89], &3_440f64.to_be_bytes());
        let info = part(&[0x15, 0x49, 0xa9, 0x66], if live { &[] } else { &long });
        let heard = part(&[0xa3], &[0x81, 0, 0, 0x80, 0xff]);
        let seen = [0x82, 0, 0, 0x80, first];
        let seen = match live {
            true => part(&[0xa3], &seen),
            false => part(&[0xa0], &part(&[0xa1], &seen)),
        };
        let cluster = [part(&[0xe7], &[0]), heard, seen].concat();
        let inside = [
            info,
            part(&[0x16, 0x54, 0xae, 0x6b], &tracks),
            part(&[0x1f, 0x43, 0xb6, 0x75], &cluster),
            vec![0x1f, 0x43],
        ]
        .concat();
        let head = part(&[0x1a, 0x45, 0xdf, 0xa3], &part(&[0x42, 0x82], kind));
        let segment = match live {
            true => [&[0x18, 0x53, 0x80, 0x67, 0xff][..], &inside].concat(),
            false => part(&[0x18, 0x53, 0x80, 0x67], &inside),
        };
        [head, segment].concat()
    }

    #[test]
    fn a_video_says_how_large_and_how_long_it_is() {
        let data = mp4_with(1_000);
        let found = read(&data).unwrap();
        assert_eq!((found.width, found.height), (640, 360));
        assert_eq!((found.kind, found.seconds), (MP4, Some(12)));
        assert_eq!(found.index, 1_032 + 8..data.len());
        // One that a phone recorded upright.
        let found = read(&mp4_of(b"avc1", 77, true, 0)).unwrap();
        assert_eq!((found.width, found.height), (360, 640));
        for (live, seconds) in [(false, Some(3)), (true, None)] {
            let found = read(&webm_of(b"webm", b"V_VP8", 0x30, live)).unwrap();
            assert_eq!((found.width, found.height), (800, 450));
            assert_eq!((found.kind, found.seconds), (WEBM, seconds));
        }
    }

    #[test]
    fn what_does_not_play_everywhere_is_refused() {
        for other in [
            mp4_of(b"hvc1", 100, false, 0),
            mp4_of(b"avc1", 244, false, 0), // 4:4:4, which ffmpeg makes of pictures.
            webm_of(b"matroska", b"V_VP9", 0x82, false),
            webm_of(b"webm", b"V_AV1", 0x82, false),
            webm_of(b"webm", b"V_VP9", 0xa2, false), // 4:4:4 here.
            webm_of(b"webm", b"V_VP9", 0x92, true),  // Ten bits for a colour.
        ] {
            assert!(is(&other));
            assert_eq!(read(&other), Err(Why::Kind));
        }
        for none in [
            &b"\x89PNG\r\n\x1a\n\0\0\0\0"[..],
            b"\0\0\0\x1cftypavif",
            b"GIF89a",
            b"",
        ] {
            assert!(!is(none));
        }
    }

    /// A file can say anything: the answer is a film within the limits or a refusal.
    #[test]
    fn nothing_that_a_file_says_stops_the_reader() {
        for good in [
            mp4_with(40),
            webm_of(b"webm", b"V_VP9", 0x82, false),
            webm_of(b"webm", b"V_VP8", 0x30, true),
        ] {
            assert!(read(&good).is_ok());
            for at in 0..good.len() {
                let _ = read(&good[..at]);
                for byte in [0, 1, 0x7f, 0x80, 0xff] {
                    let mut bad = good.clone();
                    bad[at] = byte;
                    if let Ok(film) = read(&bad) {
                        assert!(film.width <= SIDE && film.index.end <= bad.len());
                    }
                }
            }
        }
    }
}
