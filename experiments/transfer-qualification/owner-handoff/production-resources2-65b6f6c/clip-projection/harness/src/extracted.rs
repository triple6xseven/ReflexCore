use std::{io::Read,fs::File,collections::HashMap};
type Checked<T>=Result<T,&'static str>;
const MISSING:&str="Subject matching unavailable. Install or repair the verified local image model.";
pub fn read_projection_before(reader:&mut impl Read)->Checked<Vec<f32>>{
    let bytes=1572984u64;
                let mut data = Vec::with_capacity(bytes as usize);
                reader.read_to_end(&mut data).map_err(|_| MISSING)?;
                if data.len() != 120 + 512 * 768 * 4 || data[..8] != 112u64.to_le_bytes() {
                    return Err(MISSING);
                }
                let projection = data[120..]
                    .chunks_exact(4)
                    .map(|p| f32::from_le_bytes([p[0], p[1], p[2], p[3]]))
                    .collect();

Ok(projection)
}
pub fn vocab_before(mut reader:impl Read)->Checked<HashMap<Box<str>,i64>>{
let mut vocab=String::new();
reader.read_to_string(&mut vocab).map_err(|_|MISSING)?;
        let vocab = vocab
            .lines()
            .enumerate()
            .map(|(i, w)| (Box::<str>::from(w), i as i64))
            .collect();
Ok(vocab)
}
pub fn read_projection(reader: &mut impl Read) -> Checked<Vec<f32>> {
    const FLOATS: usize = 512 * 768;
    let mut header = [0u8; 120];
    reader.read_exact(&mut header).map_err(|_| MISSING)?;
    if header[..8] != 112u64.to_le_bytes() {
        return Err(MISSING);
    }
    let mut projection = Vec::with_capacity(FLOATS);
    let mut block = [0u8; 32768];
    let mut left = FLOATS * 4;
    while left != 0 {
        let count = left.min(block.len());
        reader
            .read_exact(&mut block[..count])
            .map_err(|_| MISSING)?;
        projection.extend(
            block[..count]
                .chunks_exact(4)
                .map(|p| f32::from_le_bytes([p[0], p[1], p[2], p[3]])),
        );
        left -= count;
    }
    // Preserve the original read-to-EOF requirement without retaining any
    // extra payload. A transient interrupted read is retried like read_to_end.
    loop {
        match reader.read(&mut [0u8; 1]) {
            Ok(0) => break,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            _ => return Err(MISSING),
        }
    }
    Ok(projection)
}

pub fn read_vocab(reader: &mut impl Read) -> Checked<HashMap<Box<str>, i64>> {
    fn insert(bytes: &[u8], vocab: &mut HashMap<Box<str>, i64>, index: &mut i64) -> Checked<()> {
        for word in std::str::from_utf8(bytes).map_err(|_| MISSING)?.lines() {
            vocab.insert(Box::<str>::from(word), *index);
            *index += 1;
        }
        Ok(())
    }

    let mut vocab = HashMap::new();
    let mut index = 0i64;
    let mut block = [0u8; 32768];
    let mut carry = Vec::new();
    loop {
        let count = match reader.read(&mut block) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(MISSING),
        };
        let mut bytes = &block[..count];
        if !carry.is_empty() {
            if let Some(first) = bytes.iter().position(|&b| b == b'\n') {
                carry.extend_from_slice(&bytes[..=first]);
                insert(&carry, &mut vocab, &mut index)?;
                carry.clear();
                bytes = &bytes[first + 1..];
            } else {
                carry.extend_from_slice(bytes);
                continue;
            }
        }
        if let Some(last) = bytes.iter().rposition(|&b| b == b'\n') {
            insert(&bytes[..=last], &mut vocab, &mut index)?;
            bytes = &bytes[last + 1..];
        }
        carry.extend_from_slice(bytes);
    }
    insert(&carry, &mut vocab, &mut index)?;
    Ok(vocab)
}

pub(crate) fn verify_sha256(
    file: &mut File,
    bytes: u64,
    digest: &str,
    failure: &'static str,
    check: impl Fn() -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Seek};
    let mut hash = Sha256::new();
    let mut buf = [0; 32768];
    let mut left = usize::try_from(bytes).map_err(|_| failure)?;
    while left > 0 {
        check()?;
        let count = left.min(buf.len());
        file.read_exact(&mut buf[..count]).map_err(|_| failure)?;
        hash.update(&buf[..count]);
        left -= count;
    }
    check()?;
    if file.read(&mut [0]).map_err(|_| failure)? != 0
        || format!("{:x}", hash.finalize()) != digest
    {
        return Err(failure);
    }
    file.rewind().map_err(|_| failure)?;
    Ok(())
}


#[cfg(test)] mod production_test { use super::*;
    #[test]
    fn pinned_projection_decoder_retains_exact_bits_and_length_bound() {
        let mut data = vec![0u8; 120 + 512 * 768 * 4];
        data[..8].copy_from_slice(&112u64.to_le_bytes());
        for (i, chunk) in data[120..].chunks_exact_mut(4).enumerate() {
            let bits = match i {
                0 => 0x80000000,
                1 => 0x7fc00100,
                2 => 0x7f800000,
                _ => (i as u32).wrapping_mul(2654435761),
            };
            chunk.copy_from_slice(&bits.to_le_bytes());
        }
        let decoded = read_projection(&mut std::io::Cursor::new(&data)).unwrap();
        assert_eq!(decoded.len(), 512 * 768);
        for (value, chunk) in decoded.iter().zip(data[120..].chunks_exact(4)) {
            assert_eq!(
                value.to_bits(),
                u32::from_le_bytes(chunk.try_into().unwrap())
            );
        }
        assert!(read_projection(&mut std::io::Cursor::new(&data[..119])).is_err());
        assert!(read_projection(&mut std::io::Cursor::new(&data[..data.len() - 1])).is_err());
        data.push(0);
        assert!(read_projection(&mut std::io::Cursor::new(&data)).is_err());
        data.pop();
        data[0] = 0;
        assert!(read_projection(&mut std::io::Cursor::new(&data)).is_err());
    }

}
