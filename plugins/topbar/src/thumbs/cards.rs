//! Window card painting for Alt+Tab switcher and taskbar hover previews.

use super::*;
#[cfg(test)]
use super::icons::card_icon;
use super::icons::{Thumbnail, switcher_icon};
use super::preview_state::{PreviewCard, group_canvas, group_pane_rect, group_title};

/// Paints the Alt+Tab switcher cards (individual windows and snap groups) of `host`.
/// `sel` gets the accent ring; a separately hovered card also shows its close box.
pub(crate) unsafe fn paint_switcher(
    host: HWND,
    cards: &[PreviewCard],
    rects: &[RECT],
    ids: &[Vec<Option<Thumbnail>>],
    sel: Option<usize>,
    hover: Option<usize>,
) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(host, &mut ps);
    let mut r: RECT = zeroed();
    GetClientRect(host, &mut r);
    let Some(frame) = preview_material::Frame::new(host, dc, r, ps.rcPaint, opt(Opt::PreviewGlass) != 0) else {
        EndPaint(host, &ps);
        return;
    };
    let mem = frame.dc();
    let paint = frame.paint();
    let pad = card_paint_pad();
    fill(mem, r, pal().line, sc(18));
    let inner = RECT { left: 1, top: 1, right: r.right - 1, bottom: r.bottom - 1 };
    fill(mem, inner, pal().bg, sc(18));
    crate::paint::atmosphere::paper(mem, inner, sc(18));
    let f = CreateFontW(-sc(12), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(ui_face()).as_ptr());
    let of = SelectObject(mem, f);
    SetBkMode(mem, TRANSPARENT as i32);
    for (k, (card, c)) in cards.iter().zip(rects).enumerate() {
        if !rects_intersect(inflate_rect(*c, pad), paint) {
            continue;
        }
        let on = sel == Some(k);
        let pointed = hover == Some(k);
        let inner = RECT { left: c.left + sc(2), top: c.top + sc(2), right: c.right - sc(2), bottom: c.bottom - sc(2) };
        if on {
            fill(mem, *c, pal().accent, sc(12));
        } else if pointed {
            fill(mem, *c, mix(pal().hover, pal().text, 0.25), sc(12));
            frame.opaque(*c, sc(12));
        } else {
            frame.opaque(inner, sc(10));
        }
        fill(mem, inner, if on { pal().active } else { pal().hover }, sc(10));
        let t = sc(TITLE);
        let x = close_rect(c);
        match card {
            PreviewCard::Window(w) => {
                let ic = switcher_icon(host, k, 0);
                let ic = if ic.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { ic };
                DrawIconEx(mem, c.left + sc(8), c.top + (t - sc(16)) / 2, ic, sc(16), sc(16), 0, null_mut(), DI_NORMAL);
                text_clipped(mem, &win_title(*w), RECT { left: c.left + sc(30), top: c.top, right: x.left - sc(4), bottom: c.top + t }, paint, pal().text, 0);
                if on || pointed {
                    let hot = close_hot(host, c);
                    if hot {
                        fill(mem, x, 0x001C_2BC4, sc(4));
                        frame.opaque(x, sc(4));
                    }
                    close_glyph(mem, x, paint, if hot { 0x00FF_FFFF } else { pal().text });
                }
                let a = ids.get(k).and_then(|v| v.first()).and_then(Option::as_ref).map_or_else(|| preview_area_with(c, false), |thumb| thumb.destination);
                let s = sc(48).min(a.right - a.left).min(a.bottom - a.top);
                if s > 0 {
                    DrawIconEx(mem, (a.left + a.right - s) / 2, (a.top + a.bottom - s) / 2, ic, s, s, 0, null_mut(), DI_NORMAL);
                }
            }
            PreviewCard::Group { members, work, .. } => {
                let icon_sz = sc(14).max(10);
                let ic_canvas = RECT { left: c.left + sc(8), top: c.top + (t - icon_sz) / 2, right: c.left + sc(8) + icon_sz, bottom: c.top + (t + icon_sz) / 2 };
                let ic_col = if on { pal().accent } else { pal().dim };
                for &(_, mr) in members {
                    if let Some(p) = group_pane_rect(ic_canvas, *work, mr, sc(1).max(1)) {
                        fill(mem, p, ic_col, sc(1));
                    }
                }
                let title = group_title(members);
                text_clipped(mem, &title, RECT { left: c.left + sc(30), top: c.top, right: x.left - sc(4), bottom: c.top + t }, paint, pal().text, 0);
                if on || pointed {
                    let hot = close_hot(host, c);
                    if hot {
                        fill(mem, x, 0x001C_2BC4, sc(4));
                        frame.opaque(x, sc(4));
                    }
                    close_glyph(mem, x, paint, if hot { 0x00FF_FFFF } else { pal().text });
                }
                if let Some(canvas) = group_canvas(c, *work) {
                    fill(mem, canvas, mix(pal().bg, pal().line, 0.35), sc(6));
                    let gap = sc(1).max(1);
                    let pane_bg = mix(pal().hover, pal().bg, 0.35);
                    for (mi, &(_, mr)) in members.iter().enumerate() {
                        let Some(slot) = group_pane_rect(canvas, *work, mr, gap) else { continue };
                        fill(mem, slot, pal().line, sc(3));
                        let inner_slot = RECT { left: slot.left + 1, top: slot.top + 1, right: (slot.right - 1).max(slot.left + 1), bottom: (slot.bottom - 1).max(slot.top + 1) };
                        fill(mem, inner_slot, pane_bg, sc(2));
                        let ic = switcher_icon(host, k, mi);
                        let ic = if ic.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { ic };
                        let a = ids.get(k).and_then(|v| v.get(mi)).and_then(Option::as_ref).map_or(slot, |thumb| thumb.destination);
                        let s = sc(28).min(a.right - a.left).min(a.bottom - a.top);
                        if s > 0 {
                            DrawIconEx(mem, (a.left + a.right - s) / 2, (a.top + a.bottom - s) / 2, ic, s, s, 0, null_mut(), DI_NORMAL);
                        }
                    }
                }
            }
        }
    }
    SelectObject(mem, of);
    DeleteObject(f);
    frame.present(dc);
    EndPaint(host, &ps);
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn paint_cards_region(
    host: HWND,
    dc: HDC,
    r: RECT,
    rc_paint: RECT,
    glass: bool,
    wins: &[HWND],
    rects: &[RECT],
    ids: &[Option<Thumbnail>],
    sel: Option<usize>,
    hover: Option<usize>,
    media: &[bool],
    media_hot: Option<(usize, u8)>,
    is_close_hot: impl Fn(usize, &RECT) -> bool,
) {
    let Some(frame) = preview_material::Frame::new(host, dc, r, rc_paint, glass) else {
        return;
    };
    let mem = frame.dc();
    let paint = frame.paint();
    let pad = card_paint_pad();
    fill(mem, r, pal().line, sc(18));
    let inner = RECT { left: 1, top: 1, right: r.right - 1, bottom: r.bottom - 1 };
    fill(mem, inner, pal().bg, sc(18));
    crate::paint::atmosphere::paper(mem, inner, sc(18));
    let f = CreateFontW(-sc(12), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(ui_face()).as_ptr());
    let of = SelectObject(mem, f);
    SetBkMode(mem, TRANSPARENT as i32);
    for (k, (&w, c)) in wins.iter().zip(rects).enumerate() {
        if !rects_intersect(inflate_rect(*c, pad), paint) {
            continue;
        }
        let on = sel == Some(k);
        let pointed = hover == Some(k);
        let media_here = media.get(k).copied().unwrap_or(false);
        let inner = RECT { left: c.left + sc(2), top: c.top + sc(2), right: c.right - sc(2), bottom: c.bottom - sc(2) };
        if on {
            fill(mem, *c, pal().accent, sc(12));
        } else if pointed {
            fill(mem, *c, mix(pal().hover, pal().text, 0.25), sc(12));
            frame.opaque(*c, sc(12));
        } else {
            frame.opaque(inner, sc(10));
        }
        fill(mem, inner, if on { pal().active } else { pal().hover }, sc(10));
        let ic = card_icon(host, k);
        let ic = if ic.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { ic };
        let t = sc(TITLE);
        DrawIconEx(mem, c.left + sc(8), c.top + (t - sc(16)) / 2, ic, sc(16), sc(16), 0, null_mut(), DI_NORMAL);
        let x = close_rect(c);
        text_clipped(mem, &win_title(w), RECT { left: c.left + sc(30), top: c.top, right: x.left - sc(4), bottom: c.top + t }, paint, pal().text, 0);
        if on || pointed {
            // red under the pointer, like every Windows close box (#610)
            let hot = is_close_hot(k, c);
            if hot {
                fill(mem, x, 0x001C_2BC4, sc(4));
                frame.opaque(x, sc(4));
            }
            close_glyph(mem, x, paint, if hot { 0x00FF_FFFF } else { pal().text });
        }
        // Some windows register a thumbnail without supplying pixels. Paint the large icon anyway,
        // entirely under the destination so a frame, when available, covers it without a second icon showing.
        let a = ids.get(k).and_then(Option::as_ref).map_or_else(|| preview_area_with(c, media_here), |thumb| thumb.destination);
        let s = sc(48).min(a.right - a.left).min(a.bottom - a.top);
        if s > 0 {
            DrawIconEx(mem, (a.left + a.right - s) / 2, (a.top + a.bottom - s) / 2, ic, s, s, 0, null_mut(), DI_NORMAL);
        }
        if media_here {
            let playing = crate::quick::MEDIA.lock().unwrap().as_ref().is_some_and(|m| m.playing);
            let sep_y = c.bottom - sc(MEDIA_H);
            fill(mem, RECT { left: c.left + sc(8), top: sep_y, right: c.right - sc(8), bottom: sep_y + 1 }, pal().line, 0);
            let fg = CreateFontW(-sc(13), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(winrust_common::style::icon_face()).as_ptr());
            SelectObject(mem, fg);
            for (j, br) in media_rects(c).into_iter().enumerate() {
                let hot_btn = media_hot == Some((k, j as u8));
                let bg = if hot_btn && j == 1 {
                    Some(pal().accent)
                } else if hot_btn {
                    Some(mix(pal().hover, pal().text, 0.14))
                } else if j == 1 {
                    Some(mix(pal().hover, pal().text, 0.07))
                } else {
                    None
                };
                if let Some(bg) = bg {
                    fill(mem, br, bg, sc(6));
                }
                let glyph = match j { 0 => "\u{E892}", 2 => "\u{E893}", _ if playing => "\u{E769}", _ => "\u{E768}" };
                let ink = if hot_btn && j == 1 { on_accent() } else { pal().text };
                text_clipped(mem, glyph, br, paint, ink, DT_CENTER);
            }
            SelectObject(mem, f);
            DeleteObject(fg);
        }
    }
    SelectObject(mem, of);
    DeleteObject(f);
    frame.present(dc);
}

