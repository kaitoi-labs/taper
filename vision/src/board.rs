//! A deterministic contact sheet. Labels use a small original bitmap alphabet.
//! Callers can render the full UTF-8 labels from the JSON when displaying the result.
use image::{imageops, ImageEncoder, Rgb, RgbImage, RgbaImage};
use photo_core::{Bounds, Result, Size};
const BG: [u8; 3] = [248, 247, 242];
pub struct Board(RgbImage);
impl Board {
    pub fn new(rows: usize) -> Self {
        let mut canvas = RgbImage::from_pixel(1080, 42 + 268 * rows as u32, Rgb(BG));
        for (i, name) in ["Reference", "Saved best", "Candidate"].iter().enumerate() {
            label(&mut canvas, 18 + i as u32 * 354, 14, name, 2);
        }
        Self(canvas)
    }
    pub fn row(&mut self, n: usize, name: &str) {
        // Preserve each full region ID in JSON, use the row number for
        // characters that have no glyph in the compact bitmap alphabet.
        let fallback;
        let title = if name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-'))
        {
            name
        } else {
            fallback = format!("Region {}", n + 1);
            &fallback
        };
        label(&mut self.0, 18, 46 + n as u32 * 268, title, 2);
    }
    pub fn place(
        &mut self,
        n: usize,
        column: usize,
        frame: &RgbaImage,
        b: Bounds,
    ) -> Result<Bounds> {
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        let Size(dw, dh) = Size(w, h).fit(Size(344, 228))?;
        let x = 186 + 354 * column as u32 - dw / 2;
        let y = 69 + 268 * n as u32;
        // Composite before filtering. Hidden RGB must not leak into edges.
        let mut crop = RgbImage::new(w, h);
        for (cx, cy, v) in crop.enumerate_pixels_mut() {
            let p = frame.get_pixel(b[0] + cx, b[1] + cy);
            let a = p[3] as u32;
            for c in 0..3 {
                v[c] = ((p[c] as u32 * a + BG[c] as u32 * (255 - a) + 127) / 255) as u8;
            }
        }
        let resized = imageops::resize(&crop, dw, dh, imageops::FilterType::Lanczos3);
        imageops::replace(&mut self.0, &resized, x.into(), y.into());
        Ok([x, y, x + dw, y + dh])
    }
    pub fn encode(self) -> Result<Vec<u8>> {
        let mut result = Vec::new();
        let (w, h) = self.0.dimensions();
        image::codecs::png::PngEncoder::new(&mut result)
            .write_image(&self.0, w, h, image::ExtendedColorType::Rgb8)
            .map_err(|_| "encode_failed")?;
        Ok(result)
    }
}
fn label(im: &mut RgbImage, x: u32, y: u32, text: &str, k: u32) {
    for (i, c) in text.chars().enumerate() {
        let glyph = match c.to_ascii_uppercase() {
            'A' => [14, 17, 17, 31, 17, 17, 17],
            'B' => [30, 17, 17, 30, 17, 17, 30],
            'C' => [15, 16, 16, 16, 16, 16, 15],
            'D' => [30, 17, 17, 17, 17, 17, 30],
            'E' => [31, 16, 16, 30, 16, 16, 31],
            'F' => [31, 16, 16, 30, 16, 16, 16],
            'G' => [15, 16, 16, 23, 17, 17, 15],
            'H' => [17, 17, 17, 31, 17, 17, 17],
            'I' => [14, 4, 4, 4, 4, 4, 14],
            'J' => [7, 2, 2, 2, 2, 18, 12],
            'K' => [17, 18, 20, 24, 20, 18, 17],
            'L' => [16, 16, 16, 16, 16, 16, 31],
            'M' => [17, 27, 21, 21, 17, 17, 17],
            'N' => [17, 25, 25, 21, 19, 19, 17],
            'O' => [14, 17, 17, 17, 17, 17, 14],
            'P' => [30, 17, 17, 30, 16, 16, 16],
            'Q' => [14, 17, 17, 17, 21, 18, 13],
            'R' => [30, 17, 17, 30, 20, 18, 17],
            'S' => [15, 16, 16, 14, 1, 1, 30],
            'T' => [31, 4, 4, 4, 4, 4, 4],
            'U' => [17, 17, 17, 17, 17, 17, 14],
            'V' => [17, 17, 17, 17, 17, 10, 4],
            'W' => [17, 17, 17, 21, 21, 27, 17],
            'X' => [17, 17, 10, 4, 10, 17, 17],
            'Y' => [17, 17, 10, 4, 4, 4, 4],
            'Z' => [31, 1, 2, 4, 8, 16, 31],
            '0' => [14, 17, 19, 21, 25, 17, 14],
            '1' => [4, 12, 4, 4, 4, 4, 14],
            '2' => [14, 17, 1, 2, 4, 8, 31],
            '3' => [30, 1, 1, 14, 1, 1, 30],
            '4' => [2, 6, 10, 18, 31, 2, 2],
            '5' => [31, 16, 16, 30, 1, 1, 30],
            '6' => [14, 16, 16, 30, 17, 17, 14],
            '7' => [31, 1, 2, 4, 8, 8, 8],
            '8' => [14, 17, 17, 14, 17, 17, 14],
            '9' => [14, 17, 17, 15, 1, 1, 14],
            '-' => [0, 0, 0, 31, 0, 0, 0],
            ' ' => [0; 7],
            _ => [14, 17, 1, 2, 4, 0, 4],
        };
        for j in 0..7 * k {
            for z in 0..5 * k {
                if (glyph[(j / k) as usize] & (16 >> (z / k))) != 0 {
                    im.put_pixel(x + i as u32 * 6 * k + z, y + j, Rgb([49, 47, 43]));
                }
            }
        }
    }
}
