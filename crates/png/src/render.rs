//! Render a compiled [`Calendar32k`] as a PNG calendar image (header + month calendars).
//!
//! Renders only the entry schedule body — dependency schedules are never walked
//! or drawn. Does not embed payloads; callers use
//! [`super::embed_calendar_buffer`] separately.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use image::{Rgba, RgbaImage};
use nineto5_core::date::{day_from_ymd, day_to_date, monday_of, weekday_of};
use nineto5_core::working_hour_at;
use nineto5_core::{u14, CalendarDay};
use nineto5_lang::{Calendar, Memory, Package, SourceMapInstruction, BITS_PER_DAY};
use std::collections::HashMap;
use std::io::Cursor;

const FONT_BYTES: &[u8] = include_bytes!("../assets/DejaVuSans.ttf");

const FLOW_COLOR: Rgba<u8> = Rgba([0xb2, 0x3a, 0x20, 0xff]);
const DATA_COLOR: Rgba<u8> = Rgba([0x2c, 0x4a, 0x72, 0xff]);

const PAPER: Rgba<u8> = Rgba([0xf1, 0xea, 0xd8, 0xff]);
const CARD: Rgba<u8> = Rgba([0xfb, 0xf7, 0xeb, 0xff]);
const LINE: Rgba<u8> = Rgba([0xdc, 0xd2, 0xb6, 0xff]);
const INK: Rgba<u8> = Rgba([0x21, 0x25, 0x30, 0xff]);
const INK_SOFT: Rgba<u8> = Rgba([0x6a, 0x64, 0x50, 0xff]);
const ACCENT: Rgba<u8> = Rgba([0xb2, 0x3a, 0x20, 0xff]);
const LABEL_COLOR: Rgba<u8> = Rgba([0x1f, 0x6f, 0x6a, 0xff]);
const LABEL_TEXT_COLOR: Rgba<u8> = Rgba([0xfb, 0xf7, 0xeb, 0xff]);

const COLS: i32 = 5;
const CELL_W: i32 = 84;
const CELL_H: i32 = 60;
const TITLE_H: i32 = 26;
const HEADER_H: i32 = 18;
const BLOCK_GAP: i32 = 14;
const MARGIN: i32 = 12;
const LINE_H: i32 = 9;
const MAX_LINES: usize = 3;
const LABEL_BAR_H: i32 = 9;
const DOW: [&str; 5] = ["Mo", "Tu", "We", "Th", "Fr"];

/// Error rendering a calendar PNG.
#[derive(Debug, thiserror::Error)]
pub enum CalendarError {
    #[error("failed to load embedded font: {0}")]
    Font(String),
    #[error("failed to encode PNG: {0}")]
    Encode(String),
}

fn instruction_color(source: Option<&str>) -> Rgba<u8> {
    let is_flow = matches!(
        source
            .unwrap_or_default()
            .split_whitespace()
            .next()
            .unwrap_or_default(),
        "return" | "handoff" | "consult"
    );
    if is_flow {
        FLOW_COLOR
    } else {
        DATA_COLOR
    }
}

fn event_title(source: Option<&str>) -> String {
    if let Some(source) = source.filter(|source| !source.trim().is_empty()) {
        return source.trim().to_owned();
    }
    "instruction".to_owned()
}

fn package_schedule(package: &Package) -> &nineto5_lang::Schedule {
    &package.source_map.schedules[usize::try_from(package.source_map.entry).unwrap_or(usize::MAX)]
}

fn package_data_address(package: &Package, logical_day: u14) -> Option<u14> {
    if logical_day < package.source_map.program_map_size {
        return None;
    }
    Some(logical_day - package.source_map.program_map_size)
}

fn package_day_byte(package: &Package, day: i32) -> u8 {
    if day < 0 {
        return 0;
    }
    package.ram.get(day as usize).map(|byte| *byte).unwrap_or(0)
}

