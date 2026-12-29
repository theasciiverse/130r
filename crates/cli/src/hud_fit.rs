//! Fits the HUD rows to terminals narrower than the 120 columns they were
//! written for. The HUD is drawn on a wide grid first; its fields ("LABEL
//! value") are then copied to the terminal's rows, the most useful ones first,
//! so a narrow terminal loses whole fields instead of the end of every row.

use std::fmt::Write as _;

use crate::textmode::{Grid, INK_LABEL, INK_WARN};

/// Terminals this wide show the HUD rows as they are.
pub const FULL_COLS: usize = 120;
/// Width of the grid the HUD is drawn on before it is fitted.
pub const WIDE_COLS: usize = 260;
/// HUD rows on the wide grid.
pub const WIDE_ROWS: usize = 5;
/// Blank cells kept between two fields.
const FIELD_GAP: usize = 2;
/// Terminals narrower than this get the short jump start warning.
const WARNING_COLS: usize = 84;
const SHORT_WARNING: &str = " After the third red light stay still: moving is a jump start.";

/// Fields of the telemetry row, the most useful first.
const DRIVE_FIELDS: [&str; 8] = [
    "SPEED", "GEAR", "THR", "BRK", "BOOST", "RPM", "AERO", "OVERTAKE",
];
/// The same with manual gears and aero.
const MANUAL_DRIVE_FIELDS: [&str; 8] = [
    "SPEED", "GEAR", "RPM", "AERO", "OVERTAKE", "BOOST", "BRK", "THR",
];
/// Fields of the lap and race rows, the most useful first. `CURRENT` is the
/// running lap time of a Time Trial.
const LAP_FIELDS: [&str; 20] = [
    "POS", "PHASE", "LAP", "CURRENT", "TIME", "GAP", "TYRE", "BEST", "DELTA", "BATTERY",
    "AERO DMG", "LAST", "WEATHER", "SECTOR", "S1", "S2", "S3", "OUT LAP", "BIAS", "FLAGS",
];

/// What the five HUD rows on the wide grid hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudRows {
    /// Title, telemetry, two rows of lap fields and flags.
    Driving,
    /// Title, telemetry, start lights, launch guidance and warning.
    Start,
}

/// One labelled field on the wide grid.
struct Field {
    row: usize,
    start: usize,
    end: usize,
    rank: usize,
}

impl Field {
    fn width(&self) -> usize {
        self.end - self.start
    }
}

/// Copies the HUD (all but the title) from `wide` to `rows` rows of `out`,
/// the title row included in the count: five, or four in the block view.
pub fn fit(wide: &Grid, out: &mut Grid, kind: HudRows, manual: bool, rows: usize) {
    let compact = rows < WIDE_ROWS;
    match kind {
        HudRows::Driving => {
            let drive = if manual {
                &MANUAL_DRIVE_FIELDS
            } else {
                &DRIVE_FIELDS
            };
            let _ = place(wide, out, fields(wide, &[1], drive), 1);
            let mut rest = fields(wide, &[2, 3], &LAP_FIELDS);
            for row in 2..rows - 1 {
                rest = place(wide, out, rest, row);
            }
            copy_row(wide, WIDE_ROWS - 1, out, rows - 1);
        }
        HudRows::Start => {
            // The launch needs the lights and the guidance; the compact HUD
            // drops the telemetry of the standing car for them.
            let first = if compact { 2 } else { 1 };
            for (at, row) in (first..WIDE_ROWS).enumerate() {
                copy_row(wide, row, out, at + 1);
            }
            let warning = rows - 1;
            if out.cols() < WARNING_COLS && wide.ink(1, WIDE_ROWS - 1) == Some(INK_WARN) {
                clear_row(out, warning);
                out.put_str(1, warning, SHORT_WARNING, INK_WARN, false);
            }
        }
    }
}

/// The title without the parts that do not fit into `width` cells: first the
/// game's name, then the team in brackets.
pub fn fit_title(title: &str, width: usize) -> &str {
    let mut text = title;
    if text.chars().count() > width {
        text = text.strip_prefix("130R | ").unwrap_or(text);
    }
    if text.chars().count() > width
        && let Some((head, _)) = text.rsplit_once(" (")
    {
        text = head;
    }
    text
}

