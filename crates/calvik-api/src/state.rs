use calvik_adapters::providers::LiveCarrierRegistry;
use calvik_core::crypto::KekKeyring;
use sqlx::PgPool;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub redis: Arc<RwLock<Option<redis::aio::ConnectionManager>>>,
    pub redis_url: String,
    pub nats: Arc<RwLock<Option<async_nats::Client>>>,
    pub nats_url: String,
    pub keyring: Arc<RwLock<KekKeyring>>,
    pub jwt_secret: String,
    pub livekit_url: String,
    pub livekit_api_key: String,
    pub livekit_api_secret: String,
    pub allow_private_webhooks: bool,
    pub adapters: Arc<LiveCarrierRegistry>,
}

impl AppState {
    pub async fn try_connect_redis(redis_url: &str) -> Option<redis::aio::ConnectionManager> {
        let client = redis::Client::open(redis_url).ok()?;
        redis::aio::ConnectionManager::new(client).await.ok()
    }

    pub async fn try_connect_nats(nats_url: &str) -> Option<async_nats::Client> {
        async_nats::connect(nats_url).await.ok()
    }
}
