use egui::{Color32, Ui};

pub(crate) fn render_output_panel(ui: &mut Ui, stdout: &Vec<String>, result: &String) {
    if !stdout.is_empty() {
        ui.group(|ui| {
            ui.heading("Stdout:");
            egui::ScrollArea::vertical()
                .max_height(200.0)
                .show(ui, |ui| {
                    ui.colored_label(Color32::LIGHT_GRAY, stdout.join(""));
                });
        });
    }

    if !result.is_empty() {
        ui.group(|ui| {
            ui.heading("Result:");
            ui.label(result);
        });
    }
}
