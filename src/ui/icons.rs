//! Line icons drawn for this app, all on a 24 grid.
use rune::Icon;

macro_rules! line {
    ($($name:ident = $body:literal;)*) => {$(
        pub static $name: Icon = Icon {
            name: stringify!($name), view: 24.0,
            body: concat!(r#"<g fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">"#, $body, "</g>"),
        };
    )*};
}

line! {
    ADD = r#"<path d="M4 7a3 3 0 0 1 3-3h10a3 3 0 0 1 3 3v10a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3z"/><path d="M12 8.5v7M8.5 12h7"/>"#;
    SOUND = r#"<path d="M9 18V6l10-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="16.5" cy="16" r="2.5"/>"#;
    WORDS = r#"<path d="M5 7V5h14v2M12 5v14M9 19h6"/>"#;
    SMILE = r#"<circle cx="12" cy="12" r="8.5"/><path d="M8.5 14a4.2 4.2 0 0 0 7 0M9 9.5v.5M15 9.5v.5"/>"#;
    BOLT = r#"<path d="M13 3L5 13.5h6L10 21l9-11h-6.5z"/>"#;
    WAND = r#"<path d="M5 19L15.5 8.5M14 4v3M12.5 5.5h3M19 9v3M17.5 10.5h3M8 5v2M7 6h2"/>"#;
    HOME = r#"<path d="M4 11.5L12 4l8 7.5M6 10v9.5h12V10"/>"#;
    UNDO = r#"<path d="M9 6L4.5 10.5 9 15"/><path d="M5 10.5h9a5 5 0 0 1 0 10h-2"/>"#;
    REDO = r#"<path d="M15 6l4.5 4.5L15 15"/><path d="M19 10.5h-9a5 5 0 0 0 0 10h2"/>"#;
    CUT = r#"<circle cx="6.5" cy="7" r="2.5"/><circle cx="6.5" cy="17" r="2.5"/><path d="M8.7 8.3L20 16M8.7 15.7L20 8"/>"#;
    MIC = r#"<path d="M12 3.5a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0v-5a3 3 0 0 1 3-3z"/><path d="M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3M9 21h6"/>"#;
    TRASH = r#"<path d="M5 7h14M9.5 7V4.5h5V7M7 7l.8 12.5h8.4L17 7M10.3 11v5M13.7 11v5"/>"#;
    COPY = r#"<path d="M8.5 8.5h11v11h-11z"/><path d="M15.5 8.5v-4h-11v11h4"/>"#;
    SNOW = r#"<path d="M12 3.5v17M4.6 7.8l14.8 8.4M19.4 7.8L4.6 16.2M9.5 5l2.5 2 2.5-2M9.5 19l2.5-2 2.5 2"/>"#;
    PAUSES = r#"<path d="M3 12h2M7 8v8M10 5v14M13 9.5v5"/><path d="M17 9l4 6M21 9l-4 6"/>"#;
    TURN = r#"<path d="M19 12a7 7 0 1 1-2.2-5.1"/><path d="M17.5 3.5v4h-4"/>"#;
    FLIP = r#"<path d="M12 4v16M9 8L4 16h5zM15 8l5 8h-5z"/>"#;
    CLOSE = r#"<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>"#;
    SEARCH = r#"<circle cx="11" cy="11" r="6"/><path d="M15.5 15.5L20 20"/>"#;
    PLUS = r#"<path d="M12 5.5v13M5.5 12h13"/>"#;
    MINUS = r#"<path d="M5.5 12h13"/>"#;
    FIT = r#"<path d="M4 6v12M20 6v12M7.5 12h9M10 9l-3 3 3 3M14 9l3 3-3 3"/>"#;
    TUBE = r#"<path d="M3.5 8.5a3 3 0 0 1 3-3h11a3 3 0 0 1 3 3v7a3 3 0 0 1-3 3h-11a3 3 0 0 1-3-3z"/><path d="M10.2 9.2v5.6l4.8-2.8z"/>"#;
    STAR = r#"<path d="M12 3.8l2.5 5.2 5.7.8-4.1 4 1 5.7-5.1-2.7-5.1 2.7 1-5.7-4.1-4 5.7-.8z"/>"#;
    SAVE = r#"<path d="M12 4v11M7.5 11l4.5 4.5 4.5-4.5M5 19.5h14"/>"#;
}

/// Filled when something is a favourite.
pub static STARRED: Icon = Icon { name: "starred", view: 24.0, body: r#"<path d="M12 3.8l2.5 5.2 5.7.8-4.1 4 1 5.7-5.1-2.7-5.1 2.7 1-5.7-4.1-4 5.7-.8z" fill="currentColor"/>"# };
pub static PLAY: Icon = Icon { name: "play", view: 24.0, body: r#"<path d="M7.5 4.8v14.4a.9.9 0 0 0 1.4.8l11-7.2a.95.95 0 0 0 0-1.6l-11-7.2a.9.9 0 0 0-1.4.8z" fill="currentColor"/>"# };
pub static PAUSE: Icon = Icon { name: "pause", view: 24.0, body: r#"<path d="M7 5h3.4v14H7zM13.6 5H17v14h-3.4z" fill="currentColor"/>"# };
