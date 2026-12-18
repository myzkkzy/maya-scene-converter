//! Turning arbitrary names (Maya node names) into USD prim names.
//!
//! A prim name must be an identifier: `[A-Za-z_][A-Za-z0-9_]*`. Recent USD
//! versions also accept Unicode identifiers, but older readers do not, so only
//! ASCII is written (ADR 0015).

use std::collections::HashSet;

/// Makes `raw` a valid USD identifier: every character that is not an ASCII
/// letter, digit or `_` becomes `_`, and a leading digit gets a `_` prefix.
///
/// `"pCube1"` stays as is; `"char:body|mesh"` becomes `"char_body_mesh"`.
pub fn sanitize(raw: &str) -> String {
    let mut out: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

/// Hands out unique, valid names among siblings.
///
/// Use one registry per parent prim. A name that is already taken gets the
/// smallest free suffix `_1`, `_2`, ...
#[derive(Debug, Default)]
pub struct NameRegistry {
    taken: HashSet<String>,
}

impl NameRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the sanitized, unique name for `raw` and reserves it.
    pub fn unique(&mut self, raw: &str) -> String {
        let base = sanitize(raw);
        let mut name = base.clone();
        let mut n = 1u32;
        while self.taken.contains(&name) {
            name = format!("{base}_{n}");
            n += 1;
        }
        self.taken.insert(name.clone());
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_valid_identifiers() {
        assert_eq!(sanitize("pCube1"), "pCube1");
        assert_eq!(sanitize("_root"), "_root");
    }

    #[test]
    fn replaces_maya_separators() {
        assert_eq!(sanitize("char:body|mesh"), "char_body_mesh");
        assert_eq!(sanitize("a.b-c d"), "a_b_c_d");
    }

    #[test]
    fn replaces_non_ascii_characters() {
        assert_eq!(sanitize("体mesh"), "_mesh");
        assert_eq!(sanitize("髪"), "_");
    }

    #[test]
    fn fixes_leading_digit_and_empty_name() {
        assert_eq!(sanitize("1joint"), "_1joint");
        assert_eq!(sanitize(""), "_");
    }

    #[test]
    fn registry_avoids_duplicates() {
        let mut names = NameRegistry::new();
        assert_eq!(names.unique("a:b"), "a_b");
        assert_eq!(names.unique("a|b"), "a_b_1");
        assert_eq!(names.unique("a_b_1"), "a_b_1_1");
        assert_eq!(names.unique("a.b"), "a_b_2");
        assert_eq!(names.unique("c"), "c");
    }
}
