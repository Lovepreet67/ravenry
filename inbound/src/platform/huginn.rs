use iam_contracts::destination_delivery::DeliveryRequest;
use reqwest::header;
use uuid::Uuid;

use crate::config::huginn::HuginnConfig;

pub struct HugginService {
    base_url: String,
}
impl HugginService {
    pub fn new(config: &HuginnConfig) -> Self {
        Self {
            base_url: config.base_url.clone(),
        }
    }

    pub async fn get_delivery_by_id(
        &self,
        token: &str,
        tenant_id: &Uuid,
        delivery_id: &Uuid,
    ) -> anyhow::Result<Option<DeliveryRequest>> {
        let url = format!(
            "{}/tenant/{}/deleveries/{}",
            self.base_url, tenant_id, delivery_id
        );
        let result: Option<DeliveryRequest> = reqwest::Client::new()
            .get(url)
            .header(header::AUTHORIZATION, token)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(result)
    }
}
