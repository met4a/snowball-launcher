use bytes::Bytes;
use freya::query::{QueriesStorage, Query, QueryCapability, UseQuery, use_query};
use oneclient_core::snowball::skins::{self, Skin, SkinError};
use oneclient_mc::MojangFullPlayerProfile;
use uuid::Uuid;

use super::player_profile::FetchPlayerProfileQuery;
use crate::launcher::off_ui;

#[derive(Clone, Debug, PartialEq)]
pub struct SkinCard {
    pub skin: Skin,
    pub picture: Bytes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SkinLibraryQuery;

impl QueryCapability for SkinLibraryQuery {
    type Ok = Vec<SkinCard>;
    type Err = SkinError;
    type Keys = ();

    async fn run(&self, (): &Self::Keys) -> Result<Self::Ok, Self::Err> {
        off_ui(async {
            let library = skins::library()?;
            skins::bring_over(library).await;
            let mut cards = Vec::new();
            for skin in library.list().await? {
                if let Ok(picture) = library.picture(&skin.id).await {
                    cards.push(SkinCard {
                        skin,
                        picture: picture.into(),
                    });
                }
            }
            Ok(cards)
        })
        .await
    }
}

/// What Mojang says the account wears. The worn skin joins the library on the way
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MinecraftLookQuery;

impl QueryCapability for MinecraftLookQuery {
    type Ok = Option<MojangFullPlayerProfile>;
    type Err = SkinError;
    type Keys = Option<Uuid>;

    async fn run(&self, account: &Self::Keys) -> Result<Self::Ok, Self::Err> {
        let Some(account) = *account else {
            return Ok(None);
        };
        let state = crate::launcher::state().map_err(|_| SkinError::Unreachable)?;
        let (look, kept) = off_ui(async move {
            let look = skins::profile(&state, account).await?;
            let kept = skins::keep_worn(&state, account).await;
            Ok::<_, SkinError>((look, kept))
        })
        .await?;
        match kept {
            Ok(Some(_)) => QueriesStorage::<SkinLibraryQuery>::invalidate_all().await,
            Ok(None) => {}
            Err(err) => tracing::warn!("could not keep the skin being worn: {err}"),
        }
        Ok(Some(look))
    }
}

pub fn use_skin_library() -> UseQuery<SkinLibraryQuery> {
    use_query(Query::new((), SkinLibraryQuery))
}

pub fn use_minecraft_look(account: Option<Uuid>) -> UseQuery<MinecraftLookQuery> {
    use_query(Query::new(account, MinecraftLookQuery))
}

pub async fn refresh_skins(look: bool) {
    QueriesStorage::<SkinLibraryQuery>::invalidate_all().await;
    if look {
        QueriesStorage::<MinecraftLookQuery>::invalidate_all().await;
        QueriesStorage::<FetchPlayerProfileQuery>::invalidate_all().await;
    }
}
