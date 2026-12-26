# Terminal family notes

Inspected the adjacent checkouts, each README.md and Cargo.toml. All three declare MIT OR Apache-2.0. Tributary has its own implementation with no shared code or path dependency. The example color values reproduce the six tested settings.

| Checkout and HEAD | Observed behavior and evidence | Tributary |
| --- | --- | --- |
| shelltrax 62115add46fc93cc5647c11e958c996ae47a4d6e | src/keybindings.rs binds slash to EnterSearch. src/theme.rs Theme::parse_color accepts named and hex colors with a white fallback. theme.toml.example and screenshots/shelltrax-1.png show strong selected rows, compact lists and footer. | j/k, slash, contextual status and highlighted selection. Space finds rooms. Invalid configured colors produce an error. |
| shellcast 5e77a0f87fd8222ed0513ecd6e13fc74a17310bb | src/main.rs lines 55–72 and 391–405 gate refresh with is_refreshing and replace the podcast by saved index. The handler updates status and leaves focus alone. It does not restore an episode by URL after reorder. See src/app.rs and screenshots/main.png. | Background completions leave focus alone. Generation and owner key guard the active session. Each timeline remembers a message ID. |
| shellbooks c38a5553ec3889eba99ba83f128526206854d74c | src/app.rs LibraryFocus and the book.progress.position resume path, src/list.rs ListSelector and the README describe Books and Chapters with Tab focus and bounded movement. No tracked screenshot found. | Rooms and Messages share Tab focus. Opening is explicit. Session-local scroll anchors, observed unread IDs and per-room edits are independent. |

The unmodified shelltrax example was loaded as a disposable XDG theme for the demo PTY test. The theme_mapping unit test checks border_focused (accent), artist_text (speakers), text (body), text_selected and background_selected (current row), footer_text (status) plus a hex value. Other fields are ignored. The terminal supplies the background. NO_COLOR or theme = "mono" keeps markers and weight. ASCII changes interface symbols, leaving messages in Unicode.
