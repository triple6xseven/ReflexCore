//! A small x and a compact number can look like one word to Windows OCR.
//! Re-space an existing blank column in one tracked slot. No replacement
//! character, dictionary or previous count supplies the new value.
use super::super::{Geometry, OcrEngine, Reading};
use super::{Label, Packet, Study};
use std::time::Instant;

const PAD: u32 = 5;
const SPACE: u32 = 4;

fn ambiguous(w: &Label, height: u32) -> bool {
    w.top * 540 >= 440 * height
        && w.bottom * 540 <= 529 * height
        && (10..=30).contains(&(w.bottom - w.top))
        && w.text.strip_prefix(['x', 'X', '×']).is_some_and(|tail| {
            (2..=3).contains(&tail.len()) && tail.bytes().all(|c| matches!(c, b'I' | b'O' | b'l'))
        })
}

// Require one continuous group of ink per character. Avoid mistaking a
// thin letter stem or a wide round letter for a digit on the focused read.
fn separate(w: &Label, pixels: &[u8], width: u32) -> Option<(Geometry, Vec<u8>, u32)> {
    let h = w.bottom - w.top;
    let stride = width as usize * 4;
    let columns = (w.left - 2..w.right + 2).filter(|&x| {
        (w.top..w.bottom).any(|y| {
            let at = y as usize * stride + x as usize * 4;
            pixels[at..at + 3].iter().all(|&b| b >= 180)
        })
    });
    let mut runs: Vec<(u32, u32)> = Vec::with_capacity(4);
    for x in columns {
        if let Some((_, end)) = runs.last_mut().filter(|(_, end)| *end == x) {
            *end += 1;
        } else if runs.len() < 4 {
            runs.push((x, x + 1));
        } else {
            return None;
        }
    }
    if !(3..=4).contains(&runs.len())
        || runs.len() != w.text.chars().count()
        || runs[0].0.abs_diff(w.left) > 1
        || runs.last()?.1.abs_diff(w.right) > 1
        || runs[1].0 - runs[0].1 < 2
        || runs
            .iter()
            .any(|&(a, b)| (b - a) * 4 < h || (b - a) * 6 > 5 * h)
    {
        return None;
    }
    let cut = runs[0].1 + 1;
    let start = w.left - PAD;
    let size = Geometry {
        width: w.right - start + PAD + SPACE,
        height: h + 2 * PAD,
    };
    let mut crop = Vec::with_capacity((size.width * size.height * 4) as usize);
    for row in pixels
        .chunks_exact(stride)
        .skip((w.top - PAD) as usize)
        .take(size.height as usize)
    {
        crop.extend_from_slice(&row[(start * 4) as usize..(cut * 4) as usize]);
        crop.extend_from_slice(&[0; SPACE as usize * 4]);
        crop.extend_from_slice(&row[(cut * 4) as usize..((w.right + PAD) * 4) as usize]);
    }
    Some((size, crop, cut - start))
}

fn agree(words: &[Label], size: Geometry, split: u32, length: usize) -> Option<String> {
    let [prefix, digits] = words else { return None };
    if !matches!(prefix.text.as_str(), "x" | "X" | "×")
        || digits.text.len() != length
        || digits.text.starts_with('0')
        || !digits.text.bytes().all(|b| b.is_ascii_digit())
        || prefix.left.abs_diff(PAD) > 2
        || prefix.right.abs_diff(split) > 2
        || digits.left < split + SPACE
        || digits.left > split + SPACE + PAD
        || digits.right.abs_diff(size.width - PAD) > 2
        || digits.top.abs_diff(PAD) > 2
        || digits.bottom.abs_diff(size.height - PAD) > 2
        || prefix.bottom.abs_diff(digits.bottom) > 2
        || prefix.top < digits.top.saturating_sub(2)
        || prefix.top >= digits.bottom
    {
        return None;
    }
    Some(format!("{}{}", prefix.text, digits.text))
}

