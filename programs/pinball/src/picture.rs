//! Draws the table.

use retroui_app::{Color, Pixels, Pos2, Random, Rect, TRANSPARENT, Ui, Vec2, pos2, vec2};

use crate::{
    table::{
        self, AXES, BALL, BUMPER, BUMPERS, FLIPPER, Kind, LANE, LIGHT, LIGHTS, PULL, SIZE,
        THICKNESS, WALL, closest,
    },
    world::{World, flipper_end},
};

/// How many pictures there are of each flipper between resting and raised, besides the first.
const POSES: u8 = 8;
/// Edge length of these pictures, which have the axis in the centre.
const POSE: usize = 100;

/// Draws everything. `origin` is the top left corner of the table.
pub fn paint(ui: &mut Ui, origin: Pos2, world: &World) {
    ui.images("table", &[origin], background);

    let place = |position: Pos2| origin + position.to_vec2();
    paint_targets(ui, origin, world.down());

    for (light, is_on) in LIGHTS.into_iter().zip(world.lights()) {
        paint_disc(
            ui,
            place(light),
            LIGHT,
            if is_on { [11, 3] } else { [3, 0] },
        );
    }
    for (bumper, is_lit) in BUMPERS.into_iter().zip(world.glow()) {
        let corner = place(bumper) - Vec2::splat(BUMPER);
        ui.images(("bumper", is_lit), &[corner.round()], || {
            bumper_pixels(is_lit)
        });
    }
    for (side, is_lit) in world.glow().into_iter().skip(BUMPERS.len()).enumerate() {
        let corner = origin + slingshot_rect(side).min.to_vec2();
        if is_lit {
            ui.images(("slingshot", side), &[corner], || slingshot_pixels(side));
        }
    }
    for (side, raised) in world.flippers().into_iter().enumerate() {
        paint_flipper(ui, place(AXES[side]), side, raised);
    }

    paint_plunger(ui, place(pos2(285.0, world.plunger())));
    paint_disc(ui, place(world.ball()), BALL, [7, 8]);
}

/// Draws a ball or a light. The colours are the light and the dark one.
fn paint_disc(ui: &mut Ui, center: Pos2, radius: f32, [light, dark]: [u8; 2]) {
    let diameter = whole(2.0 * radius);
    let corner = (center - Vec2::splat(radius)).round();

    ui.images(("disc", diameter, light), &[corner], || {
        Pixels::ball(diameter, light, dark)
    });
}

/// Draws the targets, which are dark when they are down.
fn paint_targets(ui: &mut Ui, origin: Pos2, down: [bool; 6]) {
    for (target, is_down) in table::targets().into_iter().zip(down) {
        let rect = target.translate(origin.to_vec2());

        if is_down {
            ui.fill(rect, Color::PALETTE[1]);
        } else {
            ui.fill(rect, Color::WHITE);
            ui.fill(rect.shrink2(vec2(0.0, 6.0)), Color::RED);
        }
        ui.outline(rect, Color::BLACK);
    }
}

/// Draws the plunger with its upper end at a point.
fn paint_plunger(ui: &mut Ui, top: Pos2) {
    let head = Rect::from_min_size(top - vec2(7.0, 0.0), vec2(14.0, 4.0));
    ui.fill(head, Color::PALETTE[7]);
    ui.outline(head, Color::BLACK);

    // The spring gets shorter, as its lower end stays.
    let bottom = top.y + PULL + 10.0;
    for winding in [0.0, 0.25, 0.5, 0.75] {
        let y = head.bottom() + (bottom - head.bottom()).min(PULL + 6.0) * winding;
        ui.hline(pos2(top.x - 5.0, y.round() + 1.0), 10.0, Color::PALETTE[8]);
    }
}