fn package_display_day_byte(package: &Package, day: u14) -> u8 {
    package
        .source_map
        .event_bytes
        .get(&day)
        .copied()
        .or_else(|| {
            package_data_address(package, day)
                .map(|addr| package_day_byte(package, i32::from(addr)))
        })
        .unwrap_or(0)
}

fn package_source_for_slot(
    package: &Package,
    day: i32,
    hour: usize,
) -> Option<&SourceMapInstruction> {
    if day < 0 || hour >= BITS_PER_DAY as usize {
        return None;
    }
    package.source_map.source_for_slot(day as u14, hour as u8)
}

#[derive(Clone, Copy)]
enum LabelSegRole {
    Start,
    Mid,
    End,
    Single,
}

struct LabelSeg {
    name: String,
    role: LabelSegRole,
}

struct MonthBlock {
    year: u32,
    month: usize,
    first: i32,
    start: i32,
    weeks: i32,
}

fn month_blocks(lo: i32, hi: i32) -> Vec<MonthBlock> {
    let lo_date = day_to_date(lo as u32);
    let hi_date = day_to_date(hi as u32);
    let mut blocks = Vec::new();
    let mut y = lo_date.year;
    let mut m = lo_date.month as u32;
    let end_key = u64::from(hi_date.year) * 12 + hi_date.month as u64;
    while u64::from(y) * 12 + u64::from(m) <= end_key {
        let first = day_from_ymd(y, m, 1).expect("valid month start") as i32;
        let next_month_first = if m == 11 {
            day_from_ymd(y + 1, 0, 1).expect("next year") as i32
        } else {
            day_from_ymd(y, m + 1, 1).expect("next month") as i32
        };
        let last = next_month_first - 1;
        let first_workday = next_workday_on_or_after(first);
        let last_workday = previous_workday_on_or_before(last);
        let start = monday_of(first_workday as u32) as i32;
        let weeks = (last_workday - start).div_euclid(7) + 1;
        blocks.push(MonthBlock {
            year: y,
            month: m as usize,
            first,
            start,
            weeks,
        });
        m += 1;
        if m > 11 {
            m = 0;
            y += 1;
        }
    }
    blocks
}

#[derive(Clone)]
struct RenderEvent {
    hour: u32,
    title: String,
    color: Rgba<u8>,
}

#[derive(Clone)]
struct RenderLabel {
    address: u14,
    source_day: u32,
    span: u14,
    name: String,
}

fn label_segs_in_range(
    labels: impl Iterator<Item = RenderLabel>,
    first_day: i32,
    last_day: i32,
) -> HashMap<i32, LabelSeg> {
    let mut segs = HashMap::new();
    for label in labels {
        let start = next_workday_on_or_after(label.source_day as i32);
        let last = advance_workdays(start, u32::from(label.span.saturating_sub(1)));
        if last < first_day || start > last_day {
            continue;
        }
        let visible_days: Vec<_> = (start.max(first_day)..=last.min(last_day))
            .filter(|day| !is_weekend(*day))
            .collect();
        let Some(first_visible) = visible_days.first().copied() else {
            continue;
        };
        let last_visible = visible_days.last().copied().unwrap_or(first_visible);
        for d in visible_days {
            let is_start = d == first_visible;
            let is_end = d == last_visible;
            let role = match (is_start, is_end) {
                (true, true) => LabelSegRole::Single,
                (true, false) => LabelSegRole::Start,
                (false, true) => LabelSegRole::End,
                (false, false) => LabelSegRole::Mid,
            };
            segs.insert(
                d,
                LabelSeg {
                    name: label.name.clone(),
                    role,
                },
            );
        }
    }
    segs
}

fn is_weekend(day: i32) -> bool {
    matches!(weekday_of(day as u32), 5 | 6)
}

fn next_workday_on_or_after(mut day: i32) -> i32 {
    while is_weekend(day) {
        day = day.saturating_add(1);
    }
    day
}

