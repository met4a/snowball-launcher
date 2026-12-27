//! Construct [`AuthService`] in the composition layer and pass it down nothing
//! in here reaches for a global or a database
//! Accounts persist to `auth.json`, encrypted on Windows, with a second copy beside it

mod data;
mod diagnostics;
mod error;
mod msa;
mod offline;
mod previous;
mod service;
mod store;
mod vault;
mod window;

pub use data::{
    AccountKind, BrowserLogin, MinecraftAccount,
};
pub use diagnostics::{AuthErrorGuidance, AuthErrorSample, diagnose_auth_error, preview_samples};
pub use error::{AuthError, AuthResult, MinecraftAuthError, MinecraftAuthStep};
pub use msa::PendingBrowserLogin;
pub use offline::{offline_account, offline_uuid, validate_offline_username};
pub use service::{AuthService, MICROSOFT_LOGIN_PROGRESS};
pub use store::CredentialsStore;
pub use window::{SIGN_IN_WINDOW_ARG, SignInRequest};
