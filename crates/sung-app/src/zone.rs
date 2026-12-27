//! Which half of the world the clock of the computer is set for, because the weather has to know when
//! winter is.

use std::path::Path;
use std::sync::OnceLock;

/// A link to the file of the time zone.
const ZONE: &str = "/etc/localtime";

/// Whether it is winter in January here. Looked up once.
pub(crate) fn is_north() -> bool {
    static NORTH: OnceLock<bool> = OnceLock::new();
    *NORTH.get_or_init(|| is_northern(&std::fs::read_link(ZONE).unwrap_or_default()))
}

/// The time zones south of the equator whose name begins with a part of the world that is mostly
/// north of it, or that has both.
const SOUTH: [&str; 34] = [
    "Australia/",
    "Antarctica/",
    "America/Argentina/",
    "America/Sao_Paulo",
    "America/Santiago",
    "America/Punta_Arenas",
    "America/Montevideo",
    "America/Asuncion",
    "America/La_Paz",
    "America/Lima",
    "America/Campo_Grande",
    "America/Cuiaba",
    "America/Bahia",
    "America/Recife",
    "America/Buenos_Aires",
    "Africa/Johannesburg",
    "Africa/Maputo",
    "Africa/Harare",
    "Africa/Lusaka",
    "Africa/Windhoek",
    "Africa/Gaborone",
    "Africa/Maseru",
    "Africa/Mbabane",
    "Africa/Blantyre",
    "Africa/Luanda",
    "Pacific/Auckland",
    "Pacific/Chatham",
    "Pacific/Fiji",
    "Pacific/Tongatapu",
    "Pacific/Noumea",
    "Indian/Mauritius",
    "Indian/Reunion",
    "Indian/Antananarivo",
    "Atlantic/Stanley",
];

/// Whether it is winter in January where the clock is set by `zone`, a file of the time zone
/// database.
fn is_northern(zone: &Path) -> bool {
    let name = zone.to_string_lossy();
    let name = name.split("zoneinfo/").last().unwrap_or_default();
    !SOUTH.iter().any(|south| name.starts_with(south))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_year_is_half_a_year_off_in_the_south() {
        let zone = |name: &str| is_northern(Path::new(&format!("/usr/share/zoneinfo/{name}")));
        for north in [
            "Europe/Berlin",
            "America/Chicago",
            "Asia/Tokyo",
            "UTC",
            "Africa/Cairo",
        ] {
            assert!(zone(north), "{north}");
        }
        for south in [
            "Australia/Sydney",
            "America/Argentina/Salta",
            "Pacific/Auckland",
        ] {
            assert!(!zone(south), "{south}");
        }
        assert!(is_northern(Path::new("")));
    }
}
