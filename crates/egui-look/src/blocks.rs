//! The building blocks. Each one brings its own distances and colours, whatever the [`Ui`] around it has set: in a
//! `MenuBar`, for example, egui leaves two pixels beside the text of a button and takes its colour away.
use crate::keyboard::{self, Kind};
use crate::{CARD_CORNER, DIALOG_CORNER, Pal, pal, sizes, step, theme};
use egui::{
    Atom, Button, Color32, Frame, Label, Layout, Margin, Modal, ModalResponse, Response, RichText, Stroke, StrokeKind,
    Style, TextEdit, TextWrapMode, Ui, Widget,
    accesskit::{Node, Role},
    vec2,
};

/// Adds a widget with the style of [`crate::set_up`], changed by `change`, instead of that of the `Ui`.
fn own(ui: &mut Ui, change: impl FnOnce(&mut Style), widget: impl Widget) -> Response {
    let before = ui.style().clone();
    ui.set_style(ui.ctx().style_of(theme(ui)));
    change(ui.style_mut());
    let response = ui.add(widget);
    ui.set_style(before);
    // egui does not scroll to what Tab reaches; a click and `request_focus` have no direction
    if response.gained_focus() && response.focused_via() != Some(egui::FocusDirection::None) {
        response.scroll_to_me(None);
    }
    response
}

pub(crate) fn hovered(fill: Color32, pal: &Pal) -> Color32 {
    fill.lerp_to_gamma(pal.on_accent, 0.12)
}

/// As [`own`], for a button of this colour. Its ring stands out from what is around the button but hardly from the button,
/// so there is a second one in it when the keyboard is there.
fn own_filled(ui: &mut Ui, fill: Color32, change: impl FnOnce(&mut Style), widget: impl Widget) -> Response {
    let pal = pal(ui);
    let all = |style: &mut Style| {
        filled(style, pal, fill);
        change(style);
    };
    let response = own(ui, all, widget);
    if response.has_focus() {
        let inside = response.rect.shrink(RING);
        ui.painter().rect_stroke(inside, 5.0 - RING, Stroke::new(1.5, pal.on_accent), StrokeKind::Inside);
    }
    response
}

/// So wide is the ring around a coloured button.
const RING: f32 = 2.0;

fn filled(style: &mut Style, pal: &Pal, fill: Color32) {
    let widgets = &mut style.visuals.widgets;
    let ring = Stroke::new(RING, pal.text);
    for (widget, fill, stroke) in [
        (&mut widgets.inactive, fill, Stroke::NONE),
        (&mut widgets.hovered, hovered(fill, pal), Stroke::NONE),
        // pressed, or reached with the keyboard
        (&mut widgets.active, hovered(fill, pal), ring),
    ] {
        (widget.weak_bg_fill, widget.bg_stroke, widget.fg_stroke.color) = (fill, stroke, pal.on_accent);
    }
}

/// The button for what the window is there for. One per window, and the one Enter presses.
pub fn main_button(ui: &mut Ui, text: &str) -> Response {
    filled_button(ui, Kind::Main, text, pal(ui).accent)
}

/// Instead of [`main_button`] when something is lost for good. In a [`dialog`] Enter presses the button after it.
pub fn danger_button(ui: &mut Ui, text: &str) -> Response {
    // An id of its own. egui counts them, and a main button that was in this place a moment ago would leave the focus
    // to it: the next Enter would delete.
    let own = egui::Id::unique(text).value() as usize;
    ui.skip_ahead_auto_ids(own);
    let response = filled_button(ui, Kind::Danger, text, pal(ui).danger);
    ui.skip_ahead_auto_ids(own.wrapping_neg());
    response
}

/// With its text in the middle, where egui follows the `Ui` around it, and never on two lines.
fn text_button(ui: &Ui, text: &str) -> Button<'static> {
    let atoms = (Atom::grow(), text.to_owned(), Atom::grow());
    Button::new(atoms).gap(0.0).wrap_mode(TextWrapMode::Extend).min_size(vec2(sizes(ui.ctx()).button, 0.0))
}

