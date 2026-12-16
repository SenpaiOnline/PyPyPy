use egui::{ScrollArea, TextEdit, TextStyle, Ui};

pub(crate) fn render_output_panel(ui: &mut Ui, stdout: &[String], result: &str) {
    if !stdout.is_empty() {
        let joined = stdout.concat();
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.heading("Output:");
                if ui.small_button("Copy").clicked() {
                    ui.ctx().copy_text(joined.clone());
                }
            });
            ScrollArea::vertical()
                .id_salt("stdout_scroll_area")
                .max_height(220.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    let mut read_only: &str = &joined;
                    ui.add(
                        TextEdit::multiline(&mut read_only)
                            .font(TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                });
        });
    }

    if !result.is_empty() {
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.heading("Result:");
                if ui.small_button("Copy").clicked() {
                    ui.ctx().copy_text(result.to_owned());
                }
            });
            ScrollArea::vertical()
                .id_salt("result_scroll_area")
                .max_height(160.0)
                .show(ui, |ui| {
                    let mut read_only: &str = result;
                    ui.add(
                        TextEdit::multiline(&mut read_only)
                            .font(TextStyle::Monospace)
                            .desired_rows(1)
                            .desired_width(f32::INFINITY),
                    );
                });
        });
    }
}
