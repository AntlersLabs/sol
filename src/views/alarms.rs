//! Alarms: the list with live countdowns, the create/edit modal and the ringing overlay.

use chrono::{Datelike, Local, NaiveDate, TimeZone, Weekday};
use rune::tok::motion;
use rune::{
    Align, Beat, Color, Cursor, Easing, El, ScrollSpec, Sequence, TextStyle, Tx, col, el, row,
    text, text_input,
};

use crate::app::{GroupPick, Ring, State, parse_time_hm};
use crate::icons::{Icon, icon};
use crate::model::*;
use crate::theme::*;
use crate::widgets::*;
use rune_kit::{HourCycle, Kit, RollingText, TimeValue, TimeWheel, WheelIndicatorStyle};

const DAY_CHIP: TextStyle = TextStyle::new(12.5, 600.0);
const DAY_CELL: TextStyle = TextStyle::new(13.0, 500.0);
const DAY_CELL_SELECTED: TextStyle = TextStyle::new(13.0, 700.0);

const RING_PULSE: &[Beat] = &[
    Beat::new(0.0).scale(1.0),
    Beat::new(0.9).scale(1.014).easing(Easing::EASE_IN_OUT),
    Beat::new(1.8).scale(1.0).easing(Easing::EASE_IN_OUT),
];

const RING_DOT: &[Beat] = &[
    Beat::new(0.0).opacity(0.55).scale(0.75),
    Beat::new(0.75)
        .opacity(1.0)
        .scale(1.2)
        .easing(Easing::EASE_IN_OUT),
    Beat::new(1.5)
        .opacity(0.55)
        .scale(0.75)
        .easing(Easing::EASE_IN_OUT),
];

