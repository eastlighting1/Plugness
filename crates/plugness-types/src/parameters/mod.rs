//! Normative parameter metadata. Descriptive values are not executable defaults.
pub mod defaults;
mod generated;
pub use generated::PARAMETERS;

#[derive(Debug)]
pub struct ParameterDefinition {
    pub id: &'static str,
    pub name: &'static str,
    pub value: &'static str,
    pub configured_at: &'static str,
    pub source: &'static str,
    pub status: &'static str,
}

pub fn lookup(id: &str) -> Option<&'static ParameterDefinition> {
    PARAMETERS
        .binary_search_by_key(&id, |entry| entry.id)
        .ok()
        .map(|index| &PARAMETERS[index])
}

#[test]
fn registry_covers_parameters_and_distinguishes_ownership_requirement() {
    assert_eq!(PARAMETERS.len(), 117);
    assert!(PARAMETERS.windows(2).all(|pair| pair[0].id < pair[1].id));
    for number in 1..=118 {
        assert_eq!(
            lookup(&format!("RS-PARAM-{number:02}")).is_some(),
            number != 115
        );
    }
    assert_eq!(
        lookup("RS-PARAM-02").unwrap().value,
        format!("`{}`", crate::IR_VERSION)
    );
    assert_eq!(lookup("RS-PARAM-11").unwrap().value, "`2s`");
    assert!(lookup("RS-PARAM-107").unwrap().value.contains("8388608"));
    assert!(lookup("unknown").is_none());
}
