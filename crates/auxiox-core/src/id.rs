//! ID-001: every entity uses a ULID primary key, exposed as a 26-character string.

use ulid::Ulid;

/// A new ULID as its canonical string form.
pub fn new_id() -> String {
    Ulid::generate().to_string()
}

/// True if `s` is a syntactically valid ULID string.
pub fn is_valid(s: &str) -> bool {
    s.len() == 26 && Ulid::from_string(s).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_valid() {
        let a = new_id();
        let b = new_id();
        assert_ne!(a, b);
        assert!(is_valid(&a));
        assert!(!is_valid("../../etc/passwd"));
    }
}
