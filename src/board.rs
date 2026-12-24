//! Where everything goes on screen: card size, pile positions, how cards spread out,
//! and text in the bundled font. Worked out again every frame from the window size,
//! so the table adapts when the window is resized.

use crate::draw::Style;
use crate::phone::is_phone;
use macroquad::prelude::*;
use solitaire::games::{AnyGame, Fan, PileKind, TableLayout, Variant};
use solitaire::Card;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.x && p.x <= self.x + self.w && p.y >= self.y && p.y <= self.y + self.h
    }

    /// Size of the overlap between two areas (0 when they don't touch).
    pub fn overlap(&self, other: &Area) -> f32 {
        let w = (self.x + self.w).min(other.x + other.w) - self.x.max(other.x);
        let h = (self.y + self.h).min(other.y + other.h) - self.y.max(other.y);
        if w > 0.0 && h > 0.0 {
            w * h
        } else {
            0.0
        }
    }

    pub fn pos(&self) -> Vec2 {
        vec2(self.x, self.y)
    }

    pub fn centre(&self) -> Vec2 {
        vec2(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The smallest area covering both.
    pub fn union(&self, o: &Area) -> Area {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Area { x, y, w: (self.x + self.w).max(o.x + o.w) - x, h: (self.y + self.h).max(o.y + o.h) - y }
    }
}

/// Identifies one card: (suit, rank, deck).
pub type Key = (usize, u8, u8);

#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub pos: Vec2,
    pub face_up: bool,
    pub z: usize, // drawing order: higher is on top
    pub pile: usize,
    pub kind: PileKind,
}

pub const BUTTON_LABEL_SIZE: f32 = 17.0;
pub const HEADER_LABELS: [&str; 7] = ["Game", "Undo", "Redo", "Hint", "Auto", "Pause", "Stats"];
pub const HEADER_ICONS: usize = 3; // settings, music, sound

/// How wide the header needs to be at normal size.
fn header_natural_width(font: &Font) -> f32 {
    let buttons: f32 =
        HEADER_LABELS.iter().map(|t| measure_text(t, Some(font), BUTTON_LABEL_SIZE as u16, 1.0).width + 22.0 + 6.0).sum();
    10.0 + buttons + HEADER_ICONS as f32 * (36.0 + 6.0) + 150.0
}

/// How much to enlarge fixed-size things (buttons, text, lines): larger with the Large
/// text setting, but never more than the window fits. Windows' display scaling (125%,
/// 150%...) needs nothing here: macroquad already measures the window in scaled units
/// and draws everything, text included, at the screen's full resolution.
pub fn ui_scale(font: &Font, large: bool) -> f32 {
    if is_phone() {
        // Phone screens are measured in real pixels. Fitting 400 units across the narrow
        // side makes buttons and text a comfortable size to touch and read. On its side,
        // there's no height to spare for larger text: the Settings panel only just fits.
        let upright = screen_height() >= screen_width();
        return screen_width().min(screen_height()) / if large && upright { 370.0 } else { 400.0 };
    }
    let wanted: f32 = if large { 1.2 } else { 1.0 };
    let fit_width = screen_width() / header_natural_width(font);
    let fit_height = screen_height() / 680.0; // the tallest panel (Settings) plus the header
    wanted.min(fit_width).min(fit_height).max(0.6)
}

/// Round a position to the nearest whole pixel of the screen. Drawing positions are in
/// window units, which on a scaled display (125%, 150%...) are more than one pixel.
pub fn snap(v: f32) -> f32 {
    let d = screen_dpi_scale();
    (v * d).round() / d
}

/// Where the controls are.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    /// A window on a computer: everything in one bar along the top.
    Window,
    /// A phone held upright: information at the top, buttons within reach of the thumb.
    Upright,
    /// A phone on its side: both in a strip on the right, leaving the height for cards.
    Sideways,
}

/// Height of the two rows of buttons on an upright phone.
const PHONE_BUTTONS_H: f32 = 108.0;
/// Width of the strip on the right when a phone is on its side.
const PHONE_STRIP_W: f32 = 168.0;

