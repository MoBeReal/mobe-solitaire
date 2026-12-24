// The game's icon, drawn pixel by pixel: a small card with a red diamond on a green
// rounded square. Used for the window (src/main.rs) and, on Windows, for the .exe file
// itself (build.rs includes this file). Plain Rust only, so both can use it.

/// RGBA pixels (4 bytes each, rows from the top) of a `size` x `size` icon.
pub fn icon_pixels(size: usize) -> Vec<u8> {
    let mut px = Vec::with_capacity(size * size * 4);
    let edge = 1.5 / size as f32;
    for y in 0..size {
        for x in 0..size {
            let u = (x as f32 + 0.5) / size as f32;
            let v = (y as f32 + 0.5) / size as f32;
            // Rounded green square.
            let (cu, cv) = ((u - 0.5).abs(), (v - 0.5).abs());
            let r = 0.16;
            let outside = cu > 0.5 - r && cv > 0.5 - r && (cu - (0.5 - r)).hypot(cv - (0.5 - r)) > r;
            let card = (0.2..=0.8).contains(&u) && (0.1..=0.9).contains(&v);
            let border = card && !((0.2 + edge..=0.8 - edge).contains(&u) && (0.1 + edge..=0.9 - edge).contains(&v));
            let diamond = (u - 0.5).abs() / 0.2 + (v - 0.5).abs() / 0.28 <= 1.0;
            let rgba = if outside {
                [0, 0, 0, 0]
            } else if diamond {
                [205, 23, 31, 255]
            } else if border {
                [128, 132, 128, 255]
            } else if card {
                [252, 252, 247, 255]
            } else {
                [18, 102, 59, 255]
            };
            px.extend_from_slice(&rgba);
        }
    }
    px
}

/// A Windows .ico file holding the icon at several sizes (uncompressed 32-bit images).
#[allow(dead_code)] // used by build.rs, not by the game itself
pub fn ico_file(sizes: &[usize]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&size| {
            let rgba = icon_pixels(size);
            let mut img = Vec::new();
            // BITMAPINFOHEADER; the height counts the image and its mask, hence * 2.
            img.extend_from_slice(&40u32.to_le_bytes());
            img.extend_from_slice(&(size as i32).to_le_bytes());
            img.extend_from_slice(&(size as i32 * 2).to_le_bytes());
            img.extend_from_slice(&1u16.to_le_bytes());
            img.extend_from_slice(&32u16.to_le_bytes());
            img.extend_from_slice(&[0u8; 24]);
            // Pixels bottom row first, as blue-green-red-alpha.
            for y in (0..size).rev() {
                for x in 0..size {
                    let i = (y * size + x) * 4;
                    img.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
                }
            }
            // The (unused) transparency mask: one bit per pixel, rows padded to 4 bytes.
            let row_bytes = size.div_ceil(32) * 4;
            img.extend(std::iter::repeat_n(0u8, row_bytes * size));
            img
        })
        .collect();
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len();
    for (&size, img) in sizes.iter().zip(&images) {
        let dim = if size >= 256 { 0 } else { size as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(img.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += img.len();
    }
    for img in images {
        out.extend(img);
    }
    out
}
