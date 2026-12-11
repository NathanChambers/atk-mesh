use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Requirement {
    subject: String,
    target: String,
    basis: String,
    check: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Finding {
    Matches,
    Differs,
    Uncertain,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Evidence {
    pub session: String,
    pub event: usize,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Observation {
    finding: Finding,
    note: String,
    pub evidence: Evidence,
    #[serde(default)]
    pub revision: u64,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Entry {
    requirement: Requirement,
    observation: Option<Observation>,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub(crate) struct Brief(BTreeMap<String, Entry>);

impl Brief {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn set(&mut self, id: String, requirement: Requirement) -> Result<(), String> {
        for (name, value) in [
            ("subject", &requirement.subject),
            ("target", &requirement.target),
            ("basis", &requirement.basis),
            ("check", &requirement.check),
        ] {
            validate_text(value, name)?;
        }
        if let Some(previous) = self.0.get(&id) {
            if previous.requirement == requirement {
                return Ok(());
            }
        } else if self.0.len() >= 64 {
            return Err("a visual brief supports at most 64 requirements".into());
        }
        self.0.insert(
            id,
            Entry {
                requirement,
                observation: None,
            },
        );
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        self.0.remove(id).ok_or("unknown visual requirement")?;
        Ok(())
    }

    pub fn review(&mut self, id: &str, observation: Observation) -> Result<(), String> {
        validate_text(&observation.note, "note")?;
        self.0
            .get_mut(id)
            .ok_or("unknown visual requirement")?
            .observation = Some(observation);
        Ok(())
    }

    pub fn status(&self, revision: u64) -> Value {
        let requirements: Vec<_> = self.0.iter().map(|(id, entry)| {
            let state = match &entry.observation {
                None => "unchecked",
                Some(record) if record.revision != revision => "stale",
                Some(record) => match record.finding {
                    Finding::Matches => "matches",
                    Finding::Differs => "differs",
                    Finding::Uncertain => "uncertain",
                },
            };
            json!({"id":id,"requirement":entry.requirement,"observation":entry.observation,"evidence_state":state})
        }).collect();
        json!({"revision":revision,"advisory_only":true,"requirements":requirements,"advice":self.advice(revision)})
    }

    pub fn advice(&self, revision: u64) -> Option<Value> {
        let follow_up = json!({"command":"visual_brief","action":"status"});
        if self.is_empty() {
            return Some(
                json!({"kind":"missing_brief","message":"Write the shape and fit checks for this asset from its brief or reference. A parts list alone does not check visual quality.","follow_up":follow_up}),
            );
        }
        let mut review = Vec::new();
        let mut revisit = Vec::new();
        for (id, entry) in &self.0 {
            match &entry.observation {
                None => review.push(id),
                Some(o) if o.revision != revision => review.push(id),
                Some(o) if !matches!(o.finding, Finding::Matches) => revisit.push(id),
                _ => {}
            }
        }
        if review.is_empty() && revisit.is_empty() {
            return None;
        }
        Some(
            json!({"kind":"visual_checks_open","review":review,"revisit":revisit,
            "message":"Review unchecked or stale requirements in a current view. For mismatches, identify what to reshape before calling the asset finished.","follow_up":follow_up}),
        )
    }
}

pub(crate) fn id(request: &Value) -> Result<&str, String> {
    request["id"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        .ok_or_else(|| "id needs 1–64 letters, digits, hyphens or underscores".into())
}

fn validate_text(value: &str, field: &str) -> Result<(), String> {
    if value.trim().is_empty() || value.len() > 1024 {
        return Err(format!("{field} needs nonempty text of at most 1024 bytes"));
    }
    Ok(())
}

pub(crate) fn tool() -> Value {
    let text = json!({"type":"string","minLength":1,"maxLength":1024});
    crate::command_catalog::tool(
        "visual_brief",
        "Author your own visual shape and fit requirements; record findings against current captures. Advisory only, never blocks modeling or export.",
        json!({"type":"object","properties":{
            "action":{"enum":["status","set","review","remove"]},
            "id":{"type":"string"},
            "requirement":{"type":"object","required":["subject","target","basis","check"],"properties":{
                "subject":text,"target":text,"basis":text,"check":text
            }},
            "observation":{"type":"object","required":["finding","note","evidence"],"properties":{
                "finding":{"enum":["matches","differs","uncertain"]},"note":text,
                "evidence":{"type":"object","required":["session","event"],"properties":{
                    "session":{"type":"string"},"event":{"type":"integer","minimum":1}
                }}
            }}
        }}),
    )
}
