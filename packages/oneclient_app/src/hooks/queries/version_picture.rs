use std::io::Cursor;
use std::time::Duration;

use bytes::Bytes;
use freya::query::{Query, QueryCapability, UseQuery, use_query};
use image::imageops::FilterType;
use image::{ImageReader, imageops};

use crate::AppAssets;
use crate::launcher::off_ui_blocking;

/// Long enough that scrolling back and forth doesn't load the same pictures again
const KEPT_FOR: Duration = Duration::from_secs(3 * 60);

/// A picture from the launcher's own files, already the size it is drawn at
#[derive(Clone, PartialEq, Debug)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Four bytes a pixel, red first
    pub pixels: Bytes,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VersionPictureKeys {
    pub path: String,
    pub width: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VersionPictureQuery;

impl QueryCapability for VersionPictureQuery {
    type Ok = Picture;
    type Err = String;
    type Keys = VersionPictureKeys;

    async fn run(&self, keys: &Self::Keys) -> Result<Self::Ok, Self::Err> {
        let VersionPictureKeys { path, width } = keys.clone();
        off_ui_blocking(move || load(&path, width)).await
    }
}

fn load(path: &str, width: u32) -> Result<Picture, String> {
    let bytes = AppAssets::get_bytes(path).ok_or_else(|| format!("{path} is missing"))?;
    let full = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|err| err.to_string())?
        .decode()
        .map_err(|err| format!("{path}: {err}"))?
        .into_rgba8();

    let picture = if full.width() > width {
        let height = (u64::from(full.height()) * u64::from(width) / u64::from(full.width())) as u32;
        imageops::resize(&full, width, height.max(1), FilterType::Triangle)
    } else {
        full
    };
    Ok(Picture {
        width: picture.width(),
        height: picture.height(),
        pixels: picture.into_raw().into(),
    })
}

pub fn use_version_picture(path: &str, width: u32) -> UseQuery<VersionPictureQuery> {
    use_query(
        Query::new(
            VersionPictureKeys {
                path: path.to_string(),
                width,
            },
            VersionPictureQuery,
        )
        .stale_time(Duration::MAX)
        .clean_time(KEPT_FOR),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_shrink_to_the_width_they_are_drawn_at() {
        let picture = load("versions/placeholders/1.21.jpg", 300).unwrap();
        assert_eq!((picture.width, picture.height), (300, 400));
        assert_eq!(picture.pixels.len(), 300 * 400 * 4);
    }

    #[test]
    fn a_missing_picture_is_an_error_not_a_crash() {
        assert!(load("versions/nothing.jpg", 300).is_err());
    }
}
