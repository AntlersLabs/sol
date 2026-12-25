//! Shared Notion-like building blocks: buttons, switches, checkboxes, pills and empty states.

use rune::tok::motion;
use rune::{Color, Cursor, Curve, Easing, El, Transition, col, el, row, text};

use crate::icons::{Icon, icon};
use crate::model::Priority;
use crate::theme::{BODY_MD, BUTTON, CAPTION, KBD, LABEL, Palette, SECTION, TITLE_MD};

/// Square icon-only button with an accessible name and tooltip.
pub fn icon_button(
    key: impl Into<String>,
    label: impl Into<String>,
    kind: Icon,
    size: f32,
    icon_size: f32,
    tint: Color,
    p: &Palette,
) -> El {
    let label = label.into();
    let key = key.into();
    el().key(key)
        .role("button")
        .label(label.clone())
        .help(label)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(size, size)
        .center()
        .radius(7.0)
        .hover_fill(p.subtle)
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .press_scale(0.93)
        .child(icon(kind, icon_size, tint))
}

/// Compact 28 pt icon button used in toolbars and list rows.
pub fn compact_icon_button(
    key: impl Into<String>,
    label: impl Into<String>,
    kind: Icon,
    p: &Palette,
) -> El {
    icon_button(key, label, kind, 28.0, 15.0, p.text_secondary, p)
}

/// Filled (primary) or outlined (secondary) button with an optional leading icon.
pub fn button(
    key: impl Into<String>,
    label: impl Into<String>,
    kind: Option<Icon>,
    primary: bool,
    p: &Palette,
) -> El {
    let label = label.into();
    let key = key.into();
    let ink = if primary { p.on_accent } else { p.text };
    let mut b = el()
        .key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(32.0)
        .px(13.0)
        .gap(7.0)
        .center_y()
        .justify_center()
        .radius(7.0)
        .fill(if primary { p.accent } else { p.panel })
        .border(1.0, if primary { p.accent } else { p.border })
        .hover_fill(if primary {
            p.accent_hover
        } else {
            p.panel_hover
        })
        .press_fill(if primary {
            p.accent_press
        } else {
            p.panel_press
        })
        .motion(motion::SNAPPY)
        .press_scale(0.97);
    if primary {
        // A soft top-light highlight gives primary buttons a little physical lift.
        b = b.gradient(Color::WHITE.alpha(0.10), Color::TRANSPARENT);
    }
    if let Some(kind) = kind {
        b = b.child(icon(kind, 15.0, ink));
    }
    b.child(text(label).font(BUTTON).color(ink))
}

