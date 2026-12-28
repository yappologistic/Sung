//! Written by the test in `ahead.rs`.

use rune::gpu::BuiltinDxbcEntry;

pub(super) static ENTRIES: [BuiltinDxbcEntry; 5] = [
    BuiltinDxbcEntry {
        key: "96f7d9d0967f66a146e6eefbfdab1465:down",
        byte_offset: 0,
        byte_len: 4108,
    },
    BuiltinDxbcEntry {
        key: "96f7d9d0967f66a146e6eefbfdab1465:up",
        byte_offset: 4108,
        byte_len: 5944,
    },
    BuiltinDxbcEntry {
        key: "96f7d9d0967f66a146e6eefbfdab1465:vs",
        byte_offset: 10052,
        byte_len: 1048,
    },
    BuiltinDxbcEntry {
        key: "fbe17e61120f8300e7d098bebf76b8e3:fs",
        byte_offset: 11100,
        byte_len: 62216,
    },
    BuiltinDxbcEntry {
        key: "fbe17e61120f8300e7d098bebf76b8e3:vs",
        byte_offset: 73316,
        byte_len: 2448,
    },
];
