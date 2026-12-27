use oneclient_core::{LauncherResult, dev, logger};

#[tokio::main]
async fn main() -> LauncherResult<()> {
    logger::init_debug()?;
    let state = dev::initialize().await?;

    println!("Sign in with Microsoft in the window that opens...");
    let session = state.auth.begin_microsoft_login().await;
    let account = state.auth.finish_microsoft_login(session).await?;

    println!(
        "Signed in as {} ({})\n  token expires: {}",
        account.username, account.id, account.expires
    );
    println!(
        "Account saved to {}",
        oneclient_common::paths::auth_file()?.display()
    );

    Ok(())
}
