//! Pixel clean-up between the shell's icon bitmap and the PNG we cache.

/// An image as straight (not premultiplied) BGRA bytes, top row first.
#[derive(Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// Alpha at or below this counts as empty when trimming margins.
const EMPTY_ALPHA: u8 = 8;

/// Prepares a shell icon for saving: fixes icons without an alpha channel,
/// undoes alpha premultiplication, and crops away empty margins when the
/// icon only fills a small part of the canvas (the shell centres a 32 or
/// 48 px icon in a 256 px image when the exe has nothing bigger).
/// `None` if the image is empty.
pub fn prepare(width: u32, height: u32, mut bgra: Vec<u8>) -> Option<Image> {
    if bgra.len() != width as usize * height as usize * 4 || width == 0 || height == 0 {
        return None;
    }
    let has_alpha = bgra.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    if !has_alpha {
        // Old-style icon: no alpha at all. Opaque if it has any colour.
        if bgra.iter().all(|&b| b == 0) {
            return None;
        }
        bgra.as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|px| px[3] = 255);
    }
    for [b, g, r, a] in bgra.as_chunks_mut::<4>().0 {
        let alpha = u32::from(*a);
        if alpha > 0 && alpha < 255 {
            for channel in [b, g, r] {
                let straight = (u32::from(*channel) * 255 + alpha / 2) / alpha;
                *channel = straight.min(255) as u8;
            }
        }
    }
    let image = Image {
        width,
        height,
        bgra,
    };
    let (left, top, right, bottom) = content_bounds(&image)?;
    let side = (right - left).max(bottom - top);
    if side * 2 > width.min(height) {
        return Some(image); // fills the canvas well enough already
    }
    let margin = (side / 16).max(1);
    let side = (side + 2 * margin).min(width.min(height));
    let center_x = (left + right) / 2;
    let center_y = (top + bottom) / 2;
    let x0 = center_x.saturating_sub(side / 2).min(width - side);
    let y0 = center_y.saturating_sub(side / 2).min(height - side);
    Some(crop(&image, x0, y0, side))
}

/// Centers a wide or tall picture on a transparent square, so it's never
/// stretched when shown as an icon.
pub fn square(image: Image) -> Image {
    if image.width == image.height {
        return image;
    }
    let side = image.width.max(image.height);
    let (x0, y0) = ((side - image.width) / 2, (side - image.height) / 2);
    let mut bgra = vec![0u8; side as usize * side as usize * 4];
    let row_bytes = image.width as usize * 4;
    for (y, row) in image.bgra.chunks_exact(row_bytes).enumerate() {
        let start = ((y0 as usize + y) * side as usize + x0 as usize) * 4;
        bgra[start..start + row_bytes].copy_from_slice(row);
    }
    Image {
        width: side,
        height: side,
        bgra,
    }
}

/// `(left, top, right, bottom)` of the visible pixels, right/bottom exclusive.
fn content_bounds(image: &Image) -> Option<(u32, u32, u32, u32)> {
    let mut bounds: Option<(u32, u32, u32, u32)> = None;
    for (i, px) in image.bgra.as_chunks::<4>().0.iter().enumerate() {
        if px[3] <= EMPTY_ALPHA {
            continue;
        }
        let (x, y) = (i as u32 % image.width, i as u32 / image.width);
        bounds = Some(match bounds {
            None => (x, y, x + 1, y + 1),
            Some((l, t, r, b)) => (l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)),
        });
    }
    bounds
}

fn crop(image: &Image, x0: u32, y0: u32, side: u32) -> Image {
    let row_bytes = side as usize * 4;
    let mut bgra = Vec::with_capacity(row_bytes * side as usize);
    for y in y0..y0 + side {
        let start = (y as usize * image.width as usize + x0 as usize) * 4;
        if let Some(row) = image.bgra.get(start..start + row_bytes) {
            bgra.extend_from_slice(row);
        }
    }
    Image {
        width: side,
        height: side,
        bgra,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(size: u32) -> Vec<u8> {
        vec![0; (size * size * 4) as usize]
    }

    fn paint(bgra: &mut [u8], size: u32, x: u32, y: u32, px: [u8; 4]) {
        let i = ((y * size + x) * 4) as usize;
        bgra[i..i + 4].copy_from_slice(&px);
    }

    #[test]
    fn wide_pictures_are_centred_on_a_square() {
        let red = [0, 0, 255, 255];
        let wide = Image {
            width: 2,
            height: 1,
            bgra: [red, red].concat(),
        };
        let out = square(wide);
        assert_eq!((out.width, out.height), (2, 2));
        // Row 0 is the picture (y0 = 0 for a 1-px-tall image), row 1 transparent.
        assert_eq!(&out.bgra[..8], &[red, red].concat()[..]);
        assert!(out.bgra[8..].iter().all(|&b| b == 0));
    }

    #[test]
    fn premultiplied_colours_are_restored() {
        // 50% transparent white is stored premultiplied as 128,128,128,128.
        let out = prepare(1, 1, vec![128, 128, 128, 128]).unwrap();
        assert_eq!(out.bgra, vec![255, 255, 255, 128]);
    }

    #[test]
    fn icons_without_alpha_become_opaque_and_empty_ones_are_rejected() {
        let out = prepare(1, 1, vec![10, 20, 30, 0]).unwrap();
        assert_eq!(out.bgra, vec![10, 20, 30, 255]);
        assert_eq!(prepare(2, 2, canvas(2)), None);
    }

    #[test]
    fn a_small_icon_centred_in_a_big_canvas_is_cropped() {
        let size = 64;
        let mut bgra = canvas(size);
        for y in 24..40 {
            for x in 24..40 {
                paint(&mut bgra, size, x, y, [1, 2, 3, 255]);
            }
        }
        let out = prepare(size, size, bgra).unwrap();
        assert_eq!((out.width, out.height), (18, 18)); // 16 px + 1 px margin each side
        assert_eq!(out.bgra.len(), 18 * 18 * 4);
        assert_eq!(&out.bgra[..4], &[0, 0, 0, 0]);
        assert_eq!(&out.bgra[(18 + 1) * 4..(18 + 1) * 4 + 4], &[1, 2, 3, 255]);
    }

    #[test]
    fn a_full_size_icon_is_left_alone() {
        let size = 8;
        let mut bgra = canvas(size);
        paint(&mut bgra, size, 0, 0, [9, 9, 9, 255]);
        paint(&mut bgra, size, 7, 7, [9, 9, 9, 255]);
        let out = prepare(size, size, bgra).unwrap();
        assert_eq!((out.width, out.height), (8, 8));
    }
}
