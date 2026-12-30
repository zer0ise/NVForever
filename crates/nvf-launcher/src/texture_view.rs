//! A game texture as pixels on the page: the first of its levels that is small enough. BC7, which
//! `fnv_dds` leaves to the graphics card, is decoded here [documented: Microsoft, "BC7 Format"
//! and "BC7 Format Mode Reference"].

use fnv_dds::{Dds, Format};

/// A picture, four bytes a pixel, and what the file says it is.
#[derive(Debug, PartialEq)]
pub struct View {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    /// Its full size and format, as "2048 x 2048 DXT5".
    pub words: String,
}

/// Decodes the texture `bytes`, at most `side` pixels on a side when it has smaller levels.
/// Transparent parts are shown solid: what they hold is part of the picture.
pub fn view(bytes: &[u8], side: u32) -> Result<View, String> {
    let mut view = pixels(bytes, side)?;
    view.rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
    Ok(view)
}

/// [`view`] with the alpha it has.
pub fn pixels(bytes: &[u8], side: u32) -> Result<View, String> {
    let bytes = fnv_dds::normalize_dds(bytes).map_err(|e| e.to_string())?;
    let dds = Dds::parse(&bytes).map_err(|e| e.to_string())?;
    let chain = dds.levels.first().ok_or("It has no picture.")?;
    let last = chain.len().saturating_sub(1);
    let level = (0..chain.len()).find(|&i| { let (w, h) = dds.header.level_dims(i as u32); w.max(h) <= side }).unwrap_or(last);
    let data = *chain.get(level).ok_or("It has no picture.")?;
    let (w, h) = dds.header.level_dims(level as u32);
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut rgba = match dds.format {
        Format::Dxt1 | Format::Dxt3 | Format::Dxt5 => fnv_dds::decode_blocks(dds.format, w, h, data),
        Format::Bc7 => bc7(w as usize, h as usize, data),
        Format::Bc4U | Format::Bc4S => fnv_dds::decode_bc4(dds.format, w, h, data).map(|v| v.into_iter().flat_map(|v| [byte(v), byte(v), byte(v), 255]).collect()),
        // A normal map without its third channel: it is worked out, as the game does.
        Format::Bc5U | Format::Bc5S => fnv_dds::decode_bc5(dds.format, w, h, data).map(|v| {
            v.into_iter()
                .flat_map(|[r, g]| {
                    let (x, y) = if dds.format == Format::Bc5S { (r, g) } else { (r * 2.0 - 1.0, g * 2.0 - 1.0) };
                    let z = (1.0 - x * x - y * y).max(0.0).sqrt();
                    [byte(x * 0.5 + 0.5), byte(y * 0.5 + 0.5), byte(z * 0.5 + 0.5), 255]
                })
                .collect()
        }),
        other => fnv_dds::to_rgba8(other, data),
    }
    .ok_or_else(|| format!("{} can't be shown here.", dds.format.name()))?;
    rgba.truncate(w as usize * h as usize * 4);
    if rgba.len() < w as usize * h as usize * 4 {
        return Err("The file is cut short.".into());
    }
    Ok(View { width: w as usize, height: h as usize, rgba, words: format!("{} x {} {}", dds.header.width, dds.header.height, dds.format.name()) })
}

/// What each of BC7's modes holds.
struct Mode {
    parts: usize,
    partition_bits: usize,
    rotation_bits: usize,
    index_mode_bits: usize,
    colour_bits: usize,
    alpha_bits: usize,
    /// An extra lowest bit for each end, or one for both ends of a part.
    end_bit: bool,
    shared_bit: bool,
    index_bits: usize,
    /// The second set of indices, for alpha.
    second_bits: usize,
}

const fn mode(n: [usize; 6], end_bit: bool, shared_bit: bool, index_bits: usize, second_bits: usize) -> Mode {
    Mode { parts: n[0], partition_bits: n[1], rotation_bits: n[2], index_mode_bits: n[3], colour_bits: n[4], alpha_bits: n[5], end_bit, shared_bit, index_bits, second_bits }
}

