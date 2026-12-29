//! The 3D view as block characters: every cell shows two by two blocks of the
//! rendered picture in two colours, so terminals that cannot show pictures
//! still get the 3D view.
//!
//! [`CellPainter`] remembers what the terminal shows and sends only the cells
//! that changed.

use std::fmt::Write as _;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::textmode::ColourMode;
use crate::view3d::Layout;

/// Pictures per second in block characters; `130R_CELLS_FPS` sets 10 to 60.
const DEFAULT_FPS: u64 = 30;
/// Blocks per cell, across and down.
const SPLIT: usize = 2;
/// Picture pixels per block across, for small and for large pictures. A block
/// is twice as tall as it is wide, so twice as many lie under it going down.
const FINE_PIXELS: u32 = 4;
const COARSE_PIXELS: u32 = 2;
/// Widest picture in cells that is drawn with [`FINE_PIXELS`].
const FINE_MAX_COLS: u32 = 140;
/// A cell is sent again only when the new picture fits it better than what it
/// shows by more than this: the squared colour error summed over the four
/// blocks. Differences below it cannot be seen and would only cost bandwidth.
const KEEP_ERROR: i32 = 150;

const GLYPHS: [char; 16] = [
    ' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛', '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█',
];

type Rgb = [i32; 3];

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Tells the overlays whether this session is drawn in block characters. Only
/// the 3D view sets it, before it builds anything.
pub fn set_active(on: bool) {
    ACTIVE.store(on, Ordering::Relaxed);
}

/// True while the 3D view is drawn in block characters.
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// Pictures per second in block characters.
pub fn target_fps() -> u64 {
    engine::profile::env_text("130R_CELLS_FPS")
        .and_then(|raw| raw.trim().parse().ok())
        .filter(|fps| (10..=60).contains(fps))
        .unwrap_or(DEFAULT_FPS)
}

/// How much thicker the mini-map is drawn: a block is several pixels wide.
pub fn overlay_scale() -> f32 {
    if active() { 2.5 } else { 1.0 }
}

/// Picture size for `layout`: a whole number of pixels under every block.
/// `coarse` halves the work for a software renderer.
pub fn picture_dims(layout: &Layout, coarse: bool) -> (u32, u32) {
    let across = if coarse || layout.img_cols > FINE_MAX_COLS {
        COARSE_PIXELS
    } else {
        FINE_PIXELS
    };
    let split = SPLIT as u32;
    (
        layout.img_cols * split * across,
        layout.img_rows * split * across * 2,
    )
}

/// What one terminal cell shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cell {
    /// Bit `i` set: block `i` (left to right, top to bottom) has colour `fg`.
    mask: u8,
    fg: Rgb,
    bg: Rgb,
}

/// Draws pictures into the image rectangle of the terminal.
pub struct CellPainter {
    colour: ColourMode,
    shown: Vec<Option<Cell>>,
    layout: Option<Layout>,
    blocks: Vec<Rgb>,
    out: String,
}

impl CellPainter {
    pub fn new(colour: ColourMode) -> Self {
        Self {
            colour,
            shown: Vec::new(),
            layout: None,
            blocks: Vec::new(),
            out: String::new(),
        }
    }

    /// Forgets what the terminal shows, after it was cleared or something
    /// else may have drawn over it: the next picture is sent whole.
    pub fn forget(&mut self) {
        self.layout = None;
    }

