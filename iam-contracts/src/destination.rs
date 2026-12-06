use chrono::Utc;
use serde::{Deserialize, Deserializer, Serialize};
use sqlx::prelude::{FromRow, Type};

use std::{collections::HashMap, fmt::Display, str::FromStr};

fn deserialize_num_or_string<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: FromStr + Deserialize<'de>,
    T::Err: Display,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum NumOrString<T> {
        Num(T),
        Str(String),
    }

    match NumOrString::<T>::deserialize(deserializer)? {
        NumOrString::Num(val) => Ok(val),
        NumOrString::Str(s) => s.parse::<T>().map_err(serde::de::Error::custom),
    }
}

fn default_max_attempts() -> u64 {
    3
}
fn default_retry_delay_ms() -> u64 {
    200
}

#[derive(Deserialize, Debug, Serialize, Type, Clone, Copy)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "destination_kind", rename_all = "snake_case")]
pub enum DestinationType {
    Http,
}

#[derive(Debug, Clone, Deserialize, Serialize, FromRow)]
pub struct Destination {
    pub id: uuid::Uuid,
    pub name: String,
    pub description: Option<String>,
    pub kind: DestinationType,
    pub is_active: bool,
    pub tenant_id: uuid::Uuid,
    pub url: String,
    #[serde(deserialize_with = "deserialize_num_or_string")]
    pub timeout: u64,
    #[serde(
        default = "default_max_attempts",
        deserialize_with = "deserialize_num_or_string"
    )]
    pub max_attempts: u64,
    #[serde(
        default = "default_retry_delay_ms",
        deserialize_with = "deserialize_num_or_string"
    )]
    pub retry_delay_ms: u64,
    #[sqlx(json)]
    pub headers: HashMap<String, String>,
    pub created_by: String,
    pub last_updated_by: String,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}