const MODES: [Mode; 8] = [
    mode([3, 4, 0, 0, 4, 0], true, false, 3, 0),
    mode([2, 6, 0, 0, 6, 0], false, true, 3, 0),
    mode([3, 6, 0, 0, 5, 0], false, false, 2, 0),
    mode([2, 6, 0, 0, 7, 0], true, false, 2, 0),
    mode([1, 0, 2, 1, 5, 6], false, false, 2, 3),
    mode([1, 0, 2, 0, 7, 8], false, false, 2, 2),
    mode([1, 0, 0, 0, 7, 7], true, false, 4, 0),
    mode([2, 6, 0, 0, 5, 5], true, false, 2, 0),
];

fn weight(bits: usize, index: usize) -> u32 {
    const TWO_BITS: [u32; 4] = [0, 21, 43, 64];
    const THREE_BITS: [u32; 8] = [0, 9, 18, 27, 37, 46, 55, 64];
    const FOUR_BITS: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
    match bits {
        2 => TWO_BITS[index],
        3 => THREE_BITS[index],
        _ => FOUR_BITS[index],
    }
}

fn block(bytes: [u8; 16]) -> [[u8; 4]; 16] {
    let word = u128::from_le_bytes(bytes);
    let number = word.trailing_zeros() as usize;
    let mut out = [[0; 4]; 16];
    let Some(m) = MODES.get(number) else { return out };
    let mut at = number + 1;
    let mut take = |bits: usize| {
        let v = (word >> at) as usize & ((1 << bits) - 1);
        at += bits;
        v
    };
    let partition = take(m.partition_bits);
    let rotation = take(m.rotation_bits);
    let index_mode = take(m.index_mode_bits) == 1;
    // By part, by end, by channel.
    let mut ends = [[[0usize; 4]; 2]; 3];
    for channel in 0..4 {
        let bits = if channel < 3 { m.colour_bits } else { m.alpha_bits };
        for part in ends.iter_mut().take(m.parts) {
            for end in part.iter_mut() {
                end[channel] = take(bits);
            }
        }
    }
    let extra = usize::from(m.end_bit || m.shared_bit);
    for part in ends.iter_mut().take(m.parts) {
        let shared = if m.shared_bit { take(1) } else { 0 };
        for end in part.iter_mut() {
            let low = if m.end_bit { take(1) } else { shared };
            for (channel, v) in end.iter_mut().enumerate() {
                let bits = if channel < 3 { m.colour_bits } else { m.alpha_bits };
                if bits == 0 {
                    *v = 255;
                    continue;
                }
                let (wide, bits) = (if extra == 1 { *v << 1 | low } else { *v }, bits + extra);
                let top = wide << (8 - bits);
                *v = top | top >> bits;
            }
        }
    }
    let part_of = |i: usize| match m.parts {
        1 => 0,
        2 => usize::from(TWO[partition] >> i & 1),
        _ => (THREE[partition] >> (2 * i) & 3) as usize,
    };
    // The first pixel of each part has a bit less: its top bit is always 0.
    let first = |i: usize| match m.parts {
        _ if i == 0 => true,
        1 => false,
        2 => i == usize::from(ANCHOR_TWO[partition]),
        _ => i == usize::from(ANCHOR_THREE[partition].0) || i == usize::from(ANCHOR_THREE[partition].1),
    };
    let mut one = [0usize; 16];
    for (i, v) in one.iter_mut().enumerate() {
        *v = take(m.index_bits - usize::from(first(i)));
    }
    let mut two = [0usize; 16];
    if m.second_bits > 0 {
        for (i, v) in two.iter_mut().enumerate() {
            *v = take(m.second_bits - usize::from(i == 0));
        }
    }
    for (i, pixel) in out.iter_mut().enumerate() {
        let (colour, alpha) = match (m.second_bits, index_mode) {
            (0, _) => (weight(m.index_bits, one[i]), weight(m.index_bits, one[i])),
            (second, false) => (weight(m.index_bits, one[i]), weight(second, two[i])),
            (second, true) => (weight(second, two[i]), weight(m.index_bits, one[i])),
        };
        let [a, b] = ends[part_of(i)];
        for channel in 0..4 {
            let w = if channel < 3 { colour } else { alpha };
            pixel[channel] = (((64 - w) * a[channel] as u32 + w * b[channel] as u32 + 32) >> 6) as u8;
        }
        if rotation > 0 {
            pixel.swap(3, rotation - 1);
        }
    }
    out
}

