//! The icons of the app, drawn for it on a grid of 24.

use rune::Icon;

macro_rules! icons {
    ($($name:ident = $body:literal;)*) => {
        $(pub(crate) static $name: Icon = Icon {
            name: stringify!($name),
            view: 24.0,
            body: $body,
        };)*
    };
}

icons! {
    PIN = r#"<path d="M8 3h8v2l-1.200 1v5l2.700 2.800V16h-4.600v5l-.9 1-.9-1v-5H6.500v-2.200L9.200 11V6L8 5z"/>"#;
    PIN_LINE = r#"<path d="M9 4h6M10 4.500v7L7.500 14v1h9v-1L14 11.500v-7M12 15v6" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>"#;
    BOX = r#"<path fill-rule="evenodd" d="M4 3h16a1 1 0 0 1 1 1v4H3V4a1 1 0 0 1 1-1zm0 6.500h16V19a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2zm5 2.500v2h6v-2z"/>"#;
    BOX_LINE = r#"<path d="M4 4h16v4H4zM5.500 8.500V19a1 1 0 0 0 1 1h11a1 1 0 0 0 1-1V8.500M10 12.500h4" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>"#;
    DROP = r#"<path d="M12 4.500c3.300 3.700 5 6.500 5 8.900a5 5 0 0 1-10 0c0-2.400 1.700-5.200 5-8.900z" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/>"#;
    MORE = r#"<path d="M6 10.200a1.800 1.800 0 1 1 0 3.600 1.800 1.800 0 0 1 0-3.600zM12 10.200a1.800 1.800 0 1 1 0 3.600 1.800 1.800 0 0 1 0-3.600zM18 10.200a1.800 1.800 0 1 1 0 3.600 1.800 1.800 0 0 1 0-3.600z"/>"#;
    EDIT = r#"<path d="M4.500 16.200L14.800 5.900l3.300 3.300L7.800 19.500H4.500zM16 4.700l1-1a1.500 1.500 0 0 1 2.100 0l1.200 1.200a1.500 1.500 0 0 1 0 2.100l-1 1z"/>"#;
    COPY = r#"<path d="M9 8h9a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1zM5 15.500V5a1 1 0 0 1 1-1h9.500" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>"#;
    KNOBS = r#"<path d="M5 7h7.500M17.500 7H19M5 17h1.500M11.500 17H19M15 4.500a2.500 2.500 0 1 1 0 5 2.500 2.500 0 0 1 0-5zM9 14.500a2.500 2.500 0 1 1 0 5 2.500 2.500 0 0 1 0-5z" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#;
    BACK = r#"<path d="M19 12H6M11.500 6L5.500 12l6 6" fill="none" stroke="currentColor" stroke-width="2.200" stroke-linejoin="round" stroke-linecap="round"/>"#;
}