pub struct Board<'a> {
    pub shape: Shape,
    /// The part of the screen the cards are on, between the controls.
    pub table: Area,
    pub cw: f32, // card width
    pub ch: f32, // card height
    pub ui: f32,
    pub header_h: f32,
    pub panel_top: f32, // panels cover the screen from here down
    pub bottom: f32, // columns stop here, leaving room for messages
    origin: Vec2,
    unit_x: f32, // pixels per card width, across (may spread wider than a card)
    step_up: f32, // spacing of face-up cards in a column, as a fraction of a card's height
    pub layout: TableLayout,
    pub font: &'a Font,
    pub style: Style,
}

impl<'a> Board<'a> {
    pub fn new(font: &'a Font, game: &AnyGame, style: Style) -> Board<'a> {
        let ui = ui_scale(font, style.large_text);
        let (sw, sh) = (screen_width(), screen_height());
        if is_phone() {
            return Board::for_phone(font, game, style, ui, sw, sh);
        }
        let header_h = 48.0 * ui;
        let bottom = sh - 58.0 * ui;
        let layout = game.layout();
        let top = header_h + 14.0 * ui;
        let cw = (sw / layout.width).min((bottom - top) / layout.height).max(24.0 * ui);
        // If the height decides the card size, spread the piles out a little across the width.
        let unit_x = cw * (sw / (layout.width * cw)).clamp(1.0, 1.3);
        let origin = vec2((sw - layout.width * unit_x) / 2.0, top);
        let table = Area { x: 0.0, y: header_h, w: sw, h: sh - header_h };
        Board { shape: Shape::Window, table, cw, ch: cw * 1.4, ui, header_h, panel_top: header_h, bottom, origin, unit_x, step_up: 0.26, layout, font, style }
    }

    fn for_phone(font: &'a Font, game: &AnyGame, style: Style, ui: f32, sw: f32, sh: f32) -> Board<'a> {
        let upright = sh >= sw;
        let mut layout = game.layout();
        if upright && game.variant() == Variant::Pyramid {
            // Upright, width is what limits the cards. The stock, the waste and the pile of
            // removed cards fit in the empty corners beside the top of the pyramid.
            let left = layout.spots.iter().filter(|s| s.kind == PileKind::Slot).map(|s| s.x).fold(f32::MAX, f32::min);
            for s in &mut layout.spots {
                match s.kind {
                    PileKind::Stock => (s.x, s.y) = (left, 0.0),
                    PileKind::Waste => (s.x, s.y) = (left + 1.05, 0.0),
                    PileKind::Foundation => (s.x, s.y) = (left + 6.0, 0.0),
                    _ => {}
                }
            }
        }
        let (shape, header_h, table) = if upright {
            let header_h = 50.0 * ui;
            (Shape::Upright, header_h, Area { x: 0.0, y: header_h, w: sw, h: sh - header_h - PHONE_BUTTONS_H * ui })
        } else {
            (Shape::Sideways, 0.0, Area { x: 0.0, y: 0.0, w: sw - PHONE_STRIP_W * ui, h: sh })
        };
        // Moves, score and time have their own place on a phone, not a spot on the table.
        layout.info = None;
        let top = table.y + 10.0 * ui;
        // Upright, leave a gap for messages above the buttons. Sideways, height is too
        // precious: messages lie over the bottom of the table.
        let bottom = table.y + table.h - if upright { 52.0 } else { 10.0 } * ui;

        // Every bit of width counts: close up the gaps between piles, then make the cards
        // as large as fits. (Pyramid's cards already touch, so nothing changes there.)
        let left = layout.spots.iter().map(|s| s.x).fold(f32::MAX, f32::min);
        let right = layout.spots.iter().map(|s| s.x).fold(0.0, f32::max);
        let has_columns = layout.spots.iter().any(|s| s.fan == Fan::Down);
        let mut gap = f32::MAX; // the closest side-by-side piles
        for a in &layout.spots {
            for b in &layout.spots {
                if (a.y - b.y).abs() < 0.01 && b.x - a.x >= 0.99 {
                    gap = gap.min(b.x - a.x);
                }
            }
        }
        // Only the column games can move their piles closer or further apart; the cards of
        // the others overlap in a fixed pattern.
        let squeeze = if has_columns { (1.05 / gap).min(1.0) } else { 1.0 };
        let widest = if has_columns { 1.25 } else { 1.0 };
        let margin = left.min(0.12);
        let width = (right - left) * squeeze + 1.0 + 2.0 * margin;
        let cw = (table.w / width).min((bottom - top) / layout.height);
        let unit_x = (cw * squeeze).max(((table.w / cw - 1.0 - 2.0 * margin) / (right - left)).min(widest) * cw);
        let spare = ((bottom - top) / cw - layout.height).max(0.0);
        let mut y = top;
        if has_columns {
            // Piles along the bottom (Spider) move down to the edge, giving the columns
            // the whole height.
            let base = layout.height;
            for s in &mut layout.spots {
                if s.y + 1.4 >= base - 0.05 {
                    s.y += spare;
                }
                s.fan_limit = s.fan_limit.map(|l| l + spare);
            }
            layout.height += spare;
        } else {
            // Pyramid and TriPeaks don't grow: put them nearer the middle.
            y += spare * cw * 0.4;
        }
        let used = (right - left) * unit_x + cw;
        let origin = vec2(table.x + (table.w - used) / 2.0 - left * unit_x, y);
        let step_up = if upright { 0.34 } else { 0.28 };
        Board { shape, table, cw, ch: cw * 1.4, ui, header_h, panel_top: 0.0, bottom, origin, unit_x, step_up, layout, font, style }
    }

    /// Top-left corner of a pile's place.
    pub fn spot(&self, pile: usize) -> Vec2 {
        let s = &self.layout.spots[pile];
        self.origin + vec2(s.x * self.unit_x, s.y * self.cw)
    }

    pub fn spot_area(&self, pile: usize) -> Area {
        let p = self.spot(pile);
        self.card_at(p)
    }

    pub fn card_at(&self, p: Vec2) -> Area {
        Area { x: p.x, y: p.y, w: self.cw, h: self.ch }
    }

    /// Spacing between cards in a column.
    pub fn step(&self, face_up: bool) -> f32 {
        if face_up {
            self.ch * self.step_up
        } else {
            self.ch * 0.12
        }
    }

    /// How thick a stack of `n` cards looks: the distance between its top and bottom
    /// cards. 0.7% of a card's width per card, a little more than real cards so it shows
    /// at any window size; a full deck is about a third of a card's width thick. Every
    /// layout leaves room for its largest stack (the tightest is Klondike's stock, 24
    /// cards, with a quarter of a card's width below it).
    pub fn stack_depth(&self, n: usize) -> f32 {
        n.saturating_sub(1) as f32 * self.cw * 0.007
    }

    /// Whether a stack's thickness rises above its place (lifting the top card) rather
    /// than showing below it: for piles along the bottom of the table, with no room below.
    pub fn stack_rises(&self, pile: usize) -> bool {
        let spot = self.layout.spots[pile];
        spot.y + 1.4 >= self.layout.height - 0.05
    }

    /// Where each card of a pile is drawn.
    pub fn card_positions(&self, cards: &[Card], pile: usize) -> Vec<Vec2> {
        let spot = self.layout.spots[pile];
        let base = self.spot(pile);
        let n = cards.len();
        match spot.fan {
            Fan::Stack if self.stack_rises(pile) => vec![base - vec2(0.0, self.stack_depth(n)); n],
            Fan::Stack => vec![base; n],
            Fan::Deals => (0..n).map(|i| base + vec2((i / 10) as f32 * 0.15 * self.cw, 0.0)).collect(),
            Fan::Waste(show) => {
                let shown = n.min(show.max(1));
                let under = n - shown;
                (0..n).map(|i| base + vec2(i.saturating_sub(under) as f32 * self.cw * 0.22, 0.0)).collect()
            }
            Fan::Down => {
                let limit = spot.fan_limit.map_or(self.bottom, |y| self.origin.y + y * self.cw);
                let steps: f32 = cards.iter().take(n.saturating_sub(1)).map(|c| self.step(c.face_up)).sum();
                let room = (limit - self.ch - base.y).max(0.0);
                let scale = if steps > room && steps > 0.0 { room / steps } else { 1.0 };
                let mut y = base.y;
                cards
                    .iter()
                    .map(|c| {
                        let p = vec2(base.x, y);
                        y += self.step(c.face_up) * scale;
                        p
                    })
                    .collect()
            }
        }
    }

    /// Where every card on the table is drawn.
    pub fn placements(&self, game: &AnyGame) -> HashMap<Key, Placed> {
        let mut map = HashMap::with_capacity(110);
        let mut z = 0;
        for (pile, cards) in game.piles().iter().enumerate() {
            let kind = self.layout.spots[pile].kind;
            for (c, pos) in cards.iter().zip(self.card_positions(cards, pile)) {
                map.insert(c.key(), Placed { pos, face_up: c.face_up, z, pile, kind });
                z += 1;
            }
        }
        map
    }

    /// The area a pile covers (its place if empty), as a drop target.
    pub fn pile_area(&self, game: &AnyGame, pile: usize) -> Area {
        let piles = game.piles();
        let positions = self.card_positions(piles[pile], pile);
        positions.iter().fold(self.spot_area(pile), |a, p| a.union(&self.card_at(*p)))
    }

    /// The area of the free spot for moves, score and time, if this game has one.
    pub fn info_area(&self) -> Option<Area> {
        let [x, y, w, h] = self.layout.info?;
        let p = self.origin + vec2(x * self.unit_x, y * self.cw);
        Some(Area { x: p.x, y: p.y, w: w * self.unit_x - (self.unit_x - self.cw), h: h * self.cw })
    }

    // ----- Text, always in the bundled font -----

    pub fn text_size(&self, text: &str, size: f32) -> TextDimensions {
        measure_text(text, Some(self.font), size.round().max(1.0) as u16, 1.0)
    }

    /// Text with its baseline at y. `aspect` below 1 squeezes it sideways.
    pub fn text_ex(&self, text: &str, x: f32, y: f32, size: f32, aspect: f32, color: Color) {
        // Glyphs placed on whole pixels stay crisp.
        draw_text_ex(
            text,
            snap(x),
            snap(y),
            TextParams { font: Some(self.font), font_size: size.round().max(1.0) as u16, font_scale: 1.0, font_scale_aspect: aspect, color, ..Default::default() },
        );
    }

    /// Text turned upside down, for the lower corner of a card. (x, y) is where the
    /// baseline starts; the text runs to the left of it, hanging below.
    pub fn text_turned(&self, text: &str, x: f32, y: f32, size: f32, aspect: f32, color: Color) {
        draw_text_ex(
            text,
            snap(x),
            snap(y),
            TextParams {
                font: Some(self.font),
                font_size: size.round().max(1.0) as u16,
                font_scale: 1.0,
                font_scale_aspect: aspect,
                rotation: std::f32::consts::PI,
                color,
            },
        );
    }

    pub fn text(&self, text: &str, x: f32, y: f32, size: f32, color: Color) {
        self.text_ex(text, x, y, size, 1.0, color);
    }

    /// Text with its centre at (cx, cy).
    pub fn text_centered(&self, text: &str, cx: f32, cy: f32, size: f32, color: Color) {
        let d = self.text_size(text, size);
        self.text(text, cx - d.width / 2.0, cy - d.height / 2.0 + d.offset_y, size, color);
    }

    /// Text centred in an area, shrunk if it doesn't fit.
    pub fn text_fit(&self, text: &str, area: &Area, size: f32, color: Color) {
        let room = area.w - 12.0 * self.ui;
        let w = self.text_size(text, size).width;
        let size = if w > room && w > 0.0 { size * room / w } else { size };
        let c = area.centre();
        self.text_centered(text, c.x, c.y, size, color);
    }
}
