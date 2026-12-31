//! A picture made fit to send: decoded from what the file really holds, made
//! small enough, and written anew. So nothing of the file itself goes out: no
//! place where a photo was taken, no part that was cropped away, no second
//! frame. A broken file fails here and not in a reader's browser.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::imageops::{FilterType as Smooth, resize, thumbnail};
use image::metadata::Orientation;
use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits,
    RgbImage,
};

/// The largest file that is looked at, and the most pixels it may unpack to.
pub const FILE_BYTES: u64 = 20 * 1024 * 1024;
const PIXELS: u64 = 40_000_000;
const UNPACKED: u64 = 400 * 1024 * 1024;
/// The longest side and the largest size of a picture in a chat. A reader
/// takes no more either: what is too large for a model stops its session.
pub const SIDE: u32 = 2048;
pub const BYTES: usize = 3584 * 1024;
/// Hard to tell from the original, at a fifth of its size.
const QUALITY: u8 = 88;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// None of the kinds that are sent, whatever its name says.
    Kind,
    Broken,
    /// More pixels than are unpacked.
    Large,
}

#[derive(Debug)]
pub struct Made {
    pub data: Vec<u8>,
    pub kind: &'static str,
    pub width: u32,
    pub height: u32,
}

/// What a file is by its first bytes.
fn format(file: &[u8]) -> Option<ImageFormat> {
    use ImageFormat::{Gif, Jpeg, Png, WebP};
    let found = image::guess_format(file).ok();
    found.filter(|one| matches!(one, Png | Jpeg | WebP | Gif))
}

fn sent_as(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Jpeg => "image/jpeg",
        _ => "image/png",
    }
}

fn size(file: &[u8], format: ImageFormat) -> Option<(u32, u32)> {
    let reader = ImageReader::with_format(Cursor::new(file), format);
    reader.into_dimensions().ok()
}

/// Whether `data` is the picture that its message describes.
pub fn is(data: &[u8], kind: &str, width: u32, height: u32) -> bool {
    use ImageFormat::{Jpeg, Png};
    let found = format(data).filter(|one| matches!(one, Png | Jpeg) && sent_as(*one) == kind);
    found.and_then(|found| size(data, found)) == Some((width, height))
}

pub fn make(file: &[u8]) -> Result<Made, Why> {
    within(file, SIDE, BYTES)
}

/// Its width and height, for one that is not too large to be unpacked. The rest of the
/// file is not looked at yet.
pub fn measured(file: &[u8]) -> Option<(u32, u32)> {
    let (width, height) = size(file, format(file)?)?;
    let fits = u64::from(width) * u64::from(height) <= PIXELS;
    (fits && width > 0 && height > 0).then_some((width, height))
}

/// The same with no side longer than `side` and no more than `bytes`.
pub fn within(file: &[u8], side: u32, bytes: usize) -> Result<Made, Why> {
    let format = format(file).ok_or(Why::Kind)?;
    let (width, height) = size(file, format).ok_or(Why::Broken)?;
    if u64::from(width) * u64::from(height) > PIXELS {
        return Err(Why::Large);
    }
    let mut picture = shrunk(unpacked(file, format).ok_or(Why::Broken)?, side);
    loop {
        let found = [ImageFormat::Png, ImageFormat::Jpeg]
            .into_iter()
            // A photo as PNG is many times its size, for nothing.
            .filter(|one| *one == ImageFormat::Jpeg || format != ImageFormat::Jpeg)
            .map(|one| (sent_as(one), written(&picture, one)))
            .find(|(_, data)| data.len() <= bytes);
        let (width, height) = picture.dimensions();
        if let Some((kind, data)) = found {
            return Ok(Made {
                data,
                kind,
                width,
                height,
            });
        }
        let longest = width.max(height);
        if longest <= 1 {
            return Err(Why::Large); // It gets no smaller.
        }
        picture = shrunk(picture, longest * 3 / 4);
    }
}

/// The first frame as it is meant to be seen: turned upright, and on white
/// where it is transparent, so that everybody sees the same and nothing stays
/// hidden under what is not shown.
fn unpacked(file: &[u8], format: ImageFormat) -> Option<RgbImage> {
    let mut reader = ImageReader::with_format(Cursor::new(file), format);
    let mut limits = Limits::default();
    limits.max_alloc = Some(UNPACKED);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let turned = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(turned);
    if !picture.color().has_alpha() {
        return Some(picture.into_rgb8());
    }
    let picture = picture.into_rgba8();
    Some(RgbImage::from_fn(
        picture.width(),
        picture.height(),
        |x, y| {
            let [colours @ .., alpha] = picture.get_pixel(x, y).0;
            let alpha = u16::from(alpha);
            let over = |one: u8| (u16::from(one) * alpha + 255 * (255 - alpha) + 127) / 255;
            image::Rgb(colours.map(|one| over(one) as u8))
        },
    ))
}

