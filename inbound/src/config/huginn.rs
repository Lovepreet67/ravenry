use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct HuginnConfig {
    pub base_url: String,
    // in future we may use the api key
}
