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
