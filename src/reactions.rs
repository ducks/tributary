//! Fixed room reactions. Capture the post and the intended operation before Enter.
use crate::{
    editor::label,
    model::{Action, App, Effect, Mode},
    transport::Job,
    wire::{Change, Msg},
};

const CHOICES: &[(&str, &str)] = &[
    ("👍", "Like"),
    ("❤️", "Love"),
    ("😂", "Laugh"),
    ("🎉", "Celebrate"),
    ("🔥", "Fire"),
    ("👀", "Eyes"),
    ("🙏", "Thanks"),
    ("👎", "Dislike"),
];

#[derive(Default)]
pub struct Picker {
    id: String,
    me: String,
    owner: String,
    member: String,
    cursor: usize,
    mine: Vec<bool>,
}

fn mine(m: &Msg, member: &str, emoji: &str) -> bool {
    m.reactors.iter().any(|(e, id)| e == emoji && id == member)
}

impl App {
    fn reaction_permission(&self) -> Result<(), &'static str> {
        if self.direct {
            return Err("Reactions are for room messages only");
        }
        if self.native {
            return Err("Reactions require --transport cli");
        }
        if !self.demo && !self.allow && !self.allow_reactions {
            return Err("Read only • use --allow-reactions");
        }
        if self.outdated
            || self.state != "live"
            || self.room().me.is_empty()
            || self.room().member_id.is_empty()
        {
            return Err("Wait for a verified live room • R refresh");
        }
        if self.room().reaction_pending {
            return Err("Reaction pending");
        }
        if self.room().reaction_refresh.is_some() {
            return Err("Check reactions after refresh • R");
        }
        Ok(())
    }

    pub fn open_reactions(&mut self) {
        if let Err(reason) = self.reaction_permission() {
            self.note = reason.into();
            return;
        }
        let r = self.room();
        let Some(m) = r.current() else {
            self.note = "Select a room message to react".into();
            return;
        };
        self.picker = Picker {
            id: m.id.clone(),
            owner: r.key.clone(),
            me: r.me.clone(),
            member: r.member_id.clone(),
            cursor: 0,
            mine: CHOICES
                .iter()
                .map(|(emoji, _)| mine(m, &r.member_id, emoji))
                .collect(),
        };
        self.note.clear();
        self.mode = Mode::Reactions;
    }

    fn reaction_target(&self) -> Option<&Msg> {
        let p = &self.picker;
        let r = self.room();
        if r.key != p.owner || r.me != p.me || r.member_id != p.member {
            return None;
        }
        r.messages.iter().find(|m| m.id == p.id)
    }

    pub fn reaction_rows(&self, ascii: bool) -> Vec<String> {
        let Some(m) = self.reaction_target() else {
            return vec!["Message unavailable • Esc close".into()];
        };
        let mut lines = vec![format!("{}: {}", m.name, label(&m.text))];
        for (i, (emoji, name)) in CHOICES.iter().enumerate() {
            let mark = if i == self.picker.cursor { ">" } else { " " };
            let icon = if ascii { "" } else { emoji };
            let action = if self.picker.mine[i] {
                "Remove yours"
            } else {
                "Add"
            };
            let count = m.reactors.iter().filter(|(e, _)| e == emoji).count();
            let total = if count == 0 {
                String::new()
            } else {
                format!(" ({count})")
            };
            lines.push(format!("{mark} {icon} {name:<10} {action}{total}"));
        }
        lines
    }

    pub fn reaction_key(&mut self, action: Action) -> Effect {
        match action {
            Action::Step(n) => {
                self.picker.cursor = self
                    .picker
                    .cursor
                    .saturating_add_signed(n)
                    .min(CHOICES.len() - 1)
            }
            Action::Top => self.picker.cursor = 0,
            Action::Bottom => self.picker.cursor = CHOICES.len() - 1,
            Action::Escape => self.mode = Mode::Normal,
            Action::Open if !self.tiny => {
                self.mode = Mode::Normal;
                if let Err(reason) = self.reaction_permission() {
                    self.note = reason.into();
                    return Effect::None;
                }
                let p = &self.picker;
                let emoji = CHOICES[p.cursor].0;
                let remove = p.mine[p.cursor];
                let Some(m) = self.reaction_target() else {
                    self.note = "Reaction canceled • message or identity changed".into();
                    return Effect::None;
                };
                if mine(m, &p.member, emoji) != remove {
                    self.note = "Reaction changed • press e to review".into();
                    return Effect::None;
                }
                let id = p.id.clone();
                if self.demo {
                    let mut people = m.reactors.clone();
                    if remove {
                        people.retain(|(e, who)| e != emoji || who != &p.member);
                    } else {
                        people.push((emoji.into(), p.member.clone()));
                    }
                    let mut counts = String::new();
                    for (e, _) in CHOICES {
                        let n = people.iter().filter(|(k, _)| k == e).count();
                        if n > 0 {
                            counts += &format!(" {e} {n}");
                        }
                    }
                    self.active().apply(Change::React(id, counts, people), None);
                    self.note = if remove {
                        "Reaction removed"
                    } else {
                        "Reaction added"
                    }
                    .into();
                } else {
                    self.active().reaction_pending = true;
                    return Effect::Send(Job::Reaction { id, emoji, remove });
                }
            }
            _ => {}
        }
        Effect::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{Data, Failure, ResultEvent};
    use Action::*;

    #[test]
    fn picker_keeps_target_when_new_posts_arrive_and_preserves_draft() {
        let mut a = App::demo();
        a.reduce(Compose(true));
        a.reduce(Paste("unfinished".into()));
        a.reduce(Escape);
        let target = a.room().selected.clone();
        a.reduce(React);
        a.simulate("arrived while choosing", false, None);
        a.reduce(Step(1));
        a.reduce(Open);
        assert_eq!(
            a.room()
                .messages
                .iter()
                .find(|m| m.id == target)
                .unwrap()
                .reactions,
            " ❤️ 1"
        );
        assert!(a.room().current().unwrap().reactions.is_empty());
        assert_eq!(a.room().draft.text, "unfinished");
        assert!(a.room().reply.is_some());
        a.reduce(Step(-1));
        a.reduce(React);
        assert!(a.reaction_rows(true)[2].contains("Remove yours"));
        a.reduce(Step(1));
        a.reduce(Open);
        assert!(a.room().current().unwrap().reactions.is_empty());
    }

    #[test]
    fn stale_targets_and_changed_reactions_do_not_dispatch() {
        for case in 0..5 {
            let mut a = App::demo();
            a.demo = false;
            a.reduce(React);
            let id = a.room().selected.clone();
            match case {
                0 => a.active().apply(Change::Remove(id), None),
                1 => a.active().me.clear(),
                2 => a.open = 1,
                3 => a.outdated = true,
                _ => a.active().apply(
                    Change::React(id, " 👍 1".into(), vec![("👍".into(), "DEMO0001".into())]),
                    None,
                ),
            }
            assert!(matches!(a.reduce(Open), Effect::None));
            assert!(!a.room().reaction_pending);
        }
    }

    #[test]
    fn uncertain_reaction_requires_fresh_history_and_never_retries() {
        let mut a = App::demo();
        a.demo = false;
        a.allow = false;
        a.reduce(React);
        assert!(a.note.contains("--allow-reactions"));
        a.allow_reactions = true;
        a.reduce(React);
        let Effect::Send(job @ Job::Reaction { remove: false, .. }) = a.reduce(Open) else {
            panic!()
        };
        let before = a.room().clock;
        a.reduce(React);
        assert_eq!(a.mode, Mode::Normal);
        let event = |job, result| ResultEvent {
            job,
            room: a.room().key.clone(),
            generation: a.generation,
            result,
        };
        let failed = event(job, Err(Failure::Timeout));
        let stale = event(Job::History(before), Ok(Data::History(before, vec![])));
        a.receive(failed, 10, 0);
        assert!(a.note.contains("unknown"));
        a.receive(stale, 11, 0);
        a.reduce(React);
        assert_eq!(a.mode, Mode::Normal);
        let clock = a.room().clock;
        a.receive(
            ResultEvent {
                job: Job::History(clock),
                room: a.room().key.clone(),
                generation: a.generation,
                result: Ok(Data::History(clock, vec![])),
            },
            12,
            0,
        );
        a.reduce(React);
        assert_eq!(a.mode, Mode::Reactions);
    }
}