pub fn view(s: &State, p: &Palette) -> El {
    let now = s.now_ms();
    let (hour, minute) = s.current_hour_minute(now);
    let clock = format_time_hm(hour, minute);

    let toolbar = row()
        .key("alarms-toolbar")
        .w_full()
        .h(54.0)
        .px(44.0)
        .center_y()
        .justify_between()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(
            row()
                .gap(7.0)
                .center_y()
                .child(icon(Icon::Bell, 14.0, p.text_tertiary))
                .child(text("Alarms").font(LABEL).color(p.text_secondary)),
        )
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    ghost_button(
                        "new-alarm-group",
                        "New group",
                        Some(Icon::FolderPlus),
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.open_new_group_of(GroupKind::Alarms, None, tx)
                    }),
                )
                .child(
                    button("new-alarm", "New alarm", Some(Icon::Plus), true, p)
                        .on_press(|s: &mut State| s.open_new_alarm()),
                ),
        );

    let heading = row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(24.0)
        .child(
            col()
                .gap(4.0)
                .child(text("Alarms").font(PAGE_TITLE).color(p.text))
                .child(text(long_date(now)).font(BODY_MD).color(p.text_secondary)),
        )
        .child(
            col()
                .items_end()
                .gap(0.0)
                .child(text(clock).key("alarms-clock").font(CLOCK).color(p.text))
                .child(text("Local time").font(CAPTION).color(p.text_tertiary)),
        );

    let banner = next_alarm_banner(s, now, p);

    let enabled_count = s.store.alarms.iter().filter(|a| a.enabled).count();
    let total = s.store.alarms.len();
    let list_header = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(section_label("Your alarms", p))
        .child(
            text(format!("{enabled_count} enabled · {total} total"))
                .font(CAPTION)
                .color(p.text_tertiary),
        );

    let has_shared = !s.shared.workspace.with_me.alarms.is_empty()
        || !s.shared.workspace.with_me.alarm_groups.is_empty();
    let mut list = col().key("alarm-list").w_full().gap(8.0);
    if total == 0 {
        if !has_shared {
            list = list.child(empty_state(
                Icon::Bell,
                "No alarms yet",
                "Create an alarm, pick a priority, and Sol will wake you with a sound that matches its urgency.",
                p,
            ));
        } else {
            list = list.child(
                text("No alarms of your own yet.")
                    .font(CAPTION)
                    .color(p.text_tertiary)
                    .py(4.0),
            );
        }
    } else {
        let ordered = s.alarms_in_order(now);
        for alarm in ordered.iter().filter(|a| a.group_id.is_none()).copied() {
            list = list.child(alarm_row(s, alarm, now, p));
        }
        let groups = s.store.groups_of(GroupKind::Alarms);
        for (gi, group) in groups.iter().enumerate() {
            list = list.child(alarm_group_block(
                s,
                group,
                gi,
                groups.len(),
                &ordered,
                now,
                p,
            ));
        }
    }

    let mut page = col()
        .key("alarms-page")
        .w_full()
        .max_w(CONTENT_MAX_W)
        .gap(20.0)
        .child(heading)
        .child(banner)
        .child(col().w_full().gap(10.0).child(list_header).child(list));
    if has_shared {
        page = page.child(shared_alarms_section(s, now, p));
    }

    col()
        .key("alarms-view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(toolbar)
        .child(
            col()
                .key("alarms-scroll")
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

fn next_alarm_banner(s: &State, now: i64, p: &Palette) -> El {
    let Some((at, alarm)) = s.soonest_alarm(now) else {
        return row()
            .key("next-alarm")
            .w_full()
            .gap(14.0)
            .center_y()
            .px(18.0)
            .py(16.0)
            .radius(12.0)
            .fill(p.panel)
            .border(1.0, p.border)
            .child(
                el().size(40.0, 40.0)
                    .radius(11.0)
                    .fill(p.panel_hover)
                    .center()
                    .child(icon(Icon::Bell, 19.0, p.text_tertiary)),
            )
            .child(
                col()
                    .gap(2.0)
                    .child(section_label("Next alarm", p))
                    .child(text("No alarms scheduled").font(TITLE_MD).color(p.text))
                    .child(
                        text("Enable an alarm or create a new one.")
                            .font(CAPTION)
                            .color(p.text_tertiary),
                    ),
            );
    };
    let color = p.priority(alarm.priority);
    let countdown = format_countdown(at, now);
    let countdown_label = format!("{countdown} · {} priority", alarm.priority.label());
    row()
        .key("next-alarm")
        .w_full()
        .gap(14.0)
        .center_y()
        .px(18.0)
        .py(16.0)
        .radius(12.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(
            el().size(40.0, 40.0)
                .radius(11.0)
                .fill(p.priority_soft(alarm.priority))
                .center()
                .child(icon(Icon::Bell, 19.0, color)),
        )
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(section_label("Next alarm", p))
                .child(
                    text(format!("{} · {}", alarm.time_text(), display_label(alarm)))
                        .font(TITLE_MD)
                        .color(p.text)
                        .truncate(),
                ),
        )
        .child(
            col()
                .items_end()
                .gap(2.0)
                .child(text(format_due(at, now)).font(LABEL).color(p.text))
                .child(
                    row()
                        .label(countdown_label)
                        .gap(4.0)
                        .center_y()
                        .child(
                            RollingText::new("next-countdown", countdown)
                                .value((at - now) as f64)
                                .font(CAPTION)
                                .color(color)
                                .spring(rune::Spring::new(0.3, 0.0))
                                .build(&Kit::neutral(p.dark)),
                        )
                        .child(
                            text(format!("· {} priority", alarm.priority.label()))
                                .font(CAPTION)
                                .color(color),
                        ),
                ),
        )
}

fn alarm_group_block(
    s: &State,
    group: &Group,
    group_index: usize,
    group_count: usize,
    ordered: &[&Alarm],
    now: i64,
    p: &Palette,
) -> El {
    let gid = group.id;
    let name = group.name.clone();
    let collapsed = group.collapsed;
    let items: Vec<&Alarm> = ordered
        .iter()
        .filter(|a| a.group_id == Some(gid))
        .copied()
        .collect();
    let count = items.len();
    let mut up = icon_button(
        format!("alarm-group-up-{gid}"),
        format!("Move group {name} up"),
        Icon::ChevronUp,
        24.0,
        13.0,
        p.text_tertiary,
        p,
    )
    .on_press(move |s: &mut State| s.move_group_of(GroupKind::Alarms, gid, -1));
    if group_index == 0 {
        up = up.opacity(0.32);
    }
    let mut down = icon_button(
        format!("alarm-group-down-{gid}"),
        format!("Move group {name} down"),
        Icon::ChevronDown,
        24.0,
        13.0,
        p.text_tertiary,
        p,
    )
    .on_press(move |s: &mut State| s.move_group_of(GroupKind::Alarms, gid, 1));
    if group_index + 1 >= group_count {
        down = down.opacity(0.32);
    }
    let header = row()
        .key(format!("alarm-group-row-{gid}"))
        .w_full()
        .h(34.0)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(8.0)
        .hover_fill(p.subtle)
        .motion(motion::SNAPPY)
        .child(
            icon_button(
                format!("alarm-group-toggle-{gid}"),
                format!(
                    "{} group {name}",
                    if collapsed { "Expand" } else { "Collapse" }
                ),
                if collapsed {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                },
                24.0,
                14.0,
                p.text_secondary,
                p,
            )
            .on_press(move |s: &mut State| s.toggle_group_of(GroupKind::Alarms, gid)),
        )
        .child(icon(Icon::Folder, 14.0, p.text_tertiary))
        .child(
            text(name.clone())
                .key(format!("alarm-group-name-{gid}"))
                .font(SIDEBAR_SELECTED)
                .color(p.text)
                .grow(1.0)
                .shrink()
                .truncate(),
        )
        .child(
            text(count.to_string())
                .key(format!("alarm-group-count-{gid}"))
                .font(CAPTION)
                .color(p.text_tertiary),
        )
        .child(up)
        .child(down)
        .child(
            icon_button(
                format!("alarm-group-share-{gid}"),
                format!("Share group {name}"),
                Icon::Share,
                24.0,
                13.0,
                if s.alarm_group_is_shared(gid) {
                    p.accent
                } else {
                    p.text_tertiary
                },
                p,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| s.open_share_for_alarm_group(gid, tx)),
        )
        .child(
            icon_button(
                format!("alarm-group-rename-{gid}"),
                format!("Rename group {name}"),
                Icon::Edit,
                24.0,
                13.0,
                p.text_tertiary,
                p,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.open_rename_group_of(GroupKind::Alarms, gid, tx)
            }),
        )
        .child(
            icon_button(
                format!("alarm-group-delete-{gid}"),
                format!("Delete group {name}"),
                Icon::Trash,
                24.0,
                13.0,
                p.text_tertiary,
                p,
            )
            .on_press(move |s: &mut State| s.delete_group_of(GroupKind::Alarms, gid)),
        );

    let mut block = col()
        .key(format!("alarm-group-{gid}"))
        .role("group")
        .label(format!("Alarm group {name}"))
        .w_full()
        .gap(6.0)
        .pt(8.0)
        .child(header);

    if collapsed {
        return block;
    }
    if count == 0 {
        block = block.child(
            row()
                .key(format!("alarm-group-empty-{gid}"))
                .w_full()
                .pl(38.0)
                .py(6.0)
                .child(
                    text("No alarms in this group yet.")
                        .font(CAPTION)
                        .color(p.text_tertiary),
                ),
        );
    } else {
        let mut rows = col().w_full().gap(8.0).pl(14.0);
        for alarm in items {
            rows = rows.child(alarm_row(s, alarm, now, p));
        }
        block = block.child(rows);
    }
    block.child(
        row().w_full().pl(14.0).child(
            ghost_button(
                format!("alarm-group-new-{gid}"),
                format!("New alarm in {name}"),
                Some(Icon::Plus),
                p.text_secondary,
                p,
            )
            .on_press(move |s: &mut State| s.open_new_alarm_in_group(Some(gid))),
        ),
    )
}

fn alarm_row(s: &State, alarm: &Alarm, now: i64, p: &Palette) -> El {
    let id = alarm.id;
    let enabled = alarm.enabled;
    let on = alarm.enabled;
    let label = display_label(alarm);
    let time_color = if enabled { p.text } else { p.text_tertiary };
    let repeat_label = alarm.repeat_label();
    let detail = if !enabled {
        format!("Off · {repeat_label}")
    } else if let Some(snooze) = alarm.snooze_until_ms {
        format!(
            "Snoozed · rings {} ({})",
            format_due(snooze, now),
            format_countdown(snooze, now)
        )
    } else if let Some(next) = s.next_ring(alarm, now) {
        format!(
            "{repeat_label} · {} · {}",
            format_due(next, now),
            format_countdown(next, now)
        )
    } else {
        repeat_label
    };

    row()
        .key(format!("alarm-row-{id}"))
        .role("group")
        .label(format!("Alarm {}: {label}", alarm.time_text()))
        .w_full()
        .center_y()
        .gap(12.0)
        .px(14.0)
        .py(12.0)
        .radius(12.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .motion(motion::SNAPPY)
        .child(
            row().w(82.0).shrink_by(0.0).items_center().child(
                text(alarm.time_text())
                    .font(ALARM_TIME)
                    .color(time_color)
                    .truncate(),
            ),
        )
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(3.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(
                            text(label.clone())
                                .key(format!("alarm-label-{id}"))
                                .font(BODY_STRONG)
                                .color(if enabled { p.text } else { p.text_secondary })
                                .truncate(),
                        )
                        .child(if alarm.snooze_until_ms.is_some() {
                            badge("Snoozed", p)
                        } else if !enabled {
                            badge("Off", p)
                        } else {
                            el()
                        }),
                )
                .child(
                    text(detail)
                        .key(format!("alarm-detail-{id}"))
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .truncate(),
                ),
        )
        .child(priority_pill(alarm.priority, p))
        .child(
            toggle_switch(
                format!("alarm-switch-{id}"),
                format!("Enable alarm {label}"),
                on,
                p,
            )
            .on_press(move |s: &mut State| s.toggle_alarm(id, !enabled)),
        )
        .child(
            icon_button(
                format!("alarm-share-{id}"),
                "Share alarm",
                Icon::Share,
                28.0,
                15.0,
                if s.alarm_is_shared(id) {
                    p.accent
                } else {
                    p.text_secondary
                },
                p,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| s.open_share_for_alarm(id, tx)),
        )
        .child(
            compact_icon_button(
                format!("alarm-move-{id}"),
                "Move alarm to group",
                Icon::Folder,
                p,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.open_group_picker_for(GroupPick::Alarm(id), tx)
            }),
        )
        .child(
            compact_icon_button(format!("alarm-edit-{id}"), "Edit alarm", Icon::Edit, p)
                .on_press(move |s: &mut State| s.open_edit_alarm(id)),
        )
        .child(
            compact_icon_button(format!("alarm-delete-{id}"), "Delete alarm", Icon::Trash, p)
                .on_press(move |s: &mut State| s.delete_alarm(id)),
        )
}

