use std::sync::Arc;

use iam_contracts::auth::jwt::verifier::JwtVerifier;

use crate::{
    application::{publish::service::PublishService, retry::service::RetryService},
    config::Config,
    platform::projection_store::ProjectionStore,
};

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub projections: Arc<ProjectionStore>,
    pub jwt_verifier: Arc<JwtVerifier>,
    pub publish_service: Arc<PublishService>,
    pub retry_service: Arc<RetryService>,
}
