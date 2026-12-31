//! Written by the test in `ahead.rs`.

use rune::gpu::BuiltinDxbcEntry;

pub(super) static ENTRIES: [BuiltinDxbcEntry; 7] = [
    BuiltinDxbcEntry {
        key: "53c598e9f2188879f5dd1aa7e4571248:detail",
        byte_offset: 0,
        byte_len: 5056,
    },
    BuiltinDxbcEntry {
        key: "53c598e9f2188879f5dd1aa7e4571248:everywhere",
        byte_offset: 5056,
        byte_len: 1048,
    },
    BuiltinDxbcEntry {
        key: "53c598e9f2188879f5dd1aa7e4571248:fs",
        byte_offset: 6104,
        byte_len: 70988,
    },
    BuiltinDxbcEntry {
        key: "53c598e9f2188879f5dd1aa7e4571248:vs",
        byte_offset: 77092,
        byte_len: 3716,
    },
    BuiltinDxbcEntry {
        key: "d38e31ae4a52b7a2dd56aa59d27fea50:down",
        byte_offset: 80808,
        byte_len: 4528,
    },
    BuiltinDxbcEntry {
        key: "d38e31ae4a52b7a2dd56aa59d27fea50:up",
        byte_offset: 85336,
        byte_len: 6732,
    },
    BuiltinDxbcEntry {
        key: "d38e31ae4a52b7a2dd56aa59d27fea50:vs",
        byte_offset: 92068,
        byte_len: 1048,
    },
];
