//! A terminal's screen, as Desktop's Terminal tab and the browser app draw it: Alacritty's grid painted cell by cell, its
//! colors, and the cell under the pointer. What keys send is in `keys.rs`, the scrollback bar in `scrollbar.rs`.
//! The view that owns the grid feeds it and sends the keys: nothing here knows where the shell runs.

mod keys;
mod scrollbar;

pub use keys::{Wheel, key_bytes, pasted, wheel_action};
pub use scrollbar::Scrollbar;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Line as GridLine, Side};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::palette::Palette;

const FONT_SIZE: f32 = 12.;
/// One line of the grid. A Commands well is sized in these (`side::well`).
pub const LINE_HEIGHT: f32 = 18.;
/// The grid's inset from the terminal's top and bottom edges.
pub const PADDING: f32 = 8.;

/// Where the grid paints: its top left, a cell's width, and the columns and rows that fit.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub origin: Point<Pixels>,
    pub cell: Pixels,
    pub cols: u16,
    pub rows: u16,
}

/// The grid, as large as its parent. `read` makes the terminal the size of the place, and reads what it shows.
pub fn screen(
    colors: TermColors,
    family: SharedString,
    focused: bool,
    read: impl FnOnce(Place, &TermColors, &Font, &mut App) -> Option<Frame> + 'static,
) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let font = font(family);
            let font_id = window.text_system().resolve_font(&font);
            let cell = window
                .text_system()
                .advance(font_id, px(FONT_SIZE), 'm')
                .map(|size| size.width)
                .unwrap_or(px(FONT_SIZE * 0.6));
            let place = Place {
                origin: bounds.origin,
                cell,
                cols: (f32::from(bounds.size.width) / f32::from(cell)).floor().max(2.) as u16,
                rows: (f32::from(bounds.size.height) / LINE_HEIGHT).floor().max(1.) as u16,
            };
            (cell, read(place, &colors, &font, cx))
        },
        move |bounds, (cell, frame), window, cx| {
            let Some(frame) = frame else {
                return;
            };
            let line_height = px(LINE_HEIGHT);
            for (row, line) in frame.lines.into_iter().enumerate() {
                let y = bounds.origin.y + line_height * row as f32;
                for (column, width, color) in line.backgrounds {
                    window.paint_quad(fill(
                        Bounds::new(
                            point(bounds.origin.x + cell * column as f32, y),
                            size(cell * width as f32, line_height),
                        ),
                        color,
                    ));
                }
                if line.text.trim().is_empty() {
                    continue;
                }
                let shaped = window
                    .text_system()
                    .shape_line(line.text.into(), px(FONT_SIZE), &line.runs, Some(cell));
                let _ = shaped.paint(
                    point(bounds.origin.x, y),
                    line_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            if let Some((column, row)) = frame.cursor {
                let cursor = Bounds::new(
                    point(
                        bounds.origin.x + cell * column as f32,
                        bounds.origin.y + line_height * row as f32,
                    ),
                    size(cell, line_height),
                );
                if focused {
                    window.paint_quad(fill(cursor, colors.cursor.opacity(0.55)));
                } else {
                    window.paint_quad(outline(cursor, colors.cursor.opacity(0.7), BorderStyle::Solid));
                }
            }
        },
    )
    .size_full()
}

/// The cell under a window position, as its column and row from 0, and which half of it.
pub fn cell_at(
    position: Point<Pixels>,
    origin: Point<Pixels>,
    cell: Pixels,
    (cols, rows): (u16, u16),
) -> (usize, usize, Side) {
    let x = f32::from(position.x - origin.x).max(0.);
    let y = f32::from(position.y - origin.y).max(0.);
    let cell = f32::from(cell).max(1.);
    let column = ((x / cell) as usize).min(usize::from(cols).saturating_sub(1));
    let row = ((y / LINE_HEIGHT) as usize).min(usize::from(rows).saturating_sub(1));
    let side = if x - column as f32 * cell > cell / 2. {
        Side::Right
    } else {
        Side::Left
    };
    (column, row, side)
}

