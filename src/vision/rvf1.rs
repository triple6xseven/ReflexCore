//! RVF1 is shared by the standalone WGC helper and the native observation readers.
//! Only the frame envelope lives here. Source ownership and time are session-local.
use std::io;

pub const MAX_WIDTH: u32 = 1280;
pub const MAX_HEIGHT: u32 = 2160;
const MAGIC: &[u8; 4] = b"RVF1";
pub const HEADER_LEN: usize = 40;
pub type Wire = [u8; HEADER_LEN];

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Live,
    Heartbeat,
    Minimized,
    SourceLost,
    Unsupported,
    AccessDenied,
    GeometryUnavailable,
    DeviceReset,
}

impl Signal {
    pub fn terminal(self) -> bool {
        matches!(
            self,
            Self::SourceLost | Self::Unsupported | Self::AccessDenied
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub status: Signal,
    pub width: u32,
    pub height: u32,
    pub generation: u64,
    pub sequence: u64,
    pub captured: i64,
}

impl Header {
    // All endpoints share Studio's signed counter range and tightly packed BGRA rows.
    pub fn payload_len(self) -> io::Result<usize> {
        if self.generation == 0
            || self.generation > i64::MAX as u64
            || self.sequence > i64::MAX as u64
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        match self.status {
            Signal::Live
                if (1..=MAX_WIDTH).contains(&self.width)
                    && (1..=MAX_HEIGHT).contains(&self.height)
                    && self.sequence > 0
                    && self.captured > 0 =>
            {
                Ok((self.width * self.height * 4) as usize)
            }
            Signal::Live => Err(io::ErrorKind::InvalidData.into()),
            _ if self.width == 0 && self.height == 0 && self.captured == 0 => Ok(0),
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }
}

impl TryFrom<Wire> for Header {
    type Error = io::Error;

    fn try_from(bytes: Wire) -> io::Result<Self> {
        use Signal::*;
        if &bytes[..4] != MAGIC {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let code = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let status = match code {
            0 => Live,
            1 => Heartbeat,
            2 => Minimized,
            3 => SourceLost,
            4 => Unsupported,
            5 => AccessDenied,
            6 => GeometryUnavailable,
            7 => DeviceReset,
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        Ok(Self {
            status,
            width: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            height: u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
            generation: u64::from_le_bytes(bytes[16..24].try_into().unwrap()),
            sequence: u64::from_le_bytes(bytes[24..32].try_into().unwrap()),
            captured: i64::from_le_bytes(bytes[32..40].try_into().unwrap()),
        })
    }
}

impl From<Header> for Wire {
    fn from(header: Header) -> Wire {
        let mut bytes = [0; HEADER_LEN];
        bytes[..4].copy_from_slice(MAGIC);
        bytes[4..8].copy_from_slice(&(header.status as u32).to_le_bytes());
        bytes[8..12].copy_from_slice(&header.width.to_le_bytes());
        bytes[12..16].copy_from_slice(&header.height.to_le_bytes());
        bytes[16..24].copy_from_slice(&header.generation.to_le_bytes());
        bytes[24..32].copy_from_slice(&header.sequence.to_le_bytes());
        bytes[32..40].copy_from_slice(&header.captured.to_le_bytes());
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Match the independent BinaryWriter fixture in tasks/vision/Packets.cs:
    // signed dimensions and counters, an unsigned status, little endian.
    // Do not generate the inputs through Header::from.
    fn packet(code: u32, width: i32, height: i32, generation: i64, sequence: i64, clock: i64) -> Wire {
        [
            b"RVF1".as_slice(),
            &code.to_le_bytes(),
            &width.to_le_bytes(),
            &height.to_le_bytes(),
            &generation.to_le_bytes(),
            &sequence.to_le_bytes(),
            &clock.to_le_bytes(),
        ]
        .concat()
        .try_into()
        .unwrap()
    }

    fn envelope(wire: Wire) -> io::Result<usize> {
        Header::try_from(wire)?.payload_len()
    }

    #[test]
    fn golden_live_bytes_match_capture_and_studio_layout() {
        // Explicit 40-byte fixture, not a round trip produced by our encoder.
        // Width 1280, height 2160, distinguish every byte of the 64-bit fields.
        let wire: Wire = [
            0x52, 0x56, 0x46, 0x31, 0, 0, 0, 0,
            0x00, 0x05, 0, 0, 0x70, 0x08, 0, 0,
            8, 7, 6, 5, 4, 3, 2, 1,
            0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11,
            0x28, 0x27, 0x26, 0x25, 0x24, 0x23, 0x22, 0x21,
        ];
        let header = Header::try_from(wire).unwrap();
        assert_eq!(header.status, Signal::Live);
        assert_eq!((header.width, header.height), (1280, 2160));
        assert_eq!(header.generation, 0x0102_0304_0506_0708);
        assert_eq!(header.sequence, 0x1122_3344_5566_7788);
        assert_eq!(header.captured, 0x2122_2324_2526_2728);
        assert_eq!(header.payload_len().unwrap(), 11_059_200);
        assert_eq!(Wire::from(header), wire);

        let mut bad = wire;
        bad[3] = b'2';
        assert_eq!(envelope(bad).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(
            envelope(packet(0, 1, 1, i64::MAX, i64::MAX, i64::MAX)).unwrap(),
            4
        );
    }

    #[test]
    fn all_signal_codes_and_terminal_classification_are_stable() {
        for (code, signal, terminal) in [
            (0, Signal::Live, false),
            (1, Signal::Heartbeat, false),
            (2, Signal::Minimized, false),
            (3, Signal::SourceLost, true),
            (4, Signal::Unsupported, true),
            (5, Signal::AccessDenied, true),
            (6, Signal::GeometryUnavailable, false),
            (7, Signal::DeviceReset, false),
        ] {
            let raw = if code == 0 { packet(code, 1, 1, 1, 1, 1) }
                      else { packet(code, 0, 0, 1, 0, 0) };
            let header = Header::try_from(raw).unwrap();
            assert_eq!(header.status, signal);
            assert_eq!(header.status.terminal(), terminal);
            assert_eq!(header.payload_len().unwrap(), if code == 0 { 4 } else { 0 });
            assert_eq!(Wire::from(header), raw);
        }
    }

    #[test]
    fn independent_signed_boundary_corpus_matches_documented_envelope() {
        // Reference rules use signed values as Studio reads them, before
        // casting anything into the unsigned fields of the native header.
        // Constants are intentionally not derived from MAX_WIDTH/HEIGHT.
        let widths = [i32::MIN, -1, 0, 1, 1280, 1281, i32::MAX];
        let heights = [i32::MIN, -1, 0, 1, 2160, 2161, i32::MAX];
        let counters = [i64::MIN, -1, 0, 1, i64::MAX];
        let mut accepted = 0;
        let mut rejected = 0;
        for code in (0..=8).chain(std::iter::once(u32::MAX)) {
            for width in widths {
                for height in heights {
                    for generation in counters {
                        for sequence in counters {
                            for clock in counters {
                                let expected = if generation <= 0 || sequence < 0 {
                                    None
                                } else if code == 0 && (1..=1280).contains(&width)
                                    && (1..=2160).contains(&height) && sequence > 0 && clock > 0 {
                                    Some((u64::try_from(width).unwrap()
                                        * u64::try_from(height).unwrap() * 4) as usize)
                                } else if (1..=7).contains(&code) && width == 0 && height == 0 && clock == 0 {
                                    Some(0)
                                } else {
                                    None
                                };
                                match (expected, envelope(packet(code, width, height, generation, sequence, clock))) {
                                    (Some(bytes), Ok(actual)) => {
                                        assert_eq!(actual, bytes);
                                        accepted += 1;
                                    }
                                    (None, Err(error)) => {
                                        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
                                        rejected += 1;
                                    }
                                    (expected, actual) => panic!(
                                        "RVF1 tuple ({code}, {width}, {height}, {generation}, {sequence}, {clock}): expected {expected:?}, got {actual:?}"
                                    ),
                                }
                            }
                        }
                    }
                }
            }
        }
        // Four valid live sizes, eight counter/clock combinations each;
        // seven non-live statuses, six counter combinations each.
        assert_eq!((accepted, rejected), (32 + 42, 61_250 - 74));
    }
}
