//! A PNG of the pixel board, for checking a layout without a device: the
//! FeatherWing's, or any other size, in its colours or in black and white.

use std::convert::Infallible;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use anyhow::{Context, Result};
use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::{OriginDimensions, Size};
use embedded_graphics_core::pixelcolor::{Rgb888, RgbColor};
use oba_pocket_core::screen::{AlertStyle, Board, Mapped, Panel, Role};

/// The tricolor panel's off-white, black and dull red.
const PAPER: Rgb888 = Rgb888::new(0xEE, 0xEC, 0xE6);
const INK: Rgb888 = Rgb888::new(0x1A, 0x1A, 0x1A);
const RED: Rgb888 = Rgb888::new(0xC0, 0x24, 0x1E);

/// An RGB image the size of the display.
struct Canvas {
    size: Size,
    px: Vec<Rgb888>,
}

impl OriginDimensions for Canvas {
    fn size(&self) -> Size {
        self.size
    }
}

impl DrawTarget for Canvas {
    type Color = Rgb888;
    type Error = Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb888>>>(
        &mut self,
        pixels: I,
    ) -> Result<(), Infallible> {
        let (w, h) = (self.size.width as i32, self.size.height as i32);
        for Pixel(p, c) in pixels {
            if (0..w).contains(&p.x) && (0..h).contains(&p.y) {
                self.px[(p.y * w + p.x) as usize] = c;
            }
        }
        Ok(())
    }
}

/// Draws `board` as `panel` shows it, through the same [`Mapped`] adapter a
/// display driver would use, and writes it to `path` scaled up by `scale`.
/// A panel that draws alerts inverted has two colours, so alerts are black.
pub fn write(board: &Board, panel: &Panel, updated: i64, scale: u32, path: &Path) -> Result<()> {
    let size = panel.size;
    let mono = panel.layout.alert == AlertStyle::Inverse;
    let mut canvas = Canvas {
        size,
        px: vec![PAPER; (size.width * size.height) as usize],
    };
    let mut target = Mapped::new(&mut canvas, |r| match r {
        Role::Paper => PAPER,
        Role::Ink => INK,
        Role::Alert if mono => INK,
        Role::Alert => RED,
    });
    let Ok(()) = board.draw_on(&mut target, panel, Some(updated));

    let scale = scale.max(1);
    let (w, h) = (size.width * scale, size.height * scale);
    // A big display scaled up can pass any sensible image size.
    const MAX_BYTES: u64 = 512 << 20;
    let bytes = u64::from(w) * u64::from(h) * 3;
    anyhow::ensure!(
        bytes <= MAX_BYTES,
        "a {w}x{h} image is too big; use a smaller --scale"
    );
    let mut rgb = Vec::with_capacity(bytes as usize);
    for y in 0..h {
        for x in 0..w {
            let c = canvas.px[((y / scale) * size.width + x / scale) as usize];
            rgb.extend_from_slice(&[c.r(), c.g(), c.b()]);
        }
    }
    let file = File::create(path).with_context(|| format!("creating {}", path.display()))?;
    let mut png = png::Encoder::new(BufWriter::new(file), w, h);
    png.set_color(png::ColorType::Rgb);
    png.write_header()?.write_image_data(&rgb)?;
    Ok(())
}
