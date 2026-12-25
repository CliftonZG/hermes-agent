//! Settings › Appearance: the design system, color mode and accent, plus where custom design
//! systems are read from.

use astra::prelude::*;

use crate::app::AppState;
use crate::design::{Mode, Theme};
use crate::ui::{badge, banner, card, hairline, node, page_header, rgba, section, Tone};

pub const AREA_LABEL: &str = "Settings";

fn segment(
    label: &'static str,
    active: bool,
    th: Theme,
    on_click: impl Fn() + 'static,
) -> impl View {
    HStack::new(0.0)
        .push(
            text(label)
                .font_size(th.t.body - 1.0)
                .medium()
                .foreground(rgba(if active {
                    th.c.text
                } else {
                    th.c.text_tertiary
                })),
        )
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .size(88.0, 30.0)
        .rounded(th.r.control)
        .background(rgba(if active {
            th.c.elevated
        } else {
            th.c.control.alpha(0.0)
        }))
        .hover_background(rgba(if active {
            th.c.elevated
        } else {
            th.c.control_hover
        }))
        .selected(active)
        .role(SemanticsRoleTag::Tab)
        .a11y_label(label)
        .on_click(on_click)
}

fn mode_control(state: AppState, th: Theme) -> impl View {
    let mode = state.mode();
    HStack::new(2.0)
        .push(segment("Dark", mode == Mode::Dark, th, move || {
            state.set_mode(Mode::Dark)
        }))
        .push(segment("Light", mode == Mode::Light, th, move || {
            state.set_mode(Mode::Light)
        }))
        .pad(2.0)
        .rounded(th.r.control + 2.0)
        .background(rgba(th.c.control))
        .role(SemanticsRoleTag::TabList)
}

fn row(
    title: &str,
    description: &str,
    trailing: impl View + 'static,
    width: f32,
    th: Theme,
) -> impl View {
    HStack::new(12.0)
        .push(
            VStack::new(3.0)
                .push(
                    text(title.to_owned())
                        .font_size(th.t.body)
                        .medium()
                        .foreground(rgba(th.c.text)),
                )
                .push(
                    text(description.to_owned())
                        .font_size(th.t.meta)
                        .foreground(rgba(th.c.text_tertiary))
                        .wrap(true)
                        .max_size(width - 320.0, 200.0),
                ),
        )
        .push(spacer())
        .push(trailing)
        .align_items(CrossAlign::Center)
        .width(width - 32.0)
        .pad_xy(0.0, 16.0)
}

#[must_use]
pub fn view(state: AppState, frame: (f32, f32), th: Theme) -> impl View {
    let (width, height) = frame;
    let column = (width - 2.0 * th.s.page_inset).min(th.s.page);
    let appearance = state.appearance.get();
    let current = appearance.system().clone();

    let mut systems = VStack::new(0.0);
    for (index, system) in appearance.systems.iter().enumerate() {
        if index > 0 {
            systems = systems.push(hairline(column - 32.0, th));
        }
        let selected = system.name == current.name;
        let name = system.name.clone();
        let mut title = HStack::new(8.0).push(
            text(system.label.clone())
                .font_size(th.t.body)
                .medium()
                .foreground(rgba(th.c.text)),
        );
        if selected {
            title = title.push(badge("In use", Tone::Brand, th));
        }
        // One preview chip showing the system's canvas, stage and brand as stripes, so it reads as
        // a theme swatch rather than three checkboxes.
        let preview = system.theme(state.mode(), "");
        // A single rounded chip: the system's stage with its brand as an inset dot. Reads as a
        // color swatch, not a checkbox.
        let swatch = HStack::new(0.0)
            .push(
                box_view()
                    .size(16.0, 16.0)
                    .rounded(th.r.round)
                    .background(rgba(preview.c.brand)),
            )
            .align_items(CrossAlign::Center)
            .justify_content(MainJustify::Center)
            .size(56.0, 28.0)
            .rounded(th.r.chip + 3.0)
            .background(rgba(preview.c.stage))
            .border(1.0, rgba(th.c.hairline));
        systems = systems.push(
            HStack::new(12.0)
                .push(
                    VStack::new(3.0)
                        .push(title.align_items(CrossAlign::Center))
                        .push(
                            text(system.description.clone())
                                .font_size(th.t.meta)
                                .foreground(rgba(th.c.text_tertiary))
                                .wrap(true)
                                .max_size(column - 200.0, 200.0),
                        ),
                )
                .push(spacer())
                .push(swatch)
                .align_items(CrossAlign::Center)
                .width(column - 32.0)
                .pad_xy(12.0, 14.0)
                .rounded(th.r.surface)
                .background(rgba(if selected {
                    th.c.row_selected
                } else {
                    th.c.row_hover.alpha(0.0)
                }))
                .hover_background(rgba(th.c.row_hover))
                .selected(selected)
                .role(SemanticsRoleTag::ListItem)
                .a11y_label(system.label.clone())
                .on_click(move || state.set_design_system(name.clone())),
        );
    }

    let mut look = VStack::new(0.0).push(row(
        "Color mode",
        "Dark navy or light surfaces.",
        mode_control(state, th),
        column,
        th,
    ));
    if !current.accents.is_empty() {
        let chosen = appearance.prefs.accent.clone();
        let mut swatches = HStack::new(8.0);
        for accent in &current.accents {
            let active = chosen == accent.name || (chosen.is_empty() && accent.name == "blue");
            let name = accent.name.clone();
            let swatch = HStack::new(0.0)
                .push(if active {
                    node(dot(8.0).background(rgba(accent.on)))
                } else {
                    node(box_view().size(1.0, 1.0))
                })
                .size(22.0, 22.0)
                .align_items(CrossAlign::Center)
                .justify_content(MainJustify::Center)
                .rounded(th.r.round)
                .background(rgba(accent.fill))
                .border(
                    if active { 2.0 } else { 1.0 },
                    rgba(if active { th.c.text } else { th.c.hairline }),
                )
                .selected(active)
                .role(SemanticsRoleTag::Button)
                .a11y_label(format!("Accent {}", accent.name))
                .on_click(move || state.set_accent(name.clone()));
            swatches = swatches.push(swatch);
        }
        look = look.push(hairline(column - 32.0, th)).push(row(
            "Accent",
            "The color of primary actions and selection.",
            swatches,
            column,
            th,
        ));
    }

    let mut page = VStack::new(th.s.rhythm)
        .push(page_header(
            AREA_LABEL,
            "How Hermes looks on this machine.",
            column,
            th,
        ))
        .push(section("Design system", card(systems, column, th), th));
    if current.name != appearance.launched_with {
        page = page.push(banner(
            "Colors and shapes changed now. The new design system's fonts apply the next time Hermes starts.",
            Tone::Brand,
            column,
            th,
        ));
    }
    for problem in &appearance.problems {
        page = page.push(banner(problem.clone(), Tone::Bad, column, th));
    }
    page = page.push(section("Look", card(look, column, th), th)).push(
        text(format!(
            "Add your own design systems as JSON files in {}.",
            crate::design::user_dir().display()
        ))
        .font_size(th.t.meta)
        .foreground(rgba(th.c.text_quaternary))
        .wrap(true)
        .max_size(column, 200.0),
    );
    scroll_view(width, height, height)
        .push(
            HStack::new(0.0)
                .push(page.width(column).pad_xy(0.0, th.s.page_top))
                .width(width)
                .justify_content(MainJustify::Center),
        )
        .scroll_id("settings.page")
        .background(rgba(th.c.stage.alpha(0.0)))
}