impl Study {
    pub(in super::super) fn read_counter(
        &self,
        engine: &OcrEngine,
        packet: Packet,
        pixels: &[u8],
        reading: &mut Reading,
    ) {
        let start = Instant::now();
        let size = packet.size;
        let words = &reading.labels;
        let mut candidates = words
            .iter()
            .enumerate()
            .filter(|(_, l)| ambiguous(l, size.height));
        let Some((i, word)) = candidates.next() else {
            return;
        };
        if candidates.next().is_some()
            || !self.progress.tracking()
            || !["battle", "ends"].iter().all(|text| {
                words
                    .iter()
                    .any(|w| w.top * 5 < size.height * 2 && w.text.eq_ignore_ascii_case(text))
            })
        {
            return;
        }
        let Some((left, right)) = self.slots.recent_slot(packet, pixels, word, PAD) else {
            return;
        };
        if words.iter().enumerate().any(|(j, other)| {
            j != i
                && other.left < right
                && other.right > left
                && other.bottom * 540 >= 440 * size.height
        }) {
            return;
        }
        let length = word.text.chars().count() - 1;
        let Some((raster, crop, cut)) = separate(word, pixels, size.width) else {
            return;
        };
        let Some(read) = reading.focused(engine, raster, crop, start) else {
            return;
        };
        if let Some(text) = agree(&read, raster, cut, length) {
            // Keep the original box. Normal two-frame confirmation, strip
            // measurement, companion and HUD checks still apply.
            reading.labels[i].text = text;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, left: u32, right: u32) -> Label {
        Label {
            text: text.into(),
            left,
            right,
            top: 5,
            bottom: 18,
        }
    }

    #[test]
    fn spacing_requires_separate_digit_sized_marks_and_preserves_every_ink_pixel() {
        let w = word("XIO", 5, 36);
        let mut pixels = vec![0u8; 41 * 23 * 4];
        let paint = |data: &mut [u8], left: usize, right: usize, value| {
            for y in 5..18 {
                data[4 * (y * 41 + left)..4 * (y * 41 + right)].fill(value);
            }
        };
        paint(&mut pixels, 5, 14, 255);
        paint(&mut pixels, 17, 22, 255);
        paint(&mut pixels, 27, 36, 255);
        let (size, crop, cut) = separate(&w, &pixels, 41).unwrap();
        assert_eq!((size.width, size.height, cut), (45, 23, 15));
        for (src, row) in pixels.chunks_exact(41 * 4).zip(crop.chunks_exact(45 * 4)) {
            assert_eq!(src[..15 * 4], row[..15 * 4]);
            assert_eq!(src[15 * 4..], row[19 * 4..]);
        }
        paint(&mut pixels, 19, 22, 0); // narrow I
        assert!(separate(&w, &pixels, 41).is_none());
        paint(&mut pixels, 19, 22, 255);
        paint(&mut pixels, 24, 27, 255); // wide O
        assert!(separate(&w, &pixels, 41).is_none());
        paint(&mut pixels, 24, 27, 0);
        paint(&mut pixels, 14, 17, 255); // merged marks
        assert!(separate(&w, &pixels, 41).is_none());
    }

    #[test]
    fn a_guess_from_letters_is_never_an_observation() {
        let size = Geometry {
            width: 45,
            height: 23,
        };
        let mut source = word("XIO", 113, 144);
        source.top += 483;
        source.bottom += 483;
        assert!(ambiguous(&source, 540));
        for text in ["x10", "x1O", "xO", "IO", "XIII1", "x:", "x4.0"] {
            source.text = text.into();
            assert!(!ambiguous(&source, 540));
        }
        let read = |tail, right| agree(&[word("x", 5, 14), word(tail, 21, right)], size, 15, 2);
        assert_eq!(read("10", 40).as_deref(), Some("x10"));
        for text in ["10%", "010", "IO", "1O", "1", "00", " 1", ""] {
            assert!(read(text, 40).is_none());
        }
        assert!(read("10", 33).is_none());
        assert!(agree(&[word("XIO", 5, 40)], size, 15, 2).is_none());
        assert!(agree(
            &[word("x", 5, 14), word("10", 21, 40), word("1", 40, 44)],
            size,
            15,
            2
        )
        .is_none());
    }
}