fn filled_button(ui: &mut Ui, kind: Kind, text: &str, fill: Color32) -> Response {
    let button = text_button(ui, text);
    keyboard::block(ui, kind, |ui| own_filled(ui, fill, |_| {}, button))
}

/// Every other button.
pub fn button(ui: &mut Ui, text: &str) -> Response {
    let button = text_button(ui, text);
    keyboard::block(ui, Kind::Other, |ui| own(ui, |_| {}, button))
}

/// A button that is only a sign from [`crate::icon`]. `name` is what it does: for the tooltip and for programs that
/// read the screen aloud.
pub fn icon_button(ui: &mut Ui, sign: &str, name: &str) -> Response {
    let sizes = sizes(ui.ctx());
    let button = Button::new(RichText::new(sign).size(sizes.text + 4.0))
        .frame_when_inactive(false)
        .min_size(egui::Vec2::splat(sizes.height));
    let response = own(ui, |style| style.spacing.button_padding = vec2(step::XS, 0.0), button);
    response.ctx.accesskit_node_builder(response.id, |node| node.set_label(name));
    response.on_hover_text(name).on_disabled_hover_text(name)
}

/// The coloured button in a menu bar, for example for a new version. It is as high as the bar.
pub fn bar_button(ui: &mut Ui, text: &str) -> Response {
    let (pal, height) = (pal(ui), ui.spacing().interact_size.y);
    let change = |style: &mut Style| {
        style.spacing.button_padding = vec2(step::S, 0.0);
        style.spacing.interact_size.y = height;
    };
    own_filled(ui, pal.accent, change, Button::new(text).wrap_mode(TextWrapMode::Extend))
}

/// A menu bar whose menus and entries have room beside their text, and whose checkboxes can be seen. In egui's own
/// it is two pixels, and without the border that egui takes away in menus an empty checkbox is white on white.
pub fn menu_bar<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    let pal = pal(ui);
    let menu = |style: &mut Style| {
        egui::containers::menu::menu_style(style);
        style.spacing.button_padding = vec2(step::S, 0.0);
        style.visuals.widgets.inactive.bg_fill = menu_box(pal);
    };
    let bar = move |style: &mut Style| {
        menu(style);
        style.spacing.item_spacing.x = 0.0;
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, pal.text);
    };
    let config = egui::containers::menu::MenuConfig::new().style(menu);
    egui::MenuBar::new().style(bar).config(config).ui(ui, content).inner
}

/// A slider whose rail can be seen. egui paints it like the inside of a checkbox. The width is that of the `Ui`.
pub fn slider(ui: &mut Ui, slider: egui::Slider<'_>) -> Response {
    let (pal, width) = (pal(ui), ui.spacing().slider_width);
    let change = |style: &mut Style| {
        style.spacing.slider_width = width;
        style.visuals.widgets.inactive.bg_fill = rail(pal);
        style.visuals.selection.bg_fill = pal.accent;
    };
    own(ui, change, slider.trailing_fill(true))
}

/// Stands out from the menu, as the check mark does from it, see the test.
pub(crate) fn menu_box(pal: &Pal) -> Color32 {
    pal.card.lerp_to_gamma(pal.weak, 0.7)
}

/// WCAG 2.2: 3 for parts one has to see, see the test.
pub(crate) fn rail(pal: &Pal) -> Color32 {
    pal.card.lerp_to_gamma(pal.weak, 0.8)
}

/// Around empty checkboxes and fields. They stand on every background, so it lets that shine through; 3 here too.
pub(crate) fn border(pal: &Pal) -> Color32 {
    pal.weak.gamma_multiply(0.7)
}

/// A label and what it is for beside it. All rows of a window have the same column for the labels. It may be empty for
/// something with a text of its own, such as a checkbox. Programs that read the screen aloud say both.
pub fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    let sizes = sizes(ui.ctx());
    ui.horizontal(|ui| {
        let size = vec2(sizes.label, sizes.height);
        let shown = ui.allocate_ui_with_layout(size, Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(size.x);
            ui.add(Label::new(label).wrap())
        });
        let response = add(ui);
        if label.is_empty() {
            return response;
        }
        let own = response.ctx.accesskit_node_builder(response.id, own_name).flatten().filter(|own| own != label);
        // takes the place of its own name
        let response = response.labelled_by(shown.inner.id);
        match own {
            Some(own) => response.accessible_name(format!("{label} {own}")),
            None => response,
        }
    })
    .inner
}

