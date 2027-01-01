use crate::serde_helper::deserialize_bool_or_string;
use chrono::Utc;
use serde::{Deserialize, Deserializer, Serialize};
use sqlx::prelude::{FromRow, Type};

use std::{collections::HashMap, fmt::Display, str::FromStr};

pub fn deserialize_num_or_string<'de, D, T>(deserializer: D) -> Result<T, D::Error>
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

pub fn deserialize_headers<'de, D>(deserializer: D) -> Result<HashMap<String, String>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum MapOrString {
        Map(HashMap<String, String>),
        Str(String),
    }

    match MapOrString::deserialize(deserializer)? {
        MapOrString::Map(m) => Ok(m),
        MapOrString::Str(s) if s.trim().is_empty() => Ok(HashMap::new()),
        MapOrString::Str(s) => serde_json::from_str(&s).map_err(serde::de::Error::custom),
    }
}

fn default_max_attempts() -> u64 {
    3
}
fn default_retry_delay_ms() -> u64 {
    200
}
pub fn default_max_parallel_requests() -> u64 {
    100
}
pub fn default_cb_failure_threshold() -> u64 {
    20
}
pub fn default_cb_open_duration_ms() -> u64 {
    30_000
}
pub fn default_cb_half_open_max_requests() -> u64 {
    1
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
    #[serde(deserialize_with = "deserialize_bool_or_string")]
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
    #[serde(default, deserialize_with = "deserialize_headers")]
    pub headers: HashMap<String, String>,
    /// Max in-flight requests to this destination, per worker process
    #[serde(
        default = "default_max_parallel_requests",
        deserialize_with = "deserialize_num_or_string"
    )]
    pub max_parallel_requests: u64,
    /// Consecutive failures before the circuit opens (0 = disabled)
    #[serde(
        default = "default_cb_failure_threshold",
        deserialize_with = "deserialize_num_or_string"
    )]
    pub cb_failure_threshold: u64,
    /// How long the circuit stays open before probing
    #[serde(
        default = "default_cb_open_duration_ms",
        deserialize_with = "deserialize_num_or_string"
    )]
    pub cb_open_duration_ms: u64,
    /// Probe requests allowed while half-open
    #[serde(
        default = "default_cb_half_open_max_requests",
        deserialize_with = "deserialize_num_or_string"
    )]
    pub cb_half_open_max_requests: u64,
    pub created_by: String,
    pub last_updated_by: String,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}
