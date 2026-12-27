use std::sync::atomic::{AtomicBool, Ordering};

use freya::prelude::*;
use oneclient_core::snowball::chat::{self, ChatSnapshot, ChatStatus};

use super::{try_default_account, use_current_account, use_dispatch};

/// Whether a page asked for the room, so that looking up a rank does not close it again
static WANTED: AtomicBool = AtomicBool::new(false);

/// The chat room as it is now, kept up to date while the component is on screen
pub fn use_chat_room() -> State<ChatSnapshot> {
    let snapshot = use_state(|| chat::room().snapshot());
    use_hook(move || {
        let mut updates = chat::room().subscribe();
        let mut snapshot = snapshot;
        spawn(async move {
            while updates.changed().await.is_ok() {
                let next = updates.borrow_and_update().clone();
                snapshot.set_if_modified(next);
            }
        });
    });
    snapshot
}

pub fn join_chat() {
    WANTED.store(true, Ordering::Relaxed);
    if let Ok(state) = crate::launcher::state() {
        chat::room().join(state);
    }
}

/// Tries again straight away instead of waiting for the next automatic attempt
pub fn rejoin_chat() {
    WANTED.store(true, Ordering::Relaxed);
    if let Ok(state) = crate::launcher::state() {
        chat::room().rejoin(state);
    }
}

/// Whether the signed-in account has staff tools. Only the chat server knows, so an account it was
/// never asked about joins once, and staff join at every start
pub fn use_staff_tools() -> State<bool> {
    let dispatch = use_dispatch();
    let account = try_default_account(&use_current_account())
        .filter(|account| !account.is_offline() && !account.needs_sign_in())
        .map(|account| account.id);
    let tools = use_state(|| chat::room().snapshot().admin.has_tools());

    use_side_effect_with_deps(&account, {
        let dispatch = dispatch.clone();
        move |account| {
            if let Some(account) = *account
                && dispatch.has_staff_tools(account) != Some(false)
                && let Ok(state) = crate::launcher::state()
            {
                chat::room().join(state);
            }
        }
    });
    use_hook(move || {
        let mut updates = chat::room().subscribe();
        let mut tools = tools;
        spawn(async move {
            loop {
                let (status, desk) = {
                    let room = updates.borrow_and_update();
                    (room.status.clone(), room.admin.clone())
                };
                tools.set_if_modified(desk.has_tools());
                if let Some(account) = desk.account
                    && !desk.permissions.is_empty()
                    && status == ChatStatus::Online
                {
                    dispatch.remember_staff_tools(account, desk.has_tools());
                    if !desk.has_tools() && !WANTED.load(Ordering::Relaxed) {
                        chat::room().leave();
                    }
                }
                if updates.changed().await.is_err() {
                    break;
                }
            }
        });
    });
    tools
}