fn shared_alarms_section(s: &State, now: i64, p: &Palette) -> El {
    let alarms = &s.shared.workspace.with_me.alarms;
    let groups = &s.shared.workspace.with_me.alarm_groups;
    let enabled = alarms.iter().filter(|alarm| alarm.enabled).count();
    let mut section = col().key("shared-alarm-section").w_full().gap(8.0).child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .child(section_label("Shared with you", p))
            .child(
                text(format!("{enabled} enabled · {} shared", alarms.len()))
                    .key("shared-alarm-count")
                    .font(CAPTION)
                    .color(p.text_tertiary),
            ),
    );
    let mut list = col().key("shared-alarm-list").w_full().gap(8.0);
    let mut sorted_groups: Vec<&crate::sync::SharedAlarmGroup> = groups.iter().collect();
    sorted_groups.sort_by(|a, b| {
        (a.owner_name.as_str(), a.name.as_str(), a.group_id.as_str()).cmp(&(
            b.owner_name.as_str(),
            b.name.as_str(),
            b.group_id.as_str(),
        ))
    });
    for group in sorted_groups {
        let owner = group.owner_user_id;
        let gid = group.group_id.clone();
        let collapsed = s.shared_group_collapsed(owner, &gid);
        let mut items: Vec<&crate::sync::SharedAlarm> = alarms
            .iter()
            .filter(|alarm| {
                alarm.owner_user_id == owner
                    && alarm.shared_via_group
                    && alarm.group_id.as_deref() == Some(gid.as_str())
            })
            .collect();
        items.sort_by(|a, b| {
            (!a.enabled, a.hour, a.minute, a.order, a.alarm_id.as_str()).cmp(&(
                !b.enabled,
                b.hour,
                b.minute,
                b.order,
                b.alarm_id.as_str(),
            ))
        });
        let count = items.len();
        let owner_label = group.owner_label();
        let toggle_gid = gid.clone();
        let group_name = group.name.clone();
        let mut block = col()
            .key(format!("shared-alarm-group-{owner}-{gid}"))
            .role("group")
            .label(format!(
                "Shared alarm group {} from {}",
                group.name, owner_label
            ))
            .w_full()
            .gap(6.0)
            .pt(6.0)
            .child(
                row()
                    .key(format!("shared-alarm-group-row-{owner}-{gid}"))
                    .w_full()
                    .h(34.0)
                    .px(8.0)
                    .gap(4.0)
                    .center_y()
                    .radius(8.0)
                    .hover_fill(p.subtle)
                    .motion(motion::SNAPPY)
                    .child(
                        icon_button(
                            format!("shared-alarm-group-toggle-{owner}-{gid}"),
                            format!(
                                "{} shared group {}",
                                if collapsed { "Expand" } else { "Collapse" },
                                group.name
                            ),
                            if collapsed {
                                Icon::ChevronRight
                            } else {
                                Icon::ChevronDown
                            },
                            24.0,
                            14.0,
                            p.text_secondary,
                            p,
                        )
                        .on_press(move |s: &mut State| s.toggle_shared_group(owner, &toggle_gid)),
                    )
                    .child(icon(Icon::Folder, 14.0, p.text_tertiary))
                    .child(
                        text(group.name.clone())
                            .font(SIDEBAR_SELECTED)
                            .color(p.text)
                            .grow(1.0)
                            .shrink()
                            .truncate(),
                    )
                    .child(badge(format!("From {owner_label}"), p))
                    .child(text(count.to_string()).font(CAPTION).color(p.text_tertiary)),
            );
        if !collapsed {
            if items.is_empty() {
                block = block.child(
                    row().w_full().pl(38.0).py(6.0).child(
                        text("No alarms in this shared group yet.")
                            .font(CAPTION)
                            .color(p.text_tertiary),
                    ),
                );
            } else {
                let mut rows = col().w_full().gap(8.0).pl(14.0);
                for alarm in items {
                    rows = rows.child(shared_alarm_row(s, alarm, now, false, p));
                }
                block = block.child(rows);
            }
            block = block.child(
                row().w_full().pl(14.0).child(
                    ghost_button(
                        format!("shared-alarm-group-new-{owner}-{gid}"),
                        format!("New alarm in {group_name}"),
                        Some(Icon::Plus),
                        p.text_secondary,
                        p,
                    )
                    .on_press(move |s: &mut State| {
                        let Some(group) = s
                            .shared
                            .workspace
                            .with_me
                            .alarm_groups
                            .iter()
                            .find(|group| group.owner_user_id == owner && group.group_id == gid)
                            .cloned()
                        else {
                            return;
                        };
                        s.open_new_alarm_in_shared_group(
                            owner,
                            group.owner_label(),
                            group.group_id.clone(),
                            group.name.clone(),
                        );
                    }),
                ),
            );
        }
        list = list.child(block);
    }
    let mut standalone: Vec<&crate::sync::SharedAlarm> = alarms
        .iter()
        .filter(|alarm| !alarm.shared_via_group)
        .collect();
    standalone.sort_by(|a, b| {
        (a.owner_name.as_str(), a.hour, a.minute, a.alarm_id.as_str()).cmp(&(
            b.owner_name.as_str(),
            b.hour,
            b.minute,
            b.alarm_id.as_str(),
        ))
    });
    for alarm in standalone {
        list = list.child(shared_alarm_row(s, alarm, now, true, p));
    }
    section = section.child(list);
    section
}

