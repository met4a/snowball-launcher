use bytes::Bytes;
use freya::engine::prelude::{
    BlendMode, Canvas, ClipOp, Color4f, Colors, FilterMode, Gradient, Interpolation, Matrix,
    MipmapMode, Paint, SamplingOptions, Shader, SkColor, SkData, SkImage, SkPoint, SkRRect, SkRect,
    TileMode, shaders,
};
use skia_safe::canvas::SrcRectConstraint;
use skia_safe::sampling_options::CubicResampler;

use crate::theme::colors;

/// How much larger than the window the picture is drawn, so it has room to move with the pointer
const OVERSCAN: f32 = 1.10;
const FROST_WIDTH_PX: f32 = 200.;
const FROST_SIGMA: f32 = 5.;

/// The sharp picture takes up the top of the window beside the sidebar, at least this tall and
/// otherwise as tall as this shape makes it
const STAGE_MIN_PX: f32 = 450.;
const STAGE_SHAPE: f32 = 2.3;
/// How far down the stage it is whole. Below that it melts into the frosted one
const WHOLE_TO: f32 = 0.64;
const MELT_STEPS: usize = 8;
/// Its left side fades out over this much, above and below the sidebar
const HIDDEN_PX: f32 = 150.;

/// What shades the sharp picture so the words on it can be read whatever it shows
const SHADE: (u8, u8, u8) = (4, 8, 14);
/// How dark that is, as a share of the way down the stage
const SHADE_DOWN: [(f32, u8); 4] = [(0., 104), (0.28, 14), (0.55, 14), (1., 110)];
/// And from the left, as a share of its width
const SHADE_ACROSS: [(f32, u8); 2] = [(0., 146), (0.7, 0)];

/// A picture as the page's backdrop: sharp where a page shows it off, frosted everywhere else
#[derive(Clone)]
pub(super) struct Scene {
    sharp: SkImage,
    frost: SkImage,
}

impl Scene {
    pub fn decode(bytes: &Bytes) -> Option<Self> {
        let data = unsafe { SkData::new_bytes(bytes) };
        let sharp = SkImage::from_encoded(data)?;
        let sharp = sharp.make_raster_image(None, None).unwrap_or(sharp);
        let frost = frosted(&sharp)?;
        Some(Self { sharp, frost })
    }

    pub fn paint_frost(&self, canvas: &Canvas, size: (f32, f32), pan: (f32, f32), alpha: f32) {
        let mut paint = Paint::default();
        paint.set_alpha_f(alpha);
        canvas.draw_image_rect_with_sampling_options(
            &self.frost,
            Some((&crop(&self.frost, size, pan), SrcRectConstraint::Strict)),
            SkRect::new(0., 0., size.0, size.1),
            SamplingOptions::from(CubicResampler::mitchell()),
            &paint,
        );
    }

    /// The whole scene on the stage beside the sidebar. None of its edges show: it runs off the top
    /// and right of the window, and melts away below and to the left. The sidebar itself is left
    /// frosted, which looks like glass without blurring anything
    pub fn paint_sharp(
        &self,
        canvas: &Canvas,
        size: (f32, f32),
        sidebar: &SkRRect,
        pan: (f32, f32),
        alpha: f32,
    ) {
        let left = sidebar.rect().right - HIDDEN_PX;
        let width = size.0 - left;
        if width <= 0. {
            return;
        }
        let stage = SkRect::from_xywh(left, 0., width, (width / STAGE_SHAPE).max(STAGE_MIN_PX));
        let Some(shader) = self.melting(stage, pan) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_shader(shader);
        paint.set_alpha_f(alpha);
        let before = canvas.save();
        canvas.clip_rrect(sidebar, ClipOp::Difference, true);
        canvas.draw_rect(stage, &paint);
        canvas.restore_to_count(before);
    }

    /// Shaded and faded in the one draw, rather than on a layer of its own, so it stays cheap
    /// while it follows the pointer
    fn melting(&self, stage: SkRect, pan: (f32, f32)) -> Option<Shader> {
        let (width, height) = (stage.width(), stage.height());
        let from = crop(&self.sharp, (width, height), pan);
        let mut place = Matrix::translate((stage.left, stage.top));
        place.pre_scale((width / from.width(), height / from.height()), None);
        place.pre_translate((-from.left, -from.top));
        let picture = self.sharp.to_shader(
            (TileMode::Clamp, TileMode::Clamp),
            SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear),
            &place,
        )?;

