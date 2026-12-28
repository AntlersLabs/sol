//! Quick Capture overlay: a compact tray/shortcut capture bar for notes, to-dos and events with a
//! live natural-date preview.

use chrono::TimeZone;
use rune::{Align, Color, Cursor, El, KeyEvent, Tx, col, el, row, text, text_input};

use crate::app::{State, today_local};
use crate::icons::{Icon, icon};
use crate::model::{
    format_date_long, format_date_medium, format_time_hm, local_date_of, local_datetime_ms,
};
use crate::quick_capture::{QuickCaptureMode, parse_natural};
use crate::theme::*;
use crate::widgets::*;

fn mode_tab(key: &'static str, mode: QuickCaptureMode, active: bool, p: &Palette) -> El {
    row()
        .key(key)
        .role("button")
        .label(mode.label())
        .focus_selected(active)
        .a11y_selected(active)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(28.0)
        .px(12.0)
        .center_y()
        .radius(7.0)
        .fill(if active { p.panel } else { Color::TRANSPARENT })
        .hover_fill(if active { p.panel } else { p.subtle })
        .press_fill(p.panel_press)
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.set_quick_capture_mode(mode);
            tx.focus("quick-capture-input", true);
        })
        .child(
            text(mode.label())
                .font(LABEL)
                .color(if active { p.text } else { p.text_secondary }),
        )
}

fn preview_text(mode: QuickCaptureMode, raw: &str, now: i64) -> String {
    let today = today_local(now);
    if mode == QuickCaptureMode::Note {
        return "Saves as a new page".to_string();
    }
    let parsed = parse_natural(raw, today);
    match mode {
        QuickCaptureMode::Note => "Saves as a new page".to_string(),
        QuickCaptureMode::Todo => {
            if parsed.date.is_some() || parsed.time.is_some() {
                let date = parsed.date.unwrap_or(today);
                let (hour, minute) = parsed.time.unwrap_or((9, 0));
                format!(
                    "Due {} · {}",
                    format_date_medium(date),
                    format_time_hm(hour, minute)
                )
            } else {
                "No due date — saved as a plain to-do".to_string()
            }
        }
        QuickCaptureMode::Event => {
            if parsed.date.is_some() && parsed.time.is_none() {
                let date = parsed.date.unwrap_or(today);
                format!("{} · All day", format_date_long(date))
            } else {
                let date = parsed.date.unwrap_or(today);
                let (hour, minute) = parsed.time.unwrap_or((9, 0));
                let start = local_datetime_ms(date, hour, minute);
                let end = start + 3_600_000;
                let end_date = local_date_of(end);
                let end_text = chrono::Local
                    .timestamp_millis_opt(end)
                    .single()
                    .map(|dt| {
                        use chrono::Timelike;
                        format_time_hm(dt.hour() as u8, dt.minute() as u8)
                    })
                    .unwrap_or_default();
                if end_date != date {
                    format!(
                        "{} · {} – tomorrow {}",
                        format_date_medium(date),
                        format_time_hm(hour, minute),
                        end_text
                    )
                } else {
                    format!(
                        "{} · {} – {}",
                        format_date_medium(date),
                        format_time_hm(hour, minute),
                        end_text
                    )
                }
            }
        }
    }
}

