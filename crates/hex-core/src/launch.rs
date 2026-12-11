use serde::{Deserialize, Serialize};

/// A command described as data. Sources produce it; only the store's launch service executes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LaunchCmd {
    /// Open a protocol URI via the shell, e.g. `steam://rungameid/578080`.
    Uri { uri: String },
    /// Spawn an executable directly.
    #[serde(rename_all = "camelCase")]
    Exe {
        exe: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        cwd: Option<String>,
    },
}

impl LaunchCmd {
    pub fn uri(uri: impl Into<String>) -> Self {
        LaunchCmd::Uri { uri: uri.into() }
    }
    pub fn exe(exe: impl Into<String>, args: Vec<String>) -> Self {
        LaunchCmd::Exe { exe: exe.into(), args, cwd: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_shape() {
        let j = serde_json::to_value(LaunchCmd::uri("steam://rungameid/1")).unwrap();
        assert_eq!(j, serde_json::json!({"kind":"uri","uri":"steam://rungameid/1"}));
        let j = serde_json::to_value(LaunchCmd::Exe {
            exe: "a.exe".into(),
            args: vec!["-x".into()],
            cwd: Some("C:\\g".into()),
        })
        .unwrap();
        assert_eq!(j["kind"], "exe");
        assert_eq!(j["cwd"], "C:\\g");
    }

    #[test]
    fn exe_defaults() {
        let c: LaunchCmd = serde_json::from_str(r#"{"kind":"exe","exe":"x.exe"}"#).unwrap();
        assert_eq!(c, LaunchCmd::exe("x.exe", vec![]));
    }
}