        const DOWN: SkPoint = SkPoint::new(0., 1.);
        const ACROSS: SkPoint = SkPoint::new(1., 0.);
        let shade = |alpha: u8| SkColor::from_argb(alpha, SHADE.0, SHADE.1, SHADE.2);
        let down = gradient(
            DOWN,
            &SHADE_DOWN.map(|(at, alpha)| (at * height, shade(alpha))),
        )?;
        let across = gradient(
            ACROSS,
            &SHADE_ACROSS.map(|(at, alpha)| (stage.left + at * width, shade(alpha))),
        )?;
        let melt = gradient(DOWN, &fade(height * WHOLE_TO, height))?;
        let hide = gradient(ACROSS, &fade(stage.left + HIDDEN_PX, stage.left))?;

        let shaded = shaders::blend(BlendMode::SrcOver, picture, down);
        let shaded = shaders::blend(BlendMode::SrcOver, shaded, across);
        let melted = shaders::blend(BlendMode::DstIn, shaded, melt);
        Some(shaders::blend(BlendMode::DstIn, melted, hide))
    }
}

/// Darkens the frosted scene (or fades it, in a light theme) until text on it is easy to read
pub(super) fn paint_tint(canvas: &Canvas, (width, height): (f32, f32)) {
    let (top, bottom) = if colors::is_light() {
        (178, 212)
    } else {
        (142, 200)
    };
    let page = |alpha: u8| SkColor::from(colors::page().with_a(alpha));
    let mut paint = Paint::default();
    paint.set_shader(gradient(
        SkPoint::new(0., 1.),
        &[(0., page(top)), (height, page(bottom))],
    ));
    canvas.draw_rect(SkRect::new(0., 0., width, height), &paint);
}

/// How much is left between where something is whole and where it is gone. Eased at both ends,
/// since a straight fade shows as a line where it starts
fn fade(whole: f32, gone: f32) -> [(f32, SkColor); MELT_STEPS + 1] {
    let mut stops = std::array::from_fn(|step| {
        let along = step as f32 / MELT_STEPS as f32;
        let lost = along * along * (3. - 2. * along);
        (
            whole + (gone - whole) * along,
            SkColor::from_argb(((1. - lost) * 255.).round() as u8, 0, 0, 0),
        )
    });
    if gone < whole {
        stops.reverse();
    }
    stops
}

/// Stops are pixels along `direction` from the top left corner
fn gradient(direction: SkPoint, stops: &[(f32, SkColor)]) -> Option<Shader> {
    let first = stops.first()?.0;
    let last = stops.last()?.0;
    let length = (last - first).max(f32::EPSILON);
    let colors: Vec<Color4f> = stops.iter().map(|(_, color)| (*color).into()).collect();
    let offsets: Vec<f32> = stops.iter().map(|(at, _)| (at - first) / length).collect();
    let colors = Colors::new(&colors, Some(&offsets), TileMode::Clamp, None);
    shaders::linear_gradient(
        (direction * first, direction * last),
        &Gradient::new(colors, Interpolation::default()),
        None,
    )
}

/// The part of a picture that fills the window, moved a little towards where the pointer is
fn crop(image: &SkImage, (width, height): (f32, f32), (x, y): (f32, f32)) -> SkRect {
    const STRENGTH: f32 = 0.01;

    let (iw, ih) = (image.width() as f32, image.height() as f32);
    let window = width / height;
    let (cw, ch) = if iw / ih > window {
        (ih * window, ih)
    } else {
        (iw, iw / window)
    };
    let (cw, ch) = (cw / OVERSCAN, ch / OVERSCAN);
    let left = (iw - cw) * 0.5 - x * 0.5 * STRENGTH * cw;
    let top = (ih - ch) * 0.5 - y * 0.5 * STRENGTH * ch;
    SkRect::new(left, top, left + cw, top + ch)
}

