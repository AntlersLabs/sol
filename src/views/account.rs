//! Dedicated Account window: friendly Ocean sign-in flow, profile and device management.

use rune::tok::motion;
use rune::{Align, Color, Cursor, El, SurfaceFit, col, el, row, text};

use crate::app::{State, SyncPhase};
use crate::icons::{Icon, icon};
use crate::model::format_updated;
use crate::sync::friendly_error_message;
use crate::theme::{BODY_MD, BODY_STRONG, BUTTON, CAPTION, LABEL, Palette, TITLE_LG, TITLE_MD};
use crate::widgets::{
    button, ghost_button, icon_button, modal_backdrop, modal_card, section_label,
};

pub fn overlay(s: &State, p: &Palette) -> El {
    let content = if s.sync.data.signed_in() {
        signed_in_view(s, p)
    } else {
        match s.sync.phase {
            Some(SyncPhase::AwaitingBrowser) => browser_view(s, p),
            Some(SyncPhase::StartingAuth) => status_view(
                s,
                p,
                "account-starting",
                "Connecting to Ocean",
                "Just a moment…",
                true,
            ),
            Some(SyncPhase::Exchanging) => status_view(
                s,
                p,
                "account-exchanging",
                "Signing you in",
                "Just a moment…",
                false,
            ),
            _ => welcome_view(s, p),
        }
    };

    let dialog = col()
        .key("account-dialog")
        .role("dialog")
        .label("Account")
        .w(420.0)
        .padding(24.0)
        .gap(16.0)
        .radius(18.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(20.0, 60.0, p.shadow)
        .modal_tx(true, |s: &mut State, _tx: &mut rune::Tx| s.close_account())
        .on_escape(|s: &mut State, tx: &mut rune::Tx| {
            s.close_account();
            tx.instant();
        })
        .focus_return("account-row")
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(text("Account").font(TITLE_LG).color(p.text))
                .child(
                    icon_button(
                        "account-close",
                        "Close account",
                        Icon::Close,
                        32.0,
                        17.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State, tx: &mut rune::Tx| {
                        s.close_account();
                        tx.instant();
                    }),
                ),
        )
        .child(content);

    modal_backdrop("account-backdrop", p).child(modal_card(dialog))
}

/// Ocean's mark, embedded from the Ocean repo (`assets/ocean-logo.svg` / `assets/icons/ocean-256.png`).
pub fn ocean_mark(s: &State, size: f32, p: &Palette) -> El {
    match s.ocean_logo.as_ref().filter(|image| image.size().is_some()) {
        Some(logo) => el()
            .size(size, size)
            .pixels_fit(logo.pixels(), SurfaceFit::Fit),
        None => el()
            .size(size, size)
            .center()
            .child(icon(Icon::Cloud, size * 0.72, p.accent)),
    }
}

fn ocean_tile(s: &State, size: f32, p: &Palette) -> El {
    el().size(size, size)
        .center()
        .radius(size * 0.3)
        .fill(p.accent_soft)
        .border(1.0, p.accent.alpha(0.32))
        .radial_gradient(
            [0.5, 0.0],
            size * 1.5,
            [
                (0.0, p.accent.alpha(if p.dark { 0.30 } else { 0.18 })),
                (1.0, Color::TRANSPARENT),
            ],
        )
        .shadow(10.0, 24.0, p.accent.alpha(if p.dark { 0.14 } else { 0.08 }))
        .child(ocean_mark(s, size * 0.62, p))
}

fn continue_with_ocean_button(s: &State, p: &Palette) -> El {
    el().key("sign-in-ocean")
        .role("button")
        .label("Continue with Ocean")
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(40.0)
        .w_full()
        .gap(9.0)
        .center_y()
        .justify_center()
        .radius(8.0)
        .fill(p.accent)
        .border(1.0, p.accent)
        .hover_fill(p.accent_hover)
        .press_fill(p.accent_press)
        .motion(motion::SNAPPY)
        .press_scale(0.97)
        .gradient(Color::WHITE.alpha(0.10), Color::TRANSPARENT)
        .child(
            el().size(24.0, 24.0)
                .center()
                .radius(12.0)
                .fill(Color::WHITE.alpha(0.95))
                .child(ocean_mark(s, 17.0, p)),
        )
        .child(text("Continue with Ocean").font(BUTTON).color(p.on_accent))
        .on_press(|s: &mut State| s.start_ocean_sign_in())
}

fn error_callout(message: &str, p: &Palette) -> El {
    col()
        .key("account-error")
        .role("alert")
        .w_full()
        .px(12.0)
        .py(10.0)
        .radius(10.0)
        .fill(p.danger.alpha(if p.dark { 0.12 } else { 0.08 }))
        .border(1.0, p.danger.alpha(0.28))
        .child(
            text(message.to_string())
                .font(CAPTION)
                .color(p.danger)
                .wrap()
                .align(Align::Center),
        )
}

