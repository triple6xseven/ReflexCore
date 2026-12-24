//! Pure fixed-width file identity encoding for Windows enumeration and handle observations.
//! Preserve byte order, lowercase digits, and leading zeroes.

pub(super) fn hex_id(id: [u8; 16]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(32);
    for byte in id {
        encoded.push(char::from(HEX[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(byte & 15)]));
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference_hex(id: [u8; 16]) -> String {
        use std::fmt::Write;
        let mut encoded = String::with_capacity(32);
        for byte in id {
            write!(encoded, "{byte:02x}").unwrap();
        }
        encoded
    }

    #[test]
    fn every_byte_and_position_preserve_lowercase_hex_and_order() {
        for position in 0..16 {
            for byte in 0u8..=255 {
                let mut id = [0; 16];
                id[position] = byte;
                let got = hex_id(id);
                assert_eq!(got.len(), 32);
                assert_eq!(got, reference_hex(id));
            }
        }
        for a in 0u8..=255 {
            for b in 0u8..=255 {
                let mut id = [0xff; 16];
                id[0] = a;
                id[15] = b;
                assert_eq!(hex_id(id), reference_hex(id));
            }
        }
        assert_eq!(hex_id([0; 16]), "00000000000000000000000000000000");
        assert_eq!(hex_id([255; 16]), "ffffffffffffffffffffffffffffffff");
    }
}
