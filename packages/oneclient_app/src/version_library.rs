//! What the Versions page knows about each Minecraft update: its name, the colour its card glows,
//! and which picture stands behind it

use freya::prelude::Color;

use crate::AppAssets;
use crate::utils::version_sort_key;

/// The oldest version with a card
pub const OLDEST: &str = "1.8.9";

const ART: &str = "versions";
const PLACEHOLDERS: &str = "versions/placeholders";
const ART_EXTENSIONS: [&str; 3] = ["jpg", "jpeg", "png"];

#[derive(Debug, PartialEq)]
pub struct Update {
    /// The version that brought it, which also names its picture
    pub first: &'static str,
    pub name: &'static str,
    pub glow: Color,
}

const fn update(first: &'static str, name: &'static str, glow: (u8, u8, u8)) -> Update {
    Update {
        first,
        name,
        glow: Color::from_rgb(glow.0, glow.1, glow.2),
    }
}

/// Oldest first. A version belongs to the last update that isn't newer than it
pub const UPDATES: [Update; 26] = [
    update("1.8", "Bountiful Update", (74, 196, 196)),
    update("1.9", "Combat Update", (168, 122, 206)),
    update("1.10", "Frostburn Update", (240, 148, 92)),
    update("1.11", "Exploration Update", (206, 140, 116)),
    update("1.12", "World of Color Update", (240, 134, 200)),
    update("1.13", "Update Aquatic", (56, 158, 240)),
    update("1.14", "Village & Pillage", (248, 190, 104)),
    update("1.15", "Buzzy Bees", (252, 186, 52)),
    update("1.16", "Nether Update", (236, 74, 48)),
    update("1.17", "Caves & Cliffs: Part I", (160, 108, 236)),
    update("1.18", "Caves & Cliffs: Part II", (128, 180, 236)),
    update("1.19", "The Wild Update", (104, 188, 128)),
    update("1.20", "Trails & Tales", (248, 160, 196)),
    update("1.20.3", "Bats and Pots", (206, 122, 82)),
    update("1.20.5", "Armored Paws", (240, 160, 76)),
    update("1.21", "Tricky Trials", (96, 176, 196)),
    update("1.21.2", "Bundles of Bravery", (206, 142, 96)),
    update("1.21.4", "The Garden Awakens", (190, 200, 196)),
    update("1.21.5", "Spring to Life", (138, 214, 98)),
    update("1.21.6", "Chase the Skies", (110, 182, 250)),
    update("1.21.9", "The Copper Age", (228, 132, 86)),
    update("1.21.11", "Mounts of Mayhem", (240, 124, 66)),
    update("26.1", "Tiny Takeover", (250, 156, 190)),
    update("26.2", "Chaos Cubed", (238, 196, 62)),
    update("26.3", "Wilderness Bound", (242, 146, 88)),
    update("26.4", "Deep Freeze", (96, 196, 238)),
];

/// The glow of a version newer than this list
const NEW_GLOW: Color = Color::from_rgb(150, 190, 236);

/// The update a version belongs to, or `None` when it's newer than the list above
pub fn update_of(version: &str) -> Option<&'static Update> {
    let key = version_sort_key(version);
    let found = UPDATES
        .iter()
        .rev()
        .find(|update| version_sort_key(update.first) <= key)?;
    let first = version_sort_key(found.first);
    // Since 26.1 the second number names the update, so 26.9 is not a later 26.4
    let same_line = first.0 == key.0 && (key.0 < 26 || first.1 == key.1);
    same_line.then_some(found)
}

pub fn has_card(version: &str) -> bool {
    version_sort_key(version) >= version_sort_key(OLDEST)
}

pub fn glow_of(version: &str) -> Color {
    update_of(version).map_or(NEW_GLOW, |update| update.glow)
}

/// The picture behind a version: one made for exactly that version, then one for its update, then
/// the stand-in that ships with the launcher
pub fn art_of(version: &str) -> String {
    let first = update_of(version).map(|update| update.first);
    [Some(version), first]
        .into_iter()
        .flatten()
        .flat_map(|name| ART_EXTENSIONS.map(|extension| format!("{ART}/{name}.{extension}")))
        .find(|path| AppAssets::get(path).is_some())
        .unwrap_or_else(|| format!("{PLACEHOLDERS}/{}.jpg", first.unwrap_or("next")))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// The shape and least size `assets/versions/README.md` asks for
    const RATIO: f64 = 3. / 4.;
    const LEAST_HEIGHT: u32 = 800;

    fn name_of(version: &str) -> Option<&'static str> {
        update_of(version).map(|update| update.name)
    }

    #[test]
    fn versions_belong_to_the_update_before_them() {
        assert_eq!(name_of("1.8.9"), Some("Bountiful Update"));
        assert_eq!(name_of("1.12.2"), Some("World of Color Update"));
        assert_eq!(name_of("1.20.2"), Some("Trails & Tales"));
        assert_eq!(name_of("1.20.4"), Some("Bats and Pots"));
        assert_eq!(name_of("1.21.10"), Some("The Copper Age"));
        assert_eq!(name_of("26.1.2"), Some("Tiny Takeover"));
        assert_eq!(name_of("26.4.1"), Some("Deep Freeze"));
    }

    #[test]
    fn a_version_newer_than_the_list_has_no_name_yet() {
        assert_eq!(name_of("26.5"), None);
        assert_eq!(name_of("27.1"), None);
        assert_eq!(art_of("27.1"), "versions/placeholders/next.jpg");
    }

    #[test]
    fn cards_start_at_the_oldest_version_people_play() {
        assert!(has_card("1.8.9"));
        assert!(!has_card("1.8.8"));
        assert!(!has_card("1.7.10"));
        assert!(has_card("27.1"));
    }

    #[test]
    fn updates_are_listed_oldest_first() {
        assert!(UPDATES.is_sorted_by_key(|update| version_sort_key(update.first)));
    }

    #[test]
    fn every_update_has_a_stand_in_and_a_line_in_the_readme() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(ART);
        let readme = std::fs::read_to_string(folder.join("README.md")).unwrap();
        for update in &UPDATES {
            let stand_in = format!("{PLACEHOLDERS}/{}.jpg", update.first);
            assert!(AppAssets::get(&stand_in).is_some(), "{stand_in} is missing");
            let line = format!("| `{}.jpg` | {} |", update.first, update.name);
            assert!(readme.contains(&line), "the README has no line {line}");
        }
        assert!(AppAssets::get(&format!("{PLACEHOLDERS}/next.jpg")).is_some());
    }

    #[test]
    fn pictures_are_upright_and_large_enough() {
        for path in AppAssets::iter().filter(|path| path.starts_with(ART) && !path.ends_with(".md"))
        {
            let bytes = AppAssets::get_bytes(&path).unwrap();
            let (width, height) = image::ImageReader::new(std::io::Cursor::new(&bytes))
                .with_guessed_format()
                .unwrap()
                .into_dimensions()
                .unwrap_or_else(|err| panic!("{path} can't be read: {err}"));
            let ratio = f64::from(width) / f64::from(height);
            assert!(
                (ratio - RATIO).abs() < 0.01 && height >= LEAST_HEIGHT,
                "{path} is {width} x {height}, it should be 1200 x 1600"
            );
        }
    }
}
