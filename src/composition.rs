use serde_json::Value;
use std::collections::BTreeMap;

/// A binding lives only for the current batch or transaction. Never use a compact reply.
#[derive(Default)]
pub struct Bindings(BTreeMap<String, Value>);

impl Bindings {
    pub fn prepare(&self, step: &mut Value) -> Result<Option<String>, String> {
        let fields = step.as_object_mut().ok_or("expected a command object")?;
        let name = match fields.remove("as") {
            None => None,
            Some(Value::String(name)) if valid_name(&name) => {
                if self.0.contains_key(&name) {
                    return Err(format!("duplicate result name '{name}'"));
                }
                Some(name)
            }
            _ => return Err("as requires a name of 1..64 letters, digits, '_' or '-'".into()),
        };

        // A nested transaction binds its own steps when they execute.
        let nested = fields.get("command").and_then(Value::as_str) == Some("transaction");
        for (field, value) in fields {
            if field == "command" || (nested && field == "commands") {
                continue;
            }
            self.resolve(value)?;
        }
        Ok(name)
    }

    pub fn record(&mut self, name: String, result: &Value) {
        self.0.insert(name, result.clone());
    }

    fn resolve(&self, value: &mut Value) -> Result<(), String> {
        match value {
            Value::Object(map) if map.len() == 1 && map.contains_key("ref") => {
                let path = map["ref"].as_str().ok_or("ref must be a result path")?;
                *value = self.lookup(path)?.clone();
            }
            Value::Object(map) => {
                for item in map.values_mut() {
                    self.resolve(item)?;
                }
            }
            Value::Array(items) => {
                for item in items {
                    self.resolve(item)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn lookup(&self, path: &str) -> Result<&Value, String> {
        let mut parts = path.split('.');
        let name = parts.next().unwrap_or_default();
        let mut current = self
            .0
            .get(name)
            .ok_or_else(|| format!("unknown earlier result '{name}'"))?;
        for (index, key) in parts.enumerate() {
            let next = match current {
                Value::Array(items) => key.parse::<usize>().ok().and_then(|i| items.get(i)),
                _ => current.get(key).or_else(|| {
                    if index == 0 {
                        current.get("operation")?.get(key)
                    } else {
                        None
                    }
                }),
            };
            current = next.ok_or_else(|| format!("cannot resolve '{path}' at '{key}'"))?;
        }
        Ok(current)
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
