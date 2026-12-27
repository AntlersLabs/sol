//! What's New: bundled release notes and author credits.

use rune::tok::TextStyle;
use rune::{El, ScrollSpec, col, el, row, text};

use crate::app::{State, UpdatePhase};
use crate::icons::{Icon, icon};
use crate::releases::{self, Author, ReleaseNote, ReleaseSection};
use crate::theme::*;
use crate::updater::UpdateInfo;
use crate::widgets::*;

pub fn view(s: &State, p: &Palette) -> El {
    let latest = releases::current();
    let pending_update = s.update.info.as_ref().filter(|_| {
        matches!(
            s.update.phase,
            UpdatePhase::Available | UpdatePhase::Downloading | UpdatePhase::Ready
        )
    });
    let header = row()
        .key("releases-toolbar")
        .w_full()
        .h(54.0)
        .px(44.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(
            row()
                .gap(7.0)
                .center_y()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(icon(Icon::Sparkles, 14.0, p.text_tertiary))
                .child(text("What's New").font(LABEL).color(p.text_secondary)),
        )
        .child(badge(
            format!("Sol v{}", crate::updater::CURRENT_VERSION),
            p,
        ));

    let mut page = col()
        .key("releases-page")
        .w_full()
        .max_w(800.0)
        .gap(12.0)
        .child(
            el().size(46.0, 46.0)
                .radius(12.0)
                .fill(p.accent_soft)
                .border(1.0, p.accent.alpha(0.35))
                .center()
                .child(icon(Icon::Sparkles, 22.0, p.accent)),
        )
        .child(
            text("What's New")
                .key("releases-title")
                .font(PAGE_TITLE)
                .color(p.text),
        )
        .child(
            row()
                .key("releases-meta")
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(format!("Latest release · {}", latest.tag))
                        .font(CAPTION)
                        .color(p.text_secondary),
                )
                .child(dot(p))
                .child(text(latest.date).font(CAPTION).color(p.text_tertiary))
                .child(dot(p))
                .child(
                    text(format!(
                        "You're running Sol v{}",
                        crate::updater::CURRENT_VERSION
                    ))
                    .font(CAPTION)
                    .color(p.text_tertiary),
                ),
        )
        .child(divider(p))
        .child(authors_block(p))
        .child(divider(p));
    if let Some(info) = pending_update {
        page = page.child(update_notice(
            info,
            s.update.phase,
            s.store.settings.auto_update,
            p,
        ));
    }

    for (index, release) in releases::RELEASES.iter().enumerate() {
        if index > 0 {
            page = page.child(divider(p));
        }
        page = page.child(release_block(release, index == 0, p));
    }

    page = page.child(divider(p)).child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(icon(Icon::Sparkles, 13.0, p.text_tertiary))
            .child(
                text("Designed, built and maintained by Fahad Bhuiyan · Built with Rune · MIT licensed")
                    .key("release-credits")
                    .font(CAPTION)
                    .color(p.text_tertiary)
                    .wrap(),
            ),
    );

    col()
        .key("releases-view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(header)
        .child(
            col()
                .key("releases-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    col()
                        .w_full()
                        .items_center()
                        .px(48.0)
                        .pt(34.0)
                        .pb(72.0)
                        .child(page),
                ),
        )
}

/// When the updater knows about a newer release, point to the install button and promise the
/// fresh notes here.
fn update_notice(info: &UpdateInfo, phase: UpdatePhase, auto_update: bool, p: &Palette) -> El {
    let detail = match phase {
        UpdatePhase::Downloading => "Downloading in the background — its notes will appear here once installed.".to_string(),
        UpdatePhase::Ready if auto_update => {
            "Downloaded and ready — installs automatically when Sol quits or restarts.".to_string()
        }
        UpdatePhase::Ready => "Downloaded and ready — restart from the sidebar or Settings → Updates to install it.".to_string(),
        _ => "A newer release is ready to install from the sidebar or Settings → Updates. Its notes will appear here afterwards.".to_string(),
    };
    row()
        .key("release-update-notice")
        .w_full()
        .gap(10.0)
        .center_y()
        .px(14.0)
        .py(12.0)
        .radius(12.0)
        .fill(p.accent_soft)
        .border(1.0, p.accent.alpha(0.35))
        .child(icon(Icon::Download, 16.0, p.accent))
        .child(
            col()
                .gap(2.0)
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(
                    text(format!("{} is available", info.tag))
                        .font(BODY_STRONG)
                        .color(p.text),
                )
                .child(text(detail).font(CAPTION).color(p.text_secondary).wrap()),
        )
}