fn shared_alarm_row(
    s: &State,
    alarm: &crate::sync::SharedAlarm,
    now: i64,
    standalone: bool,
    p: &Palette,
) -> El {
    let owner = alarm.owner_user_id;
    let alarm_id = alarm.alarm_id.clone();
    let model = alarm.to_alarm();
    let enabled = alarm.enabled;
    let label = alarm.display_label();
    let time_color = if enabled { p.text } else { p.text_tertiary };
    let repeat_label = model.repeat_label();
    let detail = if !enabled {
        format!("Off · {repeat_label}")
    } else if let Some(snooze) = alarm.snooze_until_ms {
        format!(
            "Snoozed · rings {} ({})",
            format_due(snooze, now),
            format_countdown(snooze, now)
        )
    } else if let Some(next) = s
        .shared_alarm(owner, &alarm.alarm_id)
        .and_then(|item| crate::alarm::next_ring_ms(&item.to_alarm(), now, &Local))
    {
        format!(
            "{repeat_label} · {} · {}",
            format_due(next, now),
            format_countdown(next, now)
        )
    } else {
        repeat_label
    };
    let owner_label = alarm.owner_label();
    let key = alarm.key();
    let key_switch = key.clone();
    let id_edit = alarm_id.clone();
    let id_delete = alarm_id.clone();
    row()
        .key(format!("shared-alarm-row-{owner}-{alarm_id}"))
        .role("group")
        .label(format!("Shared alarm {}: {label}", model.time_text()))
        .w_full()
        .center_y()
        .gap(12.0)
        .px(14.0)
        .py(12.0)
        .radius(12.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .motion(motion::SNAPPY)
        .child(
            row().w(82.0).shrink_by(0.0).items_center().child(
                text(model.time_text())
                    .font(ALARM_TIME)
                    .color(time_color)
                    .truncate(),
            ),
        )
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(3.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(
                            text(label.clone())
                                .key(format!("shared-alarm-label-{owner}-{alarm_id}"))
                                .font(BODY_STRONG)
                                .color(if enabled { p.text } else { p.text_secondary })
                                .truncate(),
                        )
                        .child(if alarm.snooze_until_ms.is_some() {
                            badge("Snoozed", p)
                        } else if !enabled {
                            badge("Off", p)
                        } else {
                            el()
                        })
                        .child(if standalone {
                            badge(format!("From {owner_label}"), p)
                        } else {
                            el()
                        }),
                )
                .child(
                    text(detail)
                        .key(format!("shared-alarm-detail-{owner}-{alarm_id}"))
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .truncate(),
                ),
        )
        .child(priority_pill(model.priority, p))
        .child(
            toggle_switch(
                format!("shared-alarm-switch-{owner}-{alarm_id}"),
                format!("Enable shared alarm {label}"),
                enabled,
                p,
            )
            .on_press(move |s: &mut State| s.toggle_shared_alarm(&key_switch, !enabled)),
        )
        .child(
            compact_icon_button(
                format!("shared-alarm-edit-{owner}-{alarm_id}"),
                "Edit shared alarm",
                Icon::Edit,
                p,
            )
            .on_press(move |s: &mut State| s.open_edit_shared_alarm(owner, &id_edit)),
        )
        .child(
            compact_icon_button(
                format!("shared-alarm-delete-{owner}-{alarm_id}"),
                "Delete shared alarm",
                Icon::Trash,
                p,
            )
            .on_press(move |s: &mut State| s.delete_shared_alarm(owner, &id_delete)),
        )
}

fn repeat_tab(key: &'static str, label: &'static str, selected: bool, p: &Palette) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .focus_selected(selected)
        .a11y_selected(selected)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .grow(1.0)
        .h(30.0)
        .center()
        .radius(8.0)
        .fill(if selected {
            p.accent
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if selected { p.accent_hover } else { p.subtle })
        .press_fill(if selected {
            p.accent_press
        } else {
            p.panel_press
        })
        .motion(motion::SNAPPY)
        .child(text(label).font(LABEL).color(if selected {
            p.on_accent
        } else {
            p.text_secondary
        }))
}

