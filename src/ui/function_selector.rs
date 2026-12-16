use crate::app::{GuiState, Message};
use crate::function_repo::{FunctionKey, FunctionRepository};
use crate::py::ModuleError;
use crate::py::types::PyFuncRepr;
use crate::ui::style;
use iced::widget::{
    Space, button, column, container, row, scrollable, space, text, text_input,
};
use iced::{Alignment, Element, Font, Length};

pub(crate) fn view_function_sidebar<'a>(
    repo: &'a FunctionRepository,
    state: &'a GuiState,
    search_query: &'a str,
    is_discovering: bool,
) -> Element<'a, Message> {
    let selected_key = match state {
        GuiState::Selected { key, .. } => Some(*key),
        GuiState::Idle => None,
    };

    let query_lower = search_query.trim().to_lowercase();
    let mut tree_rows: Vec<Element<'_, Message>> = Vec::new();

    for err in repo.parse_errors() {
        let rel_path = repo.format_relative_path(&err.path);
        if !query_lower.is_empty() && !matches_error_query(err, &rel_path, &query_lower) {
            continue;
        }
        tree_rows.push(view_error_row(rel_path, &err.message));
    }

    let has_visible_errors = !tree_rows.is_empty();
    let mut current_group: Option<String> = None;
    let mut visible_count = 0usize;

    for (key, (path, func)) in repo.get_all_functions() {
        let rel_path = repo.format_relative_path(path);
        if !query_lower.is_empty() && !matches_query(func, &rel_path, &query_lower) {
            continue;
        }
        visible_count += 1;

        if current_group.as_deref() != Some(rel_path.as_str()) {
            if current_group.is_some() || has_visible_errors {
                tree_rows.push(Space::new().height(6).into());
            }
            tree_rows.push(
                container(
                    text(rel_path.clone())
                        .size(11)
                        .font(style::MONO_MEDIUM)
                        .style(style::muted_text),
                )
                .padding([2, 8])
                .into(),
            );
            current_group = Some(rel_path);
        }

        let is_selected = selected_key == Some(key);
        tree_rows.push(view_function_row(key, func, is_selected));
    }

    let total = repo.total_count();
    let count_text = if visible_count == total {
        total.to_string()
    } else {
        format!("{visible_count}/{total}")
    };

    let mut badges = row![].spacing(6).align_y(Alignment::Center);
    let error_count = repo.parse_errors().len();
    if error_count > 0 {
        let err_label = if error_count == 1 {
            "1 error".to_owned()
        } else {
            format!("{error_count} errors")
        };
        badges = badges.push(
            container(text(err_label).size(11).font(style::MONO_MEDIUM))
                .padding([2, 8])
                .style(style::error_pill),
        );
    }
    badges = badges.push(
        container(text(count_text).size(11).font(style::MONO_MEDIUM))
            .padding([2, 8])
            .style(style::count_pill),
    );

    let list_body: Element<'_, Message> = if tree_rows.is_empty() {
        let empty_label = if is_discovering {
            "Scanning Python files..."
        } else if total == 0 && error_count == 0 {
            "No functions found"
        } else {
            "No matching functions"
        };
        container(text(empty_label).size(13).style(style::muted_text))
            .padding(14)
            .width(Length::Fill)
            .into()
    } else {
        scrollable(column(tree_rows).spacing(4))
            .direction(style::slim_vertical_direction())
            .spacing(6)
            .style(style::slim_scrollable)
            .height(Length::Fill)
            .into()
    };

    container(
        column![
            row![
                text("Functions").size(14).font(style::SEMIBOLD),
                space::horizontal(),
                badges,
            ]
            .align_y(Alignment::Center),
            text_input("Filter functions...", search_query)
                .on_input(Message::SearchChanged)
                .padding([7, 10])
                .size(13)
                .style(style::clean_input),
            list_body,
        ]
        .spacing(10)
        .height(Length::Fill),
    )
    .padding(12)
    .width(280)
    .height(Length::Fill)
    .style(style::panel_card)
    .into()
}

fn matches_query(func: &PyFuncRepr, rel_path: &str, query_lower: &str) -> bool {
    func.name.to_lowercase().contains(query_lower)
        || func.display_name().to_lowercase().contains(query_lower)
        || rel_path.to_lowercase().contains(query_lower)
}

fn matches_error_query(err: &ModuleError, rel_path: &str, query_lower: &str) -> bool {
    rel_path.to_lowercase().contains(query_lower)
        || err.message.to_lowercase().contains(query_lower)
}

fn view_error_row<'a>(rel_path: String, message: &'a str) -> Element<'a, Message> {
    container(
        column![
            text(rel_path)
                .size(11.5)
                .font(style::MONO_MEDIUM)
                .style(style::danger_text),
            text(message)
                .size(11)
                .font(Font::MONOSPACE)
                .style(style::muted_text),
        ]
        .spacing(3),
    )
    .padding([8, 10])
    .width(Length::Fill)
    .style(style::error_card)
    .into()
}

fn view_function_row<'a>(
    key: FunctionKey,
    func: &'a PyFuncRepr,
    is_selected: bool,
) -> Element<'a, Message> {
    let display = func.display_name();
    let title_font = if is_selected {
        style::SEMIBOLD
    } else {
        Font::DEFAULT
    };

    let mut left_col = column![text(display).size(13.5).font(title_font)].spacing(1);
    if display != func.name {
        left_col = left_col.push(
            text(&func.name)
                .size(11)
                .font(style::MONO_MEDIUM)
                .style(style::muted_text),
        );
    }

    let mut trailing = row![].spacing(5).align_y(Alignment::Center);
    if func.is_immediate_run() {
        trailing = trailing.push(text("⚡").size(12).style(style::accent_text));
    }
    let arg_count = func.arguments.len();
    if arg_count > 0 {
        trailing = trailing.push(
            container(
                text(arg_count.to_string())
                    .size(10.5)
                    .font(style::MONO_MEDIUM),
            )
            .padding([1, 6])
            .style(style::count_pill),
        );
    }

    button(
        row![left_col, space::horizontal(), trailing]
            .spacing(6)
            .align_y(Alignment::Center)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding([7, 10])
    .style(style::sidebar_row(is_selected))
    .on_press(Message::SelectFunction(key))
    .into()
}
