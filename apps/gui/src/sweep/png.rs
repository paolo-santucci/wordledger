//! A PNG writer for the screenshot sweep: RGBA, 8 bits, stored deflate blocks.
//! Standard library only, so the sweep adds no dependency (FR-52).

/// Why an image is refused.
#[derive(Debug, PartialEq, Eq)]
pub enum PngError {
    /// A width or a height of 0.
    Empty,
    /// The pixel bytes are not 4 per pixel.
    Length,
}

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
/// The most a stored deflate block can carry.
const MAX_STORED: usize = 65_535;
const ADLER_MODULUS: u32 = 65_521;
/// The most bytes summed before the Adler-32 sums are reduced without overflow.
const ADLER_CHUNK: usize = 5_552;

/// An RGBA image of 8 bits per channel as a PNG with stored (uncompressed)
/// deflate blocks, one IDAT chunk.
pub fn encode_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, PngError> {
    if width == 0 || height == 0 {
        return Err(PngError::Empty);
    }
    let row = (width as usize).checked_mul(4).ok_or(PngError::Length)?;
    if rgba.len() != row.checked_mul(height as usize).ok_or(PngError::Length)? {
        return Err(PngError::Length);
    }
    let mut raw = Vec::with_capacity(rgba.len() + height as usize);
    for line in rgba.chunks(row) {
        raw.push(0); // filter type: none
        raw.extend_from_slice(line);
    }
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]); // 8 bits, RGBA, deflate, adaptive filters, no interlace
    let mut png = SIGNATURE.to_vec();
    chunk(&mut png, *b"IHDR", &header);
    chunk(&mut png, *b"IDAT", &zlib_stored(&raw));
    chunk(&mut png, *b"IEND", &[]);
    Ok(png)
}

