use calvik_adapters::providers::LiveCarrierRegistry;
use calvik_core::crypto::KekKeyring;
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{oneshot, Mutex, RwLock};
use tokio::task::JoinHandle;
use uuid::Uuid;

pub struct CapturedRtpAudio {
    pub packets_received: usize,
    pub pcm_samples: Vec<i16>,
}

pub struct ActiveRtpCapture {
    pub stop_tx: Option<oneshot::Sender<()>>,
    pub join_handle: JoinHandle<CapturedRtpAudio>,
    pub local_rtp_port: u16,
    pub remote_rtp_addr: Option<String>,
}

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
    pub calvik_env: String,
    pub enable_mock_providers: bool,
    pub operator_secret: Option<String>,
    pub payment_webhook_secret: Option<String>,
    pub carrier_webhook_secret: Option<String>,
    pub mock_webhook_secret: String,
    pub adapters: Arc<LiveCarrierRegistry>,
    pub rtp_captures: Arc<Mutex<HashMap<Uuid, ActiveRtpCapture>>>,
}

impl AppState {
    pub fn is_production(&self) -> bool {
        self.calvik_env.eq_ignore_ascii_case("production")
    }

    pub fn mock_allowed(&self) -> bool {
        !self.is_production() && self.enable_mock_providers
    }

    pub async fn try_connect_redis(redis_url: &str) -> Option<redis::aio::ConnectionManager> {
        let client = redis::Client::open(redis_url).ok()?;
        redis::aio::ConnectionManager::new(client).await.ok()
    }

    pub async fn try_connect_nats(nats_url: &str) -> Option<async_nats::Client> {
        connect_nats_url(nats_url).await.ok()
    }
}

pub async fn connect_nats_url(
    nats_url: &str,
) -> Result<async_nats::Client, async_nats::ConnectError> {
    let target = calvik_core::security::parse_nats_target(nats_url);
    if let Some((user, pass)) = target.user_pass {
        return async_nats::ConnectOptions::with_user_and_password(user, pass)
            .connect(&target.server_url)
            .await;
    }
    if let Some(tok) = target.token {
        return async_nats::ConnectOptions::with_token(tok)
            .connect(&target.server_url)
            .await;
    }
    async_nats::connect(&target.server_url).await
}
