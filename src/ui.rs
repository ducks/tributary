use crate::{
    config::Theme,
    editor::{label, wrap},
    input::HELP,
    model::{App, Mode, Room},
    wire::Msg,
    workspace::sidebar::{Sidebar, Target},
};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Clear, Paragraph},
};
use unicode_width::UnicodeWidthStr;
fn row(f: &mut Frame, x: u16, y: u16, w: u16, s: impl Into<String>, style: Style) {
    f.render_widget(Paragraph::new(s.into()).style(style), Rect::new(x, y, w, 1));
}
fn fit(s: &str, w: usize) -> String {
    let mut t = wrap(s, w).remove(0);
    t.push_str(&" ".repeat(w.saturating_sub(t.width())));
    t
}
fn short(s: &str) -> &str {
    s.get(..5).unwrap_or("?")
}
fn speaker(r: &Room, m: &Msg) -> String {
    let n = if m.name.is_empty() { "?" } else { &m.name };
    if !m.author.is_empty() && m.author == r.me {
        return "you".into();
    }
    if m.author.is_empty() || r.roster.iter().any(|(s, k)| s == n && *k != m.author) {
        format!("{}#{}", fit(n, 5).trim(), short(&m.author))
    } else {
        n.into()
    }
}
fn body(r: &Room, m: &Msg, ascii: bool) -> String {
    let mut s = String::new();
    if let Some(id) = &m.parent {
        s.push_str(if ascii { "> " } else { "↳ " });
        if let Some(p) = r.messages.iter().find(|p| p.id == *id) {
            s.push_str(&format!(
                "{}: {}",
                speaker(r, p),
                label(&p.text).chars().take(34).collect::<String>()
            ))
        } else {
            s.push_str("original unavailable")
        }
        s.push('\n')
    }
    s.push_str(&m.text);
    if m.edited {
        s.push_str(" (edited)")
    }
    s.push_str(&m.reactions);
    s
}
// Keep prose words together. Fixed indentation and long tokens use cell wrapping.
fn prose(text: &str, width: usize) -> Vec<String> {
    let mut rows = Vec::new();
    for line in text.split('\n') {
        if line.starts_with(' ') || line.width() <= width {
            rows.extend(wrap(line, width));
            continue;
        }
        let mut current = String::new();
        for token in line.split_inclusive(' ') {
            let word = token.trim_end_matches(' ');
            if !current.is_empty() && current.width() + word.width() > width {
                rows.push(current.trim_end().to_owned());
                current.clear();
            }
            if word.width() > width {
                let mut parts = wrap(word, width);
                current = parts.pop().unwrap_or_default();
                rows.extend(parts)
            } else {
                current.push_str(word)
            }
            if token.ends_with(' ') && current.width() < width {
                current.push(' ')
            }
        }
        rows.push(current)
    }
    rows
}
fn time(m: &Msg) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::from_timestamp_micros(m.at).unwrap_or_default()
}
pub fn render(f: &mut Frame, a: &App, t: Theme, sidebar: &Sidebar) {
    let (w, h) = (f.area().width, f.area().height);
    let normal = Style::default().fg(t.text);
    let bold = normal.add_modifier(Modifier::BOLD);
    let accent = bold.fg(t.accent);
    let dim = normal.add_modifier(Modifier::DIM);
    let selected = if t.bg == ratatui::style::Color::Reset {
        bold.add_modifier(Modifier::REVERSED)
    } else {
        bold.bg(t.bg).fg(t.selected)
    };
    if w < 44 || h < 10 {
        f.render_widget(Paragraph::new("Resize to 44x10\nq quit / Ctrl-C"), f.area());
        return;
    }
    let r = a.room();
    if a.mode == Mode::Inbox {
        render_inbox(f, r, t);
        return;
    }
    let side = if w >= 100 {
        26
    } else if w >= 72 {
        19
    } else {
        0
    };
    let focused = sidebar.focus.is_some();
    if side > 0 || focused {
        let compact = side == 0;
        render_sidebar(f, sidebar, if compact { w } else { side }, t, compact);
        if compact {
            row(f, 0, h - 1, w, " j/k select  Enter open  Esc back", accent);
            return;
        }
    }
    let width = w - side;
    let mode = match a.mode {
        Mode::Compose => "INSERT",
        Mode::Search => "SEARCH",
        Mode::Switch => "ROOMS",
        Mode::Quit => "QUIT",
        Mode::Help => "HELP",
        Mode::Members | Mode::MemberSearch => "MEMBERS",
        Mode::Inspect => "MESSAGE",
        _ if a.room_focus => "ROOMS",
        _ => "NORMAL",
    };
    let rule = if t.ascii { "-" } else { "─" };
    let demo = if a.demo { "DEMO " } else { "" };
    let unread = if !a.direct && a.mode == Mode::Normal {
        r.unread_count(&r.notifications())
    } else {
        0
    };
    let badge = if unread > 0 {
        format!(" b[{unread}]")
    } else {
        String::new()
    };
    let tag = format!("{badge} {demo}{} ", a.state);
    let left = width.saturating_sub(tag.len() as u16);
    if !a.direct && a.mode != Mode::Compose {
        let count = format!(
            "   {} member{}",
            r.roster.len(),
            if r.roster.len() == 1 { "" } else { "s" }
        );
        let show_count = !r.roster.is_empty() && r.name.width() + count.len() + 4 < left as usize;
        let title = Line::from(vec![
            Span::styled(format!(" # {}", r.name), bold),
            Span::styled(if show_count { count } else { String::new() }, dim),
        ]);
        f.render_widget(Paragraph::new(title), Rect::new(side, 0, left, 1));
        row(f, side + left, 0, width - left, tag, accent);
    }
    if a.direct {
        let (name, key) = &r.roster[1];
        let transport = if a.demo {
            "DEMO"
        } else if a.outdated {
            "read"
        } else if a.exposed {
            "ARGV!"
        } else if a.allow {
            "stdin"
        } else {
            "read"
        };
        let route = format!(
            " DIRECT {}#{} via {} {}",
            fit(name, 7).trim(),
            short(key),
            fit(&r.name, if width >= 54 { 14 } else { 8 }).trim(),
            transport
        );
        row(
            f,
            side,
            0,
            width,
            format!("{route}  {}  as {}", a.state, r.nick),
            accent,
        );
    } else if a.mode == Mode::Compose {
        let channel = if a.demo {
            "DEMO"
        } else if a.outdated {
            "read"
        } else if a.native {
            "native"
        } else if a.protected[usize::from(r.reply.is_some())] {
            "stdin"
        } else if a.allow {
            "ARGV!"
        } else {
            "read"
        };
        row(
            f,
            side,
            0,
            width,
            format!(
                " ROOM {}#{} as {} {}",
                fit(&r.name, 9).trim(),
                short(&r.key),
                fit(&r.nick, 7).trim(),
                channel
            ),
            accent,
        )
    }
    let status = if a.mode == Mode::Reactions {
        " j/k select  Enter apply  Esc cancel".into()
    } else if focused {
        " j/k select   Enter open   Tab or Esc back".into()
    } else if a.mode == Mode::Quit {
        "Discard unsent work? q confirm / Esc back".into()
    } else if a.mode == Mode::MemberSearch {
        if a.note.is_empty() {
            " Up/Down move  Enter select  Esc cancel".into()
        } else {
            format!(" {}  Esc cancel", a.note)
        }
    } else if a.mode == Mode::Members && a.note.is_empty() && !a.outdated {
        " / search  j/k select  d direct  Esc close".into()
    } else if a.outdated {
        if w < 64 {
            "Read only • update riverctl and restart"
        } else {
            "Read only • newer room contract • update riverctl and restart"
        }
        .into()
    } else {
        let identity = format!("{}#{}", fit(&r.nick, 8).trim(), short(&r.me));
        let shortcuts = if a.native {
            "i send  R snapshot  gaps possible  CLI for DMs"
        } else if a.room_focus {
            "Enter open  b notifications  ? help"
        } else if r.messages.is_empty() {
            "i write  b notifications  ? help"
        } else if w < 72 || r.paused {
            "r reply  e react  b notifications ?"
        } else {
            "m members  / search  I identity  b notifications  ? help"
        };
        let hint = if r.reaction_pending {
            "Reaction pending"
        } else if r.pending {
            "pending"
        } else if r.receipt.starts_with("unknown") || r.receipt.starts_with("failed") {
            &r.receipt
        } else if !a.note.is_empty() {
            &a.note
        } else if a.mode == Mode::Compose {
            "Enter send  ^N newline  Esc keep"
        } else if a.mode == Mode::Switch {
            "Type to filter  Enter open  Esc close"
        } else if a.mode == Mode::Search {
            "Enter find  Esc cancel"
        } else if matches!(a.mode, Mode::Inspect | Mode::Help) {
            "j/k scroll  Esc close"
        } else if !r.receipt.is_empty() {
            &r.receipt
        } else if a.direct && !r.messages.is_empty() {
            "r reply  R refresh  a invite  Esc room"
        } else if a.direct {
            "i write  R refresh  Esc room"
        } else {
            shortcuts
        };
        let follow = if r.paused {
            format!("+{} G live  ", r.unread.len())
        } else {
            String::new()
        };
        let full = format!(" {mode}  {identity}   {follow}{hint}");
        if full.width() <= w as usize {
            full
        } else if !follow.is_empty() && hint == shortcuts && !a.native {
            format!(" {follow}r reply  e react  b alerts  ?")
        } else {
            format!(" {mode}  {follow}{hint}")
        }
    };
    let status = if t.ascii {
        status.replace('•', "|")
    } else {
        status
    };
    row(f, 0, h - 1, w, status, bold.fg(t.footer));
    let search = matches!(a.mode, Mode::Search | Mode::Switch | Mode::MemberSearch);
    let ed = if search { &a.input } else { &r.draft };
    let prefix = match a.mode {
        Mode::MemberSearch => " Find member > ".into(),
        Mode::Search => " Find text > ".into(),
        Mode::Switch => " Find room > ".into(),
        _ if a.direct => format!(" DM {} > ", short(&r.roster[1].1)),
        _ => format!(" {} > ", fit(&r.name, 14.min(width as usize / 4)).trim()),
    };
    let pw = prefix.width() as u16;
    let ew = (width - pw - 1) as usize;
    let lines = wrap(&ed.text, ew);
    let before = wrap(&ed.text[..ed.pos], ew);
    let cy = before.len() - 1;
    let first = (cy + 1).saturating_sub((h / 3) as usize);
    let count = (lines.len() - first).min((h / 3) as usize);
    let bottom = h - 1 - count as u16;
    row(f, side, bottom, pw, prefix, accent);
    for (i, l) in lines.iter().skip(first).take(count).enumerate() {
        row(
            f,
            side + pw,
            bottom + i as u16,
            width - pw,
            l.clone(),
            normal,
        )
    }
    if search || a.mode == Mode::Compose {
        f.set_cursor_position((
            side + pw + before[cy].width() as u16,
            bottom + (cy - first) as u16,
        ))
    }
    if !search && a.mode == Mode::Normal && ed.text.is_empty() {
        let hint = if a.room_focus {
            "Tab to return to chat"
        } else if a.direct && !r.messages.is_empty() {
            "i  Write DM    r  Reply"
        } else if a.direct {
            "i  Write a direct message"
        } else if a.native || r.messages.is_empty() || width < 50 {
            "i  Write a message"
        } else {
            "i Write   r Reply   e React"
        };
        row(f, side + pw, bottom, width - pw, hint, dim);
    }
    let mut end = bottom;
    if !search && let Some(target) = &r.reply {
        use crate::model::ReplyTarget;
        let hint = match target {
            ReplyTarget::Room { preview, .. } => format!(" ^U detach | {preview}"),
            ReplyTarget::Direct { reference, preview } => {
                format!(" ^U detach | {reference} | {preview}")
            }
        };
        end -= 1;
        row(f, side, end, width, hint, accent)
    }
    if h >= 13 {
        end -= 1;
        row(f, side, end, width, rule.repeat(width as usize), dim);
    }
    let nw = if w >= 95 { 14 } else { 11 };
    let indent = 9 + nw;
    let space = (end - 1) as usize;
    let mut timeline = Vec::new();
    let unread = r.messages.iter().position(|m| r.unread.contains(&m.id));
    let index = r.index();
    let start = index.saturating_sub(space);
    for (i, m) in r
        .messages
        .iter()
        .enumerate()
        .skip(start)
        .take(space * 2 + 1)
    {
        let at = time(m);
        if i == 0 || time(&r.messages[i - 1]).date_naive() != at.date_naive() {
            timeline.push((
                i,
                Line::styled(format!("  -- {} UTC", at.format("%a %d %b")), dim),
                false,
            ))
        }
        if Some(i) == unread {
            timeline.push((i, Line::styled("  -- unread below --", accent), false))
        }
        let active = i == index && !focused;
        let name = fit(&speaker(r, m), nw);
        for (j, line) in prose(&body(r, m, t.ascii), width as usize - indent)
            .into_iter()
            .enumerate()
        {
            let mut spans = vec![];
            if j == 0 {
                spans.push(Span::styled(
                    format!(
                        "{}{} ",
                        if active { "> " } else { "  " },
                        at.format("%H:%M")
                    ),
                    if active { bold } else { dim },
                ));
                spans.push(Span::styled(
                    format!("{name} "),
                    if active {
                        bold
                    } else if !m.author.is_empty() && r.me == m.author {
                        accent
                    } else {
                        normal.fg(t.speaker)
                    },
                ));
            } else {
                spans.push(Span::raw(" ".repeat(indent)))
            }
            spans.push(Span::raw(line));
            timeline.push((
                i,
                Line::from(spans).style(if active { selected } else { normal }),
                active,
            ))
        }
    }
    let pos = timeline
        .iter()
        .position(|(i, _, _)| *i == index)
        .unwrap_or(0);
    let mut offset = if r.paused {
        let lines = timeline[pos..]
            .iter()
            .take_while(|row| row.0 == index)
            .count();
        (pos + r.line.min(lines.saturating_sub(1))).saturating_sub(space / 3)
    } else {
        timeline.len().saturating_sub(space)
    };
    // Drop short fragments at the top. For long messages leave room to read.
    if !r.paused && offset > 0 && timeline[offset].0 == timeline[offset - 1].0 {
        let fragment = timeline[offset..]
            .iter()
            .take_while(|row| row.0 == timeline[offset].0)
            .count();
        if fragment <= space / 4 {
            offset += fragment;
        }
    }
    let gap = if !r.paused && !r.messages.is_empty() {
        space.saturating_sub(timeline.len().saturating_sub(offset))
    } else {
        0
    };
    for (j, (_, line, active)) in timeline.into_iter().skip(offset).take(space).enumerate() {
        f.render_widget(
            Paragraph::new(line).style(if active { selected } else { normal }),
            Rect::new(side, (gap + j) as u16 + 1, width, 1),
        )
    }
    if r.messages.is_empty() {
        row(
            f,
            side,
            2,
            width,
            if !a.direct && a.state == "connecting" {
                " Loading room history..."
            } else if !a.direct && a.state == "stale" {
                " Retrying history automatically..."
            } else if a.state == "unavailable" {
                " Check riverctl --version and profile"
            } else if matches!(a.state, "live" | "snapshot") {
                " No messages loaded"
            } else {
                " Waiting for history | R retry"
            },
            dim,
        )
    }
    let (title, items) = match a.mode {
        Mode::Reactions => ("React to message", a.reaction_rows(t.ascii)),
        Mode::Help => (
            "Keys",
            HELP.iter()
                .take(HELP.len() - usize::from(!a.demo))
                .map(|s| {
                    if t.ascii {
                        s.replace('•', "|")
                    } else {
                        s.to_string()
                    }
                })
                .collect(),
        ),
        Mode::Members | Mode::MemberSearch => {
            let filtering = a.mode == Mode::MemberSearch;
            let indexes = if filtering {
                a.matching_members()
            } else {
                (0..r.roster.len()).collect()
            };
            let selected = if filtering {
                indexes.get(a.member_cursor).copied()
            } else {
                Some(a.overlay)
            };
            let title = if filtering {
                "Find member"
            } else {
                "Members  / search  d direct"
            };
            let mut rows: Vec<_> = indexes
                .into_iter()
                .map(|i| {
                    let (name, key) = &r.roster[i];
                    let mark = if Some(i) == selected { ">" } else { " " };
                    format!("{mark} {}  {key}", fit(name, 14).trim())
                })
                .collect();
            if rows.is_empty() {
                rows.push(
                    if r.roster.is_empty() {
                        "No members loaded"
                    } else {
                        "No matching members"
                    }
                    .into(),
                );
            }
            (title, rows)
        }
        Mode::Switch => (
            "Open room",
            a.filtered()
                .into_iter()
                .map(|i| {
                    format!(
                        "{} {}",
                        if i == a.highlight { ">" } else { " " },
                        a.rooms[i].name
                    )
                })
                .collect(),
        ),
        Mode::Inspect => (
            if a.native {
                "Message"
            } else {
                "Message   r reply   e react   d direct"
            },
            r.current()
                .map(|m| {
                    wrap(
                        &format!(
                            "{}  {}\nID {}\n{}\n{}",
                            m.name,
                            m.author,
                            m.id,
                            time(m),
                            body(r, m, t.ascii)
                        ),
                        width as usize - 2,
                    )
                })
                .unwrap_or_default(),
        ),
        _ => return,
    };
    let rect = Rect::new(side, 1, width, end - 1);
    f.render_widget(Clear, rect);
    let close = if a.mode == Mode::MemberSearch {
        "Esc cancel"
    } else {
        "Esc close"
    };
    row(f, side, 1, width, format!(" {title}    {close}"), accent);
    let max = end as usize - 2;
    if items.is_empty() {
        let empty = match a.mode {
            Mode::Switch => " No matching rooms. Try another name.",
            _ => " No message selected.",
        };
        row(f, side, 2, width, empty, dim);
    }
    let skip = if matches!(
        a.mode,
        Mode::Switch | Mode::Members | Mode::MemberSearch | Mode::Reactions
    ) {
        items
            .iter()
            .position(|l| l.starts_with('>'))
            .unwrap_or(0)
            .saturating_sub(max - 1)
    } else {
        a.overlay.min(items.len().saturating_sub(max))
    };
    for (i, item) in items.iter().skip(skip).take(max).enumerate() {
        row(
            f,
            side,
            2 + i as u16,
            width,
            format!(" {item}"),
            if item.starts_with('>') {
                selected
            } else {
                normal
            },
        )
    }
}