/// Draws a flipper, with the picture that fits best.
fn paint_flipper(ui: &mut Ui, axis: Pos2, side: usize, raised: f32) {
    let pose = whole(raised * f32::from(POSES));
    let corner = axis - Vec2::splat(50.0);

    ui.images(("flipper", side, pose), &[corner.round()], || {
        let raised = f32::from(pose) / f32::from(POSES);
        let center = pos2(50.0, 50.0);
        let end = center + (flipper_end(side, raised) - AXES[side]);
        let mut canvas = Canvas::new(POSE, POSE);
        let area = Rect::from_center_size(center, Vec2::splat(2.0 * (FLIPPER + THICKNESS + 1.0)));

        canvas.paint(area, |position| {
            let distance = closest([center, end], position).distance(position);
            let hub = center.distance(position);
            match distance {
                _ if hub < 2.0 => Some(0),
                _ if distance > THICKNESS => None,
                _ if distance > THICKNESS - 1.0 => Some(0),
                _ if distance > THICKNESS - 2.5 => Some(9),
                _ => Some(11),
            }
        });
        canvas.pixels
    });
}

/// The nearest whole number from 0 to 255.
fn whole(value: f32) -> u8 {
    let nearest = (0..=u8::MAX).min_by(|a, b| {
        let distance = |number: &u8| (f32::from(*number) - value).abs();
        distance(a).total_cmp(&distance(b))
    });

    nearest.unwrap_or(0)
}

/// An image while it is drawn.
struct Canvas {
    /// The image.
    pixels: Pixels,
}

impl Canvas {
    /// A transparent image.
    fn new(width: usize, height: usize) -> Self {
        Self {
            pixels: Pixels {
                width,
                indices: vec![TRANSPARENT; width * height],
            },
        }
    }

    /// Sets the colours of all pixels in an area. `color` gets their centres, and returns `None`
    /// where nothing should change.
    fn paint(&mut self, area: Rect, color: impl Fn(Pos2) -> Option<u8>) {
        let center = |index: usize| f32::from(u16::try_from(index).unwrap_or(u16::MAX)) + 0.5;

        let rows = self.pixels.indices.chunks_mut(self.pixels.width);
        for (y, row) in rows.enumerate().map(|(y, row)| (center(y), row)) {
            if y < area.top() || y > area.bottom() {
                continue;
            }
            for (x, pixel) in row
                .iter_mut()
                .enumerate()
                .map(|(x, pixel)| (center(x), pixel))
            {
                if x >= area.left()
                    && x <= area.right()
                    && let Some(color) = color(pos2(x, y))
                {
                    *pixel = color;
                }
            }
        }
    }

    /// Draws a line with round ends, lit from the top left.
    fn stroke(&mut self, ends: [Pos2; 2]) {
        let area = Rect::from_two_pos(ends[0], ends[1]).expand(WALL + 1.0);

        self.paint(area, |position| {
            let offset = position - closest(ends, position);
            match offset.length() {
                length if length > WALL + 0.5 => None,
                length if length < 1.0 => Some(7),
                _ if offset.x + offset.y < 0.0 => Some(15),
                _ => Some(8),
            }
        });
    }
}

/// Everything that never changes.
fn background() -> Pixels {
    let mut canvas = Canvas::new(300, 440);
    paint_sky(&mut canvas);

    for side in 0..2 {
        paint_slingshot(&mut canvas, side, Vec2::ZERO, 1);
    }
    for light in LIGHTS {
        let area = Rect::from_center_size(light, Vec2::splat(4.0 * LIGHT));
        canvas.paint(area, |position| {
            (position.distance(light) < LIGHT + 2.0).then_some(0)
        });
    }
    let walls = table::walls();
    for wall in walls.iter().filter(|wall| wall.kind != Kind::Gate) {
        canvas.stroke(wall.ends);
    }

    canvas.pixels
}

