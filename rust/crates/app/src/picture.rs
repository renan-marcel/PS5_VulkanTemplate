// SPDX-License-Identifier: GPL-3.0-or-later
use alloc::{format, vec::Vec};

/// Make a PPM file of half the size from B8G8R8A8 pixels.
pub fn ppm(pixels: &[u32], width: usize, height: usize) -> Vec<u8> {
    let (w, h) = (width / 2, height / 2);
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    out.reserve(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            let at = 2 * (y * width + x);
            let block = [
                pixels[at],
                pixels[at + 1],
                pixels[at + width],
                pixels[at + width + 1],
            ];
            for shift in [16, 8, 0] {
                let sum: u32 = block.iter().map(|p| p >> shift & 255).sum();
                out.push(((sum + 2) / 4) as u8);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::ppm;

    #[test]
    fn blocks_are_averaged_in_rgb_order() {
        // Two blocks: one red, and one half white.
        let (red, white, black) = (0xffff0000, 0xffffffff, 0xff000000);
        let pixels = [red, red, white, black, red, red, black, white];
        assert_eq!(
            ppm(&pixels, 4, 2),
            b"P6\n2 1\n255\n\xff\x00\x00\x80\x80\x80"
        );
    }
}
