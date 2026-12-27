use thiserror::Error;

use super::types::PackageBody;
use oneclient_common::domain::ProviderId;

#[derive(Debug, Error)]
pub enum PackageError {
    #[error("this version has no file to download")]
    NoPrimaryFile,
    #[error("this isn't a modpack")]
    NotModpack,
    #[error("this kind of modpack doesn't work here")]
    UnsupportedModpackFormat,
    #[error("missing API key for provider {0:?}")]
    MissingApiKey(ProviderId),
    #[error("unsupported package body type")]
    UnsupportedBody(PackageBody),
    #[error("this is made for another Minecraft version")]
    IncompatibleMcVersion,
    #[error("this is made for another mod loader")]
    IncompatibleLoader,
    #[error("instance {0} is gone")]
    ClusterNotFound(i64),
    #[error("this file is missing: {0}")]
    ArtifactMissing(String),
    #[error("the download is broken (expected {expected}, got {actual})")]
    HashMismatch { expected: String, actual: String },
    #[error("provider {0:?} does not support this operation")]
    UnsupportedProvider(ProviderId),
    #[error("package provider {0:?} is not registered")]
    ProviderNotRegistered(ProviderId),
    #[error("invalid local file: {0}")]
    InvalidLocalFile(String),
    #[error("no project named {0}")]
    NotFound(String),
    #[error("{0} names several CurseForge projects, pick one by id: {1}")]
    AmbiguousSlug(String, String),
    #[error("CurseForge only gives out {} on its website", .0.file_name)]
    ManualDownload(Box<crate::modpacks::BlockedFile>),
    #[error("Stop the problem finder before you change this instance's mods")]
    DiagnosticsRunning,
}

pub type PackageResult<T> = Result<T, PackageError>;
