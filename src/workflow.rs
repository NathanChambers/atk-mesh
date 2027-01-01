mod resources;
pub(crate) mod visual_brief;
pub(crate) use resources::cache_file;
pub(crate) use resources::read_workspace_file;
pub(crate) use resources::resource_tools;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Workflow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stages: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub review_presets: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "visual_brief::Brief::is_empty")]
    pub visual_brief: visual_brief::Brief,
    #[serde(default)]
    resources: BTreeMap<String, Value>,
    #[serde(flatten)]
    legacy: BTreeMap<String, Value>,
}

pub(crate) fn hash_bytes(bytes: &[u8]) -> String {
    hash_byte_sequence(bytes.iter().copied())
}

pub(crate) fn hash_byte_sequence(bytes: impl IntoIterator<Item = u8>) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn text<'a>(request: &'a Value, key: &str) -> Result<&'a str, String> {
    request[key]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 4096)
        .ok_or_else(|| format!("{key} requires nonempty text, at most 4096 bytes"))
}

impl Workflow {
    pub fn reference(&self, id: &str, directory: &Path) -> Result<Value, String> {
        let resource = self.resources.get(id).ok_or("unknown reference resource")?;
        if resource["kind"] != "reference" {
            return Err("reference must name a registered reference resource".into());
        }
        if resource["path"].is_null() {
            return Err(
                "linked reference has no local image; register a workspace image to align it"
                    .into(),
            );
        }
        let bytes =
            resources::read_workspace_file(directory, resource["path"].as_str().unwrap_or(""))?;
        if hash_bytes(&bytes) != resource["content_hash"] {
            return Err("reference file is missing or modified; register the current source before aligning".into());
        }
        Ok(resource.clone())
    }

    pub fn update_reference(
        &mut self,
        id: &str,
        view: Option<Value>,
        landmarks: Option<&Value>,
    ) -> Result<Value, String> {
        let resource = self
            .resources
            .get_mut(id)
            .ok_or("unknown reference resource")?;
        if let Some(view) = view {
            resource["view"] = view;
        }
        if let Some(landmarks) = landmarks {
            resource["landmarks"] = landmarks["landmarks"].clone();
            resource["contours"] = landmarks
                .get("contours")
                .cloned()
                .unwrap_or_else(|| json!([]));
        }
        let version = resource["alignment_version"]
            .as_u64()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or("alignment version exhausted")?;
        resource["alignment_version"] = json!(version);
        Ok(
            json!({"reference":id,"alignment_version":version,"landmarks":resource["landmarks"].as_array().map(|v|v.len()).unwrap_or(0),"view":resource["view"]}),
        )
    }

    pub fn open(directory: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let path = directory.join("workflow.json");
        if !path.exists() {
            return Ok(Self::default());
        }
        let value: Value = serde_json::from_slice(&fs::read(path)?)?;
        if value["version"] != 1 {
            return Err("unsupported workflow version".into());
        }
        Ok(serde_json::from_value(value["workflow"].clone())?)
    }

    pub fn set_intent(&mut self, directory: &Path, text: &str) -> Result<(), String> {
        let text = text.trim();
        self.intent = (!text.is_empty()).then(|| text.to_owned());
        self.save(directory)
    }

    pub fn save(&self, directory: &Path) -> Result<(), String> {
        let temporary = directory.join("workflow.tmp");
        let bytes =
            serde_json::to_vec(&json!({"version":1,"workflow":self})).map_err(|e| e.to_string())?;
        fs::write(&temporary, bytes).map_err(|e| e.to_string())?;
        fs::rename(temporary, directory.join("workflow.json")).map_err(|e| e.to_string())
    }
}