fn previous_workday_on_or_before(mut day: i32) -> i32 {
    while is_weekend(day) {
        day = day.saturating_sub(1);
    }
    day
}

fn advance_workdays(day: i32, offset: u32) -> i32 {
    let mut day = next_workday_on_or_after(day);
    for _ in 0..offset {
        day = day.saturating_add(1);
        day = next_workday_on_or_after(day);
    }
    day
}

fn text_width(font: &FontRef<'_>, scale: PxScale, text: &str) -> f32 {
    let scaled = font.as_scaled(scale);
    text.chars()
        .map(|c| scaled.h_advance(font.glyph_id(c)))
        .sum()
}

fn truncate(font: &FontRef<'_>, scale: PxScale, text: &str, max_w: f32) -> String {
    if text_width(font, scale, text) <= max_w {
        return text.to_string();
    }
    let mut s = text.to_string();
    while s.len() > 1 {
        s.pop();
        let candidate = format!("{s}…");
        if text_width(font, scale, &candidate) <= max_w {
            return candidate;
        }
    }
    "…".into()
}

fn wrap_lines(
    font: &FontRef<'_>,
    scale: PxScale,
    text: &str,
    max_w: f32,
    max_lines: usize,
) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut lines = Vec::new();
    let mut line = String::new();
    for w in words {
        let next = if line.is_empty() {
            w.to_string()
        } else {
            format!("{line} {w}")
        };
        if text_width(font, scale, &next) <= max_w || line.is_empty() {
            line = next;
        } else {
            lines.push(line);
            line = w.to_string();
            if lines.len() == max_lines {
                break;
            }
        }
    }
    if lines.len() < max_lines && !line.is_empty() {
        lines.push(line);
    }
    if lines.len() == max_lines {
        if let Some(last) = lines.last_mut() {
            *last = truncate(font, scale, last, max_w);
        }
    }
    lines
}

fn blend_put(img: &mut RgbaImage, x: i32, y: i32, color: Rgba<u8>, cover: f32) {
    if x < 0 || y < 0 {
        return;
    }
    let (w, h) = (img.width() as i32, img.height() as i32);
    if x >= w || y >= h {
        return;
    }
    let px = img.get_pixel_mut(x as u32, y as u32);
    let a = (color[3] as f32 / 255.0) * cover.clamp(0.0, 1.0);
    for i in 0..3 {
        let src = color[i] as f32;
        let dst = px[i] as f32;
        px[i] = (src * a + dst * (1.0 - a)).round() as u8;
    }
    px[3] = 255;
}

fn fill_rect(img: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32, color: Rgba<u8>) {
    for py in y..y + h {
        for px in x..x + w {
            blend_put(img, px, py, color, 1.0);
        }
    }
}

fn stroke_rect(img: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32, color: Rgba<u8>, width: i32) {
    for i in 0..width {
        fill_rect(img, x + i, y + i, w - 2 * i, 1, color);
        fill_rect(img, x + i, y + h - 1 - i, w - 2 * i, 1, color);
        fill_rect(img, x + i, y + i, 1, h - 2 * i, color);
        fill_rect(img, x + w - 1 - i, y + i, 1, h - 2 * i, color);
    }
}

fn fill_round_rect(
    img: &mut RgbaImage,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    radii: [i32; 4],
    color: Rgba<u8>,
) {
    // Approximate roundRect: fill full rect then ignore corners outside radius.
    let [tl, tr, br, bl] = radii;
    for py in 0..h {
        for px in 0..w {
            let in_tl = px < tl && py < tl && {
                let dx = tl - 1 - px;
                let dy = tl - 1 - py;
                dx * dx + dy * dy > tl * tl
            };
            let in_tr = px >= w - tr && py < tr && {
                let dx = px - (w - tr);
                let dy = tr - 1 - py;
                dx * dx + dy * dy > tr * tr
            };
            let in_br = px >= w - br && py >= h - br && {
                let dx = px - (w - br);
                let dy = py - (h - br);
                dx * dx + dy * dy > br * br
            };
            let in_bl = px < bl && py >= h - bl && {
                let dx = bl - 1 - px;
                let dy = py - (h - bl);
                dx * dx + dy * dy > bl * bl
            };
            if in_tl || in_tr || in_br || in_bl {
                continue;
            }
            blend_put(img, x + px, y + py, color, 1.0);
        }
    }
}