pub fn page(a: &App, w: u16, down: bool, t: Theme) -> crate::model::Action {
    let r = a.room();
    let mut i = r.index();
    let width = (w as usize)
        .saturating_sub(if w >= 100 {
            26
        } else if w >= 72 {
            19
        } else {
            0
        })
        .saturating_sub(if w >= 95 { 23 } else { 20 })
        .max(1);
    let lines = |i: usize| {
        let m = &r.messages[i];
        prose(&body(r, m, t.ascii), width).len()
            + usize::from(i == 0 || time(&r.messages[i - 1]).date_naive() != time(m).date_naive())
            + usize::from(
                r.unread.contains(&m.id) && (i == 0 || !r.unread.contains(&r.messages[i - 1].id)),
            )
    };
    if r.messages.is_empty() {
        return crate::model::Action::Ignore;
    }
    let mut line = if r.paused {
        r.line.min(lines(i) - 1)
    } else {
        lines(i) - 1
    };
    let mut left = a.page;
    while left > 0 {
        if down {
            let n = lines(i) - line;
            if n > left {
                line += left;
                break;
            }
            if i + 1 == r.messages.len() {
                line = lines(i) - 1;
                break;
            }
            i += 1;
            line = 0;
            left -= n;
        } else {
            if line >= left || i == 0 {
                line = line.saturating_sub(left);
                break;
            }
            left -= line + 1;
            i -= 1;
            line = lines(i) - 1;
        }
    }
    crate::model::Action::Anchor(i, line)
}

