use freya::engine::prelude::{Paint, SkColor, SkRRect, SkRect};
use freya::prelude::*;
use freya::torin::prelude::Point2D;

use crate::motion::{Spring, use_spring};

/// Springs settle on values around 1, and these are pixels
const UNIT_PX: f32 = 100.;
/// For the little a mark overshoots by
const SPARE_PX: f32 = 4.;

/// Where the items of a list are, so the mark behind the selected one can glide to the next.
/// Each item reports itself through [`Places::item`]
#[derive(Clone, Copy, PartialEq)]
pub struct Places {
    /// The corner the [`Marker`] is in, which the items are measured from
    corner: State<Option<Point2D>>,
    items: State<Vec<Area>>,
}

pub fn use_places() -> Places {
    Places {
        corner: use_state(|| None),
        items: use_state(Vec::new),
    }
}

impl Places {
    pub fn item(mut self, index: usize) -> impl FnMut(Event<SizedEventData>) + 'static {
        move |event| {
            let area = event.data().area;
            if self.items.peek().get(index) == Some(&area) {
                return;
            }
            let mut items = self.items.write();
            if items.len() <= index {
                items.resize(index + 1, Area::zero());
            }
            items[index] = area;
        }
    }

    /// An item's place inside the list, once both are known
    fn of(self, index: usize) -> Option<Area> {
        let corner = (*self.corner.read())?;
        let item = *self.items.read().get(index)?;
        (!item.is_empty()).then(|| item.translate(-corner.to_vector()))
    }

    /// Room for a mark on any of the items, so it isn't laid out again while it moves
    fn room(self) -> Size2D {
        let items = self.items.read().len();
        (0..items)
            .filter_map(|index| self.of(index))
            .fold(Size2D::zero(), |room, item| {
                Size2D::new(room.width.max(item.max_x()), room.height.max(item.max_y()))
            })
    }
}

/// Marks the selected item of a list. Goes inside the list, before its items, and only repaints
/// while it moves
#[derive(PartialEq)]
pub struct Marker {
    pub places: Places,
    pub selected: Option<usize>,
    pub direction: Direction,
    pub color: Color,
    pub radius: CornerRadius,
}

impl Component for Marker {
    fn render(&self) -> impl IntoElement {
        let mut corner = self.places.corner;
        let at = self.selected.and_then(|index| self.places.of(index));
        rect()
            .position(Position::new_absolute().top(0.).left(0.))
            // Every nested element is drawn a level above the one it is in. This puts the mark on
            // the level of the items, under what they say
            .layer(Layer::Relative(-1))
            .interactive(false)
            .on_sized(move |event: Event<SizedEventData>| {
                corner.set_if_modified(Some(event.data().area.origin));
            })
            // Mounted once there is somewhere to be, so it never glides in from the corner
            .maybe_child(at.map(|at| Gliding {
                at,
                room: self.places.room(),
                direction: self.direction,
                color: self.color,
                radius: self.radius,
            }))
    }
}

#[derive(PartialEq)]
struct Gliding {
    at: Area,
    room: Size2D,
    direction: Direction,
    color: Color,
    radius: CornerRadius,
}

impl Component for Gliding {
    fn render(&self) -> impl IntoElement {
        let at = self.at;
        let down = self.direction == Direction::Vertical;
        let (start, end) = if down {
            (at.min_y(), at.max_y())
        } else {
            (at.min_x(), at.max_x())
        };

        // Each end is on a quick spring and a slow one. Taking the outermost of the two makes the
        // mark reach for where it is going and then pull the rest of itself along
        let starts =
            [Spring::REACH, Spring::FOLLOW].map(|spring| use_spring(start / UNIT_PX, spring));
        let ends = [Spring::REACH, Spring::FOLLOW].map(|spring| use_spring(end / UNIT_PX, spring));
        let start = starts[0].min(starts[1]) * UNIT_PX;
        let end = ends[0].max(ends[1]) * UNIT_PX;

        let mark = if down {
            SkRect::new(at.min_x(), start, at.max_x(), end)
        } else {
            SkRect::new(start, at.min_y(), end, at.max_y())
        };
        let color = SkColor::from(self.color);
        let radius = self.radius.top_left();

        rect()
            .width(Size::px(self.room.width + SPARE_PX))
            .height(Size::px(self.room.height + SPARE_PX))
            .interactive(false)
            .background(RenderCallback::new(move |ctx: &mut FillRenderContext| {
                if let RenderTarget::Background { canvas, .. } = &ctx.target {
                    let mut paint = Paint::default();
                    paint.set_anti_alias(true);
                    paint.set_color(color);
                    canvas.draw_rrect(SkRRect::new_rect_xy(mark, radius, radius), &paint);
                }
            }))
    }
}
