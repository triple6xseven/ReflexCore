// Standalone lab classifier. The caller supplies the qualified artifact hash and width.
use sha2::{Digest, Sha256};
use std::{env, fs::File, io::Read};

fn checkpoint(input: impl Read, hash: &str, width: usize) -> Result<Vec<f32>, &'static str> {
    if !matches!(width, 4 | 12) {
        return Err("unsupported specialist width");
    }
    let size = 8 + 131 * width * 4;
    let mut data = Vec::with_capacity(size + 1);
    input
        .take((size + 1) as u64)
        .read_to_end(&mut data)
        .map_err(|_| "checkpoint read failed")?;
    if data.len() != size
        || &data[..4] != b"RNS1"
        || data[4..8] != (width as u32).to_le_bytes()
        || format!("{:x}", Sha256::digest(&data)) != hash
    {
        return Err("checkpoint identity mismatch");
    }
    let weights: Vec<_> = data[8..]
        .chunks_exact(4)
        .map(|p| f32::from_le_bytes(p.try_into().unwrap()))
        .collect();
    if weights.iter().any(|w| !w.is_finite()) {
        return Err("nonfinite weights");
    }
    Ok(weights)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = env::args().skip(1).take(5).collect();
    if a.len() != 4 || a[3].len() > 1024 || a[1].len() != 64 {
        return Err("expected checkpoint, hash, width and phrase".into());
    }
    let k: usize = a[2].parse()?;
    let weights = checkpoint(File::open(&a[0])?, &a[1], k)?;
    let mut x = [0f32; 128];
    for word in a[3].to_lowercase().split_whitespace() {
        let chars: Vec<_> = word.chars().collect();
        for i in 0..chars.len() {
            let gram: String = chars[i..(i + 3).min(chars.len())].iter().collect();
            let hash = gram
                .bytes()
                .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
            x[(hash % 128) as usize] += 1.;
        }
    }
    let norm = x.iter().map(|z| z * z).sum::<f32>().sqrt().max(1.);
    let mut scores = [0f32; 3];
    for h in 0..k {
        let activation = x
            .iter()
            .enumerate()
            .map(|(i, f)| f * weights[i * k + h] / norm)
            .sum::<f32>()
            .tanh();
        for (c, s) in scores.iter_mut().enumerate() {
            *s += activation * weights[128 * k + 3 * h + c]
        }
    }
    let best = (0..3)
        .reduce(|a, b| if scores[b] > scores[a] { b } else { a })
        .unwrap();
    println!("{}", ["inspect", "copy", "refuse"][best]);
    Ok(())
}

#[test]
fn checkpoint_uses_only_one_bounded_read_and_checks_the_same_bytes() {
    let hash = |blob: &[u8]| format!("{:x}", Sha256::digest(blob));
    for width in [4usize, 12] {
        let mut blob = vec![0u8; 8 + 131 * width * 4];
        blob[..4].copy_from_slice(b"RNS1");
        blob[4..8].copy_from_slice(&(width as u32).to_le_bytes());
        let digest = hash(&blob);
        assert_eq!(
            checkpoint(&blob[..], &digest, width).unwrap().len(),
            131 * width
        );
        assert!(checkpoint(&blob[..], &digest, 8).is_err());
        assert!(checkpoint(&blob[..3], &hash(&blob[..3]), width).is_err());
        blob[8] = 1;
        assert!(checkpoint(&blob[..], &digest, width).is_err());
        blob[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(checkpoint(&blob[..], &hash(&blob), width).is_err());
        blob.extend([0u8; 256]);
        let mut source = &blob[..];
        assert!(checkpoint(&mut source, &hash(&blob), width).is_err());
        assert_eq!(source.len(), 255);
    }
}
