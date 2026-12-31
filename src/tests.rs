use super::*;
use crate::{
    editor::{Editor, clean, wrap},
    transport::ResultEvent,
    wire::{Change, Msg},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{backend::TestBackend, style::Color};
use unicode_width::UnicodeWidthStr;
fn msg(id: i64, at: i64) -> Msg {
    Msg {
        id: id.to_string(),
        at,
        text: "same".into(),
        ..Default::default()
    }
}
#[test]
fn replay_and_stale_snapshots() {
    let mut r = Room::default();
    for id in [3, 2, 1, 2] {
        r.apply(Change::Post(msg(id, 1)), None)
    }
    assert_eq!(r.messages.len(), 3);
    let t = r.clock;
    let mut edit = msg(2, 1);
    edit.edited = true;
    edit.text = "new".into();
    r.apply(Change::Post(edit), None);
    r.apply(Change::Remove("1".into()), None);
    let mut old = msg(2, 1);
    old.edited = true;
    r.apply(Change::Post(old), Some(t));
    r.apply(Change::Post(msg(1, 1)), Some(t));
    assert_eq!(r.messages.len(), 2);
    assert_eq!(r.messages[0].text, "new");
}
#[test]
fn periodic_history_retries_and_preserves_the_reading_position() {
    let mut a = App::demo();
    a.demo = false;
    let key = a.room().key.clone();
    let generation = a.generation;
    let event = |result| ResultEvent {
        generation,
        room: key.clone(),
        job: Job::History(0),
        result,
    };
    a.active().pick(1, false);
    let selected = a.room().selected.clone();
    let n = a.room().messages.len();
    let latest = msg(-987654321, i64::MAX);
    let history = || event(Ok(Data::History(0, vec![Change::Post(latest.clone())])));
    a.receive(event(Err(Failure::Timeout)), 100, 0);
    assert_eq!(a.state, "stale");
    assert_eq!(a.history_due.take(), Some(15_100));
    a.receive(history(), 15_200, 0);
    assert_eq!(a.state, "live");
    assert!(a.note.is_empty());
    assert_eq!(a.history_due.take(), Some(45_200));
    a.receive(history(), 45_300, 0);
    assert_eq!(a.history_due, Some(75_300));
    assert_eq!(a.room().messages.len(), n + 1);
    assert_eq!(a.room().unread.len(), 1);
    assert_eq!(a.room().selected, selected);
    a.reduce(Action::Bottom);
    assert_eq!(a.room().selected, latest.id);
    assert!(a.room().unread.is_empty());
}

#[test]
fn history_deadline_respects_earlier_checks_and_disconnects() {
    let mut a = App::demo();
    let key = a.room().key.clone();
    let generation = a.generation;
    let history = || ResultEvent {
        generation,
        room: key.clone(),
        job: Job::History(0),
        result: Ok(Data::History(0, Vec::new())),
    };
    a.history_due = Some(1500);
    a.receive(history(), 1000, 0);
    assert_eq!(a.history_due, Some(1500));
    a.retry_later(1200, 0, Failure::Exited(1));
    a.receive(history(), 1300, 0);
    assert_eq!(a.history_due, None);
    assert_eq!(a.state, "reconnecting");
    a.retry_later(1400, 0, Failure::Unavailable);
    a.receive(history(), 1500, 0);
    assert_eq!(a.history_due, None);
    assert_eq!(a.state, "unavailable");
}

#[test]
fn anchors_unread_and_retention() {
    let mut r = Room::default();
    for i in 1..401 {
        r.apply(Change::Post(msg(i, i)), None)
    }
    r.pick(120, false);
    let anchor = r.selected.clone();
    for i in [401, 402, 402] {
        r.apply(Change::Post(msg(i, i)), None)
    }
    assert_eq!(r.messages.len(), 400);
    assert_eq!(r.selected, anchor);
    assert_eq!(r.unread.len(), 2);
    r.pick(999, true);
    assert!(r.unread.is_empty());
    assert_eq!(r.selected, "402")
}
#[test]
fn stale_session_and_backoff() {
    let mut a = App::demo();
    a.generation = 3;
    a.receive(
        ResultEvent {
            generation: 2,
            room: a.room().key.clone(),
            job: Job::Stream,
            result: Err(Failure::Timeout),
        },
        100,
        0,
    );
    assert!(a.retry.is_none());
    a.retry_later(100, 50, Failure::Exited(75));
    assert_eq!(a.retry, Some(1150));
    a.retry_later(2000, 0, Failure::Exited(1));
    assert_eq!(a.retry, Some(4000));
    for _ in 0..10 {
        a.retry_later(0, 0, Failure::Timeout)
    }
    assert_eq!(a.retry, Some(30000));
    a.retry_later(0, 0, Failure::Exited(2));
    assert!(a.retry.is_none())
}
#[test]
fn focus_draft_and_late_acceptance() {
    use Action::*;
    let mut a = App::demo();
    a.reduce(Focus);
    a.reduce(Step(1));
    assert_ne!(a.open, a.highlight);
    let id = a.room().selected.clone();
    a.reduce(Compose(true));
    a.reduce(Paste("hello".into()));
    let Effect::Send(Job::Write {
        attempt,
        rev,
        parent,
        ..
    }) = a.reduce(Open)
    else {
        panic!()
    };
    assert_eq!(parent, Some(id));
    a.reduce(Compose(false));
    a.reduce(Paste("!".into()));
    assert!(matches!(a.reduce(Open), Effect::None));
    a.reduce(Escape);
    a.reduce(Focus);
    a.reduce(Open);
    assert!(a.room().draft.text.is_empty());
    a.rooms[0].finish(attempt, rev, Ok(Data::Accepted("42".into())));
    assert_eq!(a.rooms[0].draft.text, "hello!");
    assert!(a.rooms[0].reply.is_some());
    a.reduce(Quit);
    assert_eq!(a.mode, Mode::Quit)
}
#[test]
fn ambiguous_write_does_not_resend() {
    use Action::*;
    let mut a = App::demo();
    a.reduce(Compose(false));
    a.reduce(Paste("draft".into()));
    a.reduce(Open);
    a.active().finish(1, 1, Err(Failure::Timeout));
    a.reduce(Compose(false));
    assert!(matches!(a.reduce(Open), Effect::None));
    assert_eq!(a.room().draft.text, "draft")
}
#[test]
fn unicode_paste_and_width() {
    let mut e = Editor::default();
    e.insert("ä界e\u{301}👩🏽‍💻");
    e.key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    assert_eq!(e.text, "ä界e\u{301}");
    e.key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    assert_eq!(e.text, "ä界");
    assert!(wrap("a界界e\u{301}🇸🇪", 3).iter().all(|s| s.width() <= 3));
    assert_eq!(clean("a\x1b[2J\x1b]52;c;abc\x07b\r\n  c"), "ab\n  c");
    assert!(!e.insert(&"x".repeat(17000)));
}
#[test]
fn identity_and_mention_boundaries() {
    let key = "1".repeat(32);
    assert!(wire::key(&key));
    assert!(!wire::key("11111"));
    let v = serde_json::json!({"message_id":"-1","content":"č@Å","timestamp":"2026-12-26T12:01:01Z","author_verifying_key":"11111","mentions":[{"start":1,"end":5,"verifying_key":key},{"start":2,"end":5,"verifying_key":key}]});
    let Some(Change::Post(m)) = wire::decode(&v, None) else {
        panic!()
    };
    assert_eq!(m.mentions, vec![key]);
    assert!(m.author.is_empty());
}
#[test]
fn theme_mapping() {
    let t = Theme::parse(include_str!("../theme.toml.example"), "dark", false).unwrap();
    assert_eq!(t.accent, Color::Green);
    assert_eq!(t.speaker, Color::Cyan);
    assert_eq!(t.selected, Color::Black);
    assert_eq!(t.bg, Color::Green);
    assert_eq!(t.footer, Color::White);
    assert_eq!(t.text, Color::White);
    assert_eq!(
        Theme::parse("artist_text='#102030'", "light", false)
            .unwrap()
            .speaker,
        Color::Rgb(16, 32, 48)
    );
}
fn screen(a: &App, name: &str, w: u16, h: u16) {
    screen_with_sidebar(a, name, w, h, &workspace::sidebar::Sidebar::rooms(a));
}
fn screen_with_sidebar(a: &App, name: &str, w: u16, h: u16, sidebar: &workspace::sidebar::Sidebar) {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| ui::render(f, a, Theme::default(), sidebar))
        .unwrap();
    let b = term.backend().buffer();
    let mut text = String::new();
    for y in 0..h {
        let line: String = (0..w).map(|x| b[(x, y)].symbol()).collect();
        text.push_str(line.trim_end());
        text.push('\n')
    }
    let path = format!("tests/screens/{name}.txt");
    let text = format!("{}\n", text.trim_end());
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, &text).unwrap()
    }
    assert_eq!(text, std::fs::read_to_string(path).unwrap());
}
#[test]
fn layouts() {
    let mut a = App::demo();
    screen(&a, "wide", 120, 36);
    screen(&a, "compact", 44, 10);
    screen(&a, "chat", 80, 24);
    a.reduce(Action::Focus);
    screen(&a, "normal", 80, 24);
    a.reduce(Action::Compose(true));
    a.reduce(Action::Paste("Čau!\n  hello".into()));
    screen(&a, "narrow", 60, 16);
    screen(&a, "reply", 80, 24);
    a.reduce(Action::Escape);
    a.reduce(Action::Search);
    screen(&a, "search", 80, 24);
    a.reduce(Action::Escape);
    a.reduce(Action::Help);
    screen(&a, "help", 80, 24);
    screen(&a, "tiny", 30, 7);
    a.mode = Mode::Normal;
    a.active().messages.clear();
    a.active().draft = Editor::default();
    a.active().reply = None;
    screen(&a, "empty", 60, 16);
    a.retry_later(0, 0, Failure::Unavailable);
    screen(&a, "missing", 80, 24);
    a.retry_later(0, 0, Failure::Exited(75));
    screen(&a, "disconnected", 60, 16)
}
#[test]
fn printable_shortcuts_are_text() {
    let mut a = App::demo();
    a.reduce(Action::Compose(false));
    for c in "q?i@r/G ".chars() {
        a.reduce(input::action(
            KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE),
            a.mode,
        ));
    }
    assert_eq!(a.room().draft.text, "q?i@r/G ");
    a.reduce(Action::Escape);
    a.reduce(Action::Mentions);
    assert!(a.room().paused);
    assert!(a.room().current().unwrap().mentions.contains(&a.room().me));
}
#[test]
fn paging_within_a_long_post() {
    let mut a = App::demo();
    a.page = 10;
    a.simulate(&"界".repeat(1000), false, None);
    let id = a.room().selected.clone();
    let action = ui::page(&a, 60, false, Theme::default());
    a.reduce(action);
    assert_eq!(a.room().selected, id);
    assert!(a.room().line > 0);
}

