//! Shared error meanings from Annex B section 7.6 (NFR-DC-05).
mod generated;
pub use generated::ERROR_CATALOG;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug)]
pub struct ErrorDefinition {
    pub code: &'static str,
    pub owner: &'static str,
    pub severity: Severity,
    pub message: &'static str,
    pub hint: Option<&'static str>,
}

pub fn lookup(code: &str) -> Option<&'static ErrorDefinition> {
    ERROR_CATALOG
        .binary_search_by_key(&code, |entry| entry.code)
        .ok()
        .map(|index| &ERROR_CATALOG[index])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_is_sorted_unique_and_unknown_codes_do_not_resolve() {
        assert!(
            ERROR_CATALOG
                .windows(2)
                .all(|pair| pair[0].code < pair[1].code)
        );
        assert!(lookup("PLG-0000").is_none());
        for number in 9001..=9021 {
            let code=format!("PLG-{number}");
            let entry=lookup(&code).expect("Annex B 7.6.9 runtime code");
            assert_eq!(entry.owner,"C");
            assert_eq!(entry.severity,Severity::Error);
        }
        assert_eq!(lookup("PLG-3005").unwrap().hint, Some("omit the member"));
        assert_eq!(lookup("PLG-3005").unwrap().severity, Severity::Error);
        for number in 6001..=6025 {
            assert!(lookup(&format!("PLG-{number}")).is_some());
        }
        assert_eq!(lookup("PLG-6003").unwrap().severity, Severity::Warning);
        assert!(lookup("PLG-6002").unwrap().message.contains("{char}"));
    }
}