/// Quiet text button without a fill (toolbar actions, "Clear completed", links).
pub fn ghost_button(
    key: impl Into<String>,
    label: impl Into<String>,
    kind: Option<Icon>,
    tint: Color,
    p: &Palette,
) -> El {
    let label = label.into();
    let key = key.into();
    let mut b = el()
        .key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(30.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(7.0)
        .hover_fill(p.subtle)
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .press_scale(0.97);
    if let Some(kind) = kind {
        b = b.child(icon(kind, 14.0, tint));
    }
    b.child(text(label).font(LABEL).color(tint))
}

/// Pill-shaped filter chip (All / Active / Done).
pub fn filter_chip(
    key: impl Into<String>,
    label: impl Into<String>,
    selected: bool,
    p: &Palette,
) -> El {
    let label = label.into();
    let key = key.into();
    el().key(key)
        .role("button")
        .label(label.clone())
        .focus_selected(selected)
        .a11y_selected(selected)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(28.0)
        .px(11.0)
        .center_y()
        .radius(14.0)
        .fill(if selected {
            p.accent_soft
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if selected { p.accent_soft } else { p.subtle })
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .press_scale(0.96)
        .child(
            text(label)
                .font(LABEL)
                .color(if selected { p.accent } else { p.text_secondary }),
        )
}

/// 38 × 22 switch. Callers attach `.on_press(..)`; `key` is the automation key.
pub fn toggle_switch(
    key: impl Into<String>,
    label: impl Into<String>,
    on: bool,
    p: &Palette,
) -> El {
    let label = label.into();
    let key = key.into();
    let knob_x = if on { 19.0 } else { 3.0 };
    el().key(key)
        .role("switch")
        .label(label)
        .checked(on)
        .focusable(true)
        .focus_on_press()
        .cursor(Cursor::Pointer)
        .size(38.0, 22.0)
        .radius(11.0)
        .fill(if on { p.accent } else { p.switch_off })
        .border(1.0, if on { p.accent } else { p.border_strong })
        .motion(motion::SNAPPY)
        .child(
            el().size(16.0, 16.0)
                .radius(8.0)
                .fill(p.knob)
                .shadow(1.0, 2.0, p.shadow)
                .absolute(knob_x, 3.0),
        )
}

/// Round-square checkbox with a vector check mark. Callers attach `.on_press(..)`.
pub fn checkbox(
    key: impl Into<String>,
    label: impl Into<String>,
    checked: bool,
    p: &Palette,
) -> El {
    let label = label.into();
    let key = key.into();
    let mut box_el = el()
        .key(key)
        .role("checkbox")
        .label(label)
        .checked(checked)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(18.0, 18.0)
        .center()
        .radius(5.0)
        .fill(if checked {
            p.accent
        } else {
            Color::TRANSPARENT
        })
        .border(1.5, if checked { p.accent } else { p.border_strong })
        .hover_border(if checked {
            p.accent_hover
        } else {
            p.text_secondary
        })
        .motion(motion::SNAPPY);
    if checked {
        box_el = box_el.child(icon(Icon::Check, 13.0, p.on_accent));
    }
    box_el
}

/// Read-only checkbox visual used by the Markdown preview.
pub fn check_visual(checked: bool, p: &Palette) -> El {
    let mut box_el = el()
        .size(16.0, 16.0)
        .center()
        .radius(4.5)
        .fill(if checked {
            p.accent
        } else {
            Color::TRANSPARENT
        })
        .border(1.5, if checked { p.accent } else { p.border_strong });
    if checked {
        box_el = box_el.child(icon(Icon::Check, 12.0, p.on_accent));
    }
    box_el
}

/// Coloured priority badge: dot + label on a soft tint of the priority colour.
pub fn priority_pill(priority: Priority, p: &Palette) -> El {
    let color = p.priority(priority);
    row()
        .px(8.0)
        .py(3.0)
        .gap(6.0)
        .center_y()
        .radius(999.0)
        .fill(p.priority_soft(priority))
        .child(el().size(6.0, 6.0).radius(3.0).fill(color))
        .child(text(priority.label()).font(LABEL).color(color))
}

/// Small keycap chip used for keyboard shortcut hints (\`kbd\`).
pub fn kbd_chip(keys: &str, p: &Palette) -> El {
    el().px(5.0)
        .py(1.0)
        .radius(4.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(text(keys.to_string()).font(KBD).color(p.text_secondary))
}

/// Soft neutral badge.
pub fn badge(label: impl Into<String>, p: &Palette) -> El {
    row()
        .px(7.0)
        .py(2.0)
        .radius(999.0)
        .fill(p.panel_hover)
        .child(text(label.into()).font(CAPTION).color(p.text_secondary))
}

pub fn divider(p: &Palette) -> El {
    el().w_full().h(1.0).fill(p.border)
}

pub fn vertical_divider(p: &Palette) -> El {
    el().w(1.0).h_full().fill(p.border)
}

/// Full-window dimmed modal backdrop that fades in when mounted.
pub fn modal_backdrop(key: impl Into<String>, p: &Palette) -> El {
    let key = key.into();
    el().key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(p.scrim)
        .transition(Transition::opacity())
        .transition_motion(
            Curve::tween(0.18, Easing::EASE_OUT),
            Curve::tween(0.12, Easing::EASE_IN),
        )
        .enter_in_instant()
}

/// Entrance motion for a modal card: fade and a slight scale-up from 96%.
pub fn modal_card(card: El) -> El {
    card.transition(Transition::opacity().combined(Transition::scale(0.96)))
        .transition_motion(
            Curve::tween(0.22, Easing::EASE_OUT),
            Curve::tween(0.14, Easing::EASE_IN),
        )
        .enter_in_instant()
}

/// Small tracked uppercase section heading ("PAGES", "PRIORITY"…).
pub fn section_label(label: &str, p: &Palette) -> El {
    text(label.to_uppercase())
        .font(SECTION)
        .color(p.text_tertiary)
}

/// Friendly empty state: icon tile, title and one line of guidance.
pub fn empty_state(kind: Icon, title: &str, hint: &str, p: &Palette) -> El {
    col()
        .center()
        .gap(10.0)
        .py(56.0)
        .child(
            el().size(52.0, 52.0)
                .center()
                .radius(14.0)
                .fill(p.panel)
                .border(1.0, p.border)
                .child(icon(kind, 24.0, p.text_secondary)),
        )
        .child(text(title).font(TITLE_MD).color(p.text))
        .child(
            text(hint)
                .font(BODY_MD)
                .color(p.text_secondary)
                .wrap()
                .max_w(340.0)
                .align(rune::Align::Center),
        )
}
