//! RS-POLICY-28/29 session rule ordering. Input specs must come from the verified
//! snapshot; this module neither loads nor certifies that snapshot.
use crate::{
    decision::{Evidence, Level, RuleMatch},
    policy_condition, shell_command,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

struct Group {
    name: String,
    rules: Vec<Value>,
}

pub struct PolicySet {
    groups: Vec<Group>,
    extensions: Vec<String>,
}
pub struct Selection {
    pub matched: Option<RuleMatch>,
    pub construct: Option<&'static str>,
}
pub struct Inputs<'a> {
    pub argv: Option<&'a [String]>,
    pub url: Option<&'a str>,
    pub paths: Option<&'a policy_condition::Paths>,
    pub unsupported_construct: Option<&'static str>,
}
impl PolicySet {
    pub fn compile(
        project: &Value,
        blueprint: &Value,
        policies: &[Value],
    ) -> Result<Self, &'static str> {
        if !project.is_object() || !blueprint.is_object() {
            return Err("invalid_policy_context");
        }
        let mut inventory = BTreeMap::new();
        for policy in policies {
            if policy["kind"] != "Policy" {
                return Err("invalid_policy_resource");
            }
            let name = policy["name"].as_str().ok_or("invalid_policy_name")?;
            name.parse::<plugness_types::Name>()
                .map_err(|_| "invalid_policy_name")?;
            if inventory.insert(name, policy).is_some() {
                return Err("duplicate_policy");
            }
        }
        let empty = json!([]);
        let limits = match project.get("limits") {
            None => &empty,
            Some(limits) => limits
                .as_object()
                .ok_or("invalid_limits")?
                .get("deny_rules")
                .unwrap_or(&empty),
        };
        let limits = limits.as_array().ok_or("invalid_limits")?;
        // Validation covers every rule, including unreachable ones.
        policy_condition::first_match("", limits, &Value::Null, None)?;
        if limits.iter().any(|rule| rule["decide"] != "deny") {
            return Err("limits_must_deny");
        }
        let mut groups = vec![Group {
            name: "limits".into(),
            rules: limits.clone(),
        }];
        let mut names = BTreeSet::new();
        let mut extensions = Vec::new();
        let mut extension_names = BTreeSet::new();
        for reference in blueprint
            .get("policy")
            .unwrap_or(&empty)
            .as_array()
            .ok_or("invalid_policy_list")?
        {
            let name = reference.as_str().ok_or("invalid_policy_name")?;
            if !names.insert(name) {
                return Err("duplicate_policy_reference");
            }
            let policy = inventory.get(name).ok_or("missing_policy")?;
            let spec = &policy["spec"];
            if !crate::schema::resource_schema("Policy")
                .unwrap()
                .validate(spec)
                .is_empty()
            {
                return Err("invalid_policy_spec");
            }
            let rules = spec["rules"].as_array().ok_or("invalid_policy_rules")?;
            policy_condition::first_match("", rules, &Value::Null, None)?;
            groups.push(Group {
                name: name.into(),
                rules: rules.clone(),
            });
            if let Some(list) = spec.get("extensions") {
                for extension in list.as_array().ok_or("invalid_extensions")? {
                    let name = extension.as_str().ok_or("invalid_extensions")?;
                    if extension_names.insert(name.to_owned()) {
                        extensions.push(name.to_owned());
                    }
                }
            }
        }
        Ok(Self { groups, extensions })
    }
    pub fn extensions(&self) -> &[String] {
        &self.extensions
    }
    /// Exact `within` expressions needing filesystem resolution before decide.
    pub fn within_roots(&self) -> BTreeSet<String> {
        let mut roots = BTreeSet::new();
        let mut pending: Vec<&Value> = self
            .groups
            .iter()
            .flat_map(|group| group.rules.iter().filter_map(|rule| rule.get("match")))
            .collect();
        while let Some(condition) = pending.pop() {
            if let Some(root) = condition
                .get("path")
                .and_then(|path| path.get("within"))
                .and_then(Value::as_str)
            {
                roots.insert(root.to_owned());
            }
            for key in ["all", "any"] {
                if let Some(items) = condition.get(key).and_then(Value::as_array) {
                    pending.extend(items);
                }
            }
            if let Some(inner) = condition.get("not") {
                pending.push(inner);
            }
        }
        roots
    }
    /// command is known POSIX syntax; URL is likewise explicitly host-extracted.
    /// A missing extractor remains None, not a guessed field from tool input.
    pub fn select(
        &self,
        tool: &str,
        input: &Value,
        command: Option<&str>,
        url: Option<&str>,
    ) -> Result<Selection, &'static str> {
        self.select_with_paths(tool, input, command, url, None)
    }
    pub fn select_with_paths(
        &self,
        tool: &str,
        input: &Value,
        command: Option<&str>,
        url: Option<&str>,
        paths: Option<&policy_condition::Paths>,
    ) -> Result<Selection, &'static str> {
        let parsed = command.map(shell_command::parse);
        let construct = parsed
            .as_ref()
            .and_then(|result| result.as_ref().err())
            .map(|error| error.construct);
        let argv = parsed
            .as_ref()
            .and_then(|result| result.as_ref().ok())
            .map(Vec::as_slice);
        self.select_extracted(
            tool,
            input,
            &Inputs {
                argv,
                url,
                paths,
                unsupported_construct: construct,
            },
        )
    }
    pub fn select_extracted(
        &self,
        tool: &str,
        input: &Value,
        extracted: &Inputs<'_>,
    ) -> Result<Selection, &'static str> {
        let Inputs {
            argv,
            url,
            paths,
            unsupported_construct: construct,
        } = *extracted;
        for group in &self.groups {
            if let Some(index) = policy_condition::first_match_with_paths(
                tool,
                &group.rules,
                input,
                argv,
                url,
                paths,
            )? {
                let rule = &group.rules[index];
                let decision = match rule["decide"].as_str() {
                    Some("allow") => Level::Allow,
                    Some("ask") => Level::Ask,
                    Some("deny") => Level::Deny,
                    _ => return Err("invalid_policy_decision"),
                };
                return Ok(Selection {
                    matched: Some(RuleMatch {
                        id: format!(
                            "{}/{}",
                            group.name,
                            rule["id"].as_str().ok_or("invalid_rule_id")?
                        ),
                        decision,
                    }),
                    construct,
                });
            }
        }
        Ok(Selection {
            matched: None,
            construct,
        })
    }
    /// Populate only start-Policy evidence; other stages remain caller supplied.
    pub fn apply_start(&self, evidence: &mut Evidence, selection: Selection) {
        evidence.start_rule = selection.matched;
        evidence.unsupported_construct = selection.construct.map(str::to_owned);
        evidence.extensions = self.extensions.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decision::{self, Effect, ExtensionRound, OnFlag, Outcome};
    fn evidence() -> Evidence {
        Evidence {
            target_domain: "a".parse().unwrap(),
            request_domain: "a".parse().unwrap(),
            phase: "pre_tool".into(),
            stop_flag: false,
            in_port: true,
            fence_allows: true,
            is_web: false,
            start_web: true,
            live_web: None,
            delegation_allows: true,
            start_rule: None,
            live_rule: None,
            unsupported_construct: None,
            extensions: vec![],
            shield_flag: false,
            effect: Effect::Exec,
            start_on_flag: OnFlag::Mark,
            live_on_flag: None,
            live_revision: 0,
        }
    }
    fn policy(name: &str, rules: Value) -> Value {
        json!({"kind":"Policy","name":name,"spec":{"rules":rules}})
    }
    #[test]
    fn extensions_keep_first_order_and_url_evidence_selects_rule() {
        let mut first = policy(
            "web",
            json!([{"id":"trusted","tool":"Web","match":{"url":{"host":{"glob":"*.example.com"},"port":{"equals":443}}},"decide":"allow"}]),
        );
        first["spec"]["extensions"] = json!(["check-one", "check-two"]);
        let mut second = policy(
            "fallback",
            json!([{"id":"otherwise","tool":"Web","decide":"deny"}]),
        );
        second["spec"]["extensions"] = json!(["check-two", "check-three"]);
        let set = PolicySet::compile(
            &json!({}),
            &json!({"policy":["web","fallback"]}),
            &[first, second],
        )
        .unwrap();
        assert_eq!(set.extensions(), ["check-one", "check-two", "check-three"]);
        assert_eq!(
            set.select(
                "Web",
                &Value::Null,
                None,
                Some("https://API.EXAMPLE.COM./x")
            )
            .unwrap()
            .matched
            .unwrap()
            .id,
            "web/trusted"
        );
        assert_eq!(
            set.select("Web", &Value::Null, None, Some("https://example.com/x"))
                .unwrap()
                .matched
                .unwrap()
                .id,
            "fallback/otherwise"
        );
    }
    #[test]
    fn limits_precede_blueprint_order_and_qualified_ids_do_not_merge_policies() {
        let allow = policy(
            "allow",
            json!([{"id":"read","tool":"Read","decide":"allow"}]),
        );
        let deny = policy("deny", json!([{"id":"read","tool":"Read","decide":"deny"}]));
        let resources = [allow, deny];
        let selected =
            PolicySet::compile(&json!({}), &json!({"policy":["allow","deny"]}), &resources)
                .unwrap();
        let matched = selected
            .select("Read", &Value::Null, None, None)
            .unwrap()
            .matched
            .unwrap();
        assert_eq!(matched.id, "allow/read");
        assert_eq!(matched.decision, Level::Allow);
        let reversed =
            PolicySet::compile(&json!({}), &json!({"policy":["deny","allow"]}), &resources)
                .unwrap();
        assert_eq!(
            reversed
                .select("Read", &Value::Null, None, None)
                .unwrap()
                .matched
                .unwrap()
                .id,
            "deny/read"
        );
        let limited = PolicySet::compile(
            &json!({"limits":{"deny_rules":[{"id":"protected","tool":"Read","decide":"deny"}]}}),
            &json!({"policy":["allow"]}),
            &resources,
        )
        .unwrap();
        let matched = limited
            .select("Read", &Value::Null, None, None)
            .unwrap()
            .matched
            .unwrap();
        assert_eq!(matched.id, "limits/protected");
        assert_eq!(matched.decision, Level::Deny);
        assert!(
            limited
                .select("Other", &Value::Null, None, None)
                .unwrap()
                .matched
                .is_none()
        );
    }
    #[test]
    fn parsed_argv_selects_rule_and_unsupported_fallback_can_never_allow() {
        let policy = policy(
            "shell",
            json!([
                {"id":"git","tool":"Bash","match":{"argv":["git","status"]},"decide":"allow"},
                {"id":"fallback","tool":"Bash","decide":"allow"}
            ]),
        );
        let set = PolicySet::compile(&json!({}), &json!({"policy":["shell"]}), &[policy]).unwrap();
        let simple = set
            .select("Bash", &json!({}), Some("git 'status'"), None)
            .unwrap();
        assert_eq!(simple.matched.as_ref().unwrap().id, "shell/git");
        assert!(simple.construct.is_none());
        for command in [
            "git status | cat",
            "git $(echo status)",
            "git status; echo done",
        ] {
            let selection = set.select("Bash", &json!({}), Some(command), None).unwrap();
            assert_eq!(selection.matched.as_ref().unwrap().id, "shell/fallback");
            assert!(selection.construct.is_some());
            let mut evidence = evidence();
            set.apply_start(&mut evidence, selection);
            let Outcome::Final(result) = decision::decide(&evidence, &[], 1, ExtensionRound::First)
            else {
                panic!("final expected")
            };
            assert_eq!(result.decision, Level::Ask);
            assert_eq!(result.reason, "rule:shell/fallback");
            assert!(
                result
                    .stages
                    .iter()
                    .any(|stage| stage["construct"].is_string())
            );
        }
    }
    #[test]
    fn invalid_limits_references_and_late_rules_fail_before_selection() {
        let good = policy(
            "one",
            json!([{"id":"first","tool":"Read","decide":"allow"}]),
        );
        assert!(
            PolicySet::compile(
                &json!({"limits":{"deny_rules":[{"id":"bad","tool":"Read","decide":"allow"}]}}),
                &json!({}),
                &[]
            )
            .is_err()
        );
        assert!(PolicySet::compile(&json!({}), &json!({"policy":["missing"]}), &[]).is_err());
        assert!(
            PolicySet::compile(
                &json!({}),
                &json!({"policy":["one","one"]}),
                std::slice::from_ref(&good)
            )
            .is_err()
        );
        let bad = policy(
            "one",
            json!([{"id":"first","tool":"Read","decide":"allow"},{"id":"second","tool":"Read","decide":"invalid"}]),
        );
        assert!(PolicySet::compile(&json!({}), &json!({"policy":["one"]}), &[bad]).is_err());
        assert!(PolicySet::compile(&json!({}), &json!({}), &[good.clone(), good]).is_err());
    }
}