#[test]
fn direct_layout_and_routing() {
    use Action::*;
    let mut c = Controller {
        app: App::demo(),
        pool: Pool::default(),
        client: None,
        started: 0,
    };
    let mut w = workspace::Workspace::default();
    c.app.open = 1;
    c.app.highlight = 1;
    c.app.reduce(Members);
    c.app.overlay = 0;
    w.act(&mut c, Direct, 0);
    assert!(!w.view(&c).direct);
    c.app.overlay = 1;
    w.act(&mut c, Direct, 0);
    assert!(w.view(&c).direct);
    w.act(&mut c, Compose(false), 1);
    w.act(&mut c, Paste("DM for Bob 界".into()), 1);
    for (name, width, height) in [
        ("dm-wide", 120, 36),
        ("dm-normal", 80, 24),
        ("dm-narrow", 60, 16),
        ("dm-tiny", 30, 7),
    ] {
        screen_with_sidebar(w.view(&c), name, width, height, &w.sidebar(&c));
    }
    let mut term = Terminal::new(TestBackend::new(30, 7)).unwrap();
    term.draw(|f| w.render(&mut c, f, Theme::default()))
        .unwrap();
    w.act(&mut c, Open, 2);
    assert_eq!(w.view(&c).room().draft.text, "DM for Bob 界");
    w.act(&mut c, Escape, 3);
    w.act(&mut c, Focus, 3);
    screen_with_sidebar(w.view(&c), "sidebar", 50, 14, &w.sidebar(&c));
    for action in [Top, Open] {
        w.act(&mut c, action, 3);
    }
    assert_eq!(c.app.open, 0);
    assert!(!w.view(&c).direct);
    assert_eq!(w.sidebar(&c).entries.len(), 4);
    for action in [Focus, Bottom, Open] {
        w.act(&mut c, action, 3);
    }
    assert!(w.view(&c).direct);
    assert_eq!(c.app.open, 1);
    assert_eq!(w.view(&c).room().draft.text, "DM for Bob 界");
    w.act(&mut c, Escape, 3);
    assert!(w.view(&c).room().draft.text.is_empty());
    c.app.open = 0;
    c.app.reduce(Members);
    w.act(&mut c, Direct, 4);
    assert!(w.view(&c).room().draft.text.is_empty());
}