pub fn overlay(s: &State, p: &Palette) -> El {
    let Some(capture) = s.quick_capture.as_ref() else {
        return el();
    };
    let now = s.now_ms();
    let today = today_local(now);
    let parsed = parse_natural(&capture.text.text, today);
    let preview = preview_text(capture.mode, &capture.text.text, now);
    let title = "Quick capture";
    let icon_kind = match capture.mode {
        QuickCaptureMode::Note => Icon::Note,
        QuickCaptureMode::Todo => Icon::Checklist,
        QuickCaptureMode::Event => Icon::Calendar,
    };

    let tabs = row()
        .w_full()
        .center_y()
        .gap(2.0)
        .child(
            row()
                .w(220.0)
                .h(34.0)
                .padding(3.0)
                .gap(2.0)
                .radius(9.0)
                .fill(p.panel)
                .border(1.0, p.border)
                .child(mode_tab(
                    "quick-capture-mode-note",
                    QuickCaptureMode::Note,
                    capture.mode == QuickCaptureMode::Note,
                    p,
                ))
                .child(mode_tab(
                    "quick-capture-mode-todo",
                    QuickCaptureMode::Todo,
                    capture.mode == QuickCaptureMode::Todo,
                    p,
                ))
                .child(mode_tab(
                    "quick-capture-mode-event",
                    QuickCaptureMode::Event,
                    capture.mode == QuickCaptureMode::Event,
                    p,
                )),
        )
        .child(el().grow(1.0))
        .child(kbd_chip("Esc", p));

    let input = text_input(&capture.text, BODY_MD)
        .key("quick-capture-input")
        .label("Quick capture")
        .placeholder(capture.mode.placeholder(), p.text_tertiary)
        .color(p.text)
        .caret(p.accent, p.accent_soft)
        .fill(p.panel)
        .border(1.0, p.border_strong)
        .focus_border(p.accent)
        .single_line()
        .align_y(Align::Center)
        .w_full()
        .h(44.0)
        .px(11.0)
        .radius(9.0)
        .on_edit_opt(|s: &mut State| s.quick_capture.as_mut().map(|c| &mut c.text))
        .on_input_change(|s: &mut State, _tx: &mut Tx| s.quick_capture_changed())
        .on_input_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key == rune::Key::Escape {
                s.close_quick_capture();
                tx.instant();
                true
            } else if ev.key == rune::Key::Enter {
                if s.save_quick_capture(tx) {
                    tx.instant();
                }
                true
            } else {
                false
            }
        });

    let mut preview_row = row()
        .key("quick-capture-preview")
        .w_full()
        .gap(7.0)
        .center_y()
        .child(icon(icon_kind, 14.0, p.text_tertiary))
        .child(
            text(preview)
                .font(CAPTION)
                .color(if capture.mode == QuickCaptureMode::Note {
                    p.text_tertiary
                } else {
                    p.text_secondary
                }),
        );
    if capture.mode != QuickCaptureMode::Note && !parsed.title.is_empty() {
        preview_row =
            preview_row.child(text("· Enter to save").font(CAPTION).color(p.text_tertiary));
    }

    let mut body = col().w_full().gap(10.0).child(input).child(preview_row);
    if let Some(error) = &capture.error {
        body = body.child(
            text(error.clone())
                .key("quick-capture-error")
                .font(CAPTION)
                .color(p.danger),
        );
    }

    let footer = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text("Natural dates: today, tomorrow, fri, Dec 31, 15:00, 3pm…")
                .font(CAPTION)
                .color(p.text_tertiary)
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        )
        .child(
            ghost_button("quick-capture-cancel", "Cancel", None, p.text_secondary, p)
                .on_press(|s: &mut State| s.close_quick_capture()),
        )
        .child(
            button(
                "quick-capture-save",
                capture.mode.save_label(),
                Some(Icon::Check),
                true,
                p,
            )
            .on_press(|s: &mut State, tx: &mut Tx| {
                if s.save_quick_capture(tx) {
                    tx.instant();
                }
            }),
        );

    let dialog = col()
        .key("quick-capture")
        .role("dialog")
        .label(title)
        .w(540.0)
        .padding(16.0)
        .gap(12.0)
        .radius(14.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(18.0, 48.0, p.shadow)
        .modal_tx(true, |s: &mut State, _tx: &mut Tx| s.close_quick_capture())
        .child(tabs)
        .child(body)
        .child(footer);

    modal_backdrop("quick-capture-backdrop", p)
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_quick_capture();
            tx.instant();
        })
        .on_press(|s: &mut State| s.close_quick_capture())
        .child(modal_card(dialog))
}