    /// Encodes one RGBA picture as the cells that differ from the last one.
    pub fn encode(&mut self, pixels: &[u8], dims: (u32, u32), layout: &Layout) -> &[u8] {
        let (cols, rows) = (layout.img_cols as usize, layout.img_rows as usize);
        if self.layout != Some(*layout) {
            self.shown.clear();
            self.shown.resize(cols * rows, None);
            self.layout = Some(*layout);
        }
        self.average(pixels, dims, cols * SPLIT, rows * SPLIT);
        self.out.clear();
        let mut pen: Option<(Rgb, Rgb)> = None;
        for row in 0..rows {
            let mut at: Option<usize> = None;
            for col in 0..cols {
                let quad = self.quad(col, row, cols * SPLIT);
                let (mut cell, error) = best_cell(&quad);
                if self.colour == ColourMode::Ansi256 {
                    cell.fg = palette_rgb(nearest(cell.fg));
                    cell.bg = palette_rgb(nearest(cell.bg));
                }
                let error = if self.colour == ColourMode::Ansi256 {
                    cell_error(&cell, &quad)
                } else {
                    error
                };
                let slot = &mut self.shown[row * cols + col];
                if slot.is_some_and(|old| cell_error(&old, &quad) <= error + KEEP_ERROR) {
                    continue;
                }
                *slot = Some(cell);
                if at != Some(col) {
                    let _ = write!(
                        self.out,
                        "\x1b[{};{}H",
                        layout.img_row0 + 1 + row,
                        layout.img_col0 + 1 + col
                    );
                }
                at = Some(col + 1);
                // A blank cell shows no foreground: keep the pen's.
                let fg = match pen {
                    Some((fg, _)) if cell.mask == 0 => fg,
                    _ => cell.fg,
                };
                write_pen(&mut self.out, self.colour, pen, fg, cell.bg);
                pen = Some((fg, cell.bg));
                self.out.push(GLYPHS[usize::from(cell.mask)]);
            }
        }
        if pen.is_some() {
            self.out.push_str("\x1b[0m");
        }
        self.out.as_bytes()
    }

    /// Averages the picture into `wide` by `high` blocks.
    fn average(&mut self, pixels: &[u8], dims: (u32, u32), wide: usize, high: usize) {
        let (width, height) = (dims.0 as usize, dims.1 as usize);
        self.blocks.clear();
        self.blocks.reserve(wide * high);
        for y in 0..high {
            let top = y * height / high;
            let bottom = ((y + 1) * height / high).max(top + 1);
            for x in 0..wide {
                let left = x * width / wide;
                let right = ((x + 1) * width / wide).max(left + 1);
                let mut sum = [0i32; 3];
                for line in top..bottom {
                    let start = (line * width + left) * 4;
                    let end = (line * width + right) * 4;
                    for pixel in pixels[start..end].as_chunks::<4>().0 {
                        for (total, value) in sum.iter_mut().zip(pixel) {
                            *total += i32::from(*value);
                        }
                    }
                }
                let count = ((bottom - top) * (right - left)) as i32;
                self.blocks.push(sum.map(|total| total / count));
            }
        }
    }

    fn quad(&self, col: usize, row: usize, wide: usize) -> [Rgb; 4] {
        let top = row * SPLIT * wide + col * SPLIT;
        let bottom = top + wide;
        [
            self.blocks[top],
            self.blocks[top + 1],
            self.blocks[bottom],
            self.blocks[bottom + 1],
        ]
    }
}

fn distance(a: Rgb, b: Rgb) -> i32 {
    let mut sum = 0;
    for (left, right) in a.into_iter().zip(b) {
        sum += (left - right) * (left - right);
    }
    sum
}

fn cell_error(cell: &Cell, quad: &[Rgb; 4]) -> i32 {
    let mut error = 0;
    for (index, block) in quad.iter().enumerate() {
        let on = (cell.mask >> index) & 1 == 1;
        error += distance(*block, if on { cell.fg } else { cell.bg });
    }
    error
}

/// The mean of the blocks whose mask bit equals `on`.
fn mean(quad: &[Rgb; 4], mask: u8, on: bool) -> Rgb {
    let mut sum = [0i32; 3];
    let mut count = 0;
    for (index, block) in quad.iter().enumerate() {
        if ((mask >> index) & 1 == 1) == on {
            for (total, value) in sum.iter_mut().zip(block) {
                *total += value;
            }
            count += 1;
        }
    }
    if count == 0 {
        return sum;
    }
    // Steps of four are invisible and make runs of equal colours longer.
    sum.map(|total| (total / count) & !3)
}

