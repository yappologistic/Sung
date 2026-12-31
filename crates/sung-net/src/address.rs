//! Parts of an address.

use std::fmt::Write as _;

/// Text as a part of an address: everything that means something there is escaped (RFC 3986,
/// section 2.3).
pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            // Writing to a string cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::escaped;

    #[test]
    fn only_what_means_nothing_stays() {
        assert_eq!(escaped("a b&c=ü/../#"), "a%20b%26c%3D%C3%BC%2F..%2F%23");
        let all: String = (0..128).map(char::from).collect();
        let kept: String = escaped(&all)
            .split('%')
            .skip(1)
            .filter_map(|part| part.get(2..))
            .collect();
        let plain = |letter: &char| letter.is_ascii_alphanumeric() || "-._~".contains(*letter);
        assert_eq!(kept, all.chars().filter(plain).collect::<String>());
    }
}