fn welcome_view(s: &State, p: &Palette) -> El {
    let mut body = col()
        .key("account-welcome")
        .w_full()
        .gap(12.0)
        .py(10.0)
        .center()
        .child(ocean_tile(s, 72.0, p))
        .child(
            text("Sync with Ocean")
                .key("account-welcome-title")
                .font(TITLE_MD)
                .color(p.text)
                .align(Align::Center),
        )
        .child(
            text("Keep your notes, to-dos and alarms up to date on all your devices.")
                .key("account-welcome-copy")
                .font(BODY_MD)
                .color(p.text_secondary)
                .align(Align::Center)
                .max_w(300.0)
                .wrap(),
        );

    if let Some(error) = &s.sync.error {
        body = body.child(error_callout(&friendly_error_message(error), p));
    }

    body.child(continue_with_ocean_button(s, p)).child(
        ghost_button("account-cancel", "Not now", None, p.text_secondary, p)
            .w_full()
            .justify_center()
            .on_press(|s: &mut State| s.close_account()),
    )
}

fn status_view(
    s: &State,
    p: &Palette,
    key: &'static str,
    title: &'static str,
    detail: &'static str,
    cancellable: bool,
) -> El {
    let mut body = col()
        .key(key)
        .w_full()
        .gap(12.0)
        .py(18.0)
        .center()
        .child(ocean_tile(s, 64.0, p))
        .child(
            text(title)
                .key("account-status-text")
                .font(TITLE_MD)
                .color(p.text)
                .align(Align::Center),
        )
        .child(
            text(detail)
                .font(BODY_MD)
                .color(p.text_secondary)
                .align(Align::Center)
                .wrap(),
        );
    if let Some(error) = &s.sync.error {
        body = body.child(error_callout(&friendly_error_message(error), p));
    }
    if cancellable {
        body = body.child(
            ghost_button("cancel-sign-in", "Cancel", None, p.text_secondary, p)
                .w_full()
                .justify_center()
                .on_press(|s: &mut State| s.cancel_sign_in()),
        );
    }
    body
}

fn browser_view(s: &State, p: &Palette) -> El {
    let mut body = col()
        .key("account-browser")
        .w_full()
        .gap(12.0)
        .py(14.0)
        .center()
        .child(ocean_tile(s, 64.0, p))
        .child(
            text("Check your browser")
                .key("account-status-text")
                .font(TITLE_MD)
                .color(p.text)
                .align(Align::Center),
        )
        .child(
            text("Finish signing in with Ocean, then come back to Sol.")
                .font(BODY_MD)
                .color(p.text_secondary)
                .align(Align::Center)
                .max_w(280.0)
                .wrap(),
        );

    if let Some(error) = &s.sync.error {
        body = body.child(error_callout(&friendly_error_message(error), p));
    }

    body.child(
        button(
            "open-auth-browser",
            "Open browser again",
            Some(Icon::Cloud),
            true,
            p,
        )
        .h(38.0)
        .w_full()
        .on_press(|s: &mut State, tx: &mut rune::Tx| s.reopen_auth_url(tx)),
    )
    .child(
        ghost_button("cancel-sign-in", "Cancel", None, p.text_secondary, p)
            .w_full()
            .justify_center()
            .on_press(|s: &mut State| s.cancel_sign_in()),
    )
}

/// Profile avatar: the Ocean/R2/S3 photo once downloaded and decoded, otherwise initial fallback.
pub fn avatar(s: &State, name: &str, email: &str, size: f32, p: &Palette) -> El {
    let initial = name
        .trim()
        .chars()
        .next()
        .or_else(|| email.trim().chars().next())
        .unwrap_or('S')
        .to_uppercase()
        .to_string();
    let disc = el()
        .key("account-avatar")
        .size(size, size)
        .center()
        .radius(size / 2.0)
        .fill(p.accent_soft)
        .border(1.0, p.border_strong);
    if let Some(image) = s
        .avatar_image
        .as_ref()
        .filter(|image| image.size().is_some())
    {
        return disc.pixels_fit(image.pixels(), SurfaceFit::Fit);
    }
    disc.child(
        text(initial)
            .font(if size >= 50.0 { TITLE_MD } else { LABEL })
            .color(p.accent),
    )
}

fn provider_badge(s: &State, p: &Palette) -> El {
    row()
        .px(9.0)
        .py(4.0)
        .gap(5.0)
        .center_y()
        .radius(999.0)
        .fill(p.accent_soft)
        .border(1.0, p.accent.alpha(0.3))
        .child(ocean_mark(s, 14.0, p))
        .child(
            text("Ocean")
                .key("account-provider")
                .font(CAPTION)
                .color(p.accent),
        )
}