fn dot(p: &Palette) -> El {
    el().size(3.0, 3.0).radius(1.5).fill(p.text_tertiary)
}

fn authors_block(p: &Palette) -> El {
    let mut block = col().w_full().gap(8.0).child(section_label("Author", p));
    for (index, author) in releases::AUTHORS.iter().enumerate() {
        let key = if index == 0 {
            "release-author".to_string()
        } else {
            format!("release-author-{index}")
        };
        block = block.child(author_card(&key, author, p));
    }
    block
}

fn author_card(key: &str, author: &Author, p: &Palette) -> El {
    row()
        .key(key)
        .w_full()
        .gap(12.0)
        .center_y()
        .px(14.0)
        .py(12.0)
        .radius(12.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(
            el().size(42.0, 42.0)
                .radius(21.0)
                .fill(p.accent)
                .center()
                .child(
                    text(releases::initials(author.name))
                        .font(TextStyle::new(15.0, 700.0))
                        .color(p.on_accent),
                ),
        )
        .child(
            col()
                .gap(3.0)
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(text(author.name).font(TITLE_MD).color(p.text))
                        .child(
                            row()
                                .px(8.0)
                                .py(2.0)
                                .radius(999.0)
                                .fill(p.accent_soft)
                                .child(text(author.role).font(CAPTION).color(p.accent)),
                        ),
                )
                .child(
                    row()
                        .gap(6.0)
                        .center_y()
                        .child(
                            text(format!("@{}", author.handle))
                                .font(LABEL)
                                .color(p.text_secondary),
                        )
                        .child(dot(p))
                        .child(text(author.org).font(CAPTION).color(p.text_secondary))
                        .child(dot(p))
                        .child(
                            text(releases::REPOSITORY_LABEL)
                                .font(CAPTION)
                                .color(p.text_tertiary)
                                .truncate(),
                        ),
                ),
        )
}

fn release_block(release: &ReleaseNote, latest: bool, p: &Palette) -> El {
    let mut block = col()
        .key(format!("release-{}", release.version))
        .w_full()
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    row()
                        .px(9.0)
                        .py(3.0)
                        .radius(999.0)
                        .fill(if latest { p.accent } else { p.panel_hover })
                        .child(
                            text(release.tag)
                                .key(format!("release-tag-{}", release.version))
                                .font(KBD)
                                .color(if latest {
                                    p.on_accent
                                } else {
                                    p.text_secondary
                                }),
                        ),
                )
                .child(
                    text(release.title)
                        .key(format!("release-title-{}", release.version))
                        .font(TITLE_MD)
                        .color(p.text)
                        .grow(1.0)
                        .shrink(),
                )
                .child(text(release.date).font(CAPTION).color(p.text_tertiary)),
        )
        .child(
            text(release.summary)
                .font(BODY_MD)
                .color(p.text_secondary)
                .wrap(),
        )
        .child(
            text(format!("By {}", release.authors.join(" · ")))
                .key(format!("release-author-line-{}", release.version))
                .font(CAPTION)
                .color(p.text_tertiary),
        );

    for section in release.sections {
        block = block.child(release_section(section, p));
    }
    block
}

fn release_section(section: &ReleaseSection, p: &Palette) -> El {
    let mut block = col()
        .w_full()
        .gap(6.0)
        .child(section_label(section.heading, p));
    for item in section.items {
        block = block.child(
            row()
                .w_full()
                .gap(9.0)
                .child(el().size(5.0, 5.0).radius(2.5).fill(p.accent).mt(6.5))
                .child(
                    text(*item)
                        .font(BODY_MD)
                        .color(p.text_secondary)
                        .wrap()
                        .grow(1.0)
                        .shrink(),
                ),
        );
    }
    block
}
