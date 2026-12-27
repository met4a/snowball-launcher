use std::time::Duration;

use freya::query::{Query, QueryCapability, UseQuery, use_query};
use oneclient_core::LauncherError;
use oneclient_core::snowball::PlayerStats;

/// The server refreshes its counts about this often
const STATS_EVERY: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlayerStatsQuery;

impl QueryCapability for PlayerStatsQuery {
    type Ok = PlayerStats;
    type Err = LauncherError;
    type Keys = ();

    async fn run(&self, (): &Self::Keys) -> Result<Self::Ok, Self::Err> {
        let state = crate::launcher::state()?;
        oneclient_core::snowball::player_stats(&state).await
    }
}

pub fn use_player_stats() -> UseQuery<PlayerStatsQuery> {
    use_query(Query::new((), PlayerStatsQuery).interval_time(STATS_EVERY))
}