/// The create/edit alarm modal: a compact two-column alarm composer with a live ring plan.
pub fn editor_overlay(s: &State, p: &Palette) -> El {
    let Some(ed) = &s.alarm_editor else {
        return el();
    };
    let editing = ed.id.is_some();
    let title = if editing { "Edit alarm" } else { "New alarm" };
    let priority = ed.priority;
    let color = p.priority(priority);
    let has_error = ed.error.is_some();
    let time_valid = parse_time_hm(&ed.time_buf.text).is_some();
    let time_parsed = parse_time_hm(&ed.time_buf.text);
    let repeat = ed.repeat;
    let monthly_day = ed.monthly_day;
    let is_monthly = monthly_day.is_some();
    let is_weekly = !is_monthly && !repeat.once();
    let is_once = !is_monthly && repeat.once();
    let return_focus = if let Some(shared) = &ed.shared {
        match &shared.alarm_id {
            Some(id) => format!("shared-alarm-edit-{}-{id}", shared.owner_user_id),
            None => format!(
                "shared-alarm-group-new-{}-{}",
                shared.owner_user_id, shared.group_id
            ),
        }
    } else {
        match ed.id {
            Some(id) => format!("alarm-edit-{id}"),
            None => "new-alarm".to_string(),
        }
    };
    let today = crate::app::today_local(s.now_ms());

    let time_field = text_input(&ed.time_buf, TIME_INPUT)
        .key("alarm-time")
        .label("Alarm time, 24-hour HH:MM")
        .placeholder("HH:MM", p.text_tertiary)
        .color(p.text)
        .caret(p.accent, p.accent_soft)
        .required(true)
        .invalid(has_error || !time_valid)
        .single_line()
        .max_len(5)
        .align_y(Align::Center)
        .w(126.0)
        .h(58.0)
        .px(10.0)
        .radius(12.0)
        .fill(p.canvas)
        .border(
            1.0,
            if has_error || !time_valid {
                p.danger
            } else {
                p.border_strong
            },
        )
        .focus_border(p.accent)
        .on_edit_opt(|s: &mut State| s.alarm_editor.as_mut().map(|e| &mut e.time_buf))
        .on_input_change(|s: &mut State, _tx: &mut Tx| s.sanitize_alarm_time_edit())
        .on_submit(|s: &mut State, tx: &mut Tx| {
            if s.save_alarm_editor() {
                tx.instant();
            }
        });

    // Rune's tactile drum picker: scroll, drag, tap a neighbor row, or use arrow keys on the
    // Hour / Minute columns. It stays mirrored with the typed field above via `time_wheel`.
    let mut wheel_kit = Kit::neutral(p.dark);
    wheel_kit.c.text_base = p.text;
    wheel_kit.c.text_muted = p.text_secondary;
    wheel_kit.c.text_faint = p.text_tertiary;
    wheel_kit.c.text_accent = p.accent;
    wheel_kit.c.layer_02 = p.panel_hover;
    wheel_kit.c.border_muted = p.border;
    wheel_kit.c.border_strong = p.border_strong;
    wheel_kit.c.bg_base = p.panel;
    wheel_kit.ty.body = TextStyle::new(12.5, 400.0).mono();
    wheel_kit.ty.body_medium = TextStyle::new(12.5, 600.0).mono();
    let dials = TimeWheel::new(&ed.time_wheel)
        .key("alarm-time-wheel")
        .label("Alarm time dials")
        .hour_cycle(HourCycle::H24)
        .minute_step(1)
        .hour_label("Hour")
        .minute_label("Minute")
        .visible_count(3)
        .item_height(20.0)
        .tilt(true)
        .haptics(true)
        .fade_surface(p.panel)
        .indicator(
            WheelIndicatorStyle::new()
                .fill(p.panel_hover)
                .border(p.border_strong)
                .border_width(1.0)
                .radius(7.0)
                .inset_x(2.0),
        )
        .on_edit(|s: &mut State| {
            &mut s
                .alarm_editor
                .as_mut()
                .expect("alarm editor open while dials render")
                .time_wheel
        })
        .on_change(|s: &mut State, time: TimeValue| s.alarm_time_wheel_changed(time))
        .build(&wheel_kit)
        .grow(1.0);
    let time_dials = row()
        .w(174.0)
        .py(2.0)
        .px(2.0)
        .center_y()
        .radius(10.0)
        .fill(p.panel)
        .child(dials);
    let time_panel = col()
        .w_full()
        .gap(8.0)
        .padding(14.0)
        .radius(14.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(el().w(3.0).h(48.0).radius(1.5).fill(color))
                .child(time_field)
                .child(time_dials),
        )
        .child(
            text("24-hour local time · type freely or scroll the dials")
                .font(CAPTION)
                .color(p.text_tertiary),
        );

    let once = is_once;
    let date_title = if once { "Date" } else { "Starts" };
    let date_a11y = if once {
        "Alarm date"
    } else {
        "Alarm start date"
    };
    let tomorrow = today.succ_opt();
    let date_display = if ed.date == today {
        format!("Today · {}", format_date_medium(ed.date))
    } else if Some(ed.date) == tomorrow {
        format!("Tomorrow · {}", format_date_medium(ed.date))
    } else {
        format_date_medium(ed.date)
    };
    let date_block = col()
        .w_full()
        .gap(6.0)
        .child(section_label(date_title, p))
        .child(
            row()
                .key("alarm-date")
                .role("button")
                .label(format!(
                    "{date_a11y}: {}. Open calendar",
                    format_date_long(ed.date)
                ))
                .focusable(true)
                .focus_on_press()
                .press_on_return()
                .cursor(Cursor::Pointer)
                .w_full()
                .h(42.0)
                .px(11.0)
                .gap(9.0)
                .center_y()
                .radius(10.0)
                .fill(p.panel)
                .border(1.0, if ed.calendar_open { p.accent } else { p.border })
                .hover_fill(p.panel_hover)
                .press_fill(p.panel_press)
                .motion(motion::SNAPPY)
                .on_press(|s: &mut State, tx: &mut Tx| {
                    s.alarm_edit_toggle_calendar();
                    tx.instant();
                })
                .child(icon(Icon::Calendar, 15.0, p.text_secondary))
                .child(
                    text(date_display)
                        .font(BODY_STRONG)
                        .color(p.text)
                        .grow(1.0)
                        .shrink(),
                )
                .child(text("Change").font(CAPTION).color(p.text_tertiary))
                .child(icon(Icon::ChevronDown, 14.0, p.text_tertiary)),
        );

    let mode_bar = row()
        .w_full()
        .h(36.0)
        .padding(3.0)
        .gap(2.0)
        .radius(10.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(
            repeat_tab("repeat-once", "Once", is_once, p)
                .on_press(|s: &mut State| s.alarm_edit_set_repeat(Repeat::NONE)),
        )
        .child(
            repeat_tab("repeat-weekly", "Weekly", is_weekly, p)
                .on_press(|s: &mut State| s.alarm_edit_set_weekly()),
        )
        .child(
            repeat_tab("repeat-monthly", "Monthly", is_monthly, p)
                .on_press(|s: &mut State| s.alarm_edit_set_monthly()),
        );

    let repeat_content = if let Some(day) = monthly_day {
        row()
            .key("alarm-monthly")
            .role("group")
            .label("Monthly repeat day")
            .w_full()
            .padding(8.0)
            .gap(8.0)
            .center_y()
            .radius(11.0)
            .fill(p.panel)
            .border(1.0, p.border)
            .child(
                icon_button(
                    "alarm-monthly-prev",
                    "Previous day of month",
                    Icon::ChevronLeft,
                    30.0,
                    15.0,
                    p.text_secondary,
                    p,
                )
                .on_press(|s: &mut State| s.alarm_edit_step_monthly_day(-1)),
            )
            .child(
                col()
                    .items_center()
                    .min_w(92.0)
                    .gap(0.0)
                    .child(
                        el().key("alarm-monthly-day")
                            .role("spin-button")
                            .label(format!("Day of month: {day}"))
                            .child(text(format!("Day {day}")).font(TITLE_MD).color(p.text)),
                    )
                    .child(text(ordinal_day(day)).font(CAPTION).color(p.text_tertiary)),
            )
            .child(
                icon_button(
                    "alarm-monthly-next",
                    "Next day of month",
                    Icon::ChevronRight,
                    30.0,
                    15.0,
                    p.text_secondary,
                    p,
                )
                .on_press(|s: &mut State| s.alarm_edit_step_monthly_day(1)),
            )
            .child(el().grow(1.0))
            .child(
                ghost_button("repeat-last-day", "Last day", None, p.text_secondary, p)
                    .h(28.0)
                    .px(9.0)
                    .on_press(|s: &mut State| s.alarm_edit_set_monthly_day(31)),
            )
    } else if is_weekly {
        let mut days_row = row().gap(5.0).center_y();
        for day in DAYS {
            let selected = repeat.has(day);
            days_row = days_row.child(
                el().key(format!("day-{}", short_day(day).to_lowercase()))
                    .role("button")
                    .label(format!(
                        "{} {}",
                        weekday_full(day),
                        if selected { "on" } else { "off" }
                    ))
                    .focus_selected(selected)
                    .a11y_selected(selected)
                    .focusable(true)
                    .focus_on_press()
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .size(32.0, 32.0)
                    .center()
                    .radius(9.0)
                    .fill(if selected { p.accent } else { p.panel })
                    .border(1.0, if selected { p.accent } else { p.border })
                    .hover_fill(if selected {
                        p.accent_hover
                    } else {
                        p.panel_hover
                    })
                    .press_fill(p.panel_press)
                    .motion(motion::SNAPPY)
                    .on_press(move |s: &mut State| s.alarm_edit_toggle_day(day))
                    .child(text(day_initial(day)).font(DAY_CHIP).color(if selected {
                        p.on_accent
                    } else {
                        p.text_secondary
                    })),
            );
        }
        let every_day = repeat.0 == Repeat::ALL_DAYS;
        row()
            .w_full()
            .gap(6.0)
            .center_y()
            .child(days_row)
            .child(el().grow(1.0))
            .child(
                ghost_button(
                    "repeat-everyday",
                    "Every day",
                    None,
                    if every_day {
                        p.accent
                    } else {
                        p.text_secondary
                    },
                    p,
                )
                .focus_selected(every_day)
                .a11y_selected(every_day)
                .h(26.0)
                .px(8.0)
                .on_press(|s: &mut State| s.alarm_edit_set_repeat(Repeat(Repeat::ALL_DAYS))),
            )
    } else {
        row()
            .w_full()
            .padding(10.0)
            .gap(8.0)
            .center_y()
            .radius(11.0)
            .fill(p.panel)
            .border(1.0, p.border)
            .child(icon(Icon::Calendar, 14.0, p.text_tertiary))
            .child(
                text("One ring on this date, then the alarm turns itself off.")
                    .font(CAPTION)
                    .color(p.text_secondary)
                    .wrap(),
            )
    };

    let mut when_col = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(14.0)
        .child(time_panel)
        .child(
            col()
                .w_full()
                .gap(8.0)
                .child(section_label("Repeat", p))
                .child(mode_bar)
                .child(repeat_content),
        )
        .child(date_block);
    if let Some(err) = &ed.error {
        when_col = when_col.child(
            text(err.clone())
                .key("alarm-time-error")
                .role("alert")
                .font(CAPTION)
                .color(p.danger)
                .wrap(),
        );
    }

    let label_field = text_input(&ed.label, BODY)
        .key("alarm-label")
        .label("Alarm label")
        .placeholder("What is this alarm for?", p.text_tertiary)
        .color(p.text)
        .caret(p.accent, p.accent_soft)
        .spellcheck(false)
        .single_line()
        .align_y(Align::Center)
        .w_full()
        .h(38.0)
        .px(10.0)
        .radius(9.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .focus_border(p.accent)
        .on_edit_opt(|s: &mut State| s.alarm_editor.as_mut().map(|e| &mut e.label))
        .on_submit(|s: &mut State, tx: &mut Tx| {
            if s.save_alarm_editor() {
                tx.instant();
            }
        });
    let label_block = col()
        .w_full()
        .gap(6.0)
        .child(section_label("Label", p))
        .child(label_field);

    let group_block = if let Some(shared) = &ed.shared {
        col()
            .w_full()
            .gap(6.0)
            .child(section_label("Shared group", p))
            .child(
                row()
                    .key("alarm-shared-group")
                    .w_full()
                    .gap(7.0)
                    .center_y()
                    .h(34.0)
                    .px(10.0)
                    .radius(9.0)
                    .fill(p.panel)
                    .border(1.0, p.border)
                    .child(icon(Icon::Folder, 14.0, p.accent))
                    .child(
                        text(format!(
                            "{} · shared by {}",
                            shared.group_name, shared.owner_name
                        ))
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .grow(1.0)
                        .truncate(),
                    ),
            )
    } else {
        let selected_group = ed
            .group_id
            .filter(|gid| s.store.group(GroupKind::Alarms, *gid).is_some());
        let mut group_chips = row()
            .key("alarm-group-options")
            .w_full()
            .flex_wrap()
            .gap(5.0)
            .child(
                filter_chip(
                    "alarm-group-option-none",
                    "Ungrouped",
                    selected_group.is_none(),
                    p,
                )
                .on_press(|s: &mut State| s.alarm_edit_set_group(None)),
            );
        for group in s.store.groups_of(GroupKind::Alarms) {
            let gid = group.id;
            group_chips = group_chips.child(
                filter_chip(
                    format!("alarm-group-option-{gid}"),
                    group.name.clone(),
                    selected_group == Some(gid),
                    p,
                )
                .on_press(move |s: &mut State| s.alarm_edit_set_group(Some(gid))),
            );
        }
        col()
            .w_full()
            .gap(6.0)
            .child(section_label("Group", p))
            .child(group_chips)
    };

    let priority_block = col()
        .w_full()
        .gap(6.0)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(section_label("Priority", p))
                .child(
                    ghost_button("test-sound", "Test sound", Some(Icon::Play), color, p)
                        .h(26.0)
                        .px(7.0)
                        .on_press(|s: &mut State| s.preview_alarm_sound()),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(priority_option(Priority::Low, priority == Priority::Low, p))
                .child(priority_option(
                    Priority::Medium,
                    priority == Priority::Medium,
                    p,
                )),
        )
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(priority_option(
                    Priority::High,
                    priority == Priority::High,
                    p,
                ))
                .child(priority_option(
                    Priority::Critical,
                    priority == Priority::Critical,
                    p,
                )),
        )
        .child(
            text(format!("{} · {}", priority.label(), priority.sound_hint()))
                .font(CAPTION)
                .color(color)
                .wrap(),
        );

    let details_col = col()
        .w(242.0)
        .shrink_by(0.0)
        .gap(14.0)
        .child(label_block)
        .child(group_block)
        .child(priority_block);
    let body = row()
        .w_full()
        .gap(18.0)
        .items_start()
        .child(when_col)
        .child(details_col);

    let now_local = Local
        .timestamp_millis_opt(s.now_ms())
        .single()
        .map(|dt| dt.naive_local());
    let (preview_dates, once_in_past) =
        if let (Some((h, m)), Some(now_local)) = (time_parsed, now_local) {
            let mut dates = Vec::new();
            let mut cursor = now_local;
            let mut past = false;
            if let Some(day) = monthly_day {
                for _ in 0..3 {
                    if let Some(next) =
                        crate::alarm::next_monthly_occurrence(h, m, day, Some(ed.date), cursor)
                    {
                        dates.push(next.date());
                        cursor = next;
                    } else {
                        break;
                    }
                }
            } else if is_once {
                past = ed
                    .date
                    .and_hms_opt(h as u32, m as u32, 0)
                    .is_none_or(|candidate| candidate <= now_local);
                dates.push(ed.date);
            } else {
                for _ in 0..3 {
                    if let Some(next) =
                        crate::alarm::next_occurrence_dated(h, m, repeat, Some(ed.date), cursor)
                    {
                        dates.push(next.date());
                        cursor = next;
                    } else {
                        break;
                    }
                }
            }
            (dates, past)
        } else {
            (Vec::new(), false)
        };
    let preview_caption = if time_parsed.is_none() {
        String::new()
    } else if let Some(day) = monthly_day {
        if day >= 29 {
            format!(
                "Repeats monthly on the {} — shorter months ring on their last day.",
                ordinal_day(day)
            )
        } else {
            format!("Repeats monthly on the {}.", ordinal_day(day))
        }
    } else if is_weekly {
        "Repeats weekly.".to_string()
    } else if once_in_past {
        "This date is in the past.".to_string()
    } else {
        "Rings once, then switches off.".to_string()
    };
    let mut preview_chips = row().w_full().gap(6.0).center_y();
    if preview_dates.is_empty() {
        preview_chips = preview_chips.child(
            text("Enter a valid time to preview the next rings.")
                .font(CAPTION)
                .color(p.text_tertiary),
        );
    } else {
        for (index, date) in preview_dates.iter().enumerate() {
            let first = index == 0;
            let chip_color = if is_once && once_in_past {
                p.danger
            } else {
                color
            };
            let label = if is_once || date.year() != today.year() {
                format!(
                    "{} · {} {}, {}",
                    short_day(date.weekday()),
                    month_name(date.month()),
                    date.day(),
                    date.year()
                )
            } else {
                format!(
                    "{} · {} {}",
                    short_day(date.weekday()),
                    month_name(date.month()),
                    date.day()
                )
            };
            preview_chips = preview_chips.child(
                row()
                    .key(format!("alarm-preview-{index}"))
                    .h(28.0)
                    .px(9.0)
                    .gap(5.0)
                    .center_y()
                    .radius(7.0)
                    .fill(if first {
                        chip_color.alpha(if p.dark { 0.16 } else { 0.12 })
                    } else {
                        p.panel
                    })
                    .border(
                        1.0,
                        if first {
                            chip_color.alpha(0.45)
                        } else {
                            p.border
                        },
                    )
                    .child(el().size(5.0, 5.0).radius(2.5).fill(if first {
                        chip_color
                    } else {
                        p.text_tertiary
                    }))
                    .child(text(label).font(LABEL).color(if first {
                        p.text
                    } else {
                        p.text_secondary
                    })),
            );
        }
    }
    let preview_block = col()
        .key("alarm-preview")
        .role("group")
        .label("Next ring preview")
        .w_full()
        .gap(7.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .justify_between()
                .child(section_label("Coming up", p))
                .child(
                    text(preview_caption)
                        .font(CAPTION)
                        .color(if once_in_past {
                            p.danger
                        } else {
                            p.text_tertiary
                        })
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .align(Align::End)
                        .wrap(),
                ),
        )
        .child(preview_chips);

    let mut footer = row().w_full().gap(10.0).center_y().justify_between();
    if let Some(id) = ed.id {
        footer = footer.child(
            ghost_button(
                "alarm-editor-delete",
                "Delete alarm",
                Some(Icon::Trash),
                p.danger,
                p,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.delete_alarm(id);
                tx.instant();
            }),
        );
    } else {
        footer = footer.child(el());
    }
    footer = footer.child(
        row()
            .gap(8.0)
            .center_y()
            .child(button("alarm-cancel", "Cancel", None, false, p).on_press(
                |s: &mut State, tx: &mut Tx| {
                    s.close_alarm_editor();
                    tx.instant();
                },
            ))
            .child(
                button(
                    "alarm-save",
                    if editing {
                        "Save changes"
                    } else {
                        "Create alarm"
                    },
                    Some(Icon::Check),
                    true,
                    p,
                )
                .on_press(|s: &mut State, tx: &mut Tx| {
                    if s.save_alarm_editor() {
                        tx.instant();
                    }
                }),
            ),
    );

    let dialog = col()
        .key("alarm-editor")
        .role("dialog")
        .labelled_by("alarm-editor-title")
        .w(720.0)
        .padding(22.0)
        .gap(15.0)
        .radius(20.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(20.0, 60.0, p.shadow)
        .modal_tx(true, |s: &mut State, _tx: &mut Tx| s.close_alarm_editor())
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_alarm_editor();
            tx.instant();
        })
        .focus_return(return_focus)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(
                    row()
                        .gap(11.0)
                        .center_y()
                        .child(
                            el().size(40.0, 40.0)
                                .center()
                                .radius(12.0)
                                .fill(p.priority_soft(priority))
                                .child(icon(Icon::Bell, 18.0, color)),
                        )
                        .child(
                            col()
                                .gap(2.0)
                                .child(
                                    text(title)
                                        .key("alarm-editor-title")
                                        .role("heading")
                                        .level(2)
                                        .font(TITLE_LG)
                                        .color(p.text),
                                )
                                .child(
                                    text("Set the moment · Sol handles the ring")
                                        .font(CAPTION)
                                        .color(p.text_tertiary),
                                ),
                        ),
                )
                .child(
                    icon_button(
                        "alarm-editor-close",
                        "Close alarm editor",
                        Icon::Close,
                        32.0,
                        17.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.close_alarm_editor();
                        tx.instant();
                    }),
                ),
        )
        .child(body)
        .child(preview_block)
        .child(divider(p))
        .child(footer);

    modal_backdrop("alarm-editor-backdrop", p).child(modal_card(dialog))
}

