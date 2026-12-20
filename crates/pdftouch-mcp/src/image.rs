//! Picture output: PNG encoding and the base64 text MCP image content carries.

/// Base64 (RFC 4648, with padding).
/// How long the base64 text of so many bytes is.
pub fn base64_len(bytes: usize) -> usize {
    bytes.div_ceil(3).saturating_mul(4)
}

/// RFC 4648 base64 with padding.
pub fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let first = chunk.first().copied().unwrap_or(0);
        let second = chunk.get(1).copied();
        let third = chunk.get(2).copied();
        let bits = (u32::from(first) << 16)
            | (u32::from(second.unwrap_or(0)) << 8)
            | u32::from(third.unwrap_or(0));
        let letter = |shift: u32| {
            let at = usize::try_from((bits >> shift) & 63).unwrap_or(0);
            char::from(ALPHABET.get(at).copied().unwrap_or(b'A'))
        };
        out.push(letter(18));
        out.push(letter(12));
        out.push(if second.is_some() { letter(6) } else { '=' });
        out.push(if third.is_some() { letter(0) } else { '=' });
    }
    out
}

/// Decode base64 (RFC 4648; padding optional, ASCII white space ignored). `None` for a
/// letter outside the alphabet, misplaced padding, a lone trailing letter, or a result
/// longer than `limit` bytes (checked before the bytes are kept).
pub fn base64_decode(text: &str, limit: usize) -> Option<Vec<u8>> {
    fn value(letter: u8) -> Option<u32> {
        match letter {
            b'A'..=b'Z' => Some(u32::from(letter - b'A')),
            b'a'..=b'z' => Some(u32::from(letter - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(letter - b'0') + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    }
    fn byte(bits: u32) -> u8 {
        bits.to_le_bytes()[0]
    }
    let mut out = Vec::with_capacity((text.len() / 4).saturating_mul(3).min(limit));
    let (mut bits, mut count, mut padding) = (0u32, 0u32, 0usize);
    for letter in text.bytes() {
        if letter.is_ascii_whitespace() {
            continue;
        }
        if letter == b'=' {
            padding += 1;
            continue;
        }
        if padding > 0 {
            return None; // letters after padding
        }
        bits = (bits << 6) | value(letter)?;
        count += 1;
        if count == 4 {
            if out.len().saturating_add(3) > limit {
                return None;
            }
            out.extend_from_slice(&[byte(bits >> 16), byte(bits >> 8), byte(bits)]);
            (bits, count) = (0, 0);
        }
    }
    match count {
        0 if padding == 0 => {}
        2 if padding <= 2 => out.push(byte(bits >> 4)),
        3 if padding <= 1 => out.extend_from_slice(&[byte(bits >> 10), byte(bits >> 2)]),
        _ => return None,
    }
    (out.len() <= limit).then_some(out)
}

/// The pixel layout of the bytes handed to [`encode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pixel {
    /// Red, green, blue.
    Rgb,
    /// Red, green, blue, alpha.
    Rgba,
}

impl Pixel {
    fn bytes(self) -> usize {
        match self {
            Self::Rgb => 3,
            Self::Rgba => 4,
        }
    }
}

/// Encode rows of pixels as a PNG. `stride` is the distance in bytes between row starts
/// (it may be larger than a row is wide). Returns a message when the data does not fit.
pub fn encode(
    width: usize,
    height: usize,
    stride: usize,
    pixel: Pixel,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    let row = width
        .checked_mul(pixel.bytes())
        .ok_or_else(|| "picture too wide".to_owned())?;
    if width == 0 || height == 0 || stride < row {
        return Err("empty picture".to_owned());
    }
    let mut packed = Vec::with_capacity(row.saturating_mul(height));
    for y in 0..height {
        let start = y.checked_mul(stride).ok_or("picture too large")?;
        let line = start
            .checked_add(row)
            .and_then(|end| data.get(start..end))
            .ok_or_else(|| "pixel data shorter than the picture".to_owned())?;
        packed.extend_from_slice(line);
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(
        &mut out,
        u32::try_from(width).map_err(|_| "picture too wide")?,
        u32::try_from(height).map_err(|_| "picture too high")?,
    );
    encoder.set_color(match pixel {
        Pixel::Rgb => png::ColorType::Rgb,
        Pixel::Rgba => png::ColorType::Rgba,
    });
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
    writer
        .write_image_data(&packed)
        .map_err(|error| error.to_string())?;
    writer.finish().map_err(|error| error.to_string())?;
    Ok(out)
}
