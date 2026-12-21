//! One transient reader per explicit Studio study, using the existing vision owner.
//! Input has a 40-byte envelope followed by an exact BGRA frame. The response
//! is always 360 bytes. Never request capture or interact with a window here.
#[path = "lib.rs"]
pub mod strategy;
use std::io::{self, Read, Write};
use strategy::{sensor::Source, Observer};

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn run(mut input: impl Read, mut output: impl Write) -> io::Result<()> {
    let mut observer = Observer::default();
    let mut buf = Vec::new();
    let mut header = [0u8; 40];
    while input.read(&mut header[..1])? != 0 {
        input.read_exact(&mut header[1..])?;
        if &header[..4] != b"FS01" {
            return Err(invalid());
        }
        let num = |at: usize| u64::from_le_bytes(header[at..at + 8].try_into().unwrap());
        let meta = Source {
            w: u16::from_le_bytes([header[4], header[5]]) as usize,
            h: u16::from_le_bytes([header[6], header[7]]) as usize,
            seq: num(8),
            epoch: num(16),
            stamp: num(24),
            age: num(32),
        };
        buf.resize(meta.len_bgra().ok_or_else(invalid)?, 0);
        input.read_exact(&mut buf)?;
        let reading = observer.sample(meta, &buf).ok_or_else(invalid)?;
        let mut bytes = [0u8; 360];
        bytes[..4].copy_from_slice(b"FR01");
        bytes[4..28].copy_from_slice(&header[8..32]);
        let numbers = std::iter::once(reading.status)
            .chain(reading.stats)
            .chain(reading.rows.into_iter().flatten());
        for (out, v) in bytes[28..].chunks_exact_mut(4).zip(numbers) {
            out.copy_from_slice(&v.to_le_bytes());
        }
        output.write_all(&bytes)?;
        output.flush()?;
    }
    Ok(())
}
#[cfg(not(test))]
fn main() -> io::Result<()> {
    if std::env::args_os().len() != 1 {
        return Err(invalid());
    }
    run(io::stdin().lock(), io::stdout().lock())
}

#[cfg(test)]
mod wire {
    use super::*;
    fn packet(seq: u64) -> Vec<u8> {
        let mut packet = b"FS01".to_vec();
        for n in [480u16, 270] {
            packet.extend(n.to_le_bytes());
        }
        for n in [seq, 3, 20000 * seq, 9000] {
            packet.extend(n.to_le_bytes());
        }
        packet.resize(40 + 480 * 270 * 4, 0);
        packet
    }
    #[test]
    fn frame_boundaries_and_no_partial_response() {
        let a = packet(2);
        let b = packet(3);
        let mut out = vec![];
        run(&[a.as_slice(), b.as_slice()].concat()[..], &mut out).unwrap();
        assert_eq!(out.len(), 720);
        for (index, packet) in [a, b].iter().enumerate() {
            let part = &out[index * 360..(index + 1) * 360];
            assert_eq!(&part[..4], b"FR01");
            assert_eq!(&part[4..28], &packet[8..32]);
            // Both a stale frame and one without a boundary must be empty.
            assert!(matches!(part[28], 1 | 2));
            assert!(part[104..].iter().all(|n| *n == 0));
        }
        let mut bad = packet(4);
        for end in [2, 39, 41, bad.len() - 1] {
            out.clear();
            assert!(run(&bad[..end], &mut out).is_err());
            assert!(out.is_empty());
        }
        bad[5] = u8::MAX;
        assert!(run(&bad[..], &mut out).is_err());
        assert!(out.is_empty());
    }
}
