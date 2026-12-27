use thiserror::Error;

#[derive(Debug, Error)]
pub enum GameError {
    #[error("no client download exists for version {0}")]
    NoClientDownload(String),

    #[error("failed to resolve library artifact path for {0}")]
    LibraryPath(String),

    #[error("download hash mismatch for {path}: expected {expected}, got {actual}")]
    HashMismatch {
        path: String,
        expected: String,
        actual: String,
    },

    #[error("this instance has no Java that fits")]
    MissingJavaVersion,

    #[error("forge processor failed: {0}")]
    ProcessorFailed(String),

    #[error("processor main class not found for {0}")]
    ProcessorMainClass(String),

    #[error("instance {0} is open already")]
    AlreadyRunning(i64),

    #[error("another instance ({0}) is open in the same folder")]
    DirectoryInUse(i64),

    #[error(
        "{0} is open in the shared folder. Close it first"
    )]
    SharedDirectoryBusy(String),

    #[error("this instance is being reset or copied. Play it when that's done")]
    Resetting,

    #[error(
        "the problem finder is changing this instance's mods. Press Play again when that's done"
    )]
    Diagnosing,

    #[error(
        "the last reset stopped halfway. Run Reset instance again in its settings, then play it"
    )]
    ResetUnfinished,

    #[error("this instance is syncing from the shared folder. Play it when that's done")]
    Syncing,

    #[error("{0} is syncing from the shared folder. Press Play again when that's done")]
    SharedDirectorySyncing(String),

    #[error(
        "the shared folder {0} is missing; pick a folder for this instance in its settings before launching"
    )]
    SharedFolderMissing(String),

    #[error(
        "couldn't copy {0} into this instance's mods folder; check free disk space or turn off Copy Mod Files in its settings"
    )]
    ModCopyFailed(String),

    #[error(
        "couldn't put {0} into this instance's mods folder; something may be locking it (antivirus, or another copy of the game). Close the game, allow the Snowball Client folder in your antivirus, and try again"
    )]
    ModLinkFailed(String),

    #[error("Minecraft didn't start: {0}")]
    Spawn(String),

    #[error(
        "the wrapper command '{program}' could not be started: {reason}. Check the Wrapper Command setting."
    )]
    WrapperSpawn { program: String, reason: String },

    #[error("play this version once, then you can change this")]
    OptionsOutdated,

    #[error("the game isn't running")]
    NotRunning,

    #[error("this Java installation has no jcmd; use a full JDK to take thread dumps")]
    JcmdMissing,

    #[error("thread dump failed: {0}")]
    ThreadDump(String),
}

impl GameError {
    pub(crate) fn wrapper_spawn(program: &str, err: &std::io::Error) -> Self {
        let reason = match err.kind() {
            std::io::ErrorKind::NotFound => "command not found".to_string(),
            std::io::ErrorKind::PermissionDenied => {
                "insufficient permissions or file is not an executable".to_string()
            }
            _ => err.to_string(),
        };

        Self::WrapperSpawn {
            program: program.to_string(),
            reason,
        }
    }
}
