use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Styled, TestSupportExt, div, px,
};
use podpane_engine::{TerminalColor, TerminalScreenSnapshot, TerminalSpan};

use crate::shell::AppRoot;
use crate::state::DrawerSession;
use crate::theme::{PodpaneThemeExt, UiTokens};

/// Encodes a GPUI keystroke into VT/ANSI bytes suitable for writing to a PTY.
#[must_use]
pub fn encode_keystroke_to_pty_bytes(
    key: &str,
    key_char: Option<&str>,
    ctrl: bool,
    alt: bool,
    shift: bool,
) -> Option<Vec<u8>> {
    let lower = key.to_ascii_lowercase();

    if ctrl && !alt {
        if lower.len() == 1 {
            let b = lower.as_bytes()[0];
            if b.is_ascii_lowercase() {
                return Some(vec![b - b'a' + 1]);
            }
        }
        match lower.as_str() {
            "space" | "@" | "2" => return Some(vec![0x00]),
            "[" | "3" => return Some(vec![0x1b]),
            "\\" | "4" => return Some(vec![0x1c]),
            "]" | "5" => return Some(vec![0x1d]),
            "^" | "6" => return Some(vec![0x1e]),
            "_" | "7" => return Some(vec![0x1f]),
            _ => {}
        }
    }

    let seq: Option<&[u8]> = match lower.as_str() {
        "enter" | "return" => Some(b"\r"),
        "backspace" => Some(&[0x7f]),
        "tab" => Some(if shift { b"\x1b[Z" } else { b"\t" }),
        "escape" => Some(&[0x1b]),
        "up" => Some(b"\x1b[A"),
        "down" => Some(b"\x1b[B"),
        "right" => Some(b"\x1b[C"),
        "left" => Some(b"\x1b[D"),
        "home" => Some(b"\x1b[H"),
        "end" => Some(b"\x1b[F"),
        "insert" => Some(b"\x1b[2~"),
        "delete" => Some(b"\x1b[3~"),
        "pageup" => Some(b"\x1b[5~"),
        "pagedown" => Some(b"\x1b[6~"),
        "f1" => Some(b"\x1bOP"),
        "f2" => Some(b"\x1bOQ"),
        "f3" => Some(b"\x1bOR"),
        "f4" => Some(b"\x1bOS"),
        "f5" => Some(b"\x1b[15~"),
        "f6" => Some(b"\x1b[17~"),
        "f7" => Some(b"\x1b[18~"),
        "f8" => Some(b"\x1b[19~"),
        "f9" => Some(b"\x1b[20~"),
        "f10" => Some(b"\x1b[21~"),
        "f11" => Some(b"\x1b[23~"),
        "f12" => Some(b"\x1b[24~"),
        _ => None,
    };

    if let Some(bytes) = seq {
        let mut out = Vec::with_capacity(bytes.len() + usize::from(alt));
        if alt && !bytes.starts_with(&[0x1b]) {
            out.push(0x1b);
        }
        out.extend_from_slice(bytes);
        return Some(out);
    }

    let text = if let Some(ch) = key_char.filter(|s| !s.is_empty()) {
        ch
    } else if lower == "space" {
        " "
    } else {
        return None;
    };

    let mut out = Vec::with_capacity(text.len() + usize::from(alt));
    if alt {
        out.push(0x1b);
    }
    out.extend_from_slice(text.as_bytes());
    Some(out)
}

/// Computes an approximate PTY column/row dimension from the current window/drawer bounds.
#[must_use]
pub fn compute_terminal_grid_size(
    viewport_w: f32,
    drawer_height: f32,
    sidebar_collapsed: bool,
) -> (u16, u16) {
    let sidebar_w = if sidebar_collapsed { 64.0 } else { 244.0 };
    let usable_w = (viewport_w - sidebar_w - 48.0).max(320.0);
    let usable_h = (drawer_height - 52.0).max(96.0);
    let cols = (usable_w / 7.3).floor() as i32;
    let rows = (usable_h / 17.0).floor() as i32;
    (cols.clamp(40, 240) as u16, rows.clamp(6, 120) as u16)
}

#[derive(Debug, Clone)]
struct RenderedSegment {
    text: String,
    fg: TerminalColor,
    bg: TerminalColor,
    bold: bool,
    inverse: bool,
    is_cursor: bool,
}

