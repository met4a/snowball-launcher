//! The player as a turnable figure, drawn from a skin picture with nothing but Skia
//!
//! A player is twelve boxes: six limbs and a slightly larger second layer over each. Every face is
//! a rectangle of the skin stretched onto four projected corners, painted from the back forwards

use bytes::Bytes;
use freya::engine::prelude::{SkData, SkImage, SkRect};
use freya::prelude::*;
use skia_safe::canvas::SrcRectConstraint;
use skia_safe::{Canvas, FilterMode, Matrix, MipmapMode, Paint, Point, SamplingOptions};

use crate::hooks::use_player_skin;

/// Everything is measured in skin pixels. A player is 32 of them tall
const CENTER_Y: f32 = 16.;
const VISIBLE_HEIGHT: f32 = 36.;
const CAMERA_DISTANCE: f32 = 88.;
const DRAG_SENSITIVITY: f32 = 0.01;
const PITCH_LIMIT: f32 = 1.2;
/// How far the scroll wheel may pull the camera out or push it in
const WHEEL_ZOOM_RANGE: (f32, f32) = (0.8, 2.5);
const WHEEL_ZOOM_SPEED: f32 = 0.002;
/// How far apart the limbs stand, so the figure doesn't look like a cut-out
const ARM_SWING: f32 = 0.16;
const LEG_SWING: f32 = 0.12;
const CAPE_LEAN: f32 = 0.13;
/// Faces overlap by a hair so smooth edges don't leave light lines between them
const SEAM_PX: f32 = 0.35;

#[derive(PartialEq, Clone)]
pub struct PlayerModel {
    uuid: String,
    width: Size,
    height: Size,
    yaw: f32,
    pitch: f32,
    skin: Option<(Bytes, bool)>,
    cape: Option<Bytes>,
    draggable: bool,
}

impl PlayerModel {
    pub fn new(uuid: impl Into<String>) -> Self {
        Self {
            uuid: uuid.into(),
            width: Size::fill(),
            height: Size::fill(),
            yaw: 0.45,
            pitch: 0.12,
            skin: None,
            cape: None,
            draggable: true,
        }
    }

    /// The picture and whether its arms are slim. Without one the account's own skin is worn
    pub fn skin(mut self, skin: Option<(Bytes, bool)>) -> Self {
        self.skin = skin;
        self
    }

    pub fn cape(mut self, cape: Option<Bytes>) -> Self {
        self.cape = cape;
        self
    }

    pub fn draggable(mut self, draggable: bool) -> Self {
        self.draggable = draggable;
        self
    }

    pub fn width(mut self, width: Size) -> Self {
        self.width = width;
        self
    }

    pub fn height(mut self, height: Size) -> Self {
        self.height = height;
        self
    }

    pub fn yaw(mut self, yaw: f32) -> Self {
        self.yaw = yaw;
        self
    }
}

#[derive(Clone)]
struct Textures {
    skin: Option<SkImage>,
    cape: Option<SkImage>,
    /// Held so the addresses in the key stay theirs, and as a picture may still read from them
    _bytes: (Bytes, Option<Bytes>),
}

/// Which pictures are decoded, by address, as the bytes are shared and never change
type TextureKey = (usize, Option<usize>);

