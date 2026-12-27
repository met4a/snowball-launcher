use freya::prelude::*;
use oneclient_core::snowball::chat::{self, ChatSnapshot};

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
    if let Ok(state) = crate::launcher::state() {
        chat::room().join(state);
    }
}

/// Tries again straight away instead of waiting for the next automatic attempt
pub fn rejoin_chat() {
    if let Ok(state) = crate::launcher::state() {
        chat::room().rejoin(state);
    }
}