/// Drops the scrollback and the screen above the cursor's line, and moves that line (the prompt) to the top.
pub fn clear<T: EventListener>(term: &mut Term<T>) {
    term.selection = None;
    let grid = term.grid_mut();
    let lines = grid.screen_lines() as i32;
    let above = grid.cursor.point.line.0;
    if above > 0 {
        grid.scroll_up(&(GridLine(0)..GridLine(lines)), above as usize);
        grid.cursor.point.line = GridLine(0);
    }
    if lines > 1 {
        grid.reset_region(GridLine(1)..);
    }
    grid.clear_history();
}

/// The terminal's colors for the app's theme: the 16 ANSI colors tuned for its background, then xterm's 256.
#[derive(Clone, Copy)]
pub struct TermColors {
    foreground: Hsla,
    pub background: Hsla,
    cursor: Hsla,
    selection: Hsla,
    ansi: [Hsla; 16],
}

impl TermColors {
    pub fn new(palette: Palette) -> TermColors {
        let ansi: [u32; 16] = if palette.dark {
            [
                0x1d1f21, 0xf0726c, 0x7fc27f, 0xe5c07b, 0x6aa9f2, 0xc493e5, 0x5fc4c9, 0xc8c8c8, 0x6b6f76, 0xff8f8a,
                0x9ad69a, 0xf2d391, 0x8fbfff, 0xd7aef0, 0x82dade, 0xffffff,
            ]
        } else {
            [
                0x1f2328, 0xc4322b, 0x2f7d32, 0x8a6100, 0x1f5fbf, 0x8340b0, 0x167c86, 0x6e7781, 0x57606a, 0xd8453e,
                0x3a8f3e, 0x9e7100, 0x2f6fd6, 0x9554c4, 0x1c8f9a, 0x8c959f,
            ]
        };
        TermColors {
            foreground: palette.foreground,
            // The pane's own fill, so a shell sits flush in the Workbench.
            background: palette.sidebar,
            cursor: palette.foreground,
            selection: palette.foreground.opacity(if palette.dark { 0.24 } else { 0.18 }),
            ansi: ansi.map(|hex| rgb(hex).into()),
        }
    }

    fn indexed(&self, index: u8) -> Hsla {
        match index {
            0..16 => self.ansi[index as usize],
            16..232 => {
                let index = index - 16;
                let level = |value: u8| if value == 0 { 0 } else { 55 + 40 * u32::from(value) };
                let (r, g, b) = (level(index / 36), level(index / 6 % 6), level(index % 6));
                rgb((r << 16) | (g << 8) | b).into()
            }
            _ => {
                let gray = 8 + 10 * u32::from(index - 232);
                rgb((gray << 16) | (gray << 8) | gray).into()
            }
        }
    }

    fn of(&self, color: Color, set: &alacritty_terminal::term::color::Colors) -> Hsla {
        let custom = |index: usize| {
            set[index].map(|Rgb { r, g, b }| -> Hsla {
                rgb((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)).into()
            })
        };
        match color {
            Color::Spec(Rgb { r, g, b }) => rgb((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)).into(),
            Color::Indexed(index) => custom(index as usize).unwrap_or_else(|| self.indexed(index)),
            Color::Named(named) => custom(named as usize).unwrap_or_else(|| match named {
                NamedColor::Foreground | NamedColor::BrightForeground | NamedColor::Cursor => self.foreground,
                NamedColor::Background => self.background,
                NamedColor::DimForeground => self.foreground.opacity(0.66),
                named if (named as usize) < 16 => self.ansi[named as usize],
                // DimBlack to DimWhite.
                named => self.ansi[(named as usize).saturating_sub(NamedColor::DimBlack as usize) % 8].opacity(0.66),
            }),
        }
    }
}

