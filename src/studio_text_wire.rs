//! Text-only input boundary for one-shot Studio workers. The .NET Framework
//! redirected stdin writer can inject a UTF-8 preamble even for BaseStream
//! writes. Count the exact JSON payload, not that transport preamble. Never
//! use this for binary or reusable framed sessions.
use std::io::{self, BufRead, Read};

fn without_preamble(mut bytes: Vec<u8>) -> io::Result<Vec<u8>> {
    if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        bytes.drain(..3);
        if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Repeated UTF-8 preamble",
            ));
        }
    }
    Ok(bytes)
}

/// Read one newline-terminated request. Limit includes the newline. Keep
/// the existing one-byte overflow probe plus at most three preamble bytes.
pub(crate) fn line(input: impl BufRead, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    input.take(limit as u64 + 4).read_until(b'\n', &mut bytes)?;
    let bytes = without_preamble(bytes)?;
    if bytes.len() > limit || bytes.last() != Some(&b'\n') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Expected one bounded UTF-8 request",
        ));
    }
    Ok(bytes)
}

/// For operations that intentionally wait for EOF. The caller retains its
/// old length check (including its distinct overflow diagnostic).
pub(crate) fn document(input: impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    input.take(limit as u64 + 4).read_to_end(&mut bytes)?;
    without_preamble(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    const BOM: &[u8] = &[0xef, 0xbb, 0xbf];

    #[test]
    fn exact_limit_is_independent_of_one_transport_preamble() {
        let payload = vec![b'x'; 16383]
            .into_iter()
            .chain([b'\n'])
            .collect::<Vec<_>>();
        let mut wire = BOM.to_vec();
        wire.extend_from_slice(&payload);
        assert_eq!(line(&wire[..], payload.len()).unwrap(), payload);
        assert_eq!(line(&payload[..], payload.len()).unwrap(), payload);
        assert!(line(&wire[..], payload.len() - 1).is_err());
        assert!(line(&payload[..], payload.len() - 1).is_err());
        assert!(line(&wire[..wire.len() - 1], payload.len()).is_err());
        assert_eq!(document(&wire[..], payload.len()).unwrap(), payload);
        assert!(document(&wire[..], payload.len() - 1).unwrap().len() > payload.len() - 1);
    }

    #[test]
    fn only_a_single_leading_utf8_preamble_is_removed() {
        let doubled = [BOM, BOM, b"{}\n"].concat();
        let inner = [b"{\"body\":\"".as_slice(), BOM, b"\"}\n"].concat();
        let mut reader = &b"\xef\xbb\xbf{}\nnext\n"[..];
        assert_eq!(line(&mut reader, 3).unwrap(), b"{}\n");
        assert_eq!(reader, b"next\n");
        assert!(line(&doubled[..], 32).is_err());
        assert_eq!(line(&inner[..], 32).unwrap(), inner);
        assert_eq!(line(&b"\xff\xfe{}\n"[..], 32).unwrap(), b"\xff\xfe{}\n");
    }
}
