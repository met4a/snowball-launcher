use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

use crate::error::MinecraftAuthError;
use crate::msa::REDIRECT_URI;

/// Starts the launcher as nothing but the sign-in window
pub const SIGN_IN_WINDOW_ARG: &str = "--microsoft-login";

/// What the launcher tells the sign-in window, as one line of JSON on its standard input. The window
/// answers with the address Microsoft finished on, or with nothing if the player closed it
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignInRequest {
    pub url: String,
    pub redirect_uri: String,
    /// Where the page may keep its files while the window is open. Deleted afterwards, so no sign-in
    /// is left in it for the next person at this computer
    pub scratch_dir: PathBuf,
}

/// The page runs in a process of its own: a browser engine that hangs or crashes takes only its own
/// window with it, and dropping the returned future closes it
pub(crate) async fn prompt(url: &str) -> Result<Option<String>, MinecraftAuthError> {
    let failed = |err: std::io::Error| MinecraftAuthError::SignInWindow(err.to_string());

    let request = SignInRequest {
        url: url.to_string(),
        redirect_uri: REDIRECT_URI.to_string(),
        scratch_dir: std::env::temp_dir().join(format!("snowball-sign-in-{}", uuid::Uuid::new_v4())),
    };
    let _cleanup = Cleanup(request.scratch_dir.clone());

    let mut command = Command::new(launcher_exe().map_err(failed)?);
    command
        .arg(SIGN_IN_WINDOW_ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(failed)?;

    let mut line = serde_json::to_vec(&request)
        .map_err(|err| MinecraftAuthError::SignInWindow(err.to_string()))?;
    line.push(b'\n');
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(&line).await.map_err(failed)?;
    }

    let mut answer = String::new();
    let mut problem = String::new();
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    let (answered, _) = tokio::join!(
        async {
            match &mut stdout {
                Some(pipe) => pipe.read_to_string(&mut answer).await,
                None => Ok(0),
            }
        },
        async {
            match &mut stderr {
                Some(pipe) => pipe.read_to_string(&mut problem).await,
                None => Ok(0),
            }
        },
    );
    answered.map_err(failed)?;
    let status = child.wait().await.map_err(failed)?;

    if !status.success() {
        let problem = problem.trim();
        return Err(MinecraftAuthError::SignInWindow(if problem.is_empty() {
            status.to_string()
        } else {
            problem.to_string()
        }));
    }

    let answer = answer.trim();
    Ok((!answer.is_empty()).then(|| answer.to_string()))
}

/// `snowball`, the command line tool, has no windows of its own and borrows the launcher beside it
fn launcher_exe() -> std::io::Result<PathBuf> {
    let current = std::env::current_exe()?;
    let beside = current.with_file_name(format!("snowball_client{}", std::env::consts::EXE_SUFFIX));
    Ok(if beside.is_file() { beside } else { current })
}

struct Cleanup(PathBuf);

impl Drop for Cleanup {
    /// The browser engine lets go of its files a moment after its window closes
    fn drop(&mut self) {
        fn remove(dir: &Path) {
            for _ in 0..20 {
                if !dir.exists() || std::fs::remove_dir_all(dir).is_ok() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            tracing::warn!("the sign-in window's temporary files couldn't be deleted");
        }

        let dir = self.0.clone();
        std::thread::spawn(move || remove(&dir));
    }
}
