// SPDX-License-Identifier: GPL-3.0-or-later

//! Commands dialog (M11, CR-18).
//!
//! The user manages a list of named shell commands. Adding and deleting work
//! and persist; Run is disabled with the reason because running needs the KDE
//! Connect link (CR-19). No button pretends to work.
//!
//! The add form is a page inside this dialog rather than a second dialog:
//! libadwaita hosts one dialog per window, so a nested dialog would replace
//! this one.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;

use crate::core::commands::{CommandEntry, Commands};

pub fn present(parent: &impl IsA<gtk::Widget>, commands: Rc<RefCell<Commands>>) {
    let dialog = adw::Dialog::builder()
        .title(gettext("Commands"))
        .content_width(620)
        .content_height(680)
        .build();

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(
        &gettext("Commands"),
        &gettext("Run predefined commands on the phone"),
    )));

    let back = gtk::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text(gettext("Back to the command list"))
        .visible(false)
        .build();
    back.add_css_class("flat");
    header.pack_start(&back);

    let add = gtk::Button::builder()
        .icon_name("list-add-symbolic")
        .tooltip_text(gettext("Add command"))
        .build();
    add.add_css_class("flat");
    header.pack_end(&add);

    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::SlideLeftRight)
        .build();

    let group = adw::PreferencesGroup::builder()
        .title(gettext("Commands"))
        .description(gettext(
            "Commands run silently. Running needs the companion link.",
        ))
        .build();

    let empty = adw::ActionRow::builder()
        .title(gettext("No commands yet"))
        .subtitle(gettext("Add one with the + button."))
        .build();
    group.add(&empty);

    for entry in commands.borrow().entries() {
        append_row(&group, entry.clone(), &commands, &empty);
    }

    let page = adw::PreferencesPage::new();
    page.set_margin_top(12);
    page.set_margin_bottom(12);
    page.set_margin_start(12);
    page.set_margin_end(12);
    page.add(&group);
    stack.add_titled(&page, Some("list"), &gettext("Commands"));

    let name = adw::EntryRow::builder().title(gettext("Name")).build();
    let line = adw::EntryRow::builder().title(gettext("Command")).build();

    let fields = adw::PreferencesGroup::builder()
        .title(gettext("New command"))
        .description(gettext(
            "Stored on this computer. Running commands from Tumbu is not available yet.",
        ))
        .build();
    fields.add(&name);
    fields.add(&line);

    let form_page = gtk::Box::new(gtk::Orientation::Vertical, 12);
    form_page.set_margin_top(12);
    form_page.set_margin_bottom(12);
    form_page.set_margin_start(12);
    form_page.set_margin_end(12);
    form_page.append(&fields);
    stack.add_titled(&form_page, Some("form"), &gettext("New command"));

    let confirm = gtk::Button::with_label(&gettext("Add"));
    confirm.add_css_class("suggested-action");
    confirm.add_css_class("pill");
    confirm.set_sensitive(false);
    confirm.set_halign(gtk::Align::Start);
    confirm.set_margin_start(12);
    confirm.set_margin_end(12);
    form_page.append(&confirm);

    stack.connect_visible_child_name_notify({
        let back = back.clone();
        let add = add.clone();
        move |stack| {
            let on_form = stack.visible_child_name().as_deref() == Some("form");
            back.set_visible(on_form);
            add.set_visible(!on_form);
        }
    });

    back.connect_clicked({
        let stack = stack.clone();
        move |_| {
            stack.set_visible_child_name("list");
        }
    });

    add.connect_clicked({
        let stack = stack.clone();
        let name = name.clone();
        let line = line.clone();
        let confirm = confirm.clone();
        move |_| {
            name.set_text("");
            line.set_text("");
            confirm.set_sensitive(false);
            stack.set_visible_child_name("form");
        }
    });

    let update_confirm = {
        let confirm = confirm.clone();
        let name = name.clone();
        let line = line.clone();
        move || {
            confirm.set_sensitive(!name.text().trim().is_empty() && !line.text().trim().is_empty());
        }
    };
    for row in [&name, &line] {
        let update = update_confirm.clone();
        row.connect_changed(move |_| update());
    }

    confirm.connect_clicked({
        let stack = stack.clone();
        let commands = Rc::clone(&commands);
        let group = group.clone();
        let empty = empty.clone();
        let name = name.clone();
        let line = line.clone();
        move |_| {
            let entry = CommandEntry {
                name: name.text().trim().to_owned(),
                command: line.text().trim().to_owned(),
            };
            if entry.name.is_empty() || entry.command.is_empty() {
                return;
            }
            commands
                .borrow_mut()
                .add(entry.name.clone(), entry.command.clone());
            commands.borrow().save();
            append_row(&group, entry, &commands, &empty);
            stack.set_visible_child_name("list");
        }
    });

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&stack));
    dialog.set_child(Some(&toolbar));
    dialog.present(Some(parent));
}

fn append_row(
    group: &adw::PreferencesGroup,
    entry: CommandEntry,
    commands: &Rc<RefCell<Commands>>,
    empty: &adw::ActionRow,
) {
    let row = adw::ActionRow::builder()
        .title(&entry.name)
        .subtitle(&entry.command)
        .build();

    let run = gtk::Button::with_label(&gettext("Run"));
    run.add_css_class("pill");
    run.set_sensitive(false);
    run.set_tooltip_text(Some(&gettext(
        "Running commands from Tumbu is not available yet",
    )));

    let delete = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text(gettext("Delete"))
        .build();
    delete.add_css_class("flat");

    row.add_suffix(&run);
    row.add_suffix(&delete);

    delete.connect_clicked({
        let group = group.clone();
        let row = row.clone();
        let empty = empty.clone();
        let commands = Rc::clone(commands);
        move |_| {
            commands
                .borrow_mut()
                .remove_matching(&entry.name, &entry.command);
            commands.borrow().save();
            group.remove(&row);
            empty.set_visible(commands.borrow().entries().is_empty());
        }
    });

    group.add(&row);
    empty.set_visible(false);
}