/// Month calendar popup used to pick the date of a one-shot alarm.
pub fn calendar_overlay(s: &State, p: &Palette) -> El {
    let Some(ed) = s.alarm_editor.as_ref().filter(|ed| ed.calendar_open) else {
        return el();
    };
    let today = crate::app::today_local(s.now_ms());
    let year = ed.calendar_year;
    let month = ed.calendar_month;
    let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return el();
    };
    let (next_year, next_month) = crate::app::shift_month(year, month, 1);
    let next_first = NaiveDate::from_ymd_opt(next_year, next_month, 1).unwrap_or(first);
    let days_in_month = (next_first - first).num_days().clamp(28, 31) as usize;
    let offset = first.weekday().num_days_from_monday() as usize;
    let weeks = (offset + days_in_month).div_ceil(7);
    let month_title = format!("{} {}", long_month_name(month), year);

    let header = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(
            row()
                .gap(4.0)
                .center_y()
                .child(
                    icon_button(
                        "calendar-prev",
                        "Previous month",
                        Icon::ChevronLeft,
                        32.0,
                        16.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.alarm_edit_calendar_step(-1)),
                )
                .child(
                    text(month_title.clone())
                        .key("calendar-month")
                        .font(TITLE_MD)
                        .color(p.text)
                        .w(176.0)
                        .align(Align::Center),
                )
                .child(
                    icon_button(
                        "calendar-next",
                        "Next month",
                        Icon::ChevronRight,
                        32.0,
                        16.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.alarm_edit_calendar_step(1)),
                ),
        )
        .child(
            icon_button(
                "calendar-close",
                "Close calendar",
                Icon::Close,
                32.0,
                16.0,
                p.text_secondary,
                p,
            )
            .on_press(|s: &mut State, tx: &mut Tx| {
                s.close_alarm_calendar();
                tx.instant();
            }),
        );

    let mut weekdays = row().w_full().gap(2.0);
    for name in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
        weekdays = weekdays.child(
            el().grow(1.0)
                .h(22.0)
                .center()
                .child(text(name).font(CAPTION).color(p.text_tertiary)),
        );
    }

    let mut grid = col().key("calendar-grid").w_full().gap(2.0);
    for week in 0..weeks {
        let mut week_row = row().w_full().gap(2.0);
        for column in 0..7 {
            let index = week * 7 + column;
            let cell = if index < offset || index >= offset + days_in_month {
                el().grow(1.0).h(36.0)
            } else {
                let day = (index - offset + 1) as u32;
                let date = NaiveDate::from_ymd_opt(year, month, day).unwrap_or(first);
                calendar_day_cell(date, date == ed.date, date == today, date < today, p)
            };
            week_row = week_row.child(cell);
        }
        grid = grid.child(week_row);
    }

    let footer = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(
            text(format!("Today · {}", format_date_medium(today)))
                .font(CAPTION)
                .color(p.text_tertiary),
        )
        .child(
            ghost_button("calendar-today", "Today", None, p.accent, p)
                .h(28.0)
                .px(9.0)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.alarm_edit_pick_date(today);
                    tx.instant();
                }),
        );

    let card = col()
        .key("alarm-calendar")
        .role("dialog")
        .label(format!("Choose alarm date. Showing {month_title}."))
        .w(368.0)
        .padding(18.0)
        .gap(10.0)
        .radius(16.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(20.0, 60.0, p.shadow)
        .modal_tx(true, |s: &mut State, _tx: &mut Tx| s.close_alarm_calendar())
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_alarm_calendar();
            tx.instant();
        })
        .focus_return("alarm-date")
        .child(header)
        .child(weekdays)
        .child(grid)
        .child(divider(p))
        .child(footer);

    modal_backdrop("calendar-backdrop", p).child(modal_card(card))
}

