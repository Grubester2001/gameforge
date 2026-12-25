//! The games the player has marked as favorites, saved between sessions.

use std::collections::BTreeSet;

use gameforge_core::{CATALOG, GameId, GameInfo};
use serde::{Deserialize, Serialize};

use crate::stats::key;

/// Key under which favorites are stored.
const STORAGE_KEY: &str = "favorites";

/// The favorite games, keyed by the game's identifier name (such as "Chess") like the stats,
/// so saved files stay readable and survive games being added.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Favorites {
    games: BTreeSet<String>,
}

impl Favorites {
    /// Read the saved favorites, starting with none when none are saved or they are
    /// unreadable.
    ///
    /// # Arguments
    ///
    /// * `storage` - eframe's persistent storage, or `None` when persistence is unavailable.
    #[must_use]
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        storage
            .and_then(|storage| eframe::get_value(storage, STORAGE_KEY))
            .unwrap_or_default()
    }

    /// Write the favorites to persistent storage.
    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, STORAGE_KEY, self);
    }

    /// Whether game `id` is a favorite.
    #[must_use]
    pub fn contains(&self, id: GameId) -> bool {
        self.games.contains(&key(id))
    }

    /// Make game `id` a favorite, or stop it being one.
    pub fn toggle(&mut self, id: GameId) {
        let name = key(id);
        if !self.games.remove(&name) {
            self.games.insert(name);
        }
    }

    /// The favorite games, in catalog order.
    pub fn games(&self) -> impl Iterator<Item = &'static GameInfo> + '_ {
        CATALOG.iter().filter(|info| self.contains(info.id()))
    }

    /// How many games are favorites.
    #[must_use]
    pub fn len(&self) -> usize {
        self.games.len()
    }

    /// Whether no game is a favorite.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.games.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::tests::MemoryStorage;

    #[test]
    fn toggling_adds_then_removes_and_games_keep_catalog_order() {
        let mut favorites = Favorites::default();

        favorites.toggle(GameId::Snake);
        favorites.toggle(GameId::Chess);
        favorites.toggle(GameId::Hearts);
        favorites.toggle(GameId::Hearts);

        let ids: Vec<GameId> = favorites.games().map(GameInfo::id).collect();
        assert_eq!(ids, [GameId::Chess, GameId::Snake]);
        assert!(favorites.contains(GameId::Chess) && !favorites.contains(GameId::Hearts));
        assert_eq!(favorites.len(), 2);
    }

    #[test]
    fn favorites_save_and_load() {
        let mut storage = MemoryStorage::default();
        let mut favorites = Favorites::default();
        favorites.toggle(GameId::Go);

        favorites.save(&mut storage);

        assert_eq!(Favorites::load(Some(&storage)), favorites);
        assert!(Favorites::load(None).is_empty());
    }
}
