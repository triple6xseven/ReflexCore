//! Single-use visual change scoring. Five pairs of 96x96 RGB crops on stdin.
//! No window access, file paths, text prompt, coordinate output or input authority.
use super::clip::{unit, Package, Pixels};
use std::io::{self, Read};

const SIDE: u32 = 96;
const RGB: usize = SIDE as usize * SIDE as usize * 3;
const AREAS: usize = 5;
const INVALID: &str = "Invalid sector sample";

fn difference(a: &[f32], b: &[f32]) -> Result<u16, &'static str> {
    if !unit(a) || !unit(b) {
        return Err(INVALID);
    }
    let similarity = a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    Ok(((1.0 - similarity.clamp(-1., 1.)) * 10000.).round() as u16)
}

fn score(
    mut source: impl Read,
    mut encode: impl FnMut(&Pixels) -> Result<Vec<f32>, &'static str>,
) -> crate::Result<[u16; AREAS]> {
    let mut packet = vec![0u8; 4 + 2 * RGB * AREAS];
    source.read_exact(&mut packet)?;
    if &packet[..4] != b"VSC1" || source.read(&mut [0u8])? != 0 {
        return Err(INVALID.into());
    }
    let mut output = [0; AREAS];
    for (pair, result) in packet[4..].chunks_exact(RGB * 2).zip(&mut output) {
        let (a, b) = pair.split_at(RGB);
        let before = encode(&Pixels::center_rgb(SIDE, SIDE, false, a).ok_or(INVALID)?)?;
        let after = encode(&Pixels::center_rgb(SIDE, SIDE, false, b).ok_or(INVALID)?)?;
        *result = difference(&before, &after)?;
    }
    Ok(output)
}

fn compare(source: impl Read) -> crate::Result<[u16; AREAS]> {
    // Defer opening the installed model until the entire request is valid.
    let mut model = None;
    let scores = score(source, |crop| {
        if model.is_none() {
            model = Some(Package::open(|| Ok(()))?);
        }
        model.as_mut().ok_or(INVALID)?.image(crop, || Ok(()))
    })?;
    model.as_ref().ok_or(INVALID)?.recheck()?;
    Ok(scores)
}

pub(crate) fn run() -> crate::Result<()> {
    let [a, b, c, d, e] = compare(io::stdin().lock())?;
    println!("VSC1 {a} {b} {c} {d} {e}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the installed, pinned local CLIP package on Windows"]
    fn installed_encoder_ranks_the_changed_region() {
        let mut bytes = vec![0u8; 4 + 2 * RGB * AREAS];
        bytes[..4].copy_from_slice(b"VSC1");
        bytes[4 + 3 * RGB..4 + 4 * RGB].fill(255);
        let start = std::time::Instant::now();
        let scores = compare(&bytes[..]).unwrap();
        println!("Local crop comparison: {scores:?}, {:?}", start.elapsed());
        assert!(scores[1] > 0);
        assert!(scores.iter().enumerate().all(|(i, v)| i == 1 || *v == 0));
    }

    #[test]
    fn only_a_complete_ordered_packet_reaches_the_encoder() {
        let mut bytes = vec![0u8; 4 + 2 * RGB * AREAS];
        bytes[..4].copy_from_slice(b"VSC1");
        assert!(score(&bytes[1..], |_| panic!()).is_err());
        bytes.push(0);
        assert!(score(&bytes[..], |_| panic!()).is_err());
        bytes.pop();
        let mut call = 0;
        let scores = score(&bytes[..], |_| {
            let mut v = vec![0.; 512];
            v[usize::from(call == 5)] = 1.;
            call += 1;
            Ok(v)
        })
        .unwrap();
        assert_eq!(call, 10);
        assert_eq!(scores, [0, 0, 10000, 0, 0]);
        assert!(difference(&[f32::NAN; 512], &[0.; 512]).is_err());
    }
}
