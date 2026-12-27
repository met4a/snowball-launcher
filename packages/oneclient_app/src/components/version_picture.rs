use freya::elements::image::{AspectRatio, ImageCover, ImageHandle, image};
use freya::engine::prelude::{
    AlphaType, ColorType, ISize, ImageInfo, SkData, raster_from_data,
};
use freya::prelude::*;

use crate::hooks::{Picture, settled_or_loading, use_version_picture};
use crate::motion::use_arrival;

/// Widths are rounded up to this, so dragging the window's edge doesn't load every size on the way
const WIDTH_STEP: u32 = 80;

/// The picture of a Minecraft update, cropped to fill whatever holds it
#[derive(PartialEq)]
pub struct VersionPicture {
    pub path: String,
    /// How wide it is drawn, in logical pixels
    pub width: f32,
}

struct Shown {
    path: String,
    /// Where its pixels are, which tells one size of a picture from another
    at: usize,
    handle: ImageHandle,
}

impl Component for VersionPicture {
    fn render(&self) -> impl IntoElement {
        let scale = *Platform::get().current_window().scale_factor.read() as f32;
        let query = use_version_picture(&self.path, pixels_wide(self.width, scale));

        let mut shown = use_state(|| None::<Shown>);
        // A card in a list goes on to stand for another version, whose picture may not be here yet
        if shown.peek().as_ref().is_some_and(|it| it.path != self.path) {
            shown.set(None);
        }
        if let Some(picture) = settled_or_loading(&query) {
            let at = picture.pixels.as_ptr() as usize;
            if shown.peek().as_ref().is_none_or(|it| it.at != at)
                && let Some(handle) = handle(&picture)
            {
                shown.set(Some(Shown {
                    path: self.path.clone(),
                    at,
                    handle,
                }));
            }
        }
        let handle = shown.read().as_ref().map(|it| it.handle.clone());
        // A picture that is already loaded doesn't fade in again
        let opacity = use_arrival(&handle.is_some());

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .opacity(opacity)
            .maybe_child(handle.map(|handle| {
                image(handle)
                    .width(Size::fill())
                    .height(Size::fill())
                    .aspect_ratio(AspectRatio::Max)
                    .image_cover(ImageCover::Center)
            }))
    }
}

fn pixels_wide(width: f32, scale: f32) -> u32 {
    ((width * scale.max(1.)).ceil() as u32)
        .next_multiple_of(WIDTH_STEP)
        .max(WIDTH_STEP)
}

fn handle(picture: &Picture) -> Option<ImageHandle> {
    let size = ISize::new(picture.width as i32, picture.height as i32);
    let info = ImageInfo::new(size, ColorType::RGBA8888, AlphaType::Opaque, None);
    // The handle below keeps the pixels alive for as long as the image that points at them
    let data = unsafe { SkData::new_bytes(&picture.pixels) };
    let image = raster_from_data(&info, data, picture.width as usize * 4)?;
    Some(ImageHandle::new(image, picture.pixels.clone()))
}

#[cfg(test)]
mod tests {
    use super::pixels_wide;

    #[test]
    fn pictures_load_in_steps_and_never_smaller_than_drawn() {
        assert_eq!(pixels_wide(189., 1.), 240);
        assert_eq!(pixels_wide(189., 1.5), 320);
        assert_eq!(pixels_wide(0., 1.), 80);
    }
}
