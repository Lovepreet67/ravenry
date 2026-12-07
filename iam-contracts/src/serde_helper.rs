use serde::{Deserialize, Deserializer};

pub fn deserialize_bool_or_string<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum BoolOrString {
        Bool(bool),
        Int(i64),
        Str(String),
    }

    match BoolOrString::deserialize(deserializer)? {
        BoolOrString::Bool(b) => Ok(b),
        BoolOrString::Int(0) => Ok(false),
        BoolOrString::Int(1) => Ok(true),
        BoolOrString::Int(n) => Err(serde::de::Error::custom(format!(
            "invalid integer for bool: {n}"
        ))),
        BoolOrString::Str(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "t" | "yes" => Ok(true),
            "false" | "0" | "f" | "no" | "" => Ok(false),
            other => Err(serde::de::Error::custom(format!(
                "invalid string for bool: {other:?}"
            ))),
        },
    }
}