/// The text of a widget. Without one egui takes the tooltip, which is read anyway; only for a button is that its name.
fn own_name(node: &mut Node) -> Option<String> {
    let is_text = |name: &&str| node.role() == Role::Button || node.description() != Some(*name);
    node.label().filter(is_text).map(str::to_owned)
}

/// A line to type into, with its label.
pub fn field(ui: &mut Ui, label: &str, text: &mut String) -> Response {
    row(ui, label, |ui| {
        let edit = TextEdit::singleline(text).desired_width(f32::INFINITY).align(egui::Align2::LEFT_CENTER);
        keyboard::block(ui, Kind::Field, |ui| own(ui, |_| {}, edit))
    })
}

/// What belongs together, with a line around it. Takes the whole width.
pub fn card<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = Frame::new()
        .fill(pal(ui).card)
        .stroke(Stroke::new(1.0, pal(ui).line))
        .corner_radius(CARD_CORNER)
        .inner_margin(Margin::same(sizes(ui.ctx()).card as i8));
    let show = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        content(ui)
    };
    frame.show(ui, show).inner
}

/// The frame of [`dialog`], for windows that stand elsewhere.
pub fn dialog_frame(ctx: &egui::Context) -> Frame {
    Frame::popup(&ctx.global_style()).corner_radius(DIALOG_CORNER).inner_margin(Margin::same(sizes(ctx).dialog as i8))
}

/// A question in the middle of the window: title, content and, at the end of `content`, [`buttons`].
///
/// It opens with the keyboard on the first [`field`], or else on the [`main_button`], but after a [`danger_button`] on
/// the button behind that, Cancel. Enter presses the main button, from a field too; so a program does not look for
/// Enter itself. What the program gives the focus to keeps it. After it is closed with the keyboard, the focus goes back
/// to where it was; for the rows of a list see [`modal_keyboard`](crate::modal_keyboard).
///
/// `should_close` of the answer is true after Esc and after a click beside it; whoever may lose what was typed only
/// looks at Esc.
pub fn dialog<R>(ctx: &egui::Context, title: &str, width: f32, content: impl FnOnce(&mut Ui) -> R) -> ModalResponse<R> {
    Modal::new(egui::Id::unique(("egui-look dialog", title)))
        .frame(dialog_frame(ctx))
        .backdrop_color(Color32::from_black_alpha(110))
        .show(ctx, |ui| {
            ui.set_width(width.min(ctx.content_rect().width() - 2.0 * (sizes(ctx).dialog + step::S)));
            let heading = ui.heading(title);
            name_dialog(ui, &heading);
            ui.add_space(step::S);
            keyboard::begin(ui, true);
            let answer = content(ui);
            keyboard::end(ui);
            answer
        })
}

/// Tells programs that read the screen aloud what an [`egui::Modal`] of the program's own is called: like its heading,
/// which stands in `ui` or deeper. [`dialog`] does that by itself.
pub fn name_dialog(ui: &Ui, heading: &Response) {
    if let Some(window) = ui.stack().iter().find(|stack| stack.kind() == Some(egui::UiKind::Modal)) {
        let name = heading.id.accesskit_id();
        ui.ctx().accesskit_node_builder(window.unique_id, |node| node.set_labelled_by([name]));
    }
}