#[test]
fn stale_attempt_does_not_complete_a_retry() {
    use Action::*;
    let mut a = App::demo();
    a.reduce(Compose(false));
    a.reduce(Paste("unchanged".into()));
    let Effect::Send(Job::Write { attempt, rev, .. }) = a.reduce(Open) else {
        panic!()
    };
    a.active().finish(attempt, rev, Err(Failure::Unavailable));
    a.reduce(Compose(false));
    let Effect::Send(Job::Write { attempt: next, .. }) = a.reduce(Open) else {
        panic!()
    };
    assert_ne!(attempt, next);
    a.active()
        .finish(attempt, rev, Ok(Data::Accepted("old".into())));
    assert!(a.room().pending);
    assert_eq!(a.room().draft.text, "unchanged");
    a.active()
        .finish(next, rev, Ok(Data::Accepted("new".into())));
    assert!(!a.room().pending);
    assert!(a.room().draft.text.is_empty())
}

#[test]
fn inbox_replay_navigation_and_read_state() {
    use Action::*;
    let mut c = Controller {
        app: App::demo(),
        pool: Pool::default(),
        client: None,
        started: 0,
    };
    let mut desk = workspace::Workspace::default();
    c.app.simulate("First draft", true, None);
    let r = c.app.active();
    let post = r.selected.clone();
    r.draft.text = "unsent".into();
    r.inbox
        .members
        .insert("MNHORTZN".into(), r.roster[2].1.clone());
    r.inbox.members.insert("SELF1234".into(), r.me.clone());
    let event = serde_json::json!({"room":r.key,"type":"reaction","message_id":post,
        "reactors":{"❤️":["MNHORTZN","MNHORTZN","SELF1234","\u{1b}bad"]},"reactions":{"❤️":2}});
    for _ in 0..2 {
        r.apply(wire::decode(&event, Some(&r.key)).unwrap(), None);
    }
    c.app
        .simulate("Thanks for the update", false, Some(post.clone()));
    let r = c.app.active();
    r.messages.last_mut().unwrap().mentions.push(r.me.clone());
    let items = r.notifications();
    assert_eq!(items.len(), 3);
    assert!(items[0].title.contains("replied and mentioned"));
    assert_eq!(items[1].title, "Sven reacted ❤️");
    desk.act(&mut c, Notifications, 0);
    desk.act(&mut c, Step(1), 0);
    screen(&c.app, "notifications", 80, 14);
    screen(&c.app, "notifications-compact", 44, 10);
    c.app.simulate("new message", false, Some(post.clone()));
    desk.act(&mut c, Open, 0);
    let r = c.app.room();
    assert!(r.paused && r.selected == post);
    assert_eq!(r.draft.text, "unsent");
    assert_eq!(r.unread_count(&r.notifications()), 3);
    desk.act(&mut c, Notifications, 0);
    desk.act(&mut c, MarkAll, 0);
    desk.act(&mut c, Escape, 0);
    let r = c.app.active();
    r.apply(wire::decode(&event, Some(&r.key)).unwrap(), None);
    assert_eq!(r.unread_count(&r.notifications()), 0);
    r.apply(Change::Remove(post), None);
    assert!(
        r.notifications()
            .iter()
            .all(|item| !item.title.contains("reacted"))
    );
    let other = &c.app.rooms[1];
    assert_eq!(other.unread_count(&other.notifications()), 1);
}

