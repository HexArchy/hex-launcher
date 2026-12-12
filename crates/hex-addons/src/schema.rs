//! The addon's settings page, declared in the manifest and drawn by Hex (toggle / choice / text / number rows). The values live in the
//! host's state, are validated here, and the addon reads them with `hex.settings.get()`.

use crate::manifest::Text;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    Toggle,
    Choice,
    Text,
    Number,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChoiceOption {
    pub value: String,
    pub label: Text,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingField {
    pub key: String,
    #[serde(rename = "type")]
    pub kind: FieldKind,
    pub label: Text,
    #[serde(default)]
    pub description: Option<Text>,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub options: Vec<ChoiceOption>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub max_length: Option<usize>,
}

// Value is not Eq (floats), so SettingField is only PartialEq; Manifest wants Eq: floats here are validated finite, so assert it.
impl Eq for SettingField {}

impl SettingField {
    pub fn validate(&self) -> Result<(), String> {
        if self.key.is_empty() || self.key.len() > 32 || !self.key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
            return Err("key: letters, digits, _ and -, up to 32".into());
        }
        self.label.check("label", 60, true).map_err(|e| e.to_string())?;
        if let Some(d) = &self.description {
            d.check("description", 160, false).map_err(|e| e.to_string())?;
        }
        for n in [self.min, self.max].into_iter().flatten() {
            if !n.is_finite() {
                return Err("min / max must be finite numbers".into());
            }
        }
        match self.kind {
            FieldKind::Choice => {
                if self.options.is_empty() || self.options.len() > 16 {
                    return Err("a choice needs 1 to 16 options".into());
                }
                for o in &self.options {
                    if o.value.is_empty() || o.value.len() > 64 || o.value.chars().any(|c| c.is_control()) {
                        return Err("option values: 1 to 64 characters".into());
                    }
                    o.label.check("option label", 48, true).map_err(|e| e.to_string())?;
                }
                let mut vals: Vec<&String> = self.options.iter().map(|o| &o.value).collect();
                vals.sort();
                vals.dedup();
                if vals.len() != self.options.len() {
                    return Err("option values must be unique".into());
                }
            }
            FieldKind::Number => {
                if let (Some(a), Some(b)) = (self.min, self.max) {
                    if a > b {
                        return Err("min is above max".into());
                    }
                }
            }
            FieldKind::Text => {
                if self.max_length.is_some_and(|n| n == 0 || n > 500) {
                    return Err("maxLength: 1 to 500".into());
                }
            }
            FieldKind::Toggle => {}
        }
        if let Some(d) = &self.default {
            self.coerce(d).map_err(|e| format!("default: {e}"))?;
        }
        Ok(())
    }

    /// The default value (the declared one, or the type's empty value).
    pub fn default_value(&self) -> Value {
        if let Some(d) = &self.default {
            if let Ok(v) = self.coerce(d) {
                return v;
            }
        }
        match self.kind {
            FieldKind::Toggle => json!(false),
            FieldKind::Choice => json!(self.options.first().map(|o| o.value.clone()).unwrap_or_default()),
            FieldKind::Text => json!(""),
            FieldKind::Number => json!(self.min.unwrap_or(0.0)),
        }
    }

    /// Checks (and normalises) a value for this field.
    pub fn coerce(&self, v: &Value) -> Result<Value, String> {
        match self.kind {
            FieldKind::Toggle => v.as_bool().map(|b| json!(b)).ok_or_else(|| "expected true / false".to_string()),
            FieldKind::Choice => {
                let s = v.as_str().ok_or("expected a string")?;
                if self.options.iter().any(|o| o.value == s) {
                    Ok(json!(s))
                } else {
                    Err("not one of the options".into())
                }
            }
            FieldKind::Text => {
                let s = v.as_str().ok_or("expected a string")?;
                let max = self.max_length.unwrap_or(200);
                if s.chars().count() > max || s.chars().any(|c| c.is_control()) {
                    return Err(format!("at most {max} characters"));
                }
                Ok(json!(s))
            }
            FieldKind::Number => {
                let n = v.as_f64().filter(|n| n.is_finite()).ok_or("expected a number")?;
                if self.min.is_some_and(|m| n < m) || self.max.is_some_and(|m| n > m) {
                    return Err("out of range".into());
                }
                Ok(json!(n))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(j: Value) -> SettingField {
        serde_json::from_value(j).unwrap()
    }

    #[test]
    fn toggle_choice_text_number() {
        let t = field(json!({"key":"a","type":"toggle","label":"A","default":true}));
        assert!(t.validate().is_ok());
        assert_eq!(t.default_value(), json!(true));
        assert!(t.coerce(&json!("yes")).is_err());

        let c = field(json!({"key":"c","type":"choice","label":"C","options":[{"value":"x","label":"X"},{"value":"y","label":{"ru":"Игрек"}}],"default":"y"}));
        assert!(c.validate().is_ok());
        assert_eq!(c.coerce(&json!("x")).unwrap(), json!("x"));
        assert!(c.coerce(&json!("z")).is_err());

        let s = field(json!({"key":"s","type":"text","label":"S","maxLength":5}));
        assert!(s.coerce(&json!("12345")).is_ok());
        assert!(s.coerce(&json!("123456")).is_err());
        assert!(s.coerce(&json!("a\nb")).is_err());

        let n = field(json!({"key":"n","type":"number","label":"N","min":1,"max":10,"default":3}));
        assert!(n.validate().is_ok());
        assert!(n.coerce(&json!(11)).is_err());
        assert!(n.coerce(&json!(0.5)).is_err());
        assert_eq!(n.coerce(&json!(4)).unwrap(), json!(4.0));
    }

    #[test]
    fn invalid_declarations() {
        assert!(field(json!({"key":"Bad Key","type":"toggle","label":"A"})).validate().is_err());
        assert!(field(json!({"key":"c","type":"choice","label":"C","options":[]})).validate().is_err());
        assert!(field(json!({"key":"c","type":"choice","label":"C","options":[{"value":"x","label":"X"},{"value":"x","label":"Y"}]})).validate().is_err());
        assert!(field(json!({"key":"n","type":"number","label":"N","min":5,"max":1})).validate().is_err());
        assert!(field(json!({"key":"n","type":"number","label":"N","min":1,"max":5,"default":9})).validate().is_err());
        assert!(serde_json::from_value::<SettingField>(json!({"key":"a","type":"html","label":"A"})).is_err());
        assert!(serde_json::from_value::<SettingField>(json!({"key":"a","type":"toggle","label":"A","html":"<b>"})).is_err());
    }
}