impl Component for PlayerModel {
    fn render(&self) -> impl IntoElement {
        let worn = use_player_skin(self.uuid.clone());
        let (skin, slim) = self.skin.clone().unwrap_or(worn);

        let mut decoded = use_state(|| None::<(TextureKey, Textures)>);
        let key = (
            skin.as_ptr() as usize,
            self.cape.as_ref().map(|cape| cape.as_ptr() as usize),
        );
        let known = decoded.peek().clone().filter(|(at, _)| *at == key);
        let textures = known.map_or_else(
            || {
                let textures = Textures {
                    skin: decode(&skin),
                    cape: self.cape.as_ref().and_then(decode),
                    _bytes: (skin.clone(), self.cape.clone()),
                };
                decoded.set(Some((key, textures.clone())));
                textures
            },
            |(_, textures)| textures,
        );

        let start = (self.yaw, self.pitch);
        let mut turn = use_state(move || start);
        let mut drag = use_state(|| None::<(f32, f32, f32, f32)>);
        let mut zoom = use_state(|| 1f32);
        let draggable = self.draggable;
        let (yaw, pitch) = if draggable { *turn.read() } else { start };
        let camera_zoom = *zoom.read();

        let paint = RenderCallback::new(move |ctx: &mut FillRenderContext| {
            let RenderTarget::Background { canvas, .. } = &ctx.target else {
                return;
            };
            let (w, h) = (ctx.size.width, ctx.size.height);
            if w <= 0. || h <= 0. {
                return;
            }
            let camera = Camera {
                yaw,
                pitch,
                center: (w / 2., h / 2.),
                scale: h / VISIBLE_HEIGHT * camera_zoom,
            };
            draw(canvas, &camera, &textures, slim);
        });

        rect()
            .width(self.width.clone())
            .height(self.height.clone())
            .background(paint)
            .maybe(draggable, |el| {
                el.cursor(CursorIcon::Grab)
                    .on_pointer_down(move |e: Event<PointerEventData>| {
                        let at = e.global_location();
                        let (yaw, pitch) = *turn.peek();
                        drag.set(Some((at.x as f32, at.y as f32, yaw, pitch)));
                    })
                    .on_global_pointer_move(move |e: Event<PointerEventData>| {
                        let Some((x, y, yaw, pitch)) = *drag.peek() else {
                            return;
                        };
                        let at = e.global_location();
                        // Reported when the pointer leaves the window
                        if at.to_tuple() == (-1.0, -1.0) {
                            return;
                        }
                        turn.set((
                            yaw + (at.x as f32 - x) * DRAG_SENSITIVITY,
                            (pitch + (at.y as f32 - y) * DRAG_SENSITIVITY)
                                .clamp(-PITCH_LIMIT, PITCH_LIMIT),
                        ));
                    })
                    .on_wheel(move |e: Event<WheelEventData>| {
                        e.stop_propagation();
                        let (min, max) = WHEEL_ZOOM_RANGE;
                        let factor = (e.delta_y as f32 * WHEEL_ZOOM_SPEED).exp();
                        let next = (*zoom.peek() * factor).clamp(min, max);
                        zoom.set_if_modified(next);
                    })
                    // Global so letting go outside still ends the drag
                    .on_global_pointer_up(move |_: Event<PointerEventData>| {
                        drag.set_if_modified(None);
                    })
            })
    }
}

/// The side of a cape everyone else sees, flat
pub fn cape_front(picture: Bytes) -> Element {
    let paint = RenderCallback::new(move |ctx: &mut FillRenderContext| {
        let RenderTarget::Background { canvas, .. } = &ctx.target else {
            return;
        };
        let Some(sheet) = decode(&picture) else {
            return;
        };
        let detail = sheet.width() as f32 / 64.;
        canvas.draw_image_rect_with_sampling_options(
            &sheet,
            Some((
                &SkRect::from_xywh(detail, detail, 10. * detail, 16. * detail),
                SrcRectConstraint::Strict,
            )),
            SkRect::from_wh(ctx.size.width, ctx.size.height),
            SamplingOptions::new(FilterMode::Nearest, MipmapMode::None),
            &Paint::default(),
        );
    });
    rect()
        .width(Size::fill())
        .height(Size::fill())
        .background(paint)
        .into_element()
}

fn decode(bytes: &Bytes) -> Option<SkImage> {
    let image = SkImage::from_encoded(unsafe { SkData::new_bytes(bytes) })?;
    Some(image.make_raster_image(None, None).unwrap_or(image))
}

type Point3 = [f32; 3];

struct Camera {
    yaw: f32,
    pitch: f32,
    center: (f32, f32),
    scale: f32,
}

impl Camera {
    /// The point as the camera sees it, `z` growing towards the viewer
    fn turn(&self, [x, y, z]: Point3) -> Point3 {
        let y = y - CENTER_Y;
        let (sin, cos) = self.yaw.sin_cos();
        let (x, z) = (x * cos + z * sin, z * cos - x * sin);
        let (sin, cos) = self.pitch.sin_cos();
        [x, y * cos - z * sin, y * sin + z * cos]
    }