#[test]
fn search_members_by_name_or_key() {
    use Action::*;
    let mut app = App::demo();
    app.active().draft.insert("still here");
    app.reduce(Members);
    let before = app.overlay;
    app.reduce(Search);
    app.reduce(Paste("LiN".into()));
    assert_eq!(app.matching_members(), [1, 3]);
    app.reduce(Step(1));
    screen(&app, "member-search", 80, 16);
    app.reduce(Open);
    assert!(app.mode == Mode::Members);
    assert_eq!(app.overlay, 3);
    assert_ne!(before, app.overlay);
    app.reduce(Search);
    app.reduce(Paste("missing user".into()));
    app.reduce(Open);
    assert!(app.mode == Mode::MemberSearch);
    screen(&app, "member-empty", 44, 10);
    app.reduce(Escape);
    assert!(app.mode == Mode::Members);
    assert_eq!(app.overlay, 3);
    app.reduce(Search);
    app.reduce(Paste("ELIŠ".into()));
    assert_eq!(app.matching_members(), [4]);
    app.reduce(Escape);
    app.reduce(Escape);
    app.reduce(FindMember);
    let fragment = app.room().roster[2].1[4..18].to_owned();
    app.reduce(Paste(fragment));
    assert_eq!(app.matching_members(), [2]);
    app.reduce(Open);
    assert_eq!(app.overlay, 2);
    assert_eq!(app.room().draft.text, "still here");
}

