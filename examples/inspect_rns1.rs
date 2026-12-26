// Offline inspection of the legacy RNS1 ledger from #37.
// cargo run --locked --example inspect_rns1 -- <file> <sha256> <4|12>
// Identity comes from an existing receipt. Inspection never admits a model.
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
    let mut args = env::args_os().skip(1);
    let usage = "expected checkpoint path, lowercase SHA-256 and width (4 or 12)";
    let path = args.next().ok_or(usage)?;
    let hash = args.next().ok_or(usage)?;
    let hash = hash.to_str().ok_or(usage)?;
    let width = match args.next().as_deref().and_then(|v| v.to_str()) {
        Some("4") => 4,
        Some("12") => 12,
        _ => return Err(usage.into()),
    };
    if args.next().is_some()
        || hash.len() != 64
        || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(usage.into());
    }
    if !std::fs::symlink_metadata(&path)?.is_file() {
        return Err("expected a regular file".into());
    }
    let count = checkpoint(File::open(path)?, hash, width)?.len();
    println!("RNS1 width={width} finite_weights={count} digest=matched");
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
