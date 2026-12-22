//! What a search looks at before it reads any text: one fingerprint for each
//! block of about 16,000 bytes of a turn's pieces. It is a Bloom filter of
//! every three bytes in a row that hold no white space, so a block that
//! holds a word always says so, and one that does not rarely does.
//!
//! A block is written once and never changed. Indexing a turn costs the same
//! however long its conversation is and whatever its text holds, which an
//! inverted index over the same words does not (§40.55).

/// A block closes at the first piece that brings it to this much text or to
/// this many different windows.
const BLOCK: usize = 16_000;
const WINDOWS: usize = 4_000;
/// Bits for each window, and the bytes a fingerprint takes at the least and,
/// so that its row fits one page, at the most.
const BITS: usize = 6;
const LEAST: usize = 8;
const MOST: usize = 6_000;
/// The windows of a word that a scan checks.
const CHECKED: usize = 8;
/// How İ is folded.
const DOTTED: &str = "i\u{307}";

/// A piece's place: its record, then its number in it.
type Place = (i32, i32);

/// The blocks of one turn, as columns to be written.
#[derive(Default)]
pub(super) struct Blocks {
    open: Option<(Place, Place)>,
    bytes: usize,
    seen: Vec<u32>,
    pub seqs: Vec<i32>,
    pub pieces: Vec<i32>,
    pub last_seqs: Vec<i32>,
    pub last_pieces: Vec<i32>,
    pub grams: Vec<Vec<u8>>,
}

impl Blocks {
    /// The turn's next piece.
    pub fn add(&mut self, seq: i32, piece: i32, folded: &str) {
        let first = self.open.map_or((seq, piece), |(first, _)| first);
        self.open = Some((first, (seq, piece)));
        self.bytes += folded.len();
        self.seen.extend(each(folded));
        // The turn search matches with the database's folding, which takes
        // İ for a plain i. Ours keeps its dot, so both spellings are held.
        if folded.contains(DOTTED) {
            self.seen.extend(each(&folded.replace(DOTTED, "i")));
        }
        self.seen.sort_unstable();
        self.seen.dedup();
        if self.bytes >= BLOCK || self.seen.len() >= WINDOWS {
            self.close();
        }
    }

    pub fn close(&mut self) {
        let Some((first, last)) = self.open.take() else {
            return;
        };
        self.seqs.push(first.0);
        self.pieces.push(first.1);
        self.last_seqs.push(last.0);
        self.last_pieces.push(last.1);
        self.grams.push(fingerprint(&self.seen));
        self.bytes = 0;
        self.seen.clear();
    }
}

fn each(text: &str) -> impl Iterator<Item = u32> {
    let space = |byte: &u8| matches!(byte, b'\t'..=b'\r' | b' ');
    text.as_bytes()
        .windows(3)
        .filter(move |window| !window.iter().any(space))
        .map(|window| u32::from_be_bytes([0, window[0], window[1], window[2]]))
}

