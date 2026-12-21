//! PULL's storage: one SQLite file (WAL), plain SQL migrations, typed
//! queries. Callers never see sqlx types beyond `Store`.
#![forbid(unsafe_code)]

/// Dynamic SQL built only from this crate's constants (never from input:
/// values always go through `bind`).
macro_rules! q {
    ($($t:tt)*) => { sqlx::AssertSqlSafe(format!($($t)*)) };
}

mod api_keys;
mod beans;
mod care;
mod grinders;
mod brews;
mod curves;
mod devices;
mod equipment;
mod firmware;
mod hub_logs;
mod hub_runs;
mod images;
mod kettles;
mod machines;
mod oauth;
mod owner;
mod prep;
mod push;
mod signin;
mod sync;
mod trash;

use std::{path::Path, str::FromStr, time::Duration};

use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};

pub use beans::{Bean, BeanInput, BeanRow, LastBrew, Roaster};
pub use brews::{Brew, BrewDefaults, BrewEdit, BrewMode, BrewQuery, Created, NewBrew, NewFilterBrew, ShotQuery};
pub use devices::{Device, DeviceKind, Hub};
pub use equipment::{Brewer, Recipe, RecipeInput};
pub use firmware::{Channel, Release};
pub use api_keys::{ApiKey, Connector};
pub use hub_logs::HubLog;
pub use hub_runs::{HubRun, NewRun, RUN_NO_CLOCK_S, RUN_TTL, RUN_WINDOW_S};
pub use curves::{CurveFacts, CurveRow};
pub use images::{Image, NewImage};
pub use kettles::{KETTLE_KINDS, Kettle, KettleInput};
pub use machines::Machine;
pub use signin::{OidcIdentity, PasskeyRow};
pub use sync::Change;
pub use trash::{TRASH_TTL, Trashed};
pub use care::{CareAdded, CareEntry, NewCare};
pub use grinders::Grinder;
pub use prep::{PREP_MODES, PrepEntry, PrepStep, PrepTool, prep_label};
pub use push::PushSubscription;
pub use oauth::{ACCESS_TTL, CODE_TTL, OAuthClient, OAuthCode, OAuthGrant, REFRESH_TTL, TokenPair};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not found")]
    NotFound,
    #[error("{0}")]
    Conflict(String),
    #[error(transparent)]
    Invalid(#[from] pull_domain::Invalid),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error(transparent)]
    Migrate(#[from] sqlx::migrate::MigrateError),
}

#[derive(Clone, Debug)]
pub struct Store {
    pool: SqlitePool,
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl Store {
    /// Open (or create) the database and run the migrations.
    pub async fn open(path: &Path) -> Result<Store> {
        let opts = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new().max_connections(8).connect_with(opts).await?;
        sqlx::migrate!("./migrations").run(&pool).await?;
        Ok(Store { pool })
    }

    /// A fresh in-memory database (tests).
    pub async fn memory() -> Result<Store> {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
        let pool = SqlitePoolOptions::new().max_connections(1).connect_with(opts).await?;
        sqlx::migrate!("./migrations").run(&pool).await?;
        Ok(Store { pool })
    }

    /// A consistent copy of the database while it runs (`VACUUM INTO`).
    pub async fn backup_to(&self, path: &Path) -> Result<()> {
        sqlx::query("VACUUM INTO ?").bind(path.display().to_string()).execute(&self.pool).await?;
        Ok(())
    }

    pub(crate) async fn change(&self, entity: &str, id: &str, op: &str, device: Option<&str>) -> Result<()> {
        sqlx::query("INSERT INTO changes (entity, entity_id, op, device_id, at) VALUES (?, ?, ?, ?, ?)")
            .bind(entity)
            .bind(id)
            .bind(op)
            .bind(device)
            .bind(now())
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