    fn project(&self, [x, y, z]: Point3) -> Point {
        let scale = self.scale * CAMERA_DISTANCE / (CAMERA_DISTANCE - z);
        Point::new(self.center.0 + x * scale, self.center.1 - y * scale)
    }
}

#[derive(Clone, Copy)]
enum Sheet {
    Skin,
    Cape,
}

/// One box of the figure and where its picture starts on the sheet
#[derive(Clone, Copy)]
struct Limb {
    min: Point3,
    size: [f32; 3],
    uv: (f32, f32),
    /// How much larger than its picture the box is drawn, for the second layer
    grow: f32,
    /// Old skins have one arm and one leg, worn on both sides
    mirrored: bool,
    /// A turn about the x axis: the height it hangs from, its depth, and how far
    hang: (f32, f32, f32),
    /// The second layer has holes, so its far sides show through them
    see_through: bool,
}

struct Face {
    corners: [Point3; 4],
    source: SkRect,
    mirrored: bool,
    see_through: bool,
    sheet: Sheet,
}

impl Limb {
    fn faces(&self, sheet: Sheet) -> [Face; 6] {
        let [w, h, d] = self.size;
        let (u, v) = self.uv;
        let g = self.grow;
        let [x0, y0, z0] = self.min.map(|at| at - g);
        let [x1, y1, z1] = [0, 1, 2].map(|axis| self.min[axis] + self.size[axis] + g);

        // From the top left of the picture, clockwise as seen from outside
        let faces = [
            (
                [[x0, y1, z0], [x0, y1, z1], [x0, y0, z1], [x0, y0, z0]],
                (u, v + d, d, h),
            ),
            (
                [[x0, y1, z1], [x1, y1, z1], [x1, y0, z1], [x0, y0, z1]],
                (u + d, v + d, w, h),
            ),
            (
                [[x1, y1, z1], [x1, y1, z0], [x1, y0, z0], [x1, y0, z1]],
                (u + d + w, v + d, d, h),
            ),
            (
                [[x1, y1, z0], [x0, y1, z0], [x0, y0, z0], [x1, y0, z0]],
                (u + d + w + d, v + d, w, h),
            ),
            (
                [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]],
                (u + d, v, w, d),
            ),
            (
                [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
                (u + d + w, v, w, d),
            ),
        ];
        let sources = faces.map(|(_, (x, y, w, h))| SkRect::from_xywh(x, y, w, h));
        let (sin, cos) = self.hang.2.sin_cos();
        let (top, depth) = (self.hang.0, self.hang.1);

        std::array::from_fn(|i| Face {
            corners: faces[i].0.map(|[x, y, z]| {
                let (y, z) = (y - top, z - depth);
                [x, y * cos - z * sin + top, y * sin + z * cos + depth]
            }),
            // On a mirrored limb the outside and the inside trade pictures as well
            source: match (self.mirrored, i) {
                (true, 0) => sources[2],
                (true, 2) => sources[0],
                _ => sources[i],
            },
            mirrored: self.mirrored,
            see_through: self.see_through,
            sheet,
        })
    }
}

fn limbs(slim: bool, old: bool) -> Vec<Limb> {
    let arm = if slim { 3. } else { 4. };
    let limb = |min: Point3, size: [f32; 3], uv: (f32, f32)| Limb {
        min,
        size,
        uv,
        grow: 0.,
        mirrored: false,
        hang: (0., 0., 0.),
        see_through: false,
    };
    let hung = |mut limb: Limb, top: f32, swing: f32| {
        limb.hang = (top, 0., swing);
        limb
    };

    let head = limb([-4., 24., -4.], [8., 8., 8.], (0., 0.));
    let body = limb([-4., 12., -2.], [8., 12., 4.], (16., 16.));
    let right_arm = hung(
        limb([-4. - arm, 12., -2.], [arm, 12., 4.], (40., 16.)),
        22.,
        ARM_SWING,
    );
    let right_leg = hung(
        limb([-4., 0., -2.], [4., 12., 4.], (0., 16.)),
        12.,
        -LEG_SWING,
    );
    let mut left_arm = hung(
        limb([4., 12., -2.], [arm, 12., 4.], (32., 48.)),
        22.,
        -ARM_SWING,
    );
    let mut left_leg = hung(
        limb([0., 0., -2.], [4., 12., 4.], (16., 48.)),
        12.,
        LEG_SWING,
    );
    if old {
        (left_arm.uv, left_arm.mirrored) = (right_arm.uv, true);
        (left_leg.uv, left_leg.mirrored) = (right_leg.uv, true);
    }

    let over = |limb: Limb, uv: (f32, f32), grow: f32| Limb {
        uv,
        grow,
        see_through: true,
        ..limb
    };
    let mut limbs = vec![head, body, right_arm, left_arm, right_leg, left_leg];
    limbs.push(over(head, (32., 0.), 0.5));
    if !old {
        limbs.extend([
            over(body, (16., 32.), 0.25),
            over(right_arm, (40., 32.), 0.25),
            over(left_arm, (48., 48.), 0.25),
            over(right_leg, (0., 32.), 0.25),
            over(left_leg, (0., 48.), 0.25),
        ]);
    }
    limbs
}