/// The different windows of a folded word; none when it has under 3 bytes.
pub(in crate::postgres) fn windows(term: &str) -> Vec<u32> {
    let mut found: Vec<u32> = each(term).collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// Three numbers of 31 bits that place a window in a fingerprint of any
/// size. Stored fingerprints depend on them: they never change.
fn places(window: u32) -> [u32; 3] {
    let mut hash = u64::from(window).wrapping_add(0x9E37_79B9_7F4A_7C15);
    hash = (hash ^ (hash >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    hash = (hash ^ (hash >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    hash ^= hash >> 31;
    let (first, step) = (hash as u32, (hash >> 32) as u32 | 1);
    [0, 1, 2].map(|n| first.wrapping_add(step.wrapping_mul(n)) & 0x7FFF_FFFF)
}

/// The bits set for `windows`, in the order of Postgres's `get_bit`.
fn fingerprint(windows: &[u32]) -> Vec<u8> {
    let mut grams = vec![0_u8; (windows.len() * BITS).div_ceil(8).clamp(LEAST, MOST)];
    for place in windows.iter().flat_map(|window| places(*window)) {
        let bit = place as usize % (grams.len() * 8);
        grams[bit / 8] |= 1 << (bit % 8);
    }
    grams
}

/// The condition that block `b` can hold a word of these windows; `None` for
/// a word without any, which only its text can answer for. The statement
/// holds numbers of ours and nothing of the query's.
pub(in crate::postgres) fn held(windows: &[u32]) -> Option<String> {
    let checked = windows.len().min(CHECKED);
    let bits: Vec<String> = (0..checked)
        .map(|n| windows[n * windows.len() / checked])
        .flat_map(places)
        .map(|place| format!("get_bit(b.grams, mod({place}, 8 * octet_length(b.grams))) = 1"))
        .collect();
    (!bits.is_empty()).then(|| format!("({})", bits.join(" AND ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(pieces: &[&str]) -> Blocks {
        let mut blocks = Blocks::default();
        for (seq, piece) in (0..).zip(pieces) {
            blocks.add(seq, 0, piece);
        }
        blocks.close();
        blocks
    }

    fn holds(grams: &[u8], term: &str) -> bool {
        windows(term).into_iter().flat_map(places).all(|place| {
            let bit = place as usize % (grams.len() * 8);
            grams[bit / 8] & (1 << (bit % 8)) != 0
        })
    }

    #[test]
    fn a_block_that_holds_a_word_always_says_so() {
        let words: Vec<String> = (0..9_000).map(|n| format!("wörd{n}.日本/{n}")).collect();
        let pieces: Vec<String> = words.chunks(200).map(|some| some.join(" ")).collect();
        let blocks = of(&pieces.iter().map(String::as_str).collect::<Vec<_>>());
        assert!(blocks.grams.len() > 5);
        let mut wrong = 0;
        for (seq, words) in (0..).zip(words.chunks(200)) {
            for (at, grams) in blocks.grams.iter().enumerate() {
                let inside = blocks.seqs[at] <= seq && seq <= blocks.last_seqs[at];
                assert!(!inside || words.iter().all(|word| holds(grams, word)));
                wrong += usize::from(holds(grams, "absent-word"));
            }
        }
        assert_eq!(wrong, 0);
    }

    #[test]
    fn blocks_follow_each_other_and_close_by_size() {
        let piece = "some words of text ".repeat(200);
        let blocks = of(&[piece.as_str(); 11]);
        assert_eq!(blocks.seqs, [0, 5, 10]);
        assert_eq!(blocks.last_seqs, [4, 9, 10]);
        assert!(of(&[]).grams.is_empty());
        assert_eq!(of(&["ab"]).grams, [[0; LEAST]]);
    }

    #[test]
    fn a_fingerprint_fits_a_page_whatever_the_text_is() {
        // Every window differs: text no real language or code reaches.
        let mut seed = 7_u64;
        let noise: String = (0..60_000)
            .map(|_| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                char::from(b'!' + (seed >> 33) as u8 % 90)
            })
            .collect();
        let blocks = of(&[&noise, "word"]);
        assert_eq!(blocks.grams[0].len(), MOST);
        assert!(holds(&blocks.grams[0], &noise[30_000..30_050]));
        assert_eq!(blocks.grams[1].len(), LEAST);
    }

    #[test]
    fn a_word_is_checked_by_at_most_eight_windows_and_a_short_one_by_none() {
        assert_eq!(held(&windows("db")), None);
        assert!(windows("a b\tc\nd").is_empty());
        assert_eq!(windows("aaaa").len(), 1);
        assert_eq!(windows("日").len(), 1);
        let checks = |term: &str| held(&windows(term)).unwrap().matches("get_bit").count();
        assert_eq!((checks("err"), checks("thesis")), (3, 12));
        assert_eq!(checks("deserialize_any_statement_timeout"), 24);
    }

    #[test]
    fn stored_fingerprints_keep_their_meaning() {
        // From an independent Python program of the same rule.
        assert_eq!(
            places(0x746865),
            [2_094_255_746, 785_015_595, 1_623_259_092]
        );
    }
}
