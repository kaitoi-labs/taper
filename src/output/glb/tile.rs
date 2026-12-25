//! Optional colour modulation. Produce one small greyscale image per
//! requested pattern during GLB export. No image files or runtime I/O.
use super::Pattern;

fn chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let mut crc = !0u32;
    for &v in tag.iter().chain(data) {
        out.push(v);
        crc ^= v as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ ((crc & 1).wrapping_neg() & 0xedb88320);
        }
    }
    out.extend((!crc).to_be_bytes());
}

pub(super) fn png(pattern: Pattern) -> Vec<u8> {
    const N: u8 = 48;
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &[0, 0, 0, N, 0, 0, 0, N, 8, 0, 0, 0, 0]);
    // One stored DEFLATE block for the scanlines, including filter bytes.
    let size = u16::from(N) * (u16::from(N) + 1);
    let mut z = vec![0x78, 1, 1];
    z.extend(size.to_le_bytes());
    z.extend((!size).to_le_bytes());
    let mut seed = 2318u32;
    let mut noise = |n| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 16) as u8 % n
    };
    for y in 0..N {
        z.push(0);
        let line = 225 + noise(26);
        for x in 0..N {
            z.push(match pattern {
                Pattern::Procedural(_) => unreachable!(),
                Pattern::Brush => line + noise(5),
                Pattern::Grain => 212 + noise(44),
                Pattern::Weave => {
                    let thread = |i: u8| [7, 18, 24, 24, 18, 7][usize::from(i % 6)];
                    let (u, v) = if (x / 6 + y / 6) % 2 == 0 {
                        (x, y)
                    } else {
                        (y, x)
                    };
                    178 + 2 * thread(u) + thread(v)
                }
            });
        }
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &z[7..] {
        a = (a + u32::from(v)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend((b << 16 | a).to_be_bytes());
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Adaptive maps use lossless compression. Retain historical bytes for fixed maps.
/// Reuse one bounded tile across all placements of a recipe.
pub(super) enum Channel {
    Color,
    Normal,
    Surface,
    Emission,
}
// This ordering drives both the texture indices and the image payloads.
pub(super) fn channels(
    program: Option<&crate::design::Program>,
) -> impl Iterator<Item = Channel> + '_ {
    use Channel::*;
    [Color, Normal, Surface, Emission]
        .into_iter()
        .filter(move |channel| match program {
            None => !matches!(channel, Emission),
            Some(p) => match channel {
                Color => p.color.is_some(),
                Normal => p.height.is_some(),
                Surface => p.metallic.is_some() || p.roughness.is_some(),
                Emission => p.emission.is_some(),
            },
        })
}
pub(super) fn maps(
    tile: &crate::mesh::finish::Tile,
    program: Option<&crate::design::Program>,
) -> Vec<Vec<u8>> {
    channels(program)
        .map(|channel| {
            let mut raw = Vec::with_capacity(tile.height * (tile.width * 3 + 1));
            for row in tile.pixels.chunks_exact(tile.width) {
                raw.push(0);
                for p in row {
                    raw.extend(match channel {
                        Channel::Color => p.color,
                        Channel::Normal => p.normal,
                        Channel::Surface => [255, p.rough, p.metal],
                        Channel::Emission => p.emission,
                    });
                }
            }
            rgb(
                tile.width,
                tile.height,
                raw,
                program.is_some_and(|p| p.detail.is_some()),
            )
        })
        .collect()
}

// Input rows include a PNG filter byte.
pub(in crate::output) fn rgb(width: usize, height: usize, raw: Vec<u8>, compress: bool) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend((width as u32).to_be_bytes());
    header.extend((height as u32).to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    let z = if compress {
        miniz_oxide::deflate::compress_to_vec_zlib(&raw, 3)
    } else {
        stored(raw)
    };
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn stored(raw: Vec<u8>) -> Vec<u8> {
    let mut z = vec![0x78, 1];
    let mut left = raw.len();
    for block in raw.chunks(65535) {
        left -= block.len();
        let n = block.len() as u16;
        z.push(u8::from(left == 0));
        z.extend(n.to_le_bytes());
        z.extend((!n).to_le_bytes());
        z.extend(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for v in raw {
        a = (a + u32::from(v)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend((b << 16 | a).to_be_bytes());
    z
}