/// Joins the hint `items` that fit into `width` cells. Every item carries a
/// rank; the highest ranks are left out first and the order stays.
pub fn fit_hints(items: &[(u8, String)], width: usize) -> String {
    let mut limit = items.iter().map(|(rank, _)| *rank).max().unwrap_or(0);
    loop {
        let mut line = String::new();
        for (_, item) in items.iter().filter(|(rank, _)| *rank <= limit) {
            let gap = if line.is_empty() { " " } else { "  " };
            let _ = write!(line, "{gap}{item}");
        }
        if line.chars().count() <= width || limit == 0 {
            return line;
        }
        limit -= 1;
    }
}

/// The first of `candidates` that fits into `width` cells, or the last one.
pub fn first_fitting(candidates: &[String], width: usize) -> String {
    candidates
        .iter()
        .find(|text| text.chars().count() <= width)
        .or(candidates.last())
        .cloned()
        .unwrap_or_default()
}

/// Finds the labelled fields of `rows`, ranked by their place in `order`.
fn fields(grid: &Grid, rows: &[usize], order: &[&str]) -> Vec<Field> {
    let mut found: Vec<Field> = Vec::new();
    for &row in rows {
        let first = found.len();
        let mut label = String::new();
        let mut in_label = false;
        for col in 0..grid.cols() {
            let is_label = grid.ink(col, row) == Some(INK_LABEL);
            let glyph = grid.glyph(col, row);
            if is_label {
                if !in_label {
                    label.clear();
                    found.push(Field {
                        row,
                        start: col,
                        end: col + 1,
                        rank: order.len(),
                    });
                }
                label.push(glyph);
            } else if in_label && let Some(field) = found.last_mut() {
                field.rank = order
                    .iter()
                    .position(|name| *name == label)
                    .unwrap_or(order.len());
            }
            in_label = is_label;
            if glyph != ' '
                && found.len() > first
                && let Some(field) = found.last_mut()
            {
                field.end = col + 1;
            }
        }
    }
    found
}

/// Copies the best ranked fields that fit into `row`, in their order on the
/// wide grid, and returns the others.
fn place(wide: &Grid, out: &mut Grid, mut all: Vec<Field>, row: usize) -> Vec<Field> {
    let room = out.cols().saturating_sub(2);
    let mut ranks: Vec<usize> = all.iter().map(|field| field.rank).collect();
    ranks.sort_unstable();
    let mut used = 0;
    let mut limit = None;
    ranks.dedup();
    for rank in ranks {
        let width: usize = all
            .iter()
            .filter(|field| field.rank == rank)
            .map(|field| field.width() + FIELD_GAP)
            .sum();
        if used + width > room + FIELD_GAP {
            break;
        }
        used += width;
        limit = Some(rank);
    }
    let rest = match limit {
        Some(limit) => {
            let taken = all.iter().filter(|field| field.rank <= limit).count();
            // Spread the fields as widely as the full HUD does when they fit.
            let gap = if used + taken <= room {
                FIELD_GAP + 1
            } else {
                FIELD_GAP
            };
            let rest = all.iter().any(|field| field.rank > limit);
            let mut col = 1;
            for field in all.iter().filter(|field| field.rank <= limit) {
                wide.copy_to(field.row, field.start, field.end, out, row, col);
                col += field.width() + gap;
            }
            rest.then_some(limit)
        }
        None => None,
    };
    match rest {
        Some(limit) => all.retain(|field| field.rank > limit),
        None => all.clear(),
    }
    all
}

fn copy_row(wide: &Grid, from: usize, out: &mut Grid, to: usize) {
    let cols = out.cols();
    wide.copy_to(from, 0, cols, out, to, 0);
}

fn clear_row(grid: &mut Grid, row: usize) {
    for col in 0..grid.cols() {
        grid.put(col, row, ' ', INK_LABEL, false);
    }
}

#[cfg(test)]
mod tests {
    use super::{fit_hints, fit_title};

    #[test]
    fn the_title_loses_the_name_first_and_the_team_second() {
        let title = "130R | Circuit de Monaco | Quick Race | Ada (Asterion Motorsport)";
        assert_eq!(fit_title(title, 80), title);
        assert_eq!(fit_title(title, 60), &title[7..]);
        assert_eq!(fit_title(title, 50), "Circuit de Monaco | Quick Race | Ada");
    }

    #[test]
    fn hints_lose_whole_items_and_keep_their_order() {
        let items = [
            (0, "P pause".to_string()),
            (2, "R reset".to_string()),
            (1, "Q/E shift".to_string()),
        ];
        assert_eq!(fit_hints(&items, 80), " P pause  R reset  Q/E shift");
        assert_eq!(fit_hints(&items, 20), " P pause  Q/E shift");
        assert_eq!(fit_hints(&items, 5), " P pause");
    }
}
