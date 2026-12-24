//! Checksums that saved work files and known document layouts are matched with.

use sha2::{Digest, Sha256};

/// The SHA-256 of the text as UTF-8, in lowercase hexadecimal.
pub fn sha256_text(text: &str) -> String {
    Sha256::digest(text).iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_values() {
        assert_eq!(sha256_text(""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_text("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_text("가😀"), "e967831264374df1483d7b3981207c78a217802576a1469038d2d022c79f98f9");
    }
}
