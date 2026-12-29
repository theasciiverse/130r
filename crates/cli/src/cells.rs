//! The 3D picture as quadrant block characters, for truecolour terminals that
//! cannot show pictures. `130R_CELLS=1` uses it in every terminal, `0` in none.
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::view3d::Layout;

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Decides whether the 3D view is drawn in block characters, from what the
/// terminal can do.
pub fn choose(pictures: bool, truecolour_terminal: bool) -> bool {
    let on = match std::env::var("130R_CELLS").ok().as_deref() {
        Some("0") => false,
        Some(_) => true,
        None => !pictures && truecolour_terminal,
    };
    ACTIVE.store(on, Ordering::Relaxed);
    on
}

/// True while the 3D view is drawn in block characters.
pub fn enabled() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// Frames per second in block characters.
pub fn target_fps() -> u64 {
    std::env::var("130R_CELLS_FPS")
        .ok()
        .and_then(|raw| raw.parse().ok())
        .filter(|fps| (10..=60).contains(fps))
        .unwrap_or(30)
}

/// How much thicker the mini-map is drawn: a block is several pixels wide.
pub fn overlay_scale() -> f32 {
    if enabled() { 2.5 } else { 1.0 }
}

const GLYPHS: [char; 16] = [
    ' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛', '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█',
];

pub fn encode(px: &[u8], dims: (u32, u32), layout: &Layout) -> Vec<u8> {
    let (w, h) = (dims.0 as usize, dims.1 as usize);
    let (cols, rows) = (layout.img_cols as usize, layout.img_rows as usize);
    let (sw, sh) = (cols * 2, rows * 2);
    let mut sub = vec![[0i32; 3]; sw * sh];
    for y in 0..sh {
        let (y0, y1) = (y * h / sh, ((y + 1) * h / sh).max(y * h / sh + 1));
        for x in 0..sw {
            let (x0, x1) = (x * w / sw, ((x + 1) * w / sw).max(x * w / sw + 1));
            let mut sum = [0i32; 3];
            let mut n = 0;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let i = (yy * w + xx) * 4;
                    for c in 0..3 {
                        sum[c] += i32::from(px[i + c]);
                    }
                    n += 1;
                }
            }
            sub[y * sw + x] = sum.map(|v| v / n);
        }
    }
    let mut out = String::with_capacity(cols * rows * 30);
    let mut cur: Option<([i32; 3], [i32; 3])> = None;
    for r in 0..rows {
        let _ = write!(out, "\x1b[{};{}H", layout.img_row0 + 1 + r, layout.img_col0 + 1);
        for c in 0..cols {
            let q = [
                sub[2 * r * sw + 2 * c],
                sub[2 * r * sw + 2 * c + 1],
                sub[(2 * r + 1) * sw + 2 * c],
                sub[(2 * r + 1) * sw + 2 * c + 1],
            ];
            let mut best = (i32::MAX, 0usize, [0; 3], [0; 3]);
            for mask in 0..8usize {
                let avg = |on: bool| {
                    let mut s = [0; 3];
                    let mut n = 0;
                    for (i, p) in q.iter().enumerate() {
                        if ((mask >> i) & 1 == 1) == on {
                            for k in 0..3 {
                                s[k] += p[k];
                            }
                            n += 1;
                        }
                    }
                    if n == 0 { s } else { s.map(|v| (v / n) & !3) }
                };
                let (fg, bg) = (avg(true), avg(false));
                let mut err = 0;
                for (i, p) in q.iter().enumerate() {
                    let t = if (mask >> i) & 1 == 1 { fg } else { bg };
                    for k in 0..3 {
                        err += (p[k] - t[k]) * (p[k] - t[k]);
                    }
                }
                if err < best.0 {
                    best = (err, mask, fg, bg);
                }
            }
            let (_, mask, fg, bg) = best;
            if cur.is_none_or(|(_, b)| b != bg) {
                let _ = write!(out, "\x1b[48;2;{};{};{}m", bg[0], bg[1], bg[2]);
            }
            let fg_now = if mask == 0 { cur.map_or(fg, |(f, _)| f) } else { fg };
            if cur.is_none_or(|(f, _)| f != fg_now) {
                let _ = write!(out, "\x1b[38;2;{};{};{}m", fg_now[0], fg_now[1], fg_now[2]);
            }
            cur = Some((fg_now, bg));
            out.push(GLYPHS[mask]);
        }
    }
    out.push_str("\x1b[0m");
    out.into_bytes()
}