/// One painted line: its text, styled in runs, and the cells with their own background.
struct Line {
    text: String,
    runs: Vec<TextRun>,
    backgrounds: Vec<(usize, usize, Hsla)>,
}

/// What the grid shows now, read under the lock and painted after it.
pub struct Frame {
    lines: Vec<Line>,
    /// Column and row, while the cursor shows.
    cursor: Option<(usize, usize)>,
}

impl Frame {
    pub fn read<T: EventListener>(term: &Term<T>, colors: &TermColors, font: &Font) -> Frame {
        let content = term.renderable_content();
        let rows = term.screen_lines();
        let offset = content.display_offset as i32;
        let mut lines: Vec<Line> = (0..rows)
            .map(|_| Line {
                text: String::new(),
                runs: Vec::new(),
                backgrounds: Vec::new(),
            })
            .collect();
        let cursor = content.cursor;
        let show_cursor = content.mode.contains(TermMode::SHOW_CURSOR);
        for indexed in content.display_iter {
            let row = indexed.point.line.0 + offset;
            let Some(line) = usize::try_from(row).ok().and_then(|row| lines.get_mut(row)) else {
                continue;
            };
            let cell = &indexed.cell;
            let column = indexed.point.column.0;
            let (mut fg, mut bg) = (colors.of(cell.fg, content.colors), colors.of(cell.bg, content.colors));
            let mut default_bg = matches!(cell.bg, Color::Named(NamedColor::Background));
            if cell.flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
                default_bg = false;
            }
            if cell.flags.contains(Flags::DIM) {
                fg = fg.opacity(0.66);
            }
            if content.selection.is_some_and(|range| range.contains(indexed.point)) {
                bg = colors.selection;
                default_bg = false;
            }
            if !default_bg {
                match line.backgrounds.last_mut() {
                    Some((start, width, color)) if *start + *width == column && *color == bg => *width += 1,
                    _ => line.backgrounds.push((column, 1, bg)),
                }
            }
            let c = if cell.flags.intersects(Flags::HIDDEN | Flags::WIDE_CHAR_SPACER) || cell.c == '\0' {
                ' '
            } else {
                cell.c
            };
            let mut font = font.clone();
            if cell.flags.contains(Flags::BOLD) {
                font.weight = FontWeight::BOLD;
            }
            if cell.flags.contains(Flags::ITALIC) {
                font.style = FontStyle::Italic;
            }
            let underline = cell.flags.intersects(Flags::ALL_UNDERLINES).then(|| UnderlineStyle {
                thickness: px(1.),
                color: Some(fg),
                wavy: cell.flags.contains(Flags::UNDERCURL),
            });
            let strikethrough = cell.flags.contains(Flags::STRIKEOUT).then(|| StrikethroughStyle {
                thickness: px(1.),
                color: Some(fg),
            });
            let len = c.len_utf8();
            line.text.push(c);
            match line.runs.last_mut() {
                Some(run)
                    if run.color == fg
                        && run.font == font
                        && run.underline == underline
                        && run.strikethrough == strikethrough =>
                {
                    run.len += len
                }
                _ => line.runs.push(TextRun {
                    len,
                    font,
                    color: fg,
                    background_color: None,
                    underline,
                    strikethrough,
                }),
            }
        }
        let row = cursor.point.line.0 + offset;
        let cursor =
            (show_cursor && row >= 0 && (row as usize) < rows).then_some((cursor.point.column.0, row as usize));
        Frame { lines, cursor }
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn the_256_colors_follow_xterm() {
        let colors = TermColors::new(Palette::for_choice(
            crate::palette::ThemeChoice::Dark,
            WindowAppearance::Dark,
        ));
        assert_eq!(colors.indexed(16), rgb(0x000000).into());
        assert_eq!(colors.indexed(231), rgb(0xffffff).into());
        assert_eq!(colors.indexed(232), rgb(0x080808).into());
    }
}
