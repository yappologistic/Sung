//! The colours a person can choose from.

use sung_language::mark;

/// Their names and what they are, as `0xRRGGBB`: hues all round the wheel at tone 40, which is
/// Material's `primary` in light, and at chroma 72 or as much of it as a screen has there.
/// [`Theme::with_accent`](crate::Theme::with_accent) makes the accent of either theme from one.
pub const ACCENTS: [(&str, u32); 8] = [
    (mark!("Red"), 0xb1_2c25),
    (mark!("Orange"), 0x93_4b00),
    (mark!("Yellow"), 0x75_5b01),
    (mark!("Green"), 0x1e_6d01),
    (mark!("Teal"), 0x01_6a64),
    (mark!("Blue"), 0x00_629d),
    (mark!("Purple"), 0x63_3fdb),
    (mark!("Pink"), 0xa7_2485),
];