/// The scene as it looks through frosted glass. It is blurred once, small, and stretched to the
/// window when it is drawn, so the blur costs nothing per frame
fn frosted(image: &SkImage) -> Option<SkImage> {
    let (iw, ih) = (image.width() as f32, image.height() as f32);
    if iw <= 0. || ih <= 0. {
        return None;
    }
    let (w, h) = (FROST_WIDTH_PX, (FROST_WIDTH_PX * ih / iw).max(1.));
    let mut surface = skia_safe::surfaces::raster_n32_premul((w as i32, h as i32))?;
    let mut paint = Paint::default();
    paint.set_image_filter(skia_safe::image_filters::blur(
        (FROST_SIGMA, FROST_SIGMA),
        TileMode::Clamp,
        None,
        None,
    ));
    surface.canvas().draw_image_rect_with_sampling_options(
        image,
        None,
        SkRect::new(0., 0., w, h),
        SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear),
        &paint,
    );
    Some(surface.image_snapshot())
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: (f32, f32) = (1280., 760.);
    const SIDEBAR: SkRect = SkRect {
        left: 10.,
        top: 10.,
        right: 222.,
        bottom: 750.,
    };

    /// A scene of one colour, painted over black
    fn painted(color: SkColor, alpha: f32) -> impl Fn(i32, i32) -> SkColor {
        let mut plain = skia_safe::surfaces::raster_n32_premul((64, 36)).unwrap();
        plain.canvas().clear(color);
        let plain = plain.image_snapshot();
        let scene = Scene {
            frost: plain.clone(),
            sharp: plain,
        };
        let mut window =
            skia_safe::surfaces::raster_n32_premul((WINDOW.0 as i32, WINDOW.1 as i32)).unwrap();
        window.canvas().clear(SkColor::BLACK);
        let sidebar = SkRRect::new_rect_xy(SIDEBAR, 18., 18.);
        scene.paint_sharp(window.canvas(), WINDOW, &sidebar, (0., 0.), alpha);
        let pixels = window.image_snapshot();
        move |x, y| pixels.peek_pixels().unwrap().get_color((x, y))
    }

    fn steepest(line: &[i32]) -> i32 {
        line.windows(2)
            .map(|pair| (pair[0] - pair[1]).abs())
            .max()
            .unwrap()
    }

    #[test]
    fn the_scene_melts_away_without_an_edge() {
        let at = painted(SkColor::WHITE, 1.);
        let down: Vec<i32> = (0..760).map(|y| i32::from(at(1000, y).r())).collect();
        assert!(
            down[190] > 235,
            "as bright as the picture where it is shown off"
        );
        assert_eq!(down[530], 0, "gone further down");
        assert!(steepest(&down) <= 4, "an edge shows: {}", steepest(&down));

        let across: Vec<i32> = (0..1280).map(|x| i32::from(at(x, 190).r())).collect();
        assert!(
            across[..222].iter().all(|light| *light == 0),
            "the sidebar stays frosted"
        );
        assert!(
            steepest(&across[223..]) <= 2,
            "an edge shows beside the sidebar"
        );
        let above: Vec<i32> = (0..1280).map(|x| i32::from(at(x, 4).r())).collect();
        assert!(steepest(&above) <= 4, "an edge shows above the sidebar");
    }

    #[test]
    fn it_can_be_faded_out_altogether() {
        assert_eq!(painted(SkColor::WHITE, 0.)(1000, 190), SkColor::BLACK);
    }

    #[test]
    fn white_words_can_be_read_on_a_bright_sky() {
        let at = painted(SkColor::from_rgb(192, 216, 255), 1.);
        let part = |v: u8| {
            let v = f32::from(v) / 255.;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        // Along the greeting, then along the instance's name. Both are large enough to need 3 to 1
        for (x, y) in [(260, 52), (520, 52), (260, 270), (480, 270)] {
            let color = at(x, y);
            let light =
                0.2126 * part(color.r()) + 0.7152 * part(color.g()) + 0.0722 * part(color.b());
            let contrast = 1.05 / (light + 0.05);
            assert!(contrast >= 3., "{contrast:.2} at {x}, {y}");
        }
    }

    #[test]
    fn the_crop_fills_the_window_without_stretching() {
        let image = skia_safe::surfaces::raster_n32_premul((1920, 1080))
            .unwrap()
            .image_snapshot();
        for size in [(1280., 760.), (900., 600.), (600., 1200.), (2560., 720.)] {
            for pan in [(0., 0.), (1., 1.), (-1., -1.)] {
                let part = crop(&image, size, pan);
                assert!((part.width() / part.height() - size.0 / size.1).abs() < 0.001);
                assert!(part.left >= 0. && part.top >= 0.);
                assert!(part.right <= 1920. && part.bottom <= 1080.);
            }
        }
    }
}
