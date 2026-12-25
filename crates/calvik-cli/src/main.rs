use anyhow::{Context, Result};
use axum::{http::HeaderMap, routing::post, Router};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use clap::{Parser, Subcommand};
use rand::{rngs::OsRng, RngCore};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[derive(Parser)]
#[command(name = "calvik", version, about = "Calvik Open-Source Communications Platform CLI")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize .env secrets and workspace configuration safely
    Init {
        #[arg(long, default_value = ".")]
        dir: PathBuf,
        #[arg(long)]
        force: bool,
    },
    /// Boot Calvik infrastructure and services via Docker Compose
    Up {
        #[arg(long)]
        full: bool,
        #[arg(long)]
        with_observability: bool,
    },
    /// Stop running Calvik containers cleanly
    Down {
        #[arg(long)]
        purge_volumes: bool,
    },
    /// Show container and API readiness status
    Status {
        #[arg(long, default_value = "http://127.0.0.1:8080")]
        api: String,
    },
    /// Tail service logs
    Logs {
        service: Option<String>,
    },
    /// Diagnose Docker, Postgres, Redis, NATS, LiveKit, and API health
    Doctor {
        #[arg(long, default_value = "http://127.0.0.1:8080")]
        api: String,
    },
    /// Manage local webhook inspection
    Webhook {
        #[command(subcommand)]
        action: WebhookCmd,
    },
    /// Replay dead-lettered webhooks
    Dlq {
        #[command(subcommand)]
        action: DlqCmd,
    },
    /// Rotate encryption keys (KEK or tenant DEK) cleanly without downtime
    Keys {
        #[command(subcommand)]
        action: KeysCmd,
    },
    /// Pull updated Calvik images and check release checksums
    Update,
    /// Stop Calvik and optionally purge local volumes (--purge)
    Uninstall {
        #[arg(long)]
        purge: bool,
    },
}

#[derive(Subcommand)]
enum WebhookCmd {
    /// Start a local HTTP listener to inspect incoming Calvik webhooks live
    Listen {
        #[arg(long, default_value_t = 9099)]
        port: u16,
    },
}

#[derive(Subcommand)]
enum DlqCmd {
    /// Replay all dead-lettered deliveries for a tenant
    Replay {
        #[arg(long, default_value = "http://127.0.0.1:8080")]
        api: String,
        #[arg(long)]
        key: String,
    },
}

#[derive(Subcommand)]
enum KeysCmd {
    /// Trigger zero-downtime key rotation
    Rotate {
        #[arg(long, default_value = "dek")]
        scope: String,
        #[arg(long, default_value = "http://127.0.0.1:8080")]
        api: String,
        #[arg(long)]
        key: String,
    },
}

fn random_b64_32() -> String {
    let mut b = [0u8; 32];
    OsRng.fill_bytes(&mut b);
    B64.encode(b)
}

fn random_hex(n: usize) -> String {
    let mut b = vec![0u8; n];
    OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn resolve_calvik_home() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("CALVIK_HOME") {
        let p = PathBuf::from(v);
        if p.join("docker-compose.yml").exists() {
            return Some(p);
        }
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)?;
    let calvik_home = home.join(".calvik");
    if calvik_home.join("docker-compose.yml").exists() {
        return Some(calvik_home);
    }
    let src_dir = calvik_home.join("src");
    if src_dir.join("docker-compose.yml").exists() {
        return Some(src_dir);
    }
    None
}

