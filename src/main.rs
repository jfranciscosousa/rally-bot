mod calendar;
mod commands;
mod config;
mod db;
mod health;
mod homepage;
mod interactions;
mod render;
mod scheduler;
mod timeparse;

use std::{
    env,
    net::Ipv4Addr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context as _, bail};
use serenity::{
    all::{ClientBuilder, FullEvent, GatewayIntents, Interaction},
    gateway::{ConnectionStage, ShardStageUpdateEvent},
    prelude::EventHandler,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

use config::Config;
use interactions::retry::RetryCache;

pub type Error = anyhow::Error;
pub type CommandContext<'a> = poise::ApplicationContext<'a, Data, Error>;

pub struct Data {
    pub pool: PgPool,
    pub retry_cache: RetryCache,
    pub gateway_connected: Arc<AtomicBool>,
}

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("{error:#}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Error> {
    let mut args = env::args_os().skip(1);
    match args.next() {
        Some(arg) if arg == "healthcheck" && args.next().is_none() => {
            return health::check(config::health_port_from_env()?).await;
        }
        Some(_) => bail!("Usage: rally-bot [healthcheck]"),
        None => {}
    }

    let config = Config::from_env().context("Invalid configuration")?;
    let filter = EnvFilter::try_new(&config.rust_log).context("Invalid RUST_LOG")?;
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stdout)
        .json()
        .try_init()
        .map_err(Error::msg)?;

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await
        .context("Connect to Postgres")?;
    sqlx::migrate!()
        .run(&pool)
        .await
        .context("Run migrations")?;

    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, config.health_port))
        .await
        .context("Bind the health port")?;
    let gateway_connected = Arc::new(AtomicBool::new(false));
    let http = serenity::http::Http::new(&config.discord_token);
    let data = Data {
        pool: pool.clone(),
        retry_cache: RetryCache::default(),
        gateway_connected: Arc::clone(&gateway_connected),
    };

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: vec![
                commands::settings::settings(),
                commands::event::event(),
                commands::events::events(),
                calendar::add_to_calendar(),
            ],
            initialize_owners: false,
            event_handler: |framework, event| Box::pin(handle_event(framework, event)),
            ..Default::default()
        })
        .setup(move |_, _, _| Box::pin(async move { Ok(data) }))
        .build();

    let application = http
        .get_current_application_info()
        .await
        .context("Get the Discord application")?;
    let application_id = application.id;
    http.set_application_id(application_id);
    poise::builtins::register_globally(&http, &framework.options().commands)
        .await
        .context("Register global commands")?;

    let mut client = ClientBuilder::new_with_http(http, GatewayIntents::GUILDS)
        .framework(framework)
        .event_handler(GatewayStatus(Arc::clone(&gateway_connected)))
        .await
        .context("Build the Discord client")?;

    let health_pool = pool.clone();
    let health_task = tokio::spawn(async move {
        if let Err(error) =
            health::serve(listener, health_pool, gateway_connected, application_id).await
        {
            tracing::error!(%error, "Web server stopped");
        }
    });
    let scheduler_task = tokio::spawn(scheduler::run(pool, Arc::clone(&client.http)));

    let result = client.start().await;
    health_task.abort();
    scheduler_task.abort();
    result.context("Run the Discord client")
}

async fn handle_event(
    framework: poise::FrameworkContext<'_, Data, Error>,
    event: &FullEvent,
) -> Result<(), Error> {
    if let FullEvent::InteractionCreate {
        interaction: Interaction::Component(interaction),
    } = event
        && interaction.guild_id.is_some()
    {
        interactions::route(framework.serenity_context, framework.user_data, interaction).await?;
    }
    Ok(())
}

struct GatewayStatus(Arc<AtomicBool>);

#[serenity::async_trait]
impl EventHandler for GatewayStatus {
    async fn shard_stage_update(&self, _: serenity::all::Context, event: ShardStageUpdateEvent) {
        self.0
            .store(event.new == ConnectionStage::Connected, Ordering::Relaxed);
    }
}