fn chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut blocks = raw.chunks(MAX_STORED).peekable();
    while let Some(block) = blocks.next() {
        out.push(u8::from(blocks.peek().is_none()));
        out.extend_from_slice(&(block.len() as u16).to_le_bytes());
        out.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&adler32(raw).to_be_bytes());
    out
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for part in bytes.chunks(ADLER_CHUNK) {
        for byte in part {
            a += u32::from(*byte);
            b += a;
        }
        a %= ADLER_MODULUS;
        b %= ADLER_MODULUS;
    }
    (b << 16) | a
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

    /// Pixel bytes that a decoder in another language recomputes.
    fn pattern(width: u32, height: u32) -> Vec<u8> {
        (0..u64::from(width) * u64::from(height))
            .flat_map(|i| {
                [
                    (i * 7 % 256) as u8,
                    (i * 13 % 256) as u8,
                    (i * 29 % 256) as u8,
                    255,
                ]
            })
            .collect()
    }

    fn be32(bytes: &[u8]) -> u32 {
        u32::from_be_bytes(bytes[..4].try_into().unwrap())
    }

    /// The chunks as (type, data, stored crc, crc of type and data).
    fn chunks(png: &[u8]) -> Vec<([u8; 4], Vec<u8>, u32, u32)> {
        let mut found = Vec::new();
        let mut at = SIGNATURE.len();
        while at < png.len() {
            let length = be32(&png[at..]) as usize;
            let kind: [u8; 4] = png[at + 4..at + 8].try_into().unwrap();
            let data = png[at + 8..at + 8 + length].to_vec();
            let stored = be32(&png[at + 8 + length..]);
            found.push((
                kind,
                data,
                stored,
                reference_crc(&png[at + 4..at + 8 + length]),
            ));
            at += 12 + length;
        }
        found
    }

    /// Bitwise CRC-32, written apart from the encoder's.
    fn reference_crc(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    fn adler(bytes: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for byte in bytes {
            a = (a + u32::from(*byte)) % 65_521;
            b = (b + a) % 65_521;
        }
        (b << 16) | a
    }

    /// The zlib stream, its stored block sizes and the bytes it carries.
    fn inflate_stored(zlib: &[u8]) -> (Vec<usize>, Vec<u8>) {
        assert_eq!(zlib[0] & 0x0f, 8, "deflate");
        assert_eq!(
            (u32::from(zlib[0]) << 8 | u32::from(zlib[1])) % 31,
            0,
            "header check"
        );
        let (mut at, mut sizes, mut out) = (2, Vec::new(), Vec::new());
        loop {
            let last = zlib[at] & 1 == 1;
            assert_eq!(zlib[at] & 0b110, 0, "stored block");
            let length = usize::from(u16::from_le_bytes([zlib[at + 1], zlib[at + 2]]));
            let complement = u16::from_le_bytes([zlib[at + 3], zlib[at + 4]]);
            assert_eq!(complement, !(length as u16));
            out.extend_from_slice(&zlib[at + 5..at + 5 + length]);
            sizes.push(length);
            at += 5 + length;
            if last {
                break;
            }
        }
        assert_eq!(be32(&zlib[at..]), adler(&out), "Adler-32");
        assert_eq!(zlib.len(), at + 4);
        (sizes, out)
    }

    fn checked(width: u32, height: u32) -> (Vec<u8>, Vec<usize>) {
        let pixels = pattern(width, height);
        let png = encode_rgba(width, height, &pixels).unwrap();
        assert_eq!(png[..8], SIGNATURE);
        let parts = chunks(&png);
        assert_eq!(parts.first().unwrap().0, *b"IHDR");
        assert_eq!(parts.last().unwrap().0, *b"IEND");
        for (kind, _, stored, computed) in &parts {
            assert_eq!(stored, computed, "CRC-32 of {kind:?}");
        }
        let header = &parts[0].1;
        assert_eq!((be32(header), be32(&header[4..])), (width, height));
        assert_eq!(header[8..], [8, 6, 0, 0, 0], "8 bits, RGBA, no interlace");
        let zlib: Vec<u8> = parts
            .iter()
            .filter(|part| part.0 == *b"IDAT")
            .flat_map(|part| part.1.clone())
            .collect();
        let (sizes, raw) = inflate_stored(&zlib);
        let row = width as usize * 4;
        let expected: Vec<u8> = pixels
            .chunks(row)
            .flat_map(|line| std::iter::once(0).chain(line.iter().copied()))
            .collect();
        assert_eq!(raw, expected, "scanlines with filter 0");
        (png, sizes)
    }

    #[test]
    fn a_2x2_image_is_a_valid_png() {
        let (_, sizes) = checked(2, 2);
        assert_eq!(sizes, [2 * (1 + 8)]);
    }

    #[test]
    fn a_1x70000_image_splits_into_stored_blocks_of_at_most_65535_bytes() {
        let (_, sizes) = checked(1, 70_000);
        assert!(
            sizes.len() > 1 && sizes.iter().all(|size| *size <= 65_535),
            "{sizes:?}"
        );
    }

    #[test]
    fn python_zlib_decodes_the_pixels() {
        let (width, height) = (3, 70_000);
        let png = encode_rgba(width, height, &pattern(width, height)).unwrap();
        let path = std::env::temp_dir().join(format!("wl-sweep-png-{}.png", std::process::id()));
        std::fs::write(&path, &png).unwrap();
        let script = "import sys, zlib, struct\n\
            d = open(sys.argv[1], 'rb').read()\n\
            assert d[:8] == b'\\x89PNG\\r\\n\\x1a\\n'\n\
            at, idat = 8, b''\n\
            while at < len(d):\n\
            \tn, = struct.unpack('>I', d[at:at+4])\n\
            \tif d[at+4:at+8] == b'IDAT': idat += d[at+8:at+8+n]\n\
            \tat += 12 + n\n\
            raw = zlib.decompress(idat)\n\
            w, h = 3, 70000\n\
            assert len(raw) == h * (1 + 4 * w)\n\
            for y in (0, 1, 34999, 69999):\n\
            \trow = raw[y * (1 + 4 * w):(y + 1) * (1 + 4 * w)]\n\
            \tassert row[0] == 0\n\
            \tfor x in range(w):\n\
            \t\ti = y * w + x\n\
            \t\tassert tuple(row[1 + 4 * x:5 + 4 * x]) == (i * 7 % 256, i * 13 % 256, i * 29 % 256, 255)\n";
        let run = std::process::Command::new("python3")
            .args(["-I", "-c", script])
            .arg(&path)
            .output();
        std::fs::remove_file(&path).ok();
        let run = run.expect("python3 is part of the development environment");
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
    }

    #[test]
    fn an_empty_image_is_refused() {
        assert_eq!(encode_rgba(0, 4, &[]), Err(PngError::Empty));
        assert_eq!(encode_rgba(4, 0, &[]), Err(PngError::Empty));
    }

    #[test]
    fn pixel_bytes_that_do_not_fit_are_refused() {
        assert_eq!(encode_rgba(2, 2, &[0; 15]), Err(PngError::Length));
    }
}