fn draw_text(
    img: &mut RgbaImage,
    font: &FontRef<'_>,
    scale: PxScale,
    color: Rgba<u8>,
    x: f32,
    y_top: f32,
    text: &str,
) {
    let scaled = font.as_scaled(scale);
    let baseline = y_top + scaled.ascent();
    let mut caret = x;
    for c in text.chars() {
        let id = font.glyph_id(c);
        let glyph = id.with_scale_and_position(scale, ab_glyph::point(caret, baseline));
        caret += scaled.h_advance(id);
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, v| {
                if v > 0.01 {
                    blend_put(
                        img,
                        bounds.min.x as i32 + gx as i32,
                        bounds.min.y as i32 + gy as i32,
                        color,
                        v,
                    );
                }
            });
        }
    }
}

fn label_seg_radii(role: LabelSegRole) -> [i32; 4] {
    match role {
        LabelSegRole::Start => [2, 0, 0, 2],
        LabelSegRole::End => [0, 2, 2, 0],
        LabelSegRole::Single => [2, 2, 2, 2],
        LabelSegRole::Mid => [0, 0, 0, 0],
    }
}

fn draw_day_cell(
    img: &mut RgbaImage,
    font: &FontRef<'_>,
    by_day: &HashMap<i32, Vec<RenderEvent>>,
    byte_by_day: &HashMap<i32, u8>,
    day: i32,
    in_month: bool,
    is_today: bool,
    x: i32,
    cy: i32,
    seg: Option<&LabelSeg>,
) {
    let scale_day = PxScale::from(12.0);
    let scale_event = PxScale::from(8.0);
    let scale_label = PxScale::from(7.0);

    fill_rect(
        img,
        x,
        cy,
        CELL_W - 1,
        CELL_H - 1,
        if in_month { CARD } else { PAPER },
    );
    stroke_rect(img, x, cy, CELL_W - 1, CELL_H - 1, LINE, 1);
    if is_today {
        stroke_rect(img, x + 1, cy + 1, CELL_W - 3, CELL_H - 3, ACCENT, 2);
    }

    let date = day_to_date(day as u32);
    draw_text(
        img,
        font,
        scale_day,
        if in_month { INK } else { INK_SOFT },
        (x + 4) as f32,
        (cy + 3) as f32,
        &date.day.to_string(),
    );
    if in_month && seg.is_some() {
        let day_byte = byte_by_day.get(&day).copied().unwrap_or_default();
        let day_ascii = if day_byte == b' ' {
            "␣".to_owned()
        } else if (33..=126).contains(&day_byte) {
            char::from(day_byte).to_string()
        } else {
            format!("\\x{day_byte:02X}")
        };
        draw_text(
            img,
            font,
            PxScale::from(9.0),
            INK_SOFT,
            (x + 25) as f32,
            (cy + 5) as f32,
            &day_ascii,
        );
    }

    if !in_month {
        return;
    }

    let mut ly = cy + 18;
    if let Some(seg) = seg {
        let bar_y = cy + 16;
        let bar_x = match seg.role {
            LabelSegRole::Start | LabelSegRole::Single => x + 4,
            _ => x,
        };
        let bar_r = match seg.role {
            LabelSegRole::End | LabelSegRole::Single => x + CELL_W - 4,
            _ => x + CELL_W,
        };
        fill_round_rect(
            img,
            bar_x,
            bar_y,
            bar_r - bar_x,
            LABEL_BAR_H,
            label_seg_radii(seg.role),
            LABEL_COLOR,
        );
        if matches!(seg.role, LabelSegRole::Start | LabelSegRole::Single) {
            let label = truncate(font, scale_label, &seg.name, (bar_r - bar_x - 8) as f32);
            draw_text(
                img,
                font,
                scale_label,
                LABEL_TEXT_COLOR,
                (bar_x + 5) as f32,
                (bar_y + 1) as f32,
                &label,
            );
        }
        ly = cy + 27;
    }

    let events = by_day.get(&day).map(Vec::as_slice).unwrap_or_default();
    let hour_w = 16;
    let tick_x = x + 4 + hour_w;
    let title_x = tick_x + 6;
    let title_max_w = (x + CELL_W - 3 - title_x) as f32;
    let visible = if events.len() > MAX_LINES {
        &events[..MAX_LINES - 1]
    } else {
        &events[..]
    };

    for event in visible {
        let hour_s = format!("{:02}", event.hour);
        draw_text(
            img,
            font,
            scale_event,
            INK_SOFT,
            (x + 4) as f32,
            ly as f32,
            &hour_s,
        );
        fill_rect(img, tick_x, ly, 2, 9, event.color);
        let title = truncate(font, scale_event, &event.title, title_max_w);
        draw_text(
            img,
            font,
            scale_event,
            INK,
            title_x as f32,
            ly as f32,
            &title,
        );
        ly += LINE_H;
    }
    if events.len() > MAX_LINES {
        let more = format!("+{} more", events.len() - (MAX_LINES - 1));
        draw_text(
            img,
            font,
            scale_event,
            INK_SOFT,
            (x + 4) as f32,
            ly as f32,
            &more,
        );
    }
}

