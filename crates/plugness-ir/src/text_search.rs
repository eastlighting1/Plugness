//! Bounded line search for a tool that Core runs itself.
pub struct Pattern(regex::Regex);
impl Pattern {
    /// The expression engine has no backtracking, so a pattern cannot stall.
    pub fn new(source: &str, ignore_case: bool) -> Result<Self, &'static str> {
        if source.is_empty() || source.len() > 4096 {
            return Err("search_pattern_invalid");
        }
        regex::RegexBuilder::new(source)
            .case_insensitive(ignore_case)
            .size_limit(1024 * 1024)
            .build()
            .map(Self)
            .map_err(|_| "search_pattern_invalid")
    }
    pub fn matches(&self, line: &str) -> bool {
        self.0.is_match(line)
    }
}
