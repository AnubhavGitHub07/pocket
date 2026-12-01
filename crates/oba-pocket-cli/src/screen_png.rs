//! A PNG of the e-ink board, for checking the layout without a device.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use anyhow::{Context, Result};
use oba_pocket_core::screen::{Frame, HEIGHT, Ink, WIDTH};

pub fn write(frame: &Frame, scale: u32, path: &Path) -> Result<()> {
    let scale = scale.max(1);
    let (w, h) = (WIDTH * scale, HEIGHT * scale);
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            rgb.extend_from_slice(match frame.get((x / scale) as i32, (y / scale) as i32) {
                // The panel's off-white and its dull red.
                Ink::White => &[0xEE, 0xEC, 0xE6],
                Ink::Black => &[0x1A, 0x1A, 0x1A],
                Ink::Red => &[0xC0, 0x24, 0x1E],
            });
        }
    }
    let file = File::create(path).with_context(|| format!("creating {}", path.display()))?;
    let mut png = png::Encoder::new(BufWriter::new(file), w, h);
    png.set_color(png::ColorType::Rgb);
    png.write_header()?.write_image_data(&rgb)?;
    Ok(())
}