fn sync_card(s: &State, p: &Palette) -> El {
    let syncing = matches!(s.sync.phase, Some(SyncPhase::Syncing));
    let error = s.sync.error.as_deref().map(friendly_error_message);
    let (title, detail, color) = if syncing {
        (
            "Syncing…".to_string(),
            "Your latest changes are on their way.".to_string(),
            p.accent,
        )
    } else if let Some(error) = error {
        ("Sync paused".to_string(), error, p.danger)
    } else if let Some(last) = s.sync.data.last_sync_ms {
        (
            "All caught up".to_string(),
            format!("Synced {}", format_updated(last, s.now_ms())),
            p.success,
        )
    } else {
        (
            "Waiting to sync".to_string(),
            "Your changes will sync in a moment.".to_string(),
            p.text_secondary,
        )
    };
    let border = if color == p.danger {
        p.danger.alpha(0.3)
    } else {
        p.border
    };
    let label = if syncing { "Syncing…" } else { "Sync now" };
    col()
        .key("sync-card")
        .w_full()
        .gap(10.0)
        .px(14.0)
        .py(12.0)
        .radius(12.0)
        .fill(p.panel)
        .border(1.0, border)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(el().size(9.0, 9.0).radius(4.5).fill(color))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text(title)
                                .key("sync-status-text")
                                .font(BODY_STRONG)
                                .color(if color == p.danger { p.danger } else { p.text })
                                .truncate(),
                        )
                        .child(
                            text(detail)
                                .key("sync-status-detail")
                                .font(CAPTION)
                                .color(if color == p.danger {
                                    p.danger
                                } else {
                                    p.text_secondary
                                })
                                .wrap(),
                        ),
                )
                .child(
                    button("sync-now", label, Some(Icon::Sync), false, p)
                        .on_press(|s: &mut State| s.sync_now()),
                ),
        )
}

fn device_row(session: &crate::sync::AccountSession, loading: bool, p: &Palette) -> El {
    let current = session.current;
    let session_id = session.id;
    let name = if session.name.trim().is_empty() {
        "Sol device".to_string()
    } else {
        session.name.clone()
    };
    let title = if current {
        "This device".to_string()
    } else {
        name.clone()
    };
    let mut row_el = row()
        .key(format!("session-row-{session_id}"))
        .w_full()
        .gap(10.0)
        .center_y()
        .px(12.0)
        .py(8.0)
        .radius(10.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(icon(
            Icon::Device,
            17.0,
            if current { p.accent } else { p.text_secondary },
        ))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(1.0)
                .child(text(title).font(LABEL).color(p.text).truncate())
                .child(
                    text(if current {
                        name
                    } else {
                        "Signed in".to_string()
                    })
                    .font(CAPTION)
                    .color(p.text_tertiary)
                    .truncate(),
                ),
        );
    if current {
        row_el = row_el.child(icon(Icon::Check, 15.0, p.accent));
    } else {
        row_el = row_el.child(
            ghost_button(
                format!("session-sign-out-{session_id}"),
                "Sign out",
                None,
                p.text_secondary,
                p,
            )
            .on_press(move |s: &mut State| {
                if !loading {
                    s.revoke_account_session(session_id);
                }
            }),
        );
    }
    row_el
}

fn devices_block(s: &State, p: &Palette) -> El {
    let mut header = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(section_label("Devices", p));
    if s.sync.sessions.len() > 1 && !s.sync.sessions_loading {
        header = header.child(
            ghost_button(
                "sign-out-others",
                "Sign out other devices",
                None,
                p.text_secondary,
                p,
            )
            .on_press(|s: &mut State| s.sign_out_other_sessions()),
        );
    }

    let mut block = col().key("devices-section").w_full().gap(8.0).child(header);

    if let Some(_error) = &s.sync.sessions_error {
        block = block.child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(8.0)
                .child(
                    text("Couldn't load your devices.")
                        .key("sessions-error")
                        .font(CAPTION)
                        .color(p.text_secondary),
                )
                .child(
                    ghost_button("sessions-retry", "Try again", None, p.accent, p)
                        .on_press(|s: &mut State| s.retry_sessions()),
                ),
        );
    } else if s.sync.sessions.is_empty() {
        block = block.child(
            text(if s.sync.sessions_loading {
                "Loading devices…"
            } else {
                "No other devices yet."
            })
            .font(CAPTION)
            .color(p.text_tertiary),
        );
    } else {
        for session in &s.sync.sessions {
            block = block.child(device_row(session, s.sync.sessions_loading, p));
        }
    }
    block
}

fn signed_in_view(s: &State, p: &Palette) -> El {
    let session = s.sync.data.session.as_ref().expect("checked signed in");
    let user = &session.user;
    let mut body = col()
        .key("account-signed-in")
        .w_full()
        .gap(16.0)
        .child(
            row()
                .key("account-profile")
                .w_full()
                .gap(14.0)
                .center_y()
                .child(avatar(s, &user.name, &user.email, 58.0, p))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text(user.name.clone())
                                .key("account-name")
                                .font(TITLE_MD)
                                .color(p.text)
                                .truncate(),
                        )
                        .child(
                            text(user.email.clone())
                                .key("account-email")
                                .font(BODY_MD)
                                .color(p.text_secondary)
                                .truncate(),
                        ),
                )
                .child(provider_badge(s, p)),
        )
        .child(sync_card(s, p))
        .child(devices_block(s, p));

    let mut footer = row().w_full().center_y().justify_between().gap(8.0);
    footer = footer.child(
        ghost_button("sign-out", "Sign out", None, p.text_secondary, p)
            .on_press(|s: &mut State| s.sign_out()),
    );
    footer = footer.child(
        button("account-done", "Done", None, true, p).on_press(|s: &mut State| s.close_account()),
    );
    body = body.child(footer);
    body
}