fn calendar_day_cell(date: NaiveDate, selected: bool, today: bool, past: bool, p: &Palette) -> El {
    let day = date.day();
    if past {
        // Days before today are shown muted and cannot be picked (and carry no automation key).
        return el().grow(1.0).h(36.0).center().radius(9.0).child(
            text(day.to_string())
                .font(DAY_CELL)
                .color(p.text_tertiary.alpha(0.45)),
        );
    }
    let mut cell = el()
        .key(format!("calendar-day-{}", date.format("%Y-%m-%d")))
        .role("button")
        .label(format!("Pick {}", format_date_long(date)))
        .focus_selected(selected)
        .a11y_selected(selected)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .grow(1.0)
        .h(36.0)
        .center()
        .radius(9.0)
        .motion(motion::SNAPPY)
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.alarm_edit_pick_date(date);
            tx.instant();
        });
    if selected {
        cell = cell
            .fill(p.accent)
            .hover_fill(p.accent_hover)
            .press_fill(p.accent_press)
            .child(
                text(day.to_string())
                    .font(DAY_CELL_SELECTED)
                    .color(p.on_accent),
            );
    } else if today {
        cell = cell
            .fill(p.accent_soft)
            .border(1.0, p.accent)
            .hover_fill(p.panel_hover)
            .press_fill(p.panel_press)
            .child(
                text(day.to_string())
                    .font(DAY_CELL_SELECTED)
                    .color(p.accent),
            );
    } else {
        cell = cell
            .fill(Color::TRANSPARENT)
            .hover_fill(p.subtle)
            .press_fill(p.panel_press)
            .child(text(day.to_string()).font(DAY_CELL).color(p.text));
    }
    cell
}

