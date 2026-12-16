use crate::app::Message;
use crate::py::types::{ArgInput, Argument, PyArgumentSpec, PyFuncRepr};
use crate::ui::style;
use iced::widget::{
    button, checkbox, column, container, row, scrollable, space, text, text_input, toggler,
};
use iced::{Alignment, Element, Length};
use std::collections::HashMap;

pub(crate) fn view_arguments_panel<'a>(
    func: &'a PyFuncRepr,
    argument_inputs: &'a HashMap<String, ArgInput>,
    runner_active: bool,
) -> Option<Element<'a, Message>> {
    if func.arguments.is_empty() {
        return None;
    }

    let controls_enabled = !runner_active;
    let rows: Vec<Element<'_, Message>> = func
        .arguments
        .iter()
        .map(|arg| view_argument_row(arg, argument_inputs.get(&arg.name), controls_enabled))
        .collect();

    let card = container(
        column![
            row![
                text("Arguments").size(14).font(style::SEMIBOLD),
                space::horizontal(),
                button(text("Reset defaults").size(12))
                    .style(style::ghost_button)
                    .padding([4, 8])
                    .on_press_maybe(controls_enabled.then_some(Message::ResetArgDefaults)),
            ]
            .align_y(Alignment::Center),
            container(
                scrollable(column(rows).spacing(8))
                    .direction(style::slim_vertical_direction())
                    .spacing(6)
                    .style(style::slim_scrollable),
            )
            .max_height(240),
        ]
        .spacing(10),
    )
    .padding([12, 16])
    .width(Length::Fill)
    .style(style::panel_card);

    Some(card.into())
}

fn view_argument_row<'a>(
    arg: &'a Argument,
    current_input: Option<&'a ArgInput>,
    controls_enabled: bool,
) -> Element<'a, Message> {
    let text_val = current_input.map_or("", |inp| inp.text.as_str());
    let is_none = current_input.is_some_and(|inp| inp.is_none);

    let type_badge = container(
        text(arg.spec.type_label())
            .size(11)
            .font(style::MONO_MEDIUM),
    )
    .padding([2, 6])
    .style(style::type_pill);

    let label_col = row![
        text(&arg.name).size(13.5).font(style::SEMIBOLD),
        type_badge,
    ]
    .spacing(8)
    .width(210)
    .align_y(Alignment::Center);

    let widget = view_spec_control(&arg.name, &arg.spec, text_val, is_none, controls_enabled);

    row![label_col, widget]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
}

fn view_spec_control<'a>(
    arg_name: &'a str,
    spec: &'a PyArgumentSpec,
    text_val: &'a str,
    is_none: bool,
    controls_enabled: bool,
) -> Element<'a, Message> {
    match spec {
        PyArgumentSpec::Optional { inner, .. } => {
            let inner_enabled = controls_enabled && !is_none;
            let inner_control =
                view_spec_control(arg_name, inner, text_val, false, inner_enabled);
            let name_owned = arg_name.to_owned();

            row![
                container(inner_control).width(Length::Fill),
                checkbox(is_none)
                    .label("None")
                    .size(15)
                    .text_size(12.5)
                    .on_toggle_maybe(controls_enabled.then_some(move |checked| {
                        Message::ArgNoneToggled {
                            name: name_owned.clone(),
                            is_none: checked,
                        }
                    })),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into()
        }
        PyArgumentSpec::Bool(_) => {
            let checked = text_val.trim().parse().unwrap_or(false);
            let name_owned = arg_name.to_owned();
            toggler(checked)
                .label(if checked { "True" } else { "False" })
                .size(17)
                .text_size(12.5)
                .on_toggle_maybe(controls_enabled.then_some(move |val| {
                    Message::ArgBoolToggled {
                        name: name_owned.clone(),
                        value: val,
                    }
                }))
                .into()
        }
        PyArgumentSpec::FilePath(_) | PyArgumentSpec::PathlibPath(_) => {
            let browse_msg = controls_enabled.then(|| Message::BrowseArgFile(arg_name.to_owned()));
            row![
                build_text_input("File path...", arg_name, text_val, controls_enabled),
                button(text("Browse...").size(12.5))
                    .style(style::toolbar_button)
                    .padding([6, 12])
                    .on_press_maybe(browse_msg),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into()
        }
        PyArgumentSpec::DirPath(_) => {
            let browse_msg =
                controls_enabled.then(|| Message::BrowseArgFolder(arg_name.to_owned()));
            row![
                build_text_input("Folder path...", arg_name, text_val, controls_enabled),
                button(text("Browse...").size(12.5))
                    .style(style::toolbar_button)
                    .padding([6, 12])
                    .on_press_maybe(browse_msg),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into()
        }
        PyArgumentSpec::Complex(_) => build_text_input(
            "real, imag (e.g. 1.0, -2.5)",
            arg_name,
            text_val,
            controls_enabled,
        )
        .into(),
        PyArgumentSpec::Bytes(_) => build_text_input(
            "hex bytes (e.g. deadbeef)",
            arg_name,
            text_val,
            controls_enabled,
        )
        .into(),
        PyArgumentSpec::List { .. } => {
            build_text_input("comma-separated values", arg_name, text_val, controls_enabled).into()
        }
        PyArgumentSpec::Int(_) => {
            build_text_input("integer", arg_name, text_val, controls_enabled).into()
        }
        PyArgumentSpec::Float(_) => {
            build_text_input("float", arg_name, text_val, controls_enabled).into()
        }
        PyArgumentSpec::Str(_)
        | PyArgumentSpec::Dynamic
        | PyArgumentSpec::UserDefinedType { .. } => {
            build_text_input("value", arg_name, text_val, controls_enabled).into()
        }
    }
}

fn build_text_input<'a>(
    placeholder: &'a str,
    arg_name: &'a str,
    text_val: &'a str,
    enabled: bool,
) -> iced::widget::TextInput<'a, Message> {
    let name_owned = arg_name.to_owned();
    text_input(placeholder, text_val)
        .padding([6, 10])
        .size(13)
        .width(Length::Fill)
        .style(style::clean_input)
        .on_input_maybe(enabled.then_some(move |value| Message::ArgTextChanged {
            name: name_owned.clone(),
            value,
        }))
        .on_submit_maybe(enabled.then_some(Message::Execute))
}