#[test]
fn native_snapshots_retry_and_preserve_pending_send_checks() {
    let mut a = App::demo();
    a.native = true;
    let room = a.room().key.clone();
    let generation = a.generation;
    let snapshot = |result| ResultEvent {
        room: room.clone(),
        generation,
        job: Job::History(0),
        result,
    };
    a.receive(snapshot(Err(Failure::Timeout)), 100, 0);
    assert_eq!(a.history_due.take(), Some(15_100));
    a.receive(snapshot(Ok(Data::History(0, vec![]))), 15_100, 0);
    assert_eq!(a.history_due, Some(45_100));
    assert!(a.note.is_empty());
    a.history_due = Some(16_500);
    a.receive(snapshot(Ok(Data::History(0, vec![]))), 16_000, 0);
    assert_eq!(a.history_due, Some(16_500));
}

#[test]
fn inspect_reply_keeps_selected_room_parent() {
    use Action::*;
    let mut a = App::demo();
    a.reduce(Step(-1));
    let id = a.room().selected.clone();
    a.reduce(Open);
    assert!(a.mode == Mode::Inspect);
    a.reduce(Compose(true));
    a.reduce(Paste("on it".into()));
    let Effect::Send(Job::Write { parent, body, .. }) = a.reduce(Open) else {
        panic!()
    };
    assert_eq!(parent, Some(id));
    assert_eq!(body, "on it");
}

#[test]
fn dm_reply_sends_only_the_selected_time_and_user_text() {
    use Action::*;
    let mut c = Controller {
        app: App::demo(),
        ..Default::default()
    };
    let mut w = workspace::Workspace::default();
    for action in [
        Members,
        Step(1),
        Direct,
        Compose(true),
        Paste("yes\n界".into()),
        Escape,
    ] {
        w.act(&mut c, action, 0);
    }
    let a = w.view(&c);
    assert!(a.direct && a.room().reply.is_some());
    let at = chrono::DateTime::from_timestamp_micros(a.room().current().unwrap().at).unwrap();
    for action in [Compose(false), Open] {
        w.act(&mut c, action, 1);
    }
    let r = w.view(&c).room();
    let sent = r.messages.last().unwrap();
    assert_eq!(
        sent.text,
        format!("Re: {}\nyes\n界", at.format("%Y-%m-%d %H:%M:%S UTC"))
    );
    assert!(sent.parent.is_none() && r.reply.is_none() && r.draft.text.is_empty());
}

#[test]
fn dm_reply_limit_and_detach_preserve_text() {
    use Action::*;
    let mut a = App::demo();
    a.direct = true;
    a.reduce(Compose(true));
    let text = "x".repeat(editor::MAX_BYTES);
    a.reduce(Paste(text.clone()));
    assert!(matches!(a.reduce(Open), Effect::None));
    assert!(a.note.contains("too long") && !a.room().pending);
    a.reduce(CancelReply);
    let Effect::Send(Job::Write { parent, body, .. }) = a.reduce(Open) else {
        panic!()
    };
    assert!(parent.is_none());
    assert_eq!(body, text);
}