/// No side longer than `most`.
fn shrunk(picture: RgbImage, most: u32) -> RgbImage {
    let (width, height) = picture.dimensions();
    let longest = width.max(height);
    if longest <= most {
        return picture;
    }
    let to = |side: u32, most: u32| {
        let scaled = u64::from(side) * u64::from(most) / u64::from(longest);
        (scaled as u32).max(1)
    };
    // A very large one goes most of the way at once: the finer way needs
    // twenty times its memory.
    let near = most * 2;
    let picture = match longest > near {
        true => thumbnail(&picture, to(width, near), to(height, near)),
        false => picture,
    };
    resize(
        &picture,
        to(width, most),
        to(height, most),
        Smooth::CatmullRom,
    )
}

fn written(picture: &RgbImage, format: ImageFormat) -> Vec<u8> {
    let (width, height) = picture.dimensions();
    let mut data = Vec::new();
    let colours = ExtendedColorType::Rgb8;
    let done = match format {
        ImageFormat::Jpeg => JpegEncoder::new_with_quality(&mut data, QUALITY)
            .write_image(picture, width, height, colours),
        _ => {
            PngEncoder::new_with_quality(&mut data, CompressionType::Default, FilterType::Adaptive)
                .write_image(picture, width, height, colours)
        }
    };
    done.expect("a small picture is written to memory");
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, Rgba, RgbaImage};

    fn of(width: u32, height: u32) -> RgbImage {
        RgbImage::from_fn(width, height, |x, y| {
            Rgb([(x * 7) as u8, (y * 11) as u8, (x ^ y) as u8])
        })
    }

    fn file(picture: impl Into<DynamicImage>, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        picture.into().write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    fn opened(made: &Made) -> RgbImage {
        assert!(is(&made.data, made.kind, made.width, made.height));
        image::load_from_memory(&made.data).unwrap().into_rgb8()
    }

    /// The JPEG with one more segment behind its start.
    fn with_segment(jpeg: &[u8], mark: u8, body: &[u8]) -> Vec<u8> {
        let length = u16::try_from(body.len() + 2).unwrap().to_be_bytes();
        [&jpeg[..2], &[0xff, mark], &length, body, &jpeg[2..]].concat()
    }

    #[test]
    fn a_picture_stays_what_it_shows_in_the_kind_it_was() {
        for format in [ImageFormat::Png, ImageFormat::WebP] {
            let made = make(&file(of(60, 40), format)).unwrap();
            assert_eq!((made.kind, made.width, made.height), ("image/png", 60, 40));
            assert_eq!(opened(&made), of(60, 40));
        }
        let made = make(&file(of(60, 40), ImageFormat::Jpeg)).unwrap();
        assert_eq!(made.kind, "image/jpeg");
        opened(&made);
        let made = make(&file(of(60, 40), ImageFormat::Gif)).unwrap();
        assert_eq!(made.kind, "image/png");
        opened(&made);
    }

    #[test]
    fn what_is_too_large_becomes_smaller_until_it_fits() {
        let made = make(&file(of(2100, 40), ImageFormat::Png)).unwrap();
        assert_eq!((made.width, made.height), (2048, 39));
        // Both ways to make one smaller.
        for longest in [90, 500] {
            let png = file(of(3, longest), ImageFormat::Png);
            let made = within(&png, 50, BYTES).unwrap();
            assert_eq!((made.width, made.height), (1, 50));
        }
        // Noise cannot be packed: it goes out as a JPEG, and in the end smaller.
        let mut state = 7u32;
        let noise = RgbImage::from_fn(200, 200, |_, _| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            Rgb([(state >> 24) as u8, (state >> 16) as u8, (state >> 8) as u8])
        });
        let png = file(noise, ImageFormat::Png);
        let made = within(&png, SIDE, 80_000).unwrap();
        assert_eq!((made.kind, made.width), ("image/jpeg", 200));
        let made = within(&png, SIDE, 20_000).unwrap();
        assert!(made.data.len() <= 20_000 && made.width < 200);
        opened(&made);
        // One that fits in no size ends as well.
        assert_eq!(within(&png, SIDE, 10).unwrap_err(), Why::Large);
    }

    #[test]
    fn nothing_that_is_not_seen_goes_out() {
        let secret = b"52.5200 N 13.4050 E";
        let jpeg = with_segment(&file(of(30, 20), ImageFormat::Jpeg), 0xfe, secret);
        let mut png = file(of(30, 20), ImageFormat::Png);
        // What a cropped picture may still have behind its end.
        png.extend(secret);
        for file in [jpeg, png] {
            assert!(file.windows(secret.len()).any(|at| at == secret));
            let made = make(&file).unwrap();
            assert!(!made.data.windows(8).any(|at| at == &secret[..8]));
        }
        // Colours under transparent pixels, and half of one over white.
        let hidden = RgbaImage::from_fn(4, 1, |x, _| {
            Rgba([[9, 8, 7, 0], [0, 0, 0, 255], [0, 0, 0, 128], [255, 0, 0, 0]][x as usize])
        });
        let made = opened(&make(&file(hidden, ImageFormat::Png)).unwrap());
        let seen: Vec<u8> = made.pixels().map(|one| one.0[0]).collect();
        assert_eq!(seen, [255, 0, 127, 255]);
        assert_eq!(made.get_pixel(0, 0).0, [255; 3]);
    }

    #[test]
    fn a_photo_that_was_turned_stands_upright() {
        // Exif, big-endian, with one entry: orientation 6, a quarter to the right.
        let exif = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let jpeg = with_segment(&file(of(32, 16), ImageFormat::Jpeg), 0xe1, exif);
        let made = make(&jpeg).unwrap();
        assert_eq!((made.width, made.height), (16, 32));
        assert!(!made.data.windows(4).any(|at| at == b"Exif"));
    }

    #[test]
    fn what_is_no_picture_or_says_too_much_is_refused() {
        let why = |file: &[u8]| make(file).unwrap_err();
        let png = file(of(30, 20), ImageFormat::Png);
        for text in [
            &b""[..],
            b"hello",
            b"<svg xmlns='http://www.w3.org/2000/svg'/>",
            b"BM  ",
        ] {
            assert_eq!(why(text), Why::Kind);
        }
        assert_eq!(why(&png[..png.len() / 2]), Why::Broken);
        assert_eq!(why(&png[..12]), Why::Broken);
        // It says 100,000 pixels on each side, and its checksum agrees.
        let mut huge = png;
        for at in [16, 20] {
            huge[at..at + 4].copy_from_slice(&100_000u32.to_be_bytes());
        }
        let sum = crc(&huge[12..29]).to_be_bytes();
        huge[29..33].copy_from_slice(&sum);
        assert_eq!(why(&huge), Why::Large);
    }

    fn crc(data: &[u8]) -> u32 {
        !data.iter().fold(!0u32, |sum, byte| {
            (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
                (sum >> 1) ^ (0xedb8_8320 & (sum & 1).wrapping_neg())
            })
        })
    }

    /// A file comes from anywhere. Whatever is wrong in one, the answer is a
    /// picture within the limits or a refusal.
    #[test]
    fn a_damaged_file_never_does_more_than_fail() {
        let mut state = 0x2026_1230u32;
        let mut next = move |most: usize| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as usize % most
        };
        use ImageFormat::{Gif, Jpeg, Png, WebP};
        let mut shown = 0;
        for format in [Png, Jpeg, WebP, Gif] {
            let whole = file(of(23, 17), format);
            for _ in 0..1500 {
                let mut file = whole.clone();
                for _ in 0..=next(4) {
                    let at = next(file.len());
                    match next(4) {
                        0 => file.truncate(at.max(1)),
                        1 => file[at] = [0, 1, 0x7f, 0x80, 0xff][next(5)],
                        2 => {
                            let from = next(file.len());
                            let to = (from + next(16)).min(file.len());
                            let piece = file[from..to].to_vec();
                            file.splice(at..at, piece);
                        }
                        _ => file[at] ^= 1 << next(8),
                    }
                }
                if let Ok(made) = make(&file) {
                    shown += 1;
                    assert!(made.width.max(made.height) <= SIDE && made.data.len() <= BYTES);
                }
            }
        }
        // The damage has to get past the first look, or this proves little.
        assert!((600..5400).contains(&shown), "{shown} of 6000 were shown");
    }
}