fn split_line_with_cursor(
    spans: &[TerminalSpan],
    cursor_col: Option<usize>,
) -> Vec<RenderedSegment> {
    let mut out = Vec::new();
    let mut col_offset = 0usize;
    let mut cursor_placed = false;

    for span in spans {
        let char_count = span.text.chars().count();
        let start = col_offset;
        let end = start + char_count;

        if let Some(cur) = cursor_col
            && !cursor_placed
            && cur >= start
            && cur < end
        {
            let local_idx = cur - start;
            let mut before = String::new();
            let mut at_cursor = String::new();
            let mut after = String::new();
            for (idx, ch) in span.text.chars().enumerate() {
                if idx < local_idx {
                    before.push(ch);
                } else if idx == local_idx {
                    at_cursor.push(ch);
                } else {
                    after.push(ch);
                }
            }
            if !before.is_empty() {
                out.push(RenderedSegment {
                    text: before,
                    fg: span.fg,
                    bg: span.bg,
                    bold: span.bold,
                    inverse: span.inverse,
                    is_cursor: false,
                });
            }
            out.push(RenderedSegment {
                text: if at_cursor.is_empty() {
                    " ".to_string()
                } else {
                    at_cursor
                },
                fg: span.fg,
                bg: span.bg,
                bold: span.bold,
                inverse: span.inverse,
                is_cursor: true,
            });
            if !after.is_empty() {
                out.push(RenderedSegment {
                    text: after,
                    fg: span.fg,
                    bg: span.bg,
                    bold: span.bold,
                    inverse: span.inverse,
                    is_cursor: false,
                });
            }
            cursor_placed = true;
        } else {
            out.push(RenderedSegment {
                text: span.text.clone(),
                fg: span.fg,
                bg: span.bg,
                bold: span.bold,
                inverse: span.inverse,
                is_cursor: false,
            });
        }
        col_offset = end;
    }

    if let Some(cur) = cursor_col
        && !cursor_placed
    {
        if cur > col_offset {
            out.push(RenderedSegment {
                text: " ".repeat(cur - col_offset),
                fg: TerminalColor::Default,
                bg: TerminalColor::Default,
                bold: false,
                inverse: false,
                is_cursor: false,
            });
        }
        out.push(RenderedSegment {
            text: " ".to_string(),
            fg: TerminalColor::Default,
            bg: TerminalColor::Default,
            bold: false,
            inverse: false,
            is_cursor: true,
        });
    }

    out
}

fn map_terminal_color(color: TerminalColor, tokens: &UiTokens, is_fg: bool) -> gpui_kit::Hsla {
    match color {
        TerminalColor::Default => {
            if is_fg {
                tokens.text_primary
            } else {
                tokens.bg_inset
            }
        }
        TerminalColor::Black => tokens.bg_window,
        TerminalColor::BrightBlack => tokens.text_muted,
        TerminalColor::Red | TerminalColor::BrightRed => tokens.status_rose,
        TerminalColor::Green | TerminalColor::BrightGreen => tokens.status_green,
        TerminalColor::Yellow | TerminalColor::BrightYellow => tokens.status_amber,
        TerminalColor::Blue
        | TerminalColor::BrightBlue
        | TerminalColor::Cyan
        | TerminalColor::BrightCyan => tokens.accent_fg,
        TerminalColor::Magenta | TerminalColor::BrightMagenta => tokens.accent_default,
        TerminalColor::White => tokens.text_secondary,
        TerminalColor::BrightWhite => tokens.text_primary,
    }
}