/// Turned to face backwards, which is how its picture is drawn
fn cape_faces() -> [Face; 6] {
    let cape = Limb {
        min: [-5., 8., -3.3],
        size: [10., 16., 1.],
        uv: (0., 0.),
        grow: 0.,
        mirrored: false,
        hang: (24., -2.3, CAPE_LEAN),
        see_through: false,
    };
    let mut faces = cape.faces(Sheet::Cape);
    let (inside, outside) = (faces[1].source, faces[3].source);
    (faces[1].source, faces[3].source) = (outside, inside);
    faces
}

fn cross(a: Point3, b: Point3) -> Point3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn minus(a: Point3, b: Point3) -> Point3 {
    std::array::from_fn(|i| a[i] - b[i])
}

fn dot(a: Point3, b: Point3) -> f32 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

fn draw(canvas: &Canvas, camera: &Camera, textures: &Textures, slim: bool) {
    let old = textures
        .skin
        .as_ref()
        .is_some_and(|skin| skin.height() * 2 == skin.width());

    let mut faces: Vec<Face> = Vec::new();
    if textures.skin.is_some() {
        faces.extend(
            limbs(slim, old)
                .iter()
                .flat_map(|limb| limb.faces(Sheet::Skin)),
        );
    }
    if textures.cape.is_some() {
        faces.extend(cape_faces());
    }

    let mut seen: Vec<(f32, f32, [Point3; 4], Face)> = faces
        .into_iter()
        .filter_map(|face| {
            let corners = face.corners.map(|corner| camera.turn(corner));
            let normal = cross(minus(corners[3], corners[0]), minus(corners[1], corners[0]));
            let towards = minus([0., 0., CAMERA_DISTANCE], corners[0]);
            let facing = dot(normal, towards) > 0.;
            if !facing && !face.see_through {
                return None;
            }
            let depth = corners.iter().map(|corner| corner[2]).sum::<f32>() / 4.;
            Some((depth, light(normal, facing), corners, face))
        })
        .collect();
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));

    let sampling = SamplingOptions::new(FilterMode::Nearest, MipmapMode::None);
    for (_, light, corners, face) in seen {
        let sheet = match face.sheet {
            Sheet::Skin => textures.skin.as_ref(),
            Sheet::Cape => textures.cape.as_ref(),
        };
        let Some(sheet) = sheet else { continue };
        // Skins and capes may come at several times the usual size
        let detail = sheet.width() as f32 / 64.;
        let source = SkRect::from_xywh(
            face.source.left * detail,
            face.source.top * detail,
            face.source.width() * detail,
            face.source.height() * detail,
        );
        let mut target = grown(corners.map(|corner| camera.project(corner)));
        if face.mirrored {
            target = [target[1], target[0], target[3], target[2]];
        }
        let picture = [
            Point::new(source.left, source.top),
            Point::new(source.right, source.top),
            Point::new(source.right, source.bottom),
            Point::new(source.left, source.bottom),
        ];
        // Seen edge on, a face has no area and nothing to show
        let Some(matrix) = Matrix::from_poly_to_poly(&picture, &target) else {
            continue;
        };

        let shade = (light * 255.).round() as u8;
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_color_filter(skia_safe::color_filters::lighting(
            skia_safe::Color::from_rgb(shade, shade, shade),
            skia_safe::Color::BLACK,
        ));
        canvas.save();
        canvas.concat(&matrix);
        canvas.draw_image_rect_with_sampling_options(
            sheet,
            Some((&source, SrcRectConstraint::Strict)),
            source,
            sampling,
            &paint,
        );
        canvas.restore();
    }
}

