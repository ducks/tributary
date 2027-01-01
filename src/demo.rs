use crate::{
    model::{App, Room},
    wire::{Change, Msg},
};
fn person(i: u8) -> String {
    bs58::encode([i; 32]).into_string()
}
impl App {
    pub fn demo() -> Self {
        let mut app = App {
            demo: true,
            allow: true,
            state: "live",
            ..Default::default()
        };
        for (i, name) in ["Builders", "Placeville", "General"].iter().enumerate() {
            let mut r = Room::new(person(i as u8 + 10), name);
            r.nick = "Ada".into();
            r.me = person(1);
            r.member_id = "DEMO0001".into();
            r.inbox.members.insert(r.member_id.clone(), r.me.clone());
            r.roster = ["Ada", "Lin", "Sven", "Lin", "Eliška"]
                .iter()
                .enumerate()
                .map(|(i, n)| (n.to_string(), person(i as u8 + 1)))
                .collect();
            if i == 1 {
                r.nick = "Alice".into();
                r.roster[0].0 = "Alice".into();
                r.roster[1].0 = "Bob".into();
            }
            app.rooms.push(r);
            app.open = i;
            for j in 0..48 {
                app.simulate(
                    &format!(
                        "{} · run {:02}   {}",
                        name,
                        j + 1,
                        [
                            "checking the nightly build",
                            "all checks passed",
                            "new snapshot available"
                        ][j % 3]
                    ),
                    false,
                    None,
                )
            }
            for line in [
                "Morning! Did the reconnect test pass?",
                "Almost. I'm checking the last page after we change rooms.",
                "This is the version I ran on the train yesterday.",
                "https://example.invalid/builds/tributary/compare/63875678234567823456782345678234567823456782345678234567823456782345678234567823456782345678234567823",
                "Příliš žluťoučký kůň úpěl ďábelské ódy.",
                "Åsa kör testet på nytt. Tack!",
                "Here’s the small reproducer.",
                "fn main() {\n    let rooms = [\"north\", \"south\"];\n    for room in rooms {\n        println!(\"{room}\");\n    }\n}",
                "No duplicates on my side. 🚀",
                "I switched back and the draft was still there.",
                "The anchor survived the resize too.",
                "Thanks for checking!",
                "@Ada can you try a reply from the terminal?",
            ] {
                app.simulate(line, false, None)
            }
            let v = &mut app.active().messages;
            let n = v.len();
            v[n - 11].parent = Some("missing".into());
            v[n - 5].reactions = " 👍 3".into();
            v[n - 5].reactors = (2..=4)
                .map(|i| ("👍".into(), format!("DEMO000{i}")))
                .collect();
            v[n - 4].edited = true;
            v[n - 2].parent = Some(v[n - 3].id.clone());
            v[n - 1].mentions.push(person(1));
        }
        app.open = 0;
        app
    }
    pub fn simulate(&mut self, text: &str, mine: bool, parent: Option<String>) {
        self.serial += 1;
        let s = self.serial;
        let r = self.active();
        let (name, author) = r.roster[if mine {
            0
        } else {
            1 + s as usize % (r.roster.len() - 1)
        }]
        .clone();
        r.apply(
            Change::Post(Msg {
                id: s.to_string(),
                at: (1798240800 + s as i64 * 137) * 1000000,
                name,
                author,
                text: text.into(),
                parent,
                ..Default::default()
            }),
            None,
        )
    }
}