pub fn render_terminal_surface(
    session: &DrawerSession,
    screen_opt: Option<&TerminalScreenSnapshot>,
    terminal_focus: &FocusHandle,
    is_focused: bool,
    cx: &mut Context<AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let sid_for_keys = session.id.clone();
    let copy_text = screen_opt
        .map(TerminalScreenSnapshot::plain_text)
        .unwrap_or_else(|| session.lines.join("\n"));
    let focus_for_click = terminal_focus.clone();

    let mut surface = div()
        .id("terminal-surface")
        .test_support()
        .track_focus(terminal_focus)
        .w_full()
        .min_h_full()
        .px(px(4.0))
        .py(px(2.0))
        .rounded(px(4.0))
        .bg(tokens.bg_inset)
        .border_1()
        .border_color(if is_focused {
            tokens.accent_default
        } else {
            tokens.line_hairline
        })
        .font_family("JetBrainsMono Nerd Font")
        .text_size(px(12.0))
        .cursor_text()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |_, _, window, cx| {
                focus_for_click.focus(window, cx);
                cx.notify();
            }),
        )
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
            let m = &event.keystroke.modifiers;
            let key_lower = event.keystroke.key.to_ascii_lowercase();

            if (m.control && m.shift && key_lower == "c") || (m.platform && key_lower == "c") {
                if !copy_text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                    this.state.update(cx, |s, _| {
                        s.status_notice = Some("Copied terminal output to clipboard".to_string());
                    });
                    cx.notify();
                }
                cx.stop_propagation();
                return;
            }

            if ((m.control && key_lower == "v") || (m.platform && key_lower == "v")) && !m.alt {
                if let Some(pasted) = cx.read_from_clipboard().and_then(|item| item.text())
                    && !pasted.is_empty()
                {
                    this.trigger_terminal_bytes(&sid_for_keys, pasted.into_bytes(), cx);
                }
                cx.stop_propagation();
                return;
            }

            if let Some(bytes) = encode_keystroke_to_pty_bytes(
                &event.keystroke.key,
                event.keystroke.key_char.as_deref(),
                m.control,
                m.alt,
                m.shift,
            ) {
                cx.stop_propagation();
                this.trigger_terminal_bytes(&sid_for_keys, bytes, cx);
            }
        }))
        .flex()
        .flex_col()
        .gap(px(1.0));

    if let Some(screen) = screen_opt {
        let mut last_non_empty = 0usize;
        for (idx, line) in screen.lines.iter().enumerate() {
            let has_text = line.iter().any(|sp| !sp.text.trim().is_empty());
            if has_text || (screen.cursor_visible && idx == screen.cursor_row as usize) {
                last_non_empty = idx;
            }
        }
        let max_row = last_non_empty.min(screen.lines.len().saturating_sub(1));

        for (row_idx, line) in screen.lines.iter().enumerate().take(max_row + 1) {
            let cursor_col =
                if screen.cursor_visible && screen.alive && row_idx == screen.cursor_row as usize {
                    Some(screen.cursor_col as usize)
                } else {
                    None
                };
            let segments = split_line_with_cursor(line, cursor_col);
            let row_el = div()
                .w_full()
                .min_h(px(17.0))
                .flex()
                .items_center()
                .when(segments.is_empty(), |r| r.child(" "))
                .children(segments.into_iter().map(|seg| {
                    let (fg, bg) = if seg.is_cursor {
                        (tokens.text_on_accent, tokens.accent_default)
                    } else if seg.inverse {
                        (
                            map_terminal_color(seg.bg, &tokens, false),
                            map_terminal_color(seg.fg, &tokens, true),
                        )
                    } else {
                        (
                            map_terminal_color(seg.fg, &tokens, true),
                            map_terminal_color(seg.bg, &tokens, false),
                        )
                    };
                    let mut span_el = div()
                        .flex_shrink_0()
                        .text_color(fg)
                        .when(
                            seg.is_cursor || seg.inverse || seg.bg != TerminalColor::Default,
                            |s| s.bg(bg),
                        )
                        .when(seg.bold, |s| s.font_weight(gpui_kit::FontWeight::SEMIBOLD))
                        .child(seg.text);
                    if seg.is_cursor {
                        span_el = span_el.rounded(px(2.0));
                    }
                    span_el
                }));
            surface = surface.child(row_el);
        }

        if !screen.alive {
            surface = surface.child(
                div()
                    .pt(px(4.0))
                    .text_size(px(11.0))
                    .text_color(tokens.text_muted)
                    .child("[PTY session exited — click '+ Host Shell' or open a container shell to start a new session]"),
            );
        }
    } else {
        surface = surface.children(session.lines.iter().map(|line| {
            let line_color = if line.starts_with("[stderr]")
                || line.starts_with("[error]")
                || line.starts_with("# error")
            {
                tokens.status_rose
            } else if line.starts_with("$ ") {
                tokens.accent_fg
            } else if line.starts_with("# ") {
                tokens.text_muted
            } else {
                tokens.text_secondary
            };
            div()
                .min_h(px(17.0))
                .text_color(line_color)
                .child(line.clone())
        }));
    }

    surface.into_any_element()
}
