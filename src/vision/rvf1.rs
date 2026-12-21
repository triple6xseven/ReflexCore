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