/// Light from above the viewer's left shoulder
fn light(normal: Point3, facing: bool) -> f32 {
    const SUN: Point3 = [-0.38, 0.62, 0.69];
    let length = dot(normal, normal).sqrt();
    if length == 0. {
        return 1.;
    }
    let side = if facing { 1. } else { -1. };
    let lit = dot(normal, SUN) / length * side;
    0.7 + 0.3 * lit.max(0.)
}

fn grown(corners: [Point; 4]) -> [Point; 4] {
    let x = corners.iter().map(|corner| corner.x).sum::<f32>() / 4.;
    let y = corners.iter().map(|corner| corner.y).sum::<f32>() / 4.;
    corners.map(|corner| {
        let (dx, dy) = (corner.x - x, corner.y - y);
        let length = dx.hypot(dy);
        if length == 0. {
            return corner;
        }
        let by = 1. + SEAM_PX / length;
        Point::new(x + dx * by, y + dy * by)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    /// A skin whose face is red, back of the head green and right arm blue
    fn skin(height: u32) -> SkImage {
        let picture = image::RgbaImage::from_fn(64, height, |x, y| {
            let within = |x0, y0, w, h| (x0..x0 + w).contains(&x) && (y0..y0 + h).contains(&y);
            image::Rgba(if within(8, 8, 8, 8) {
                RED
            } else if within(24, 8, 8, 8) {
                GREEN
            } else if within(40, 16, 16, 16) {
                BLUE
            } else if within(32, 0, 32, 16) || y >= 32 && !(16..40).contains(&x) {
                [0; 4]
            } else {
                [120, 120, 120, 255]
            })
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        picture
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        decode(&Bytes::from(bytes.into_inner())).unwrap()
    }

    fn pixel(skin: SkImage, yaw: f32, at: Point3) -> [u8; 4] {
        let mut surface = skia_safe::surfaces::raster_n32_premul((360, 360)).unwrap();
        surface.canvas().clear(skia_safe::Color::TRANSPARENT);
        let camera = Camera {
            yaw,
            pitch: 0.,
            center: (180., 180.),
            scale: 10.,
        };
        let textures = Textures {
            skin: Some(skin),
            cape: None,
            _bytes: (Bytes::new(), None),
        };
        draw(surface.canvas(), &camera, &textures, false);
        let at = camera.project(camera.turn(at));
        let color = surface
            .image_snapshot()
            .peek_pixels()
            .unwrap()
            .get_color((at.x as i32, at.y as i32));
        [color.r(), color.g(), color.b(), color.a()]
    }

    fn mostly(color: [u8; 4], channel: usize) -> bool {
        color[3] == 255 && (0..3).all(|i| (color[i] > 120) == (i == channel))
    }

    #[test]
    fn the_face_looks_at_the_viewer_and_turns_away() {
        assert!(mostly(pixel(skin(64), 0., [0., 28., 4.]), 0));
        assert!(mostly(
            pixel(skin(64), std::f32::consts::PI, [0., 28., -4.]),
            1
        ));
    }

    #[test]
    fn the_right_arm_is_on_the_viewers_left() {
        assert!(mostly(pixel(skin(64), 0., [-6., 20., 2.]), 2));
        assert!(!mostly(pixel(skin(64), 0., [6., 20., 2.]), 2));
    }

    #[test]
    fn old_skins_wear_one_arm_on_both_sides() {
        assert!(mostly(pixel(skin(32), 0., [-6., 20., 2.]), 2));
        assert!(mostly(pixel(skin(32), 0., [6., 20., 2.]), 2));
    }

    #[test]
    fn nothing_is_drawn_beside_the_player() {
        assert_eq!(pixel(skin(64), 0., [14., 28., 0.]), [0; 4]);
    }
}
