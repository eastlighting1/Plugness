//! Check the exact assembled user input against the captured selected Shields.
//! This is not a host grant, classifier attestation, or a committed audit.
use crate::{
    canonical,
    decision_configuration::Config,
    input_shield::{Assessment, ClassifierResult, Source, Verdict},
    runtime_p2::ObservedP2,
    turn_input,
};
use plugness_types::Sha256;
use std::collections::BTreeMap;

#[derive(Debug)]
pub enum Error {
    Configuration(&'static str),
    Input(turn_input::Error),
    Shield(crate::input_shield::Error),
    Digest,
}
/// Contains potentially sensitive input; deliberately has no Debug or Clone.
pub struct CheckedInput {
    input: String,
    revision: u64,
    digest: Sha256,
    assessments: Vec<(String, Assessment)>,
    verdict: Verdict,
}
impl CheckedInput {
    pub fn prepare(
        config: &Config,
        observed: &ObservedP2,
        user_input: &str,
        classifiers: &BTreeMap<String, ClassifierResult>,
    ) -> Result<Self, Error> {
        let shields = config
            .input_shields(observed)
            .map_err(Error::Configuration)?;
        let rendered =
            turn_input::from_controls(user_input, observed.revision(), observed.controls())
                .map_err(Error::Input)?;
        let input = rendered.input().to_owned();
        let digest = canonical::sha256_hex(input.as_bytes())
            .parse()
            .map_err(|_| Error::Digest)?;
        let mut assessments = Vec::new();
        let mut verdict = Verdict::Pass;
        for shield in shields {
            let assessment = shield
                .evaluate(
                    input.as_bytes(),
                    Source::User,
                    "turn-input",
                    "text/plain",
                    classifiers.get(shield.name()).copied(),
                )
                .map_err(Error::Shield)?;
            verdict = match (verdict, assessment.verdict()) {
                (Verdict::Block, _) | (_, Verdict::Block) => Verdict::Block,
                (Verdict::Flag, _) | (_, Verdict::Flag) => Verdict::Flag,
                _ => Verdict::Pass,
            };
            assessments.push((shield.name().to_owned(), assessment));
        }
        Ok(Self {
            input,
            revision: observed.revision(),
            digest,
            assessments,
            verdict,
        })
    }
    /// The inspected text, including directives. Not permission to deliver it.
    pub fn input(&self) -> &str {
        &self.input
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn sha256(&self) -> &Sha256 {
        &self.digest
    }
    pub fn byte_count(&self) -> usize {
        self.input.len()
    }
    pub fn verdict(&self) -> Verdict {
        self.verdict
    }
    pub fn assessments(&self) -> &[(String, Assessment)] {
        &self.assessments
    }
}
