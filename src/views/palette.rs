//! Ctrl/Cmd+K command palette overlay.

use rune::{Align, Color, Cursor, El, KeyEvent, ScrollSpec, Tx, col, el, row, text, text_input};

use crate::app::State;
use crate::icons::icon;
use crate::palette::entries;
use crate::theme::*;
use crate::widgets::*;

pub fn overlay(s: &State, p: &Palette) -> El {
    let Some(palette) = s.command_palette.as_ref() else {
        return el();
    };
    let results = entries(s);
    let selected = if results.is_empty() {
        0
    } else {
        palette.selected.min(results.len() - 1)
    };

    let input_row = row()
        .w_full()
        .h(52.0)
        .px(14.0)
        .gap(10.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(icon(crate::icons::Icon::Search, 17.0, p.text_tertiary))
        .child(
            text_input(&palette.query, BODY_MD)
                .key("command-palette-input")
                .label("Search pages, to-dos, events and commands")
                .placeholder("Search pages, to-dos, events, commands…", p.text_tertiary)
                .color(p.text)
                .caret(p.accent, p.accent_soft)
                .single_line()
                .align_y(Align::Center)
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .h(38.0)
                .px(0.0)
                .fill(Color::TRANSPARENT)
                .border(0.0, Color::TRANSPARENT)
                .on_edit_opt(|s: &mut State| s.command_palette.as_mut().map(|p| &mut p.query))
                .on_input_change(|s: &mut State, _tx: &mut Tx| {
                    s.command_palette_reset_selection();
                })
                .on_input_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
                    s.handle_command_palette_key(ev, tx)
                }),
        );

    let mut list = col()
        .key("command-palette-results")
        .role("listbox")
        .label("Results")
        .w_full()
        .gap(2.0)
        .px(6.0)
        .py(6.0);
    if results.is_empty() {
        list = list.child(
            col()
                .key("command-palette-empty")
                .w_full()
                .py(26.0)
                .center()
                .child(
                    text("No results found.")
                        .font(BODY_MD)
                        .color(p.text_secondary),
                ),
        );
    } else {
        for (index, entry) in results.iter().enumerate() {
            let is_selected = index == selected;
            list = list.child(
                row()
                    .key(entry.key.clone())
                    .role("button")
                    .label(entry.title.clone())
                    .description(entry.subtitle.clone())
                    .focusable(true)
                    .focus_on_press()
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .w_full()
                    .h(40.0)
                    .px(10.0)
                    .gap(10.0)
                    .center_y()
                    .radius(8.0)
                    .fill(if is_selected {
                        p.selected
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover_fill(if is_selected { p.selected } else { p.subtle })
                    .press_fill(p.panel_press)
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        s.run_command_palette_entry(index, tx);
                        tx.instant();
                    })
                    .child(icon(
                        entry.kind.icon(),
                        16.0,
                        if is_selected {
                            p.accent
                        } else {
                            p.text_secondary
                        },
                    ))
                    .child(
                        col()
                            .grow(1.0)
                            .shrink()
                            .min_w(0.0)
                            .gap(1.0)
                            .child(
                                text(entry.title.clone())
                                    .font(LABEL)
                                    .color(p.text)
                                    .truncate(),
                            )
                            .child(
                                text(entry.subtitle.clone())
                                    .font(CAPTION)
                                    .color(p.text_tertiary)
                                    .truncate(),
                            ),
                    )
                    .child(
                        text(entry.kind.label())
                            .font(SECTION)
                            .color(p.text_tertiary),
                    ),
            );
        }
    }

    let footer = row()
        .w_full()
        .h(34.0)
        .px(14.0)
        .gap(10.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(kbd_chip("↑↓", p))
        .child(text("Navigate").font(CAPTION).color(p.text_tertiary))
        .child(kbd_chip("↵", p))
        .child(text("Open").font(CAPTION).color(p.text_tertiary))
        .child(kbd_chip("Esc", p))
        .child(text("Close").font(CAPTION).color(p.text_tertiary))
        .child(el().grow(1.0))
        .child(
            text(if results.len() == 1 {
                "1 result".to_string()
            } else {
                format!("{} results", results.len())
            })
            .font(CAPTION)
            .color(p.text_tertiary),
        );

    let card = col()
        .key("command-palette")
        .role("dialog")
        .label("Command palette")
        .w(620.0)
        .max_h(500.0)
        .radius(14.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(18.0, 48.0, p.shadow)
        .modal_tx(true, |s: &mut State, _tx: &mut Tx| {
            s.close_command_palette()
        })
        .child(input_row)
        .child(
            col()
                .w_full()
                .max_h(360.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
        .child(footer);

    modal_backdrop("command-palette-backdrop", p)
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_command_palette();
            tx.instant();
        })
        .on_press(|s: &mut State| s.close_command_palette())
        .child(modal_card(card))
}
