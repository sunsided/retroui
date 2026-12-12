//! Pixel images in the 16 VGA colours.
//!
//! Each image is a text file with one hexadecimal palette index per pixel and `.` for
//! transparency, so it can be edited and reviewed as text.

use eframe::egui::{
    Color32, ColorImage, Context, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions, pos2,
    vec2,
};

/// The VGA palette in the order of the hexadecimal digits.
pub const PALETTE: [Color32; 16] = [
    Color32::from_rgb(0x00, 0x00, 0x00),
    Color32::from_rgb(0x80, 0x00, 0x00),
    Color32::from_rgb(0x00, 0x80, 0x00),
    Color32::from_rgb(0x80, 0x80, 0x00),
    Color32::from_rgb(0x00, 0x00, 0x80),
    Color32::from_rgb(0x80, 0x00, 0x80),
    Color32::from_rgb(0x00, 0x80, 0x80),
    Color32::from_rgb(0xC0, 0xC0, 0xC0),
    Color32::from_rgb(0x80, 0x80, 0x80),
    Color32::from_rgb(0xFF, 0x00, 0x00),
    Color32::from_rgb(0x00, 0xFF, 0x00),
    Color32::from_rgb(0xFF, 0xFF, 0x00),
    Color32::from_rgb(0x00, 0x00, 0xFF),
    Color32::from_rgb(0xFF, 0x00, 0xFF),
    Color32::from_rgb(0x00, 0xFF, 0xFF),
    Color32::from_rgb(0xFF, 0xFF, 0xFF),
];

/// Decodes an image from its text. All lines must have the same length.
pub fn decode(source: &str) -> ColorImage {
    let width = source.lines().next().map_or(0, str::len);
    let pixels = source
        .lines()
        .flat_map(str::chars)
        .map(|digit| {
            digit
                .to_digit(16)
                .map_or(Color32::TRANSPARENT, |index| PALETTE[index as usize])
        })
        .collect();

    ColorImage::new([width, source.lines().count()], pixels)
}

/// The texture called `name`, made from the result of `image` on first use.
pub fn texture(ctx: &Context, name: &str, image: impl FnOnce() -> ColorImage) -> TextureHandle {
    let id = Id::unique(("retro-sprite", name));

    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return texture;
    }

    let texture = ctx.load_texture(name, image(), TextureOptions::NEAREST);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));

    texture
}

/// Draws a texture in its own size with its top left corner at `position`.
pub fn paint_texture(painter: &Painter, texture: &TextureHandle, position: Pos2) {
    painter.image(
        texture.id(),
        Rect::from_min_size(position, texture.resolution_vec2()),
        Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// Draws the image `source` with its centre at `center`. `name` identifies its texture.
pub fn paint_centered(painter: &Painter, name: &str, source: &str, center: Pos2) {
    let texture = texture(painter.ctx(), name, || decode(source));
    let corner = center - texture.resolution_vec2() / 2.0;

    paint_texture(painter, &texture, (corner - vec2(0.01, 0.01)).round());
}