/// The two colours and the shape that come closest to `quad`, with the error
/// that remains. Half of the shapes suffice: the others swap the colours.
fn best_cell(quad: &[Rgb; 4]) -> (Cell, i32) {
    let mut best: Option<(Cell, i32)> = None;
    for mask in 0..8u8 {
        let cell = Cell {
            mask,
            fg: mean(quad, mask, true),
            bg: mean(quad, mask, false),
        };
        let error = cell_error(&cell, quad);
        if best.is_none_or(|(_, least)| error < least) {
            best = Some((cell, error));
        }
    }
    best.expect("eight shapes were tried")
}

fn write_pen(out: &mut String, colour: ColourMode, pen: Option<(Rgb, Rgb)>, fg: Rgb, bg: Rgb) {
    let new_fg = pen.is_none_or(|(old, _)| old != fg);
    let new_bg = pen.is_none_or(|(_, old)| old != bg);
    if !new_fg && !new_bg {
        return;
    }
    out.push_str("\x1b[");
    if new_fg {
        write_colour(out, colour, 38, fg);
    }
    if new_bg {
        if new_fg {
            out.push(';');
        }
        write_colour(out, colour, 48, bg);
    }
    out.push('m');
}

fn write_colour(out: &mut String, colour: ColourMode, ground: u8, rgb: Rgb) {
    let _ = match colour {
        ColourMode::TrueColor => write!(out, "{ground};2;{};{};{}", rgb[0], rgb[1], rgb[2]),
        ColourMode::Ansi256 => write!(out, "{ground};5;{}", nearest(rgb)),
    };
}

/// Levels of the six steps per channel in the 256-colour cube.
const CUBE_LEVELS: [i32; 6] = [0, 95, 135, 175, 215, 255];
/// First cube colour and first grey of the 256-colour palette; the sixteen
/// colours below them look different in every terminal.
const CUBE_START: usize = 16;
const GREY_START: usize = 232;

/// RGB value of palette entry `index` (16 to 255).
fn palette_rgb(index: u8) -> Rgb {
    let index = usize::from(index);
    if index >= GREY_START {
        return [8 + 10 * (index - GREY_START) as i32; 3];
    }
    let cube = index.saturating_sub(CUBE_START);
    [
        CUBE_LEVELS[cube / 36],
        CUBE_LEVELS[cube / 6 % 6],
        CUBE_LEVELS[cube % 6],
    ]
}

/// Nearest entry of the 256-colour palette, from a table built on first use.
fn nearest(rgb: Rgb) -> u8 {
    const STEPS: usize = 64;
    static TABLE: OnceLock<Vec<u8>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table = Vec::with_capacity(STEPS * STEPS * STEPS);
        for r in 0..STEPS {
            for g in 0..STEPS {
                for b in 0..STEPS {
                    table.push(nearest_uncached(
                        [r, g, b].map(|step| (step * 4 + 2) as i32),
                    ));
                }
            }
        }
        table
    });
    let [r, g, b] = rgb.map(|value| (value.clamp(0, 255) / 4) as usize);
    table[(r * STEPS + g) * STEPS + b]
}

fn nearest_uncached(rgb: Rgb) -> u8 {
    let mut best = CUBE_START as u8;
    for index in CUBE_START as u8..=u8::MAX {
        if perceived_distance(rgb, palette_rgb(index)) < perceived_distance(rgb, palette_rgb(best))
        {
            best = index;
        }
    }
    best
}

/// Colour distance that counts brightness and hue apart. With the palette's
/// coarse steps the plain distance turns blue skies purple.
fn perceived_distance(a: Rgb, b: Rgb) -> i32 {
    let brightness = |rgb: Rgb| (30 * rgb[0] + 59 * rgb[1] + 11 * rgb[2]) / 100;
    let (left, right) = (brightness(a), brightness(b));
    (left - right) * (left - right)
        + distance(a.map(|value| value - left), b.map(|value| value - right))
}