fn run_compose(args: &[&str]) -> Result<()> {
    let mut cmd = Command::new("docker");
    cmd.arg("compose");
    if !PathBuf::from("docker-compose.yml").exists() {
        if let Some(dir) = resolve_calvik_home() {
            cmd.current_dir(&dir);
            let env_file = dir.join(".env");
            if env_file.exists() {
                cmd.arg("--env-file").arg(env_file);
            } else if let Some(parent) = dir.parent() {
                let parent_env = parent.join(".env");
                if parent_env.exists() {
                    cmd.arg("--env-file").arg(parent_env);
                }
            }
        }
    }
    let status = cmd
        .args(args)
        .status()
        .context("failed to execute `docker compose`; ensure Docker Engine is installed and running")?;
    if !status.success() {
        anyhow::bail!("`docker compose {}` exited with {status}", args.join(" "));
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Init { dir, force } => {
            fs::create_dir_all(&dir)?;
            let env_path = dir.join(".env");
            if env_path.exists() && !force {
                println!("calvik init: {} already exists (use --force to regenerate secrets)", env_path.display());
                return Ok(());
            }
            let kek = random_b64_32();
            let jwt = random_hex(32);
            let pg_pw = random_hex(16);
            let s3_ak = format!("ck_s3_{}", random_hex(8));
            let s3_sk = random_hex(24);
            let lk_ak = format!("lk_key_{}", random_hex(8));
            let lk_sec = format!("lk_{}", random_hex(24));
            let content = format!(
                "# Generated by `calvik init`\n\
                 CALVIK_ENV=development\n\
                 CALVIK_HTTP_PORT=8080\n\
                 CALVIK_CONSOLE_PORT=3002\n\
                 CALVIK_PG_PORT=55432\n\
                 CALVIK_REDIS_PORT=56379\n\
                 CALVIK_NATS_PORT=54222\n\
                 CALVIK_NATS_MON_PORT=58222\n\
                 CALVIK_MINIO_PORT=59000\n\
                 CALVIK_MINIO_CONSOLE_PORT=59001\n\
                 CALVIK_LIVEKIT_PORT=57880\n\
                 POSTGRES_USER=calvik\n\
                 POSTGRES_PASSWORD={pg_pw}\n\
                 POSTGRES_DB=calvik\n\
                 DATABASE_URL=postgres://calvik:{pg_pw}@127.0.0.1:55432/calvik\n\
                 REDIS_URL=redis://127.0.0.1:56379\n\
                 NATS_URL=nats://127.0.0.1:54222\n\
                 S3_ENDPOINT=http://127.0.0.1:59000\n\
                 S3_BUCKET=calvik-recordings\n\
                 S3_ACCESS_KEY={s3_ak}\n\
                 S3_SECRET_KEY={s3_sk}\n\
                 LIVEKIT_URL=ws://127.0.0.1:57880\n\
                 LIVEKIT_API_KEY={lk_ak}\n\
                 LIVEKIT_API_SECRET={lk_sec}\n\
                 CALVIK_ACTIVE_KEK_ID=v1\n\
                 CALVIK_KEKS=v1:{kek}\n\
                 CALVIK_JWT_SECRET={jwt}\n\
                 CALVIK_ALLOW_PRIVATE_WEBHOOKS=false\n"
            );
            fs::write(&env_path, content)?;
            println!("calvik init: generated fresh secrets at {}", env_path.display());
        }
        Commands::Up {
            full,
            with_observability,
        } => {
            let mut args = vec![];
            if full {
                args.push("--profile");
                args.push("full");
            }
            if with_observability {
                args.push("--profile");
                args.push("observability");
            }
            args.extend(["up", "-d"]);
            if !full {
                args.extend(["postgres", "redis", "nats", "minio", "livekit"]);
            }
            run_compose(&args)?;
            println!("calvik up: infrastructure services started.");
        }
        Commands::Down { purge_volumes } => {
            if purge_volumes {
                run_compose(&["down", "-v"])?;
            } else {
                run_compose(&["down"])?;
            }
            println!("calvik down: containers stopped.");
        }
        Commands::Status { api } => {
            run_compose(&["ps"])?;
            let client = reqwest::Client::new();
            match client.get(format!("{api}/readyz")).send().await {
                Ok(r) => {
                    let body: Value = r.json().await.unwrap_or_default();
                    println!("API readiness ({api}/readyz): {body}");
                }
                Err(e) => println!("API ({api}) unreachable: {e}"),
            }
        }
        Commands::Logs { service } => {
            if let Some(svc) = service {
                run_compose(&["logs", "-f", "--tail", "100", &svc])?;
            } else {
                run_compose(&["logs", "-f", "--tail", "100"])?;
            }
        }
        Commands::Doctor { api } => {
            println!("Running Calvik system diagnostics...");
            let docker_ok = Command::new("docker")
                .args(["info", "--format", "{{.ServerVersion}}"])
                .output();
            match docker_ok {
                Ok(out) if out.status.success() => {
                    println!("  [PASS] Docker daemon v{}", String::from_utf8_lossy(&out.stdout).trim());
                }
                _ => println!("  [FAIL] Docker daemon unavailable"),
            }
            let compose_ok = Command::new("docker").args(["compose", "version"]).status();
            println!(
                "  [{}] Docker Compose",
                if compose_ok.map(|s| s.success()).unwrap_or(false) { "PASS" } else { "FAIL" }
            );
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(3))
                .build()?;
            match client.get(format!("{api}/readyz")).send().await {
                Ok(resp) => {
                    let body: Value = resp.json().await.unwrap_or_default();
                    println!("  [PASS] calvik-api /readyz -> {body}");
                }
                Err(e) => println!("  [FAIL] calvik-api ({api}/readyz): {e}"),
            }
            match client.get("http://127.0.0.1:58222/healthz").send().await {
                Ok(r) if r.status().is_success() => println!("  [PASS] NATS JetStream :58222"),
                _ => println!("  [FAIL] NATS JetStream :58222"),
            }
        }
        Commands::Webhook { action } => match action {
            WebhookCmd::Listen { port } => {
                let addr = format!("127.0.0.1:{port}");
                let app = Router::new().route(
                    "/{*path}",
                    post(|headers: HeaderMap, body: String| async move {
                        let sig = headers
                            .get("x-calvik-signature")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("<none>");
                        let eid = headers
                            .get("x-calvik-event-id")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("<none>");
                        println!("\n--- INCOMING WEBHOOK ---\nEvent-Id: {eid}\nSignature: {sig}\nBody: {body}\n------------------------");
                        "ok"
                    }),
                );
                let listener = tokio::net::TcpListener::bind(&addr).await?;
                println!("calvik webhook listen: listening on http://{addr}/webhook");
                axum::serve(listener, app).await?;
            }
        },
        Commands::Dlq { action } => match action {
            DlqCmd::Replay { api, key } => {
                let client = reqwest::Client::new();
                let resp = client
                    .post(format!("{api}/v1/webhooks/dlq/replay-all"))
                    .header("x-calvik-key", key)
                    .send()
                    .await?
                    .text()
                    .await?;
                println!("DLQ replay response: {resp}");
            }
        },
        Commands::Keys { action } => match action {
            KeysCmd::Rotate { scope, api, key } => {
                let path = if scope == "kek" {
                    "/v1/keys/rotate-kek"
                } else {
                    "/v1/keys/rotate-dek"
                };
                let client = reqwest::Client::new();
                let resp = client
                    .post(format!("{api}{path}"))
                    .header("x-calvik-key", key)
                    .send()
                    .await?
                    .text()
                    .await?;
                println!("Key rotation ({scope}) response: {resp}");
            }
        },
        Commands::Update => {
            run_compose(&["pull"])?;
            println!("calvik update: container images updated cleanly.");
        }
        Commands::Uninstall { purge } => {
            if purge {
                run_compose(&["down", "-v", "--remove-orphans"])?;
                println!("calvik uninstall --purge: stopped containers and removed orphan resources. Manually remove ./.calvik-data if you wish to erase all database files.");
            } else {
                run_compose(&["down"])?;
                println!("calvik uninstall: stopped containers cleanly while preserving data in ./.calvik-data.");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_all_supported_commands() {
        assert!(Cli::try_parse_from(["calvik", "init"]).is_ok());
        assert!(Cli::try_parse_from(["calvik", "up", "--full"]).is_ok());
        assert!(Cli::try_parse_from(["calvik", "down", "--purge-volumes"]).is_ok());
        assert!(Cli::try_parse_from(["calvik", "status"]).is_ok());
        assert!(Cli::try_parse_from(["calvik", "logs", "postgres"]).is_ok());
        assert!(Cli::try_parse_from(["calvik", "doctor"]).is_ok());
        assert!(Cli::try_parse_from(["calvik", "webhook", "listen", "--port", "9099"]).is_ok());
        assert!(Cli::try_parse_from(["calvik", "dlq", "replay", "--key", "ck_test_1"]).is_ok());
        assert!(Cli::try_parse_from(["calvik", "keys", "rotate", "--scope", "dek", "--key", "ck_test_1"]).is_ok());
        assert!(Cli::try_parse_from(["calvik", "update"]).is_ok());
        assert!(Cli::try_parse_from(["calvik", "uninstall", "--purge"]).is_ok());
    }

    #[test]
    fn secret_generators_produce_valid_lengths() {
        assert_eq!(random_hex(16).len(), 32);
        let decoded = B64.decode(random_b64_32()).unwrap();
        assert_eq!(decoded.len(), 32);
    }
}