/// A night sky that gets brighter at the horizon, with a moon and stars. Outside of the arc there is
/// only the cabinet.
fn paint_sky(canvas: &mut Canvas) {
    let center = pos2(150.0, 150.0);
    canvas.paint(Rect::from_min_size(Pos2::ZERO, SIZE), |position| {
        if position.y < center.y && position.distance(center) > 146.0 {
            return Some(1);
        }
        if position.x > LANE && position.y > 110.0 {
            return Some(0);
        }
        // Two colours mixed in a pattern, in steps of a quarter.
        let is_odd = |value: f32| value.rem_euclid(2.0) >= 1.0;
        let threshold = match (is_odd(position.x), is_odd(position.y)) {
            (false, false) => 0.125,
            (true, true) => 0.375,
            (true, false) => 0.625,
            (false, true) => 0.875,
        };
        let height = position.y / SIZE.y * 2.0;
        let [upper, lower] = if height < 1.0 { [0, 4] } else { [4, 5] };
        Some(if height % 1.0 > threshold {
            lower
        } else {
            upper
        })
    });

    let moon = pos2(206.0, 265.0);
    canvas.paint(
        Rect::from_center_size(moon, Vec2::splat(50.0)),
        |position| {
            let is_dark = position.distance(moon + vec2(-9.0, -5.0)) < 19.0;
            (position.distance(moon) < 21.0 && !is_dark).then_some(14)
        },
    );

    let mut random = Random::new(3);
    for _ in 0..60 {
        let mut place = |end: u16| {
            let place = random.below(end.into());
            f32::from(u16::try_from(place).unwrap_or(0)) + 0.5
        };
        let star = pos2(10.0 + place(258), 10.0 + place(400));
        let color = if star.x > 140.0 { 15 } else { 7 };
        if star.distance(center) < 140.0 || star.y > center.y {
            canvas.paint(Rect::from_center_size(star, Vec2::splat(0.5)), |_| {
                Some(color)
            });
        }
    }
}

/// The area of a slingshot.
fn slingshot_rect(side: usize) -> Rect {
    let area = Rect::from_points(&table::slingshot(side)).expand(3.0);

    Rect::from_min_max(area.min.floor(), area.max.ceil())
}

/// Draws a slingshot. `shift` moves it.
fn paint_slingshot(canvas: &mut Canvas, side: usize, shift: Vec2, color: u8) {
    let corners = table::slingshot(side).map(|corner| corner + shift);

    canvas.paint(Rect::from_points(&corners), |position| {
        let sides = [0, 1, 2].map(|index| {
            let (from, to) = (corners[index], corners[(index + 1) % 3]);
            (to - from).rot90().dot(position - from) > 0.0
        });
        (sides == [true; 3] || sides == [false; 3]).then_some(color)
    });
}

/// A slingshot that has just hit the ball.
fn slingshot_pixels(side: usize) -> Pixels {
    let area = slingshot_rect(side);
    let mut canvas = Canvas::new(whole(area.width()).into(), whole(area.height()).into());
    let shift = -area.min.to_vec2();

    paint_slingshot(&mut canvas, side, shift, 11);
    let [back, top, tip] = table::slingshot(side).map(|corner| corner + shift);
    for ends in [[back, top], [back, tip], [top, tip]] {
        canvas.stroke(ends);
    }

    canvas.pixels
}

/// A bumper, which lights up when it has hit the ball.
fn bumper_pixels(is_lit: bool) -> Pixels {
    let size = whole(2.0 * BUMPER).into();
    let mut canvas = Canvas::new(size, size);
    let center = Pos2::ZERO + Vec2::splat(BUMPER);
    let (ring, cap) = if is_lit { (11, 15) } else { (9, 11) };

    canvas.paint(Rect::EVERYTHING, |position| {
        match position.distance(center) {
            distance if distance > BUMPER => None,
            distance if distance > BUMPER - 1.2 => Some(0),
            distance if distance > BUMPER - 4.0 => Some(15),
            distance if distance > BUMPER - 8.0 => Some(ring),
            distance if distance > BUMPER - 9.0 => Some(0),
            _ => Some(cap),
        }
    });

    canvas.pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The picture is as large as the table.
    #[test]
    fn background_covers_the_table() {
        let background = background();

        assert_eq!(SIZE, vec2(300.0, 440.0));
        assert_eq!((background.width, background.height()), (300, 440));
        assert!(!background.indices.contains(&TRANSPARENT));
    }
}