fn priority_option(pr: Priority, selected: bool, p: &Palette) -> El {
    let color = p.priority(pr);
    el().key(format!("priority-{}", pr.label().to_lowercase()))
        .role("button")
        .label(format!("{} priority", pr.label()))
        .focus_selected(selected)
        .a11y_selected(selected)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .grow(1.0)
        .h(36.0)
        .gap(7.0)
        .center_y()
        .justify_center()
        .radius(9.0)
        .fill(if selected {
            p.priority_soft(pr)
        } else {
            p.panel
        })
        .border(
            if selected { 1.5 } else { 1.0 },
            if selected { color } else { p.border },
        )
        .hover_fill(if selected {
            p.priority_soft(pr)
        } else {
            p.panel_hover
        })
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .on_press(move |s: &mut State| s.alarm_edit_set_priority(pr))
        .child(el().size(8.0, 8.0).radius(4.0).fill(color))
        .child(
            text(pr.label())
                .font(BUTTON)
                .color(if selected { color } else { p.text_secondary }),
        )
}

/// The full-window ringing overlay: unmissable, priority-coloured, Snooze or Dismiss only.
pub fn ring_overlay(s: &State, ring: &Ring, p: &Palette) -> El {
    let local_alarm = s.store.alarm(ring.alarm_id);
    let (label, time, repeat, shared_owner) = if let Some(shared) = &ring.shared {
        (
            shared.label.clone(),
            shared.time_text.clone(),
            shared.repeat_label.clone(),
            Some(shared.owner_name.clone()),
        )
    } else {
        (
            local_alarm
                .map(display_label)
                .unwrap_or_else(|| "Alarm".to_string()),
            local_alarm
                .map(|a| a.time_text())
                .unwrap_or_else(|| "--:--".to_string()),
            local_alarm
                .map(|a| a.repeat_label())
                .unwrap_or_else(|| "Once".to_string()),
            None,
        )
    };
    let priority = ring.priority;
    let color = p.priority(priority);

    let mut card = col()
        .key("ring-overlay")
        .role("dialog")
        .label(format!(
            "Alarm ringing: {label} at {time}, {} priority",
            priority.label()
        ))
        .w(460.0)
        .px(32.0)
        .py(30.0)
        .items_center()
        .gap(0.0)
        .radius(24.0)
        .fill(p.ring_backdrop)
        .border(2.0, color)
        .shadow(26.0, 80.0, color.alpha(if p.dark { 0.34 } else { 0.24 }))
        .sequence(Sequence::new(RING_PULSE).repeating())
        .modal_trap()
        .child(
            row()
                .px(12.0)
                .py(5.0)
                .gap(7.0)
                .center_y()
                .radius(999.0)
                .fill(p.priority_soft(priority))
                .child(
                    el().size(8.0, 8.0)
                        .radius(4.0)
                        .fill(color)
                        .sequence(Sequence::new(RING_DOT).repeating()),
                )
                .child(
                    text(format!("{} PRIORITY", priority.label().to_uppercase()))
                        .font(SECTION)
                        .color(color),
                ),
        )
        .child(el().h(14.0))
        .child(text(time).key("ring-time").font(RING_TIME).color(p.text))
        .child(
            text(label.clone())
                .key("ring-label")
                .font(TITLE_LG)
                .color(p.text)
                .wrap()
                .align(Align::Center)
                .max_w(360.0),
        )
        .child(el().h(6.0))
        .child(
            text(format!("{repeat} · {}", priority.sound_hint()))
                .font(BODY_MD)
                .color(p.text_secondary)
                .align(Align::Center),
        );
    if let Some(owner) = shared_owner {
        card = card
            .child(el().h(4.0))
            .child(badge(format!("Shared by {owner}"), p));
    }

    if let Some(err) = s.engine.error() {
        card = card.child(
            row()
                .mt(12.0)
                .px(10.0)
                .py(6.0)
                .gap(6.0)
                .center_y()
                .radius(8.0)
                .fill(p.danger_soft)
                .child(icon(Icon::VolumeMute, 14.0, p.danger))
                .child(
                    text(format!("Audio unavailable — {err}"))
                        .key("ring-audio-error")
                        .font(CAPTION)
                        .color(p.danger)
                        .wrap()
                        .max_w(330.0),
                ),
        );
    }

    card = card.child(el().h(24.0)).child(
        row()
            .w_full()
            .gap(10.0)
            .center_y()
            .child(
                button("ring-snooze", "Snooze 5 min", Some(Icon::Clock), false, p)
                    .grow(1.0)
                    .h(46.0)
                    .radius(12.0)
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.ring_snooze();
                        tx.instant();
                    }),
            )
            .child(
                button("ring-dismiss", "Dismiss", Some(Icon::Check), true, p)
                    .grow(1.0)
                    .h(46.0)
                    .radius(12.0)
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.ring_dismiss();
                        tx.instant();
                    }),
            ),
    );

    let glow = color.alpha(if p.dark { 0.32 } else { 0.20 });
    modal_backdrop("ring-backdrop", p)
        .radial_gradient(
            [0.5, 0.5],
            430.0,
            [
                (0.0, glow),
                (0.55, color.alpha(if p.dark { 0.10 } else { 0.06 })),
                (1.0, Color::TRANSPARENT),
            ],
        )
        .child(modal_card(card))
}

fn display_label(alarm: &Alarm) -> String {
    let t = alarm.label.trim();
    if t.is_empty() {
        "Alarm".to_string()
    } else {
        t.to_string()
    }
}

fn weekday_full(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

fn long_date(now_ms: i64) -> String {
    match Local.timestamp_millis_opt(now_ms).single() {
        Some(dt) => format!(
            "{}, {} {}",
            weekday_full(dt.weekday()),
            month_name(dt.month()),
            dt.day()
        ),
        None => "Today".to_string(),
    }
}
