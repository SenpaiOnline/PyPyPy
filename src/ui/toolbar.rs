use crate::app::Message;
use crate::function_repo::FunctionRepository;
use crate::runner::python_runner::PythonRunner;
use crate::ui::style;
use iced::widget::{button, container, pick_list, row, space, text, toggler};
use iced::{Alignment, Element, Font, Length, Theme};

pub(crate) fn view_toolbar<'a>(
    repo: &'a FunctionRepository,
    runner: &'a PythonRunner,
    is_discovering: bool,
    themes: &'a [Theme],
    current_theme: &'a Theme,
) -> Element<'a, Message> {
    let can_pick_target = !runner.is_active();
    let can_reload = !runner.is_active() && !is_discovering && repo.has_target();
    let reload_label = if is_discovering {
        "Scanning..."
    } else {
        "Reload"
    };
    let target_label = if repo.has_target() {
        repo.module_path().display().to_string()
    } else {
        "No target selected".to_owned()
    };

    let path_badge = container(
        text(target_label)
            .size(12)
            .font(Font::MONOSPACE)
            .style(style::muted_text),
    )
    .padding([5, 10])
    .style(style::path_chip);

    container(
        row![
            button(text("Open Script").size(13))
                .style(style::toolbar_button)
                .padding([6, 12])
                .on_press_maybe(can_pick_target.then_some(Message::PickTargetScript)),
            button(text("Open Folder").size(13))
                .style(style::toolbar_button)
                .padding([6, 12])
                .on_press_maybe(can_pick_target.then_some(Message::PickTargetFolder)),
            button(text(reload_label).size(13))
                .style(style::toolbar_button)
                .padding([6, 12])
                .on_press_maybe(can_reload.then_some(Message::ReloadFunctions)),
            path_badge,
            space::horizontal(),
            toggler(repo.only_decorated())
                .label("Only @exec_task")
                .size(16)
                .text_size(12.5)
                .on_toggle_maybe(can_reload.then_some(Message::ToggleOnlyDecorated)),
            pick_list(themes, Some(current_theme.clone()), Message::ThemeSelected)
                .text_size(12.5)
                .padding([6, 10])
                .style(style::clean_pick_list),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([8, 12])
    .width(Length::Fill)
    .style(style::toolbar_bar)
    .into()
}
