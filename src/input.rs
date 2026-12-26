use crate::model::{
    Action::{self, *},
    Mode,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
pub const HELP: &[&str] = &[
    "Tab       rooms / messages",
    "j k       move   •   g G   first / live",
    "PgUp/Dn   page   •   Enter   open / inspect",
    "Space     find room",
    "i / r     compose / reply",
    "Ctrl-N    newline   •   Ctrl-U   detach reply",
    "Esc       keep draft / close",
    "/         search loaded messages",
    "n N       next / previous match",
    "@         loaded mentions",
    "m         members (not presence)",
    "R         reconnect + refresh",
    "q         quit   •   Ctrl-C   exit now",
    "DEMO      + incoming   •   D drop + recover",
];
pub fn action(k: KeyEvent, mode: Mode) -> Action {
    use KeyCode::*;
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    match k.code {
        Char('c') if ctrl => Exit,
        Esc => Escape,
        Enter => Open,
        Char('u') if ctrl && mode == Mode::Compose => CancelReply,
        Down if mode == Mode::Switch => Step(1),
        Up if mode == Mode::Switch => Step(-1),
        _ if matches!(mode, Mode::Compose | Mode::Search | Mode::Switch) => Key(k),
        Tab | BackTab => Focus,
        Char('j') | Down => Step(1),
        Char('k') | Up => Step(-1),
        Char('g') | Home => Top,
        Char('G') | End => Bottom,
        PageUp => Page(false),
        PageDown => Page(true),
        Char('i') => Compose(false),
        Char('r') => Compose(true),
        Char(' ') => Switch,
        Char('/') => Search,
        Char('n') => Next(false),
        Char('N') => Next(true),
        Char('@') => Mentions,
        Char('m') => Members,
        Char('?') => Help,
        Char('q') => Quit,
        Char('R') => Retry,
        Char('D') => Drop,
        Char('+') => Incoming,
        _ => Ignore,
    }
}
