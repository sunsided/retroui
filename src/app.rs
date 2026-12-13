//! The eframe application: pixel scale, session start and session end.

use eframe::egui::{self, Align2, Color32, Context, Ui, ViewportCommand};

use crate::{desktop::Desktop, theme};

/// The whole application.
pub struct App {
    /// The running Windows session, or `None` at the DOS prompt after it ended.
    pub session: Option<Desktop>,
}

impl App {
    /// Installs the theme and starts a session.
    pub fn new(ctx: &Context) -> Self {
        theme::install(ctx);

        Self {
            session: Some(Desktop::new()),
        }
    }

    /// Draws the DOS prompt that is left after Windows exits. Any click or key restarts it.
    fn show_dos_prompt(&mut self, ui: &Ui) {
        let screen = ui.max_rect();
        theme::fill(ui.painter(), screen, Color32::BLACK);
        ui.painter().text(
            screen.min + egui::vec2(8.0, 8.0),
            Align2::LEFT_TOP,
            "C:\\>win_",
            theme::system_font(),
            theme::FACE,
        );

        let restart = ui.input(|input| {
            input.pointer.any_click()
                || input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Key { pressed: true, .. }))
        });

        if restart {
            self.session = Some(Desktop::new());
            ui.ctx().request_repaint();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        snap_scale(ui.ctx());

        let Some(desktop) = &mut self.session else {
            self.show_dos_prompt(ui);
            return;
        };

        // The close button of the real window must not lose unsaved changes either.
        if ui.input(|input| input.viewport().close_requested()) {
            ui.ctx().send_viewport_cmd(ViewportCommand::CancelClose);
            desktop.end();
        }

        if desktop.show(ui) {
            self.session = None;
            ui.ctx().request_repaint();

            if cfg!(not(target_arch = "wasm32")) {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
}

/// Keeps one UI pixel at a whole number of device pixels, so that nothing blurs.
fn snap_scale(ctx: &Context) {
    let native = ctx.native_pixels_per_point().unwrap_or(1.0);
    ctx.set_pixels_per_point(native.round().max(1.0));
}
