use crate::app::Message;
use crate::ui::output_buffer::{MAX_OUTPUT_LINES, OutputBuffer};
use crate::ui::style;
use iced::widget::{button, column, container, row, space, text, text_editor};
use iced::{Alignment, Element, Font, Length};

pub(crate) fn view_output_panel<'a>(
    stdout_buf: &'a OutputBuffer,
    stdout_editor: &'a text_editor::Content,
    result_raw: &'a str,
    result_editor: &'a text_editor::Content,
) -> Element<'a, Message> {
    let has_stdout = !stdout_buf.is_empty();
    let has_any = has_stdout || !result_raw.is_empty();

    let terminal_box = container(
        text_editor(stdout_editor)
            .placeholder("Standard output and stderr will stream here...")
            .font(Font::MONOSPACE)
            .size(13)
            .padding(8)
            .height(Length::Fill)
            .style(style::borderless_editor)
            .on_action(Message::StdoutEditorAction),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(style::terminal_well);

    let mut header_left = row![text("Output").size(14).font(style::SEMIBOLD)]
        .spacing(8)
        .align_y(Alignment::Center);
    if stdout_buf.is_truncated() {
        header_left = header_left.push(
            container(
                text(format!("Last {MAX_OUTPUT_LINES} lines"))
                    .size(11)
                    .font(style::MONO_MEDIUM),
            )
            .padding([2, 8])
            .style(style::count_pill),
        );
    }

    let output_card = container(
        column![
            row![
                header_left,
                space::horizontal(),
                button(text("Copy").size(12))
                    .style(style::ghost_button)
                    .padding([4, 9])
                    .on_press_maybe(has_stdout.then_some(Message::CopyOutput)),
                button(text("Clear").size(12))
                    .style(style::ghost_button)
                    .padding([4, 9])
                    .on_press_maybe(has_any.then_some(Message::ClearOutput)),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
            terminal_box,
        ]
        .spacing(8)
        .height(Length::Fill),
    )
    .padding([12, 16])
    .width(Length::Fill)
    .height(Length::Fill)
    .style(style::panel_card);

    if result_raw.is_empty() {
        return output_card.into();
    }

    let result_well = container(
        text_editor(result_editor)
            .font(Font::MONOSPACE)
            .size(13)
            .padding([6, 8])
            .max_height(120)
            .style(style::borderless_editor)
            .on_action(Message::ResultEditorAction),
    )
    .width(Length::Fill)
    .style(style::terminal_well);

    let result_card = container(
        column![
            row![
                text("Result").size(14).font(style::SEMIBOLD),
                space::horizontal(),
                button(text("Copy").size(12))
                    .style(style::ghost_button)
                    .padding([4, 9])
                    .on_press(Message::CopyResult),
            ]
            .align_y(Alignment::Center),
            result_well,
        ]
        .spacing(8),
    )
    .padding([12, 16])
    .width(Length::Fill)
    .style(style::panel_card);

    column![output_card, result_card]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
