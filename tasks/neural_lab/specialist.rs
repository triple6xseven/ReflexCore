// Standalone lab classifier. The caller supplies the qualified artifact hash and width.
use sha2::{Digest, Sha256};
use std::{env, fs};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = env::args().skip(1).collect();
    if a.len() != 4 || a[3].len() > 1024 {
        return Err("expected checkpoint, hash, width and phrase".into());
    }
    let k: usize = a[2].parse()?;
    if ![4, 12].contains(&k) || fs::metadata(&a[0])?.len() != (8 + 131 * k * 4) as u64 {
        return Err("incompatible dimensions".into());
    }
    let data = fs::read(&a[0])?;
    if format!("{:x}", Sha256::digest(&data)) != a[1]
        || &data[..4] != b"RNS1"
        || u32::from_le_bytes(data[4..8].try_into()?) as usize != k
    {
        return Err("checkpoint identity mismatch".into());
    }
    let weights: Vec<_> = data[8..]
        .chunks_exact(4)
        .map(|p| f32::from_le_bytes(p.try_into().unwrap()))
        .collect();
    if !weights.iter().all(|w| w.is_finite()) {
        return Err("nonfinite weights".into());
    }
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