#[cfg(test)]
mod tests {
    use super::{CellPainter, palette_rgb, picture_dims};
    use crate::textmode::ColourMode;
    use crate::view3d::Layout;

    fn layout() -> Layout {
        Layout::blocks(80, 24, 1).expect("80x24 fits")
    }

    fn plain(layout: &Layout, rgb: [u8; 3]) -> (Vec<u8>, (u32, u32)) {
        let dims = picture_dims(layout, false);
        let pixel = [rgb[0], rgb[1], rgb[2], 255];
        (pixel.repeat((dims.0 * dims.1) as usize), dims)
    }

    #[test]
    fn a_picture_is_sent_whole_once_and_then_only_where_it_changes() {
        let layout = layout();
        let mut painter = CellPainter::new(ColourMode::TrueColor);
        let (mut pixels, dims) = plain(&layout, [40, 80, 120]);
        let first = String::from_utf8(painter.encode(&pixels, dims, &layout).to_vec()).unwrap();
        assert_eq!(first.matches(' ').count(), 80 * layout.img_rows as usize);
        assert!(first.contains("48;2;40;80;120"));
        assert!(painter.encode(&pixels, dims, &layout).is_empty());

        // The top left block turns white: one cell, at the picture's corner.
        for y in 0..(dims.1 / (layout.img_rows * 2)) {
            for x in 0..(dims.0 / (layout.img_cols * 2)) {
                let at = ((y * dims.0 + x) * 4) as usize;
                pixels[at..at + 3].fill(255);
            }
        }
        let change = String::from_utf8(painter.encode(&pixels, dims, &layout).to_vec()).unwrap();
        assert_eq!(change.matches('▘').count(), 1, "{change:?}");
        assert!(change.starts_with(&format!("\x1b[{};1H", layout.img_row0 + 1)));

        painter.forget();
        assert!(painter.encode(&pixels, dims, &layout).len() > first.len() / 2);
    }

    #[test]
    fn a_slow_drift_never_leaves_a_cell_far_from_the_picture() {
        let layout = layout();
        let mut painter = CellPainter::new(ColourMode::TrueColor);
        for level in 0..=200u8 {
            let (pixels, dims) = plain(&layout, [level; 3]);
            let _ = painter.encode(&pixels, dims, &layout);
            let shown = painter.shown[0].expect("the cell was drawn").bg[0];
            assert!((shown - i32::from(level)).abs() <= 5, "{shown} for {level}");
        }
    }

    #[test]
    fn a_new_layout_is_drawn_from_scratch() {
        let mut painter = CellPainter::new(ColourMode::TrueColor);
        for layout in [layout(), Layout::blocks(100, 30, 1).expect("100x30 fits")] {
            let (pixels, dims) = plain(&layout, [10, 20, 30]);
            let text = String::from_utf8(painter.encode(&pixels, dims, &layout).to_vec()).unwrap();
            let cells = (layout.img_cols * layout.img_rows) as usize;
            assert_eq!(text.matches(' ').count(), cells);
        }
    }

    #[test]
    fn without_truecolour_only_palette_colours_are_used() {
        let layout = layout();
        let mut painter = CellPainter::new(ColourMode::Ansi256);
        let (pixels, dims) = plain(&layout, [250, 0, 0]);
        let text = String::from_utf8(painter.encode(&pixels, dims, &layout).to_vec()).unwrap();
        assert!(text.contains("48;5;196") && !text.contains(";2;"));
        assert_eq!(super::nearest([128, 128, 128]), 244);
        assert_eq!(palette_rgb(244), [128; 3]);
        assert_eq!(palette_rgb(196), [255, 0, 0]);
    }
}
