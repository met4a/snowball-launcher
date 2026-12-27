use thiserror::Error;

use crate::stage::ClusterStage;
use oneclient_common::domain::GameLoader;

pub type ClusterResult<T> = Result<T, ClusterError>;

#[derive(Debug, Error)]
pub enum ClusterError {
    #[error(transparent)]
    Io(#[from] polyio::IOError),

    #[error(transparent)]
    StdIo(#[from] std::io::Error),

    #[error(transparent)]
    Db(#[from] oneclient_db::DbError),

    #[error("Database execution failed: {0}")]
    Sql(#[from] sqlx::Error),

    #[error(transparent)]
    Paths(#[from] oneclient_common::PathsError),

    #[error("Unable to parse JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("invalid settings profile: {reason}")]
    InvalidProfile { reason: String },

    #[error("{0} isn't a Minecraft version")]
    InvalidVersion(String),

    #[error(transparent)]
    Logs(#[from] crate::logs::LogsError),

    #[error(transparent)]
    Screenshots(#[from] crate::screenshots::ScreenshotsError),

    #[error(transparent)]
    Worlds(#[from] crate::worlds::WorldsError),

    #[error(transparent)]
    Request(#[from] oneclient_net::RequestError),

    #[error("instance {0} is gone")]
    NotFound(i64),

    #[error("the folder of this instance is gone: {0}")]
    FolderNotFound(String),

    #[error("this instance is busy ({0})")]
    Busy(ClusterStage),

    #[error("this instance has no Java that fits")]
    MissingJavaVersion,

    #[error("{0} doesn't exist for {1}")]
    MismatchedLoader(GameLoader, GameLoader),

    #[error("setting profile '{0}' not found")]
    ProfileNotFound(String),

    #[error("cluster has no settings profile assigned")]
    NoProfile,

    #[error("instance {0} is open already")]
    AlreadyRunning(i64),

    #[error("this name has no letters or numbers")]
    EmptyName,

    #[error("invalid name: {0}")]
    InvalidName(crate::naming::NameProblem),

    #[error("unknown loader id {0} in database")]
    InvalidLoader(i64),

    #[error("unknown stage id {0} in database")]
    InvalidStage(i64),

    #[error("unknown cluster kind id {0} in database")]
    InvalidKind(i64),

    #[error("instance {0} always has its own game folder")]
    DedicatedRequired(i64),

    #[error("{0} already uses that folder, so there is nothing to sync.")]
    SameFolder(String),

    #[error("There are still instances in {0}. Give them another folder first.")]
    SharedGroupInUse(String),

    #[error("You already have a shared folder called {0}.")]
    SharedGroupExists(String),

    #[error("There is no shared folder called {0}.")]
    SharedGroupMissing(String),

    #[error("The name needs at least one letter or number.")]
    InvalidSharedGroupName,

    #[error("{0} is taken by the launcher. Pick another name.")]
    ReservedSharedGroupName(String),
}