fn bc7(w: usize, h: usize, data: &[u8]) -> Option<Vec<u8>> {
    let across = w.div_ceil(4);
    let blocks = data.as_chunks::<16>().0;
    if blocks.len() < across * h.div_ceil(4) {
        return None;
    }
    let mut out = vec![0; w * h * 4];
    for (n, bytes) in blocks.iter().take(across * h.div_ceil(4)).enumerate() {
        let (left, top) = (n % across * 4, n / across * 4);
        for (i, pixel) in block(*bytes).into_iter().enumerate() {
            let (x, y) = (left + i % 4, top + i / 4);
            if x < w && y < h {
                out[(y * w + x) * 4..][..4].copy_from_slice(&pixel);
            }
        }
    }
    Some(out)
}

/// Which of two parts each pixel is in, a bit a pixel, by partition.
const TWO: [u16; 64] = [
    0xCCCC, 0x8888, 0xEEEE, 0xECC8, 0xC880, 0xFEEC, 0xFEC8, 0xEC80,
    0xC800, 0xFFEC, 0xFE80, 0xE800, 0xFFE8, 0xFF00, 0xFFF0, 0xF000,
    0xF710, 0x008E, 0x7100, 0x08CE, 0x008C, 0x7310, 0x3100, 0x8CCE,
    0x088C, 0x3110, 0x6666, 0x366C, 0x17E8, 0x0FF0, 0x718E, 0x399C,
    0xAAAA, 0xF0F0, 0x5A5A, 0x33CC, 0x3C3C, 0x55AA, 0x9696, 0xA55A,
    0x73CE, 0x13C8, 0x324C, 0x3BDC, 0x6996, 0xC33C, 0x9966, 0x0660,
    0x0272, 0x04E4, 0x4E40, 0x2720, 0xC936, 0x936C, 0x39C6, 0x639C,
    0x9336, 0x9CC6, 0x817E, 0xE718, 0xCCF0, 0x0FCC, 0x7744, 0xEE22,
];
/// The same for three parts, two bits a pixel.
const THREE: [u32; 64] = [
    0xAA685050, 0x6A5A5040, 0x5A5A4200, 0x5450A0A8, 0xA5A50000, 0xA0A05050, 0x5555A0A0, 0x5A5A5050,
    0xAA550000, 0xAA555500, 0xAAAA5500, 0x90909090, 0x94949494, 0xA4A4A4A4, 0xA9A59450, 0x2A0A4250,
    0xA5945040, 0x0A425054, 0xA5A5A500, 0x55A0A0A0, 0xA8A85454, 0x6A6A4040, 0xA4A45000, 0x1A1A0500,
    0x0050A4A4, 0xAAA59090, 0x14696914, 0x69691400, 0xA08585A0, 0xAA821414, 0x50A4A450, 0x6A5A0200,
    0xA9A58000, 0x5090A0A8, 0xA8A09050, 0x24242424, 0x00AA5500, 0x24924924, 0x24499224, 0x50A50A50,
    0x500AA550, 0xAAAA4444, 0x66660000, 0xA5A0A5A0, 0x50A050A0, 0x69286928, 0x44AAAA44, 0x66666600,
    0xAA444444, 0x54A854A8, 0x95809580, 0x96969600, 0xA85454A8, 0x80959580, 0xAA141414, 0x96960000,
    0xAAAA1414, 0xA05050A0, 0xA0A5A5A0, 0x96000000, 0x40804080, 0xA9A8A9A8, 0xAAAAAA44, 0x2A4A5254,
];
/// The second part's first pixel whose index has a bit less, of two parts.
const ANCHOR_TWO: [u8; 64] = [
    15, 15, 15, 15, 15, 15, 15, 15,
    15, 15, 15, 15, 15, 15, 15, 15,
    15, 2, 8, 2, 2, 8, 8, 15,
    2, 8, 2, 2, 8, 8, 2, 2,
    15, 15, 6, 8, 2, 8, 15, 15,
    2, 8, 2, 2, 2, 15, 15, 6,
    6, 2, 6, 8, 15, 15, 2, 2,
    15, 15, 15, 15, 15, 2, 2, 15,
];
/// The same for the second and the third of three parts.
const ANCHOR_THREE: [(u8, u8); 64] = [
    (3, 15), (3, 8), (15, 8), (15, 3), (8, 15), (3, 15), (15, 3), (15, 8),
    (8, 15), (8, 15), (6, 15), (6, 15), (6, 15), (5, 15), (3, 15), (3, 8),
    (3, 15), (3, 8), (8, 15), (15, 3), (3, 15), (3, 8), (6, 15), (10, 8),
    (5, 3), (8, 15), (8, 6), (6, 10), (8, 15), (5, 15), (15, 10), (15, 8),
    (8, 15), (15, 3), (3, 15), (5, 10), (6, 10), (10, 8), (8, 9), (15, 10),
    (15, 6), (3, 15), (15, 8), (5, 15), (15, 3), (15, 6), (15, 6), (15, 8),
    (3, 15), (15, 3), (5, 15), (5, 15), (5, 15), (8, 15), (5, 15), (10, 15),
    (5, 15), (10, 15), (8, 15), (13, 15), (15, 3), (12, 15), (3, 15), (3, 8),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Four blocks of each mode with everything else in them random, eight blocks across, and what
    /// another decoder (Pillow 12's) makes of them: a number for all its pixels, and the first
    /// pixel of each mode's first block.
    const BLOCKS: &str = "39b4e652e44da7f2370d9e260e27136551a4a3a6d07f5c0c332f8b1224083fd22b902f8911e81818f8c99d5d5d9831957504d90e945de2e8f54ee781cc75f636da5099095aa300165a67036f9b540d6b8e0be21124179c3dd9f73817ce6e118d264aad6cb6dd210faf94acd3cf92c190227cb11f5d108cf25930263938b370a1b4769fa0f1483f95a90d9df2f130d60fcc04bd93f50ae69514da8c659ce2b10cccdaebf990d19838b0d7ec0b3e97818ecc96c4dbadbe172296d5234a42b24c6ba8e6ed24ec636a8ac0a1271e5866279238aaf84e58056d8f2fa8edd094ba97ae8815442ee2db611a91bfe39469733a9248d58fa3c55018300372555fd235f11830fb388c22e44cb637f01210c3707a90b005420fb169779edfb5b9342405157f50b12eae62d11e887eb0766d1877f8c6f0f26b5010af3177d161e79587a766ec20e4037458a9905cad87bd4c77e2983f20745ccb9a31052e944cf1b220eaa2c7e01b7d3e3f73f414af6e0d935520dd4c2047738606f2bf7ec70209e0cd05ee5740edbcba3acce672084ab649fcbce49b40bdecface4abd12108f391ebc070e83c0180a6bd4f43a2afffcd3c12ef890574075e826e2cbeaee82af2c7d696cf46b807c090af4e146f6d03110ab86efde1380eabac37a0dde8ef2d3b1925e1302ca80501fe0ca9a7fd1ccc151504242125780e0feb17b4aa559cd9f28984b14267f";
    const ALL: u64 = 0x40d3_1511_b13a_8e7a;
    const FIRST: [[u8; 4]; 8] = [[79, 33, 110, 255], [66, 106, 90, 255], [222, 140, 107, 255], [242, 30, 224, 255], [64, 142, 90, 168], [140, 152, 42, 53], [193, 148, 37, 229], [31, 167, 217, 66]];

    #[test]
    fn every_mode_of_bc7_decodes_as_another_decoder_has_it() {
        let data: Vec<u8> = BLOCKS.as_bytes().as_chunks::<2>().0.iter().map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect();
        let out = bc7(32, 16, &data).unwrap();
        for (m, first) in FIRST.iter().enumerate() {
            assert_eq!(out[(m / 2 * 4 * 32 + m % 2 * 16) * 4..][..4], *first, "mode {m}");
        }
        assert_eq!(out.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)), ALL);
        assert!(bc7(32, 20, &data).is_none());
    }

    #[test]
    fn what_is_no_texture_is_refused() {
        assert!(view(b"", 64).is_err() && view(b"DDS cut short", 64).is_err());
    }
}