fn render_inbox(f: &mut Frame, r: &Room, t: Theme) {
    let (w, h) = (f.area().width, f.area().height);
    let items = r.notifications();
    let unread = r.unread_count(&items);
    let cursor = r.cursor(&items);
    let normal = Style::default().fg(t.text);
    let accent = normal.fg(t.accent).add_modifier(Modifier::BOLD);
    let dim = normal.add_modifier(Modifier::DIM);
    let rule = if t.ascii { "-" } else { "─" }.repeat(w.into());
    let header = format!(" Notifications   {unread} unread   # {}", r.name);
    row(f, 0, 0, w, header, accent);
    row(f, 0, 1, w, &rule, dim);
    let capacity = (h as usize - 5) / 2;
    let first = cursor
        .saturating_sub(capacity / 2)
        .min(items.len().saturating_sub(capacity));
    for (n, item) in items.iter().skip(first).take(capacity).enumerate() {
        let y = (2 + n * 2) as u16;
        let selected = first + n == cursor;
        let arrow = if selected { ">" } else { " " };
        let new = !r.inbox.read.contains(&item.id);
        let mark = if new { "*" } else { " " };
        let style = if selected {
            normal.add_modifier(Modifier::REVERSED)
        } else if new {
            accent
        } else {
            normal
        };
        let stamp = chrono::DateTime::from_timestamp_micros(item.at).unwrap_or_default();
        let (time, cols) = if w < 60 {
            (stamp.format("%H:%M").to_string(), 6)
        } else {
            (stamp.format("%m-%d %H:%M").to_string(), 12)
        };
        row(
            f,
            0,
            y,
            w - cols - 1,
            format!("{arrow}{mark} {}", item.title),
            style,
        );
        row(f, w - cols, y, cols, time, dim);
        row(f, 3, y + 1, w - 4, &item.preview, dim);
    }
    if items.is_empty() {
        row(f, 1, 3, w - 2, "No notifications in this room", accent);
        row(f, 1, 4, w - 2, "Replies, mentions, reactions and DMs", dim);
    }
    row(f, 0, h - 3, w, &rule, dim);
    let position = if items.is_empty() { 0 } else { cursor + 1 };
    let state = if r.inbox.status.is_empty() {
        "R refresh DMs"
    } else {
        r.inbox.status
    };
    row(
        f,
        0,
        h - 2,
        w,
        format!(" {position}/{}   {state}   UTC", items.len()),
        dim,
    );
    row(
        f,
        0,
        h - 1,
        w,
        " j/k move  Enter open  A read all  Esc back",
        accent,
    );
}

