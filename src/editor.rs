use crossterm::event::{KeyCode::*, KeyEvent, KeyModifiers};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub fn clean(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' | '\u{9b}' | '\u{9d}' => {
                let kind = match c {
                    '\x1b' => chars.next(),
                    '\u{9b}' => Some('['),
                    _ => Some(']'),
                };
                match kind {
                    Some('[') => {
                        chars.find(|x| ('@'..='~').contains(x));
                    }
                    Some(']' | 'P' | '_' | '^' | 'X') => {
                        while let Some(x) = chars.next() {
                            if x == '\x07'
                                || x == '\u{9c}'
                                || (x == '\x1b' && chars.next_if_eq(&'\\').is_some())
                            {
                                break;
                            }
                        }
                    }
                    _ => (),
                }
            }
            '\r' => {
                chars.next_if_eq(&'\n');
                out.push('\n')
            }
            '\n' => out.push(c),
            '\t' => out.push_str("    "),
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => (),
            _ if !c.is_control() => out.push(c),
            _ => (),
        }
    }
    out
}
pub fn label(s: &str) -> String {
    clean(s).replace('\n', " ")
}
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut rows = vec![String::new()];
    let mut col = 0;
    for g in text.graphemes(true) {
        if g == "\n" || col + g.width() > width {
            rows.push(String::new());
            col = 0
        }
        if g != "\n" {
            rows.last_mut().unwrap().push_str(g);
            col += g.width();
        }
    }
    rows
}
pub const MAX_BYTES: usize = 16384;

#[derive(Default, Clone)]
pub struct Editor {
    pub text: String,
    pub pos: usize,
    pub rev: u64,
}
impl Editor {
    pub fn insert(&mut self, s: &str) -> bool {
        let s = clean(s);
        if self.text.len() + s.len() > MAX_BYTES {
            return false;
        }
        if s.is_empty() {
            self.normalize();
            return true;
        }
        self.text.insert_str(self.pos, &s);
        self.pos += s.len();
        self.rev += 1;
        self.normalize();
        true
    }
    fn normalize(&mut self) {
        self.pos = self
            .text
            .grapheme_indices(true)
            .map(|x| x.0)
            .find(|&i| i >= self.pos)
            .unwrap_or(self.text.len());
    }
    pub fn key(&mut self, k: KeyEvent) -> bool {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let word = ctrl || k.modifiers.contains(KeyModifiers::ALT);
        let before = &self.text[..self.pos];
        let after = &self.text[self.pos..];
        let left = if word {
            before.unicode_word_indices().next_back().map(|x| x.0)
        } else {
            before.grapheme_indices(true).next_back().map(|x| x.0)
        }
        .unwrap_or(0);
        let right = self.pos
            + if word {
                after
                    .unicode_word_indices()
                    .next()
                    .map(|(i, s)| i + s.len())
                    .unwrap_or(after.len())
            } else {
                after.graphemes(true).next().map_or(0, str::len)
            };
        match k.code {
            Left => self.pos = left,
            Right => self.pos = right,
            Home => self.pos = 0,
            End => self.pos = self.text.len(),
            Backspace => {
                self.text.drain(left..self.pos);
                self.pos = left;
                self.rev += 1
            }
            Delete => {
                self.text.drain(self.pos..right);
                self.rev += 1
            }
            Char('j' | 'n') if ctrl => return self.insert("\n"),
            Char(c) if !ctrl => return self.insert(&c.to_string()),
            _ => (),
        }
        self.insert("")
    }
}