/// Render the entry schedule in `calendar` as a PNG (pixels only, no embedded
/// payload). Dates and labels come from the compiled calendar layout.
pub fn calendar_to_png(package: &Package) -> Result<Vec<u8>, CalendarError> {
    calendar_to_png_with_month_limit(package, false)
}

/// Render a calendar PNG, optionally limiting the image to the first month.
///
/// The embedded bytecode calendar remains unaffected by this visual limit.
pub fn calendar_to_png_with_month_limit(
    package: &Package,
    single_month: bool,
) -> Result<Vec<u8>, CalendarError> {
    let calendar = package;
    let schedule = package_schedule(package);

    let font =
        FontRef::try_from_slice(FONT_BYTES).map_err(|e| CalendarError::Font(e.to_string()))?;

    let entry = package.metadata().start_address;
    let source_origin = schedule.source_start_day.min(i32::MAX as u32) as i32;
    let source_date = |day: CalendarDay, source: Option<&SourceMapInstruction>| {
        source.map_or_else(
            || {
                let offset = u32::from(day.saturating_sub(schedule.start_day()));
                advance_workdays(source_origin, offset)
            },
            |source| source.source_day.min(i32::MAX as u32) as i32,
        )
    };
    // The entry address points into the opcode arena. Get its date from the
    // matching slot, since the compiled-to-source day map uses RAM addresses.
    let today = package
        .source_map
        .compiled_day_for_instruction(entry)
        .and_then(|day| {
            let slot = package
                .source_map
                .days
                .get(&day)?
                .slots
                .iter()
                .find(|slot| slot.instruction == entry)?;
            let source = (!slot.source.raw.is_empty()).then_some(&slot.source);
            Some(source_date(day, source))
        })
        .unwrap_or(source_origin);
    let name = schedule.header.name.as_deref().unwrap_or("Untitled");
    let author = schedule.header.author.as_deref().unwrap_or("");
    let description = schedule.header.blurb.as_deref().unwrap_or("");

    let mut by_day = HashMap::<i32, Vec<RenderEvent>>::new();
    let labels: Vec<_> = package
        .source_map
        .label_indices()
        .filter_map(|index| {
            let label = calendar.get_label(index).ok()?;
            let metadata = package.source_map.labels.get(&index)?;
            if metadata.schedule != package.source_map.entry {
                return None;
            }
            let kind = calendar.get_type(label.kind).ok()?;
            let (address, span) = if metadata.is_data {
                (label.day, kind.value_span)
            } else {
                (label.day, 1)
            };
            Some(RenderLabel {
                address,
                source_day: metadata.source_day,
                span,
                name: metadata.bare_name().to_owned(),
            })
        })
        .collect();
    let mut byte_by_day = HashMap::<i32, u8>::new();
    for label in &labels {
        for offset in 0..u32::from(label.span.max(1)) {
            let source_day = advance_workdays(label.source_day as i32, offset);
            let linked_day = i32::from(label.address).saturating_add(offset as i32);
            byte_by_day
                .entry(source_day)
                .or_insert_with(|| package_day_byte(calendar, linked_day));
        }
    }
    // Read the actual slot table. A day's byte also contains data and busy
    // bits, so it is not a reliable list of authored instruction events.
    let next_schedule_start = package
        .source_map
        .schedules
        .iter()
        .enumerate()
        .filter(|(index, other)| {
            *index != usize::try_from(package.source_map.entry).unwrap_or(usize::MAX)
                && other.start_day() > schedule.start_day()
        })
        .map(|(_, other)| other.start_day())
        .min();
    let mut first_event_day = today;
    let mut last_event_day = today;
    for &day in package.source_map.days.keys() {
        if day < schedule.start_day() || next_schedule_start.is_some_and(|end| day >= end) {
            continue;
        }
        for hour_index in 0..u32::from(BITS_PER_DAY) {
            let Some(hour) = working_hour_at(hour_index) else {
                continue;
            };
            if package
                .source_map
                .instruction_for_slot(day, hour_index as u8)
                .is_none()
            {
                continue;
            }
            let source = package_source_for_slot(package, i32::from(day), hour_index as usize);
            let source_day = source_date(day, source);
            byte_by_day.insert(source_day, package_display_day_byte(package, day));
            let source = source.map(|source| source.raw.as_str());
            {
                by_day.entry(source_day).or_default().push(RenderEvent {
                    hour,
                    title: event_title(source),
                    color: instruction_color(source),
                });
                first_event_day = first_event_day.min(source_day);
                last_event_day = last_event_day.max(source_day);
            }
        }
    }
    // Data/const labels may be allocated before the entry schedule's first
    // instruction. Include them in the visible date range so labels such as
    // the hello example's `Message` appear on the calendar.
    let first_day = labels
        .iter()
        .map(|label| next_workday_on_or_after(label.source_day as i32))
        .min()
        .unwrap_or(first_event_day)
        .min(first_event_day);
    let last_day = labels
        .iter()
        .map(|label| {
            advance_workdays(
                label.source_day.min(i32::MAX as u32) as i32,
                u32::from(label.span.saturating_sub(1)),
            )
        })
        .max()
        .unwrap_or(today)
        .max(last_event_day);
    let mut blocks = month_blocks(first_day, last_day);
    if single_month {
        blocks.truncate(1);
    }
    let label_segs = label_segs_in_range(labels.into_iter(), first_day, last_day);

    let width = COLS * CELL_W + MARGIN * 2;
    let text_w = (width - MARGIN * 2) as f32;
    let scale_name = PxScale::from(20.0);
    let scale_author = PxScale::from(12.0);
    let scale_desc = PxScale::from(11.0);
    let scale_month = PxScale::from(15.0);
    let scale_dow = PxScale::from(11.0);

    let desc_lines = if description.is_empty() {
        Vec::new()
    } else {
        wrap_lines(&font, scale_desc, description, text_w, 3)
    };

    let mut header_h = MARGIN + 24;
    if !author.is_empty() {
        header_h += 16;
    }
    if !desc_lines.is_empty() {
        header_h += 4 + desc_lines.len() as i32 * 14;
    }
    header_h += 10;

    let grid_h = blocks
        .iter()
        .map(|b| TITLE_H + HEADER_H + b.weeks * CELL_H)
        .sum::<i32>()
        + BLOCK_GAP * (blocks.len().saturating_sub(1) as i32);
    let height = header_h + grid_h + MARGIN;

    let mut img = RgbaImage::from_pixel(width as u32, height as u32, PAPER);

    let mut y = MARGIN;
    let name_drawn = truncate(&font, scale_name, name, text_w);
    draw_text(
        &mut img,
        &font,
        scale_name,
        INK,
        MARGIN as f32,
        y as f32,
        &name_drawn,
    );
    y += 24;
    if !author.is_empty() {
        let by = truncate(&font, scale_author, &format!("by {author}"), text_w);
        draw_text(
            &mut img,
            &font,
            scale_author,
            INK_SOFT,
            MARGIN as f32,
            y as f32,
            &by,
        );
        y += 16;
    }
    if !desc_lines.is_empty() {
        y += 4;
        for line in &desc_lines {
            draw_text(
                &mut img,
                &font,
                scale_desc,
                INK_SOFT,
                MARGIN as f32,
                y as f32,
                line,
            );
            y += 14;
        }
    }
    y += 4;
    fill_rect(&mut img, MARGIN, y, width - MARGIN * 2, 1, LINE);
    y = header_h;

    for b in &blocks {
        let month_label = {
            let date = day_to_date(b.first as u32);
            format!("{} {}", nineto5_core::MONTHS_FULL[date.month], date.year)
        };
        draw_text(
            &mut img,
            &font,
            scale_month,
            INK,
            MARGIN as f32,
            (y + 4) as f32,
            &month_label,
        );
        y += TITLE_H;

        for c in 0..COLS {
            draw_text(
                &mut img,
                &font,
                scale_dow,
                INK_SOFT,
                (MARGIN + c * CELL_W + 4) as f32,
                (y + 3) as f32,
                DOW[c as usize],
            );
        }
        y += HEADER_H;

        for w in 0..b.weeks {
            for c in 0..COLS {
                // Rows still follow calendar weeks, but render only working
                // days (Monday through Friday).
                let day = b.start + w * 7 + c;
                let date = day_to_date(day as u32);
                let in_month = date.month == b.month && date.year == b.year;
                let x = MARGIN + c * CELL_W;
                let cy = y + w * CELL_H;
                draw_day_cell(
                    &mut img,
                    &font,
                    &by_day,
                    &byte_by_day,
                    day,
                    in_month,
                    day == today,
                    x,
                    cy,
                    label_segs.get(&day),
                );
            }
        }
        y += b.weeks * CELL_H + BLOCK_GAP;
    }

    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| CalendarError::Encode(e.to_string()))?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nineto5_lang::{Schedule, ScheduleHeader, SourceMap};

    #[test]
    fn calendar_to_png_produces_valid_png() {
        let day = day_from_ymd(1970, 2, 13).unwrap() as i32;
        let mut source_map = SourceMap::default();
        source_map.entry = 0;
        source_map.schedules.push(Schedule {
            header: ScheduleHeader {
                author: Some("Ada".to_owned()),
                blurb: Some("hello".to_owned()),
                ..ScheduleHeader::default()
            },
            start: day as u16,
            source_start_day: day as u32,
            span: 1,
            source: Some("name: Demo".to_owned()),
        });
        let package = Package {
            source_map,
            ..Package::default()
        };
        let png = calendar_to_png(&package).unwrap();
        assert!(png.len() > 100);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");

        // The metadata chunk added by the packer must not make the rendered
        // image unreadable to ordinary PNG viewers.
        let embedded = crate::embed_calendar_buffer(&png, &package).unwrap();
        let decoded = image::load_from_memory(&embedded).unwrap();
        assert!(decoded.width() > 0);
        assert!(decoded.height() > 0);
    }
}
