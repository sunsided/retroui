//! Draws images of programs.

use eframe::egui::{
    Color32, ColorImage, Context, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions, pos2,
};
use retroui_app::{Color, Image};

/// The colour of a pixel, see [`Pixels`](retroui_app::Pixels).
pub fn color(index: u8) -> Color32 {
    Color::PALETTE
        .get(usize::from(index))
        .map_or(Color32::TRANSPARENT, |color| {
            Color32::from_rgb(color.red, color.green, color.blue)
        })
}

/// The texture of an image, which is uploaded on first use.
fn texture(ctx: &Context, image: &Image) -> TextureHandle {
    let id = Id::unique(("retro-sprite", image.key()));

    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return texture;
    }

    let pixels = image.pixels();
    let colors = pixels.indices.iter().map(|index| color(*index)).collect();
    let colors = ColorImage::new([pixels.width, pixels.height()], colors);
    let texture = ctx.load_texture("sprite", colors, TextureOptions::NEAREST);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));

    texture
}

/// Draws an image with its top left corner at `position`.
pub fn paint(painter: &Painter, image: &Image, position: Pos2) {
    let texture = texture(painter.ctx(), image);

    painter.image(
        texture.id(),
        Rect::from_min_size(position, texture.resolution_vec2()),
        Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}
