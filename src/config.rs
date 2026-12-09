use std::{env, num::NonZeroU64};

use serenity::all::GuildId;
use thiserror::Error;

const DEFAULT_HEALTH_PORT: u16 = 8080;
const DEFAULT_RUST_LOG: &str = "info";

pub struct Config {
    pub discord_token: String,
    pub database_url: String,
    pub guild_id: GuildId,
    pub health_port: u16,
    pub rust_log: String,
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("{0} is required and must not be empty")]
    Missing(&'static str),
    #[error("{0} must be valid UTF-8")]
    NonUnicode(&'static str),
    #[error("{name} must be {expected}")]
    Invalid {
        name: &'static str,
        expected: &'static str,
    },
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Ok(Self {
            discord_token: required("DISCORD_TOKEN")?,
            database_url: required("DATABASE_URL")?,
            guild_id: GuildId::new(
                required("GUILD_ID")?
                    .parse::<NonZeroU64>()
                    .map_err(|_| ConfigError::Invalid {
                        name: "GUILD_ID",
                        expected: "a nonzero Discord guild ID",
                    })?
                    .get(),
            ),
            health_port: health_port_from_env()?,
            rust_log: optional("RUST_LOG")?.unwrap_or_else(|| DEFAULT_RUST_LOG.to_owned()),
        })
    }
}

/// Read the port without requiring bot credentials for the healthcheck command.
pub fn health_port_from_env() -> Result<u16, ConfigError> {
    match optional("HEALTH_PORT")? {
        Some(value) => value
            .parse::<std::num::NonZeroU16>()
            .map(std::num::NonZeroU16::get)
            .map_err(|_| ConfigError::Invalid {
                name: "HEALTH_PORT",
                expected: "a port number from 1 to 65535",
            }),
        None => Ok(DEFAULT_HEALTH_PORT),
    }
}

fn required(name: &'static str) -> Result<String, ConfigError> {
    optional(name)?
        .filter(|value| !value.trim().is_empty())
        .ok_or(ConfigError::Missing(name))
}

fn optional(name: &'static str) -> Result<Option<String>, ConfigError> {
    match env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => Err(ConfigError::NonUnicode(name)),
    }
}