fn render_sidebar(f: &mut Frame, bar: &Sidebar, width: u16, t: Theme, compact: bool) {
    let h = f.area().height;
    let text = Style::default().fg(t.text);
    let dim = text.add_modifier(Modifier::DIM);
    let accent = text.fg(t.accent).add_modifier(Modifier::BOLD);
    let selected = if t.bg == ratatui::style::Color::Reset {
        accent.add_modifier(Modifier::REVERSED)
    } else {
        accent.bg(t.bg).fg(t.selected)
    };
    let rail = width - u16::from(!compact);
    if !compact {
        for y in 0..h - 1 {
            row(f, rail, y, 1, if t.ascii { "|" } else { "│" }, dim)
        }
    }
    row(f, 0, 0, rail, "  Tributary", accent);
    let (channels, dms) = bar.entries.split_at(bar.channels);
    let space = (h - 7) as usize;
    let channel_rows = channels
        .len()
        .min((space / 2).max(space.saturating_sub((dms.len() * 2).max(1))));
    let sections = [
        ("CHANNELS", 2, channels, channel_rows),
        (
            "DMs",
            4 + channel_rows as u16,
            dms,
            (space - channel_rows) / 2,
        ),
    ];
    for (title, y, items, capacity) in sections {
        let cursor = bar
            .focus
            .as_ref()
            .and_then(|target| items.iter().position(|entry| &entry.target == target));
        let active = items.iter().position(|entry| entry.target == bar.active);
        let i = cursor.or(active).unwrap_or(0);
        let count = if items.len() > capacity {
            format!("{}/{}", i + 1, items.len())
        } else {
            items.len().to_string()
        };
        row(
            f,
            0,
            y,
            rail,
            format!("  {title}  {count}"),
            if cursor.is_some() { accent } else { dim },
        );
        if items.is_empty() {
            let hint = match bar.status {
                "CLI only" => "  CLI only",
                "Checking DMs" => "  Loading...",
                "DM check failed" => "  Unavailable",
                _ => "  M  Find member",
            };
            row(f, 0, y + 1, rail, hint, dim);
        }
        let start = i
            .saturating_sub(capacity / 2)
            .min(items.len().saturating_sub(capacity));
        for (n, item) in items.iter().enumerate().skip(start).take(capacity) {
            let style = if cursor == Some(n) {
                selected
            } else if active == Some(n) || item.marker == "!" {
                accent
            } else {
                text
            };
            let mark = if active == Some(n) {
                ">"
            } else if matches!(item.target, Target::Channel(_)) {
                "#"
            } else {
                "@"
            };
            let flag = if item.marker.is_empty() {
                " "
            } else {
                item.marker
            };
            let label = fit(&item.name, (rail - 4) as usize);
            let step = if item.room.is_some() { 2 } else { 1 };
            let top = y + 1 + (n - start) as u16 * step;
            if let Some(room) = &item.room {
                let name = fit(room, (rail - 4) as usize);
                row(
                    f,
                    0,
                    top + 1,
                    rail,
                    format!("    {name}"),
                    if cursor == Some(n) { selected } else { dim },
                );
            }
            row(f, 0, top, rail, format!(" {mark}{flag} {label}"), style);
        }
    }
    row(
        f,
        0,
        h - 2,
        rail,
        if bar.focus.is_some() {
            "  Tab  Chat"
        } else {
            "  Tab  Browse"
        },
        accent,
    );
}