/// The last row of a dialog: first the main button, then the others, Cancel last.
pub fn buttons<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(step::L - ui.spacing().item_spacing.y);
    ui.horizontal(content).inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Density, icon, set_up};
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    const ALL: [Density; 3] = [Density::Compact, Density::Normal, Density::Large];

    fn rig<'a>(density: Density, draw: impl FnMut(&mut Ui) + 'a) -> Harness<'a> {
        let mut rig = Harness::builder()
            .with_size([900.0, 600.0])
            .with_context_setup(move |ctx| set_up(ctx, density))
            .build_ui(draw);
        rig.run_steps(3);
        rig
    }

    fn text_width(ui: &Ui, text: &str) -> f32 {
        let font = egui::TextStyle::Button.resolve(ui.style());
        ui.painter().layout_no_wrap(text.into(), font, Color32::WHITE).size().x
    }

    type Block = fn(&mut Ui, &str) -> Response;
    type Distance = fn(Density) -> f32;

    #[test]
    fn buttons_keep_their_distances_everywhere() {
        const TEXT: &str = "A text that is wider than any button has to be";
        let icon: Block = |ui, text| icon_button(ui, icon::GEAR, text);
        let blocks: [(&str, Block, Distance); 5] = [
            ("main", main_button, |density| density.sizes().inside),
            ("danger", danger_button, |density| density.sizes().inside),
            ("button", button, |density| density.sizes().inside),
            ("bar", bar_button, |_| step::S),
            ("icon", icon, |_| 0.0),
        ];
        for density in ALL {
            for (name, block, beside) in blocks {
                rig(density, |ui| {
                    let free = block(ui, TEXT).rect;
                    let bar = egui::MenuBar::new().ui(ui, |ui| block(ui, TEXT).rect).inner;
                    let own_bar = menu_bar(ui, |ui| block(ui, TEXT).rect);
                    for rect in [free, bar, own_bar] {
                        assert_eq!(rect.width().round(), free.width().round(), "{density:?}, {name}");
                        assert!(rect.height() >= density.sizes().height - 0.5, "{density:?}, {name}: {rect:?}");
                    }
                    if name == "icon" {
                        assert!(free.width() >= density.sizes().text + 4.0 + step::S, "{density:?}, {name}: {free:?}");
                    } else {
                        let room = (free.width() - text_width(ui, TEXT)) / 2.0;
                        assert!((room - beside(density)).abs() < 1.0, "{density:?}, {name}: {room}");
                    }
                });
            }
        }
    }

    #[test]
    fn short_texts_are_in_the_middle() {
        let mut middle = 0.0;
        let rig = rig(Density::Normal, |ui| middle = button(ui, "OK").rect.center().x);
        let texts = rig.output().shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.visual_bounding_rect().center().x),
            _ => None,
        });
        let found: Vec<f32> = texts.collect();
        drop(rig);
        assert!(found.len() == 1 && (found[0] - middle).abs() < 1.5, "{found:?}, {middle}");
    }

    #[test]
    fn the_style_around_a_block_stays() {
        rig(Density::Normal, |ui| {
            ui.spacing_mut().button_padding = vec2(1.0, 1.0);
            main_button(ui, "OK");
            assert_eq!(ui.spacing().button_padding, vec2(1.0, 1.0));
        });
    }

    #[test]
    fn menus_have_room_beside_their_text() {
        rig(Density::Normal, |ui| {
            let menu = menu_bar(ui, |ui| ui.menu_button("File", |_| {}).response.rect);
            let room = (menu.width() - text_width(ui, "File")) / 2.0;
            assert!((room - step::S).abs() < 1.0, "{room}");
        });
    }

    #[test]
    fn fields_and_buttons_line_up() {
        for density in ALL {
            let mut text = String::from("Text");
            rig(density, |ui| {
                let field = field(ui, "Name", &mut text).rect.height();
                assert_eq!((field, button(ui, "OK").rect.height()), (density.sizes().height, density.sizes().height));
            });
        }
    }

    /// WCAG 1.4.11 and 2.4.11: 3 for the ring around what the keyboard has reached, beside the colour of the button as well.
    #[test]
    fn the_focus_can_be_seen_on_coloured_buttons() {
        use crate::tests::contrast;
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let pal = crate::pal_of(theme);
            for (block, fill) in [
                (main_button as fn(&mut Ui, &str) -> Response, pal.accent),
                (danger_button, pal.danger),
                (bar_button, pal.accent),
            ] {
                let mut rig = rig(Density::Normal, |ui| _ = block(ui, "Go"));
                rig.ctx.set_theme(theme);
                rig.get_by_label("Go").focus();
                rig.run_steps(3);
                let place = rig.get_by_label("Go").rect().expand(0.5);
                let ring = |shape: &egui::epaint::ClippedShape| match &shape.shape {
                    egui::Shape::Rect(r) if r.stroke.width > 0.0 && place.contains_rect(r.rect) => Some(r.stroke.color),
                    _ => None,
                };
                let rings: Vec<Color32> = rig.output().shapes.iter().filter_map(ring).collect();
                for beside in [hovered(fill, pal), pal.card] {
                    let best = rings.iter().map(|&ring| contrast(ring, beside)).fold(0.0, f32::max);
                    assert!(best >= 3.0, "{theme:?} {fill:?} {beside:?}: {best:.2}");
                }
            }
        }
    }

    #[test]
    fn a_dialog_has_a_margin_and_can_be_operated() {
        let (mut name, mut pressed) = (String::new(), "");
        let mut rig = rig(Density::Normal, |ui| {
            let answer = dialog(ui.ctx(), "Title", 400.0, |ui| {
                field(ui, "Name", &mut name);
                buttons(ui, |ui| {
                    if main_button(ui, "Save").clicked() {
                        pressed = "Save";
                    }
                    button(ui, "Cancel");
                });
                ui.min_rect()
            });
            let outside = answer.response.rect;
            assert!(outside.left() + step::XL <= answer.inner.left() + 0.5, "{outside:?} {:?}", answer.inner);
        });
        rig.get_by_role_and_label(egui::accesskit::Role::Dialog, "Title");
        // found by the label beside it
        rig.get_by_role_and_label(egui::accesskit::Role::TextInput, "Name").focus();
        rig.run_steps(2);
        rig.get_by_label("Save").click();
        rig.run_steps(2);
        drop(rig);
        assert_eq!(pressed, "Save");
    }

    /// WCAG 2.4.7. A click or a program that sets the focus leaves the content where it is.
    #[test]
    fn the_keyboard_brings_a_button_into_sight() {
        let mut offset = 0.0;
        let mut scrolled = |act: fn(&mut Harness)| {
            let mut rig = rig(Density::Normal, |ui| {
                let area = egui::ScrollArea::vertical().max_height(100.0);
                let blocks = [button, main_button, danger_button];
                offset = area
                    .show(ui, |ui| (0..9).for_each(|i| _ = blocks[i % 3](ui, &i.to_string())))
                    .state
                    .clamped_offset()
                    .y;
            });
            act(&mut rig);
            rig.run_steps(5);
            drop(rig);
            offset
        };
        let tab = |rig: &mut Harness| {
            (0..9).for_each(|_| {
                rig.key_press(egui::Key::Tab);
                rig.run_steps(1);
            })
        };
        let last = 9.0 * (Density::Normal.sizes().height + step::S) - step::S - 100.0;
        assert!((scrolled(tab) - last).abs() < 1.0);
        assert!(scrolled(|rig| rig.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Tab)) > last - 1.0);
        // the third one is cut off at the bottom
        assert_eq!(scrolled(|rig| rig.get_by_label("2").click()), 0.0);
        assert_eq!(scrolled(|rig| rig.get_by_label("8").focus()), 0.0);
    }

    /// Opens a dialog with Enter on a button behind it, then does what `act` says. Answers what was pressed.
    fn pressed(content: fn(&mut Ui, &mut String) -> &'static str, act: impl FnOnce(&mut Harness)) -> Vec<&'static str> {
        let (mut open, mut text, mut pressed) = (false, String::new(), vec![]);
        let mut rig = rig(Density::Normal, |ui| {
            if ui.button("Open").clicked() {
                pressed.push("Open");
                open = true;
            }
            if open {
                match dialog(ui.ctx(), "Title", 400.0, |ui| content(ui, &mut text)).inner {
                    "" => (),
                    name => pressed.push(name),
                }
            }
        });
        press(&mut rig, egui::Key::Tab);
        press(&mut rig, egui::Key::Enter);
        act(&mut rig);
        drop(rig);
        assert_eq!(pressed.remove(0), "Open");
        pressed
    }

    /// By its label alone one finds the dialog.
    fn heading<'a>(rig: &'a Harness, title: &str) -> egui_kittest::Node<'a> {
        rig.get_all_by_role(egui::accesskit::Role::Label)
            .find(|label| label.accesskit_node().value().as_deref() == Some(title))
            .unwrap()
    }

    fn press(rig: &mut Harness, key: egui::Key) {
        rig.key_press(key);
        rig.run_steps(3);
    }

    /// The main button or the danger button, and Cancel.
    fn answers(ui: &mut Ui, yes: Block, name: &'static str) -> &'static str {
        buttons(ui, |ui| {
            let yes = yes(ui, name).clicked();
            let no = button(ui, "Cancel").clicked();
            assert!(!(yes && no));
            if yes { name } else { ["", "Cancel"][no as usize] }
        })
    }

    #[test]
    fn enter_presses_the_main_button_once() {
        let save = |ui: &mut Ui, _: &mut String| answers(ui, main_button, "Save");
        // the Enter that opens the dialog does not answer it
        assert_eq!(pressed(save, |_| ()), [""; 0]);
        assert_eq!(pressed(save, |rig| press(rig, egui::Key::Enter)), ["Save"]);
        // after a click on nothing as well
        let nothing = |rig: &mut Harness| {
            heading(rig, "Title").click();
            rig.run_steps(3);
            assert_eq!(rig.ctx.memory(|memory| memory.focused()), None);
            press(rig, egui::Key::Enter);
        };
        assert_eq!(pressed(save, nothing), ["Save"]);
        let tab = |rig: &mut Harness| [egui::Key::Tab, egui::Key::Enter].map(|key| press(rig, key));
        assert_eq!(pressed(save, |rig| _ = tab(rig)), ["Cancel"]);
        let locked = |ui: &mut Ui, _: &mut String| {
            let save = ui.add_enabled_ui(false, |ui| main_button(ui, "Save")).inner;
            ["", "Save"][save.clicked() as usize]
        };
        assert_eq!(pressed(locked, |rig| press(rig, egui::Key::Enter)), [""; 0]);
    }

    #[test]
    fn enter_never_presses_a_danger_button_by_itself() {
        let delete = |ui: &mut Ui, _: &mut String| answers(ui, danger_button, "Delete");
        assert_eq!(pressed(delete, |rig| press(rig, egui::Key::Enter)), ["Cancel"]);
        let typed = |ui: &mut Ui, text: &mut String| {
            field(ui, "Name", text);
            answers(ui, danger_button, "Delete")
        };
        assert_eq!(pressed(typed, |rig| (0..3).for_each(|_| press(rig, egui::Key::Enter))), [""; 0]);
        // only who goes there presses it
        let back = |rig: &mut Harness| {
            rig.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Tab);
            rig.run_steps(3);
            press(rig, egui::Key::Enter);
        };
        assert_eq!(pressed(delete, back), ["Delete"]);
    }

    #[test]
    fn a_dialog_opens_in_its_field_and_enter_saves() {
        let content = |ui: &mut Ui, text: &mut String| {
            let id = field(ui, "Name", text).id;
            let answer = answers(ui, main_button, "Save");
            if answer == "Save" {
                assert_eq!(text, "abc");
            }
            assert!(!ui.memory(|memory| memory.has_focus(id)) || text.is_empty() || text == "abc");
            answer
        };
        let type_and_save = |rig: &mut Harness| {
            rig.event(egui::Event::Text("abc".into()));
            rig.run_steps(3);
            press(rig, egui::Key::Enter);
        };
        assert_eq!(pressed(content, type_and_save), ["Save"]);
    }

    #[test]
    fn enter_is_for_the_dialog_in_front() {
        let mut pressed = vec![];
        let mut rig = rig(Density::Normal, |ui| {
            for name in ["Behind", "In front"] {
                if !pressed.contains(&name) && dialog(ui.ctx(), name, 400.0, |ui| main_button(ui, "OK")).inner.clicked()
                {
                    pressed.push(name);
                }
            }
        });
        // a click on nothing: neither has the keyboard any more
        heading(&rig, "In front").click();
        rig.run_steps(3);
        press(&mut rig, egui::Key::Enter);
        press(&mut rig, egui::Key::Enter);
        drop(rig);
        assert_eq!(pressed, ["In front", "Behind"]);
    }

    /// A program may have fields of its own, and Tab reaches what is not from here.
    #[test]
    fn a_dialog_takes_the_keyboard_from_nobody() {
        let content = |ui: &mut Ui, text: &mut String| {
            let own = ui.text_edit_singleline(text);
            if text.is_empty() {
                own.request_focus();
            }
            ui.checkbox(&mut false, "Check");
            answers(ui, main_button, "Save")
        };
        let focused = |rig: &Harness, label: &str| rig.get_by_label(label).is_focused();
        pressed(content, |rig| {
            rig.event(egui::Event::Text("abc".into()));
            rig.run_steps(3);
            assert_eq!(rig.get_by_role(egui::accesskit::Role::TextInput).value().as_deref(), Some("abc"));
            for label in ["Check", "Save", "Cancel"] {
                press(rig, egui::Key::Tab);
                assert!(focused(rig, label), "{label}");
            }
            // once around
            press(rig, egui::Key::Tab);
            press(rig, egui::Key::Tab);
            assert!(focused(rig, "Check"));
        });
    }

    #[test]
    fn without_a_label_a_row_keeps_the_name_of_what_is_in_it() {
        rig(Density::Normal, |ui| {
            row(ui, "", |ui| ui.checkbox(&mut false, "Look for updates"));
        })
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Look for updates");
    }

    /// The label of the row and the text of what is in it, as name or as value.
    #[test]
    fn a_row_and_what_is_in_it_are_read_aloud() {
        type Part = fn(&mut Ui) -> Response;
        fn combo(ui: &mut Ui) -> Response {
            egui::ComboBox::from_id_salt("combo").selected_text("Own").show_ui(ui, |_| {}).response
        }
        fn line(ui: &mut Ui) -> Response {
            ui.text_edit_singleline(&mut String::from("Own"))
        }
        let parts: [(&str, Part, Role, &str, Option<&str>); 11] = [
            ("button", |ui| button(ui, "Own"), Role::Button, "Row Own", None),
            ("sign", |ui| icon_button(ui, icon::X, "Own"), Role::Button, "Row Own", None),
            ("checkbox", |ui| ui.checkbox(&mut false, "Own"), Role::CheckBox, "Row Own", None),
            ("radio", |ui| ui.radio(false, "Own"), Role::RadioButton, "Row Own", None),
            ("list", combo, Role::ComboBox, "Row", Some("Own")),
            ("slider", |ui| slider(ui, egui::Slider::new(&mut 5, 0..=9)), Role::Slider, "Row", Some("5")),
            // egui itself puts both together
            (
                "slider, text",
                |ui| slider(ui, egui::Slider::new(&mut 5, 0..=9).text("Own")),
                Role::Slider,
                "Own Row",
                Some("5"),
            ),
            ("field", line, Role::TextInput, "Row", Some("Own")),
            // named like the row by the program itself: once is enough
            (
                "number, named",
                |ui| ui.add(egui::DragValue::new(&mut 5)).accessible_name("Row"),
                Role::SpinButton,
                "Row",
                Some("5"),
            ),
            // a tooltip is read as the description, it is no text of the widget
            ("list, tooltip", |ui| combo(ui).on_hover_text("Tip"), Role::ComboBox, "Row", Some("Own")),
            ("field, tooltip", |ui| line(ui).on_hover_text("Tip"), Role::TextInput, "Row", Some("Own")),
        ];
        let read = parts.map(|(what, part, role, ..)| {
            let rig = rig(Density::Normal, |ui| _ = row(ui, "Row", part));
            let node = rig.get_by_role(role);
            let node = node.accesskit_node();
            let value = node.value().or_else(|| node.numeric_value().map(|number| number.to_string()));
            (what, node.label().unwrap_or_default(), value)
        });
        let expected = parts.map(|(what, _, _, name, value)| (what, name.to_owned(), value.map(str::to_owned)));
        assert_eq!(read, expected);
    }

    #[test]
    fn a_sign_has_a_name() {
        rig(Density::Normal, |ui| {
            icon_button(ui, icon::GEAR, "Settings");
        })
        .get_by_label("Settings");
    }
}
