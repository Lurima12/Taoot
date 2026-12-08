// SPDX-License-Identifier: GPL-3.0-or-later

//! Commands dialog (M11, CR-18/CR-19/CR-20).
//!
//! Two lists:
//! * **On the phone** — a line sent to the phone with `adb shell`. Destructive
//!   lines ask first and the output streams into this dialog.
//! * **On this computer** — offered to the paired phone through KDE Connect's
//!   RunCommand plugin. When the phone runs one it executes here, without a
//!   shell (C3), so pipes and redirection do not work.
//!
//! The add form is a page inside this dialog rather than a second dialog:
//! libadwaita hosts one dialog per window, so a nested dialog would replace
//! this one. Commands stay in `core`; this file only drives the widgets.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;

use crate::core::commands::{CommandEntry, Commands};
use crate::core::plugins::{Plugin, Plugins};
use crate::core::terminal::{self, CommandSpec, Terminal, TerminalEvent};
use crate::core::toolchain::Toolchain;

pub fn present(
    parent: &impl IsA<gtk::Widget>,
    commands: Rc<RefCell<Commands>>,
    plugins: Rc<RefCell<Plugins>>,
    target: Rc<dyn Fn() -> Option<(Toolchain, String)>>,
    on_offered_changed: Rc<dyn Fn()>,
) {
    let dialog = adw::Dialog::builder()
        .title(gettext("Commands"))
        .content_width(640)
        .content_height(760)
        .build();

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(
        &gettext("Commands"),
        &gettext("Run commands on the phone, or offer some to it"),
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

    // --- On the phone -----------------------------------------------------
    let phone_group = adw::PreferencesGroup::builder()
        .title(gettext("On the phone"))
        .description(gettext(
            "Each line runs as a shell command on the phone over adb. Destructive lines ask first.",
        ))
        .build();
    let phone_empty = adw::ActionRow::builder()
        .title(gettext("No commands yet"))
        .subtitle(gettext("Add one with the + button."))
        .build();
    phone_group.add(&phone_empty);

    // --- On this computer -------------------------------------------------
    let offered_group = adw::PreferencesGroup::builder()
        .title(gettext("On this computer"))
        .description(gettext(
            "The phone's KDE Connect app lists these under Run command and they run here. They are split into arguments and started without a shell, so pipes and redirection do not work.",
        ))
        .build();
    let offered_empty = adw::ActionRow::builder()
        .title(gettext("Nothing offered to the phone yet"))
        .subtitle(gettext("Add one with the + button."))
        .build();
    offered_group.add(&offered_empty);

    // --- Output of the phone commands ------------------------------------
    let output_group = adw::PreferencesGroup::builder()
        .title(gettext("Output"))
        .build();
    let run_status = gtk::Label::builder()
        .label(gettext("Nothing has run yet."))
        .xalign(0.0)
        .wrap(true)
        .build();
    run_status.add_css_class("dim-label");
    output_group.add(&run_status);

    let output = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::WordChar)
        .build();
    output.add_css_class("monospace");
    let output_scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(140)
        .child(&output)
        .build();
    output_group.add(&output_scroller);
    output_group.set_visible(false);

    let page = adw::PreferencesPage::new();
    page.set_margin_top(12);
    page.set_margin_bottom(12);
    page.set_margin_start(12);
    page.set_margin_end(12);
    page.add(&phone_group);
    page.add(&offered_group);
    page.add(&output_group);
    stack.add_titled(&page, Some("list"), &gettext("Commands"));

    // --- Add form ---------------------------------------------------------
    let name = adw::EntryRow::builder().title(gettext("Name")).build();
    let line = adw::EntryRow::builder().title(gettext("Command")).build();

    let places = gtk::StringList::new(&[&gettext("On the phone"), &gettext("On this computer")]);
    let where_row = adw::ComboRow::builder()
        .title(gettext("Runs on"))
        .model(&places)
        .build();

    let fields = adw::PreferencesGroup::builder()
        .title(gettext("New command"))
        .build();
    fields.add(&where_row);
    fields.add(&name);
    fields.add(&line);
    let hint = gtk::Label::builder()
        .label(gettext(
            "On the phone: a shell line for adb, for example input keyevent 26.",
        ))
        .xalign(0.0)
        .wrap(true)
        .build();
    hint.add_css_class("dim-label");
    hint.add_css_class("caption");
    fields.add(&hint);

    where_row.connect_selected_notify({
        let hint = hint.clone();
        move |row| {
            hint.set_label(&if row.selected() == 0 {
                gettext("On the phone: a shell line for adb, for example input keyevent 26.")
            } else {
                gettext(
                    "On this computer: a command offered to the phone, for example loginctl lock-session.",
                )
            });
        }
    });

    let form_page = gtk::Box::new(gtk::Orientation::Vertical, 12);
    form_page.set_margin_top(12);
    form_page.set_margin_bottom(12);
    form_page.set_margin_start(12);
    form_page.set_margin_end(12);
    form_page.append(&fields);
    // Center the form like the command list; without a clamp the entry rows
    // stretch against the dialog edges.
    let form_clamp = adw::Clamp::new();
    form_clamp.set_maximum_size(600);
    form_clamp.set_child(Some(&form_page));
    stack.add_titled(&form_clamp, Some("form"), &gettext("New command"));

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

    // --- Running a phone command -----------------------------------------
    let parent_widget: gtk::Widget = parent.upcast_ref::<gtk::Widget>().clone();
    let (terminal, receiver) = Terminal::new();
    let buffer = output.buffer();

    let start: Rc<dyn Fn(Toolchain, CommandSpec, String)> = Rc::new({
        let terminal = terminal.clone();
        let output_group = output_group.clone();
        let run_status = run_status.clone();
        let buffer = buffer.clone();
        move |toolchain, spec, name| {
            output_group.set_visible(true);
            run_status.set_label(&format!("{} {name}...", gettext("Running")));
            let mut end = buffer.end_iter();
            if buffer.char_count() > 0 {
                buffer.insert(&mut end, "\n");
            }
            let mut end = buffer.end_iter();
            buffer.insert(&mut end, &format!("$ {name}\n"));
            match terminal.start(&toolchain, &spec.argv) {
                Ok(()) => {}
                Err(error) => run_status.set_label(&format!("! {error}")),
            }
        }
    });

    let run_phone_entry: Rc<dyn Fn(CommandEntry)> = Rc::new({
        let plugins = Rc::clone(&plugins);
        let parent_widget = parent_widget.clone();
        let start = Rc::clone(&start);
        let run_status = run_status.clone();
        let output_group = output_group.clone();
        move |entry| {
            output_group.set_visible(true);
            if !plugins.borrow().is_enabled(Plugin::Commands) {
                run_status.set_label(&gettext(
                    "The Commands plugin is off. Turn it on in Plugins & Advanced.",
                ));
                return;
            }
            let Some((toolchain, serial)) = target() else {
                run_status.set_label(&gettext(
                    "Connect a phone first; commands run on the phone over adb.",
                ));
                return;
            };

            // parse() gives the same argv and destructive-command check the
            // adb console uses. The stored line is a phone shell command, so
            // it is prefixed with `shell` and split into arguments.
            let spec = match terminal::parse(&format!("shell {}", entry.command), &serial) {
                Ok(Some(spec)) => spec,
                Ok(None) => return,
                Err(error) => {
                    run_status.set_label(&error);
                    return;
                }
            };

            let name = entry.name.clone();
            if !spec.confirm {
                start(toolchain, spec, name);
                return;
            }

            let confirm = adw::AlertDialog::builder()
                .heading(format!("{} {name}?", gettext("Run")))
                .body(
                    spec.reason
                        .clone()
                        .unwrap_or_else(|| gettext("This command changes the phone.")),
                )
                .build();
            confirm.add_response("cancel", &gettext("Cancel"));
            confirm.add_response("run", &gettext("Run"));
            confirm.set_response_appearance("run", adw::ResponseAppearance::Destructive);
            let start = Rc::clone(&start);
            confirm.connect_response(None, move |_, response| {
                if response == "run" {
                    start(toolchain.clone(), spec.clone(), name.clone());
                }
            });
            confirm.present(Some(&parent_widget));
        }
    });

    for entry in commands.borrow().entries() {
        append_phone_row(
            &phone_group,
            entry.clone(),
            &commands,
            &phone_empty,
            Rc::clone(&run_phone_entry),
        );
    }
    for entry in commands.borrow().offered() {
        append_offered_row(
            &offered_group,
            entry.clone(),
            &commands,
            &offered_empty,
            Rc::clone(&on_offered_changed),
        );
    }

    confirm.connect_clicked({
        let stack = stack.clone();
        let commands = Rc::clone(&commands);
        let phone_group = phone_group.clone();
        let phone_empty = phone_empty.clone();
        let offered_group = offered_group.clone();
        let offered_empty = offered_empty.clone();
        let name = name.clone();
        let line = line.clone();
        let run_phone_entry = Rc::clone(&run_phone_entry);
        let on_offered_changed = Rc::clone(&on_offered_changed);
        let where_row = where_row.clone();
        move |_| {
            let entry = CommandEntry {
                name: name.text().trim().to_owned(),
                command: line.text().trim().to_owned(),
            };
            if entry.name.is_empty() || entry.command.is_empty() {
                return;
            }

            if where_row.selected() == 0 {
                commands
                    .borrow_mut()
                    .add(entry.name.clone(), entry.command.clone());
                commands.borrow().save();
                append_phone_row(
                    &phone_group,
                    entry,
                    &commands,
                    &phone_empty,
                    Rc::clone(&run_phone_entry),
                );
            } else {
                commands
                    .borrow_mut()
                    .add_offered(entry.name.clone(), entry.command.clone());
                commands.borrow().save();
                append_offered_row(
                    &offered_group,
                    entry,
                    &commands,
                    &offered_empty,
                    Rc::clone(&on_offered_changed),
                );
                on_offered_changed();
            }
            stack.set_visible_child_name("list");
        }
    });

    // Stream the command output into the dialog. The receiver closes when
    // this dialog (and its Terminal) goes away.
    glib::spawn_future_local({
        let buffer = buffer.clone();
        let run_status = run_status.clone();
        async move {
            while let Ok(event) = receiver.recv().await {
                match event {
                    TerminalEvent::Line(line) => {
                        let mut end = buffer.end_iter();
                        buffer.insert(&mut end, &format!("{line}\n"));
                    }
                    TerminalEvent::Exited(code) => {
                        run_status.set_label(&match code {
                            Some(0) => gettext("Finished."),
                            Some(code) => format!("{} {code}", gettext("Finished with exit code")),
                            None => gettext("Stopped."),
                        });
                    }
                }
            }
        }
    });

    dialog.connect_closed({
        let terminal = terminal.clone();
        move |_| terminal.cancel()
    });

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&stack));
    dialog.set_child(Some(&toolbar));
    dialog.present(Some(parent));
}

/// A command that runs on the phone: Run is enabled and destructive lines ask
/// first (in `run_phone_entry`).
fn append_phone_row(
    group: &adw::PreferencesGroup,
    entry: CommandEntry,
    commands: &Rc<RefCell<Commands>>,
    empty: &adw::ActionRow,
    run_entry: Rc<dyn Fn(CommandEntry)>,
) {
    let row = adw::ActionRow::builder()
        .title(&entry.name)
        .subtitle(&entry.command)
        .build();

    let run = gtk::Button::with_label(&gettext("Run"));
    run.add_css_class("pill");
    run.set_tooltip_text(Some(&gettext("Run this command on the phone")));
    run.connect_clicked({
        let entry = entry.clone();
        move |_| run_entry(entry.clone())
    });

    row.add_suffix(&run);
    row.add_suffix(&delete_button(group, &row, empty, commands, &entry, false));

    group.add(&row);
    empty.set_visible(false);
}

/// A command offered to the phone; it runs on this computer, so the row has
/// no Run button. Deleting it removes it from the phone on the next connect.
fn append_offered_row(
    group: &adw::PreferencesGroup,
    entry: CommandEntry,
    commands: &Rc<RefCell<Commands>>,
    empty: &adw::ActionRow,
    on_changed: Rc<dyn Fn()>,
) {
    let row = adw::ActionRow::builder()
        .title(&entry.name)
        .subtitle(&entry.command)
        .build();

    let delete = delete_button(group, &row, empty, commands, &entry, true);
    delete.connect_clicked({
        let on_changed = Rc::clone(&on_changed);
        move |_| on_changed()
    });
    row.add_suffix(&delete);

    group.add(&row);
    empty.set_visible(false);
}

fn delete_button(
    group: &adw::PreferencesGroup,
    row: &adw::ActionRow,
    empty: &adw::ActionRow,
    commands: &Rc<RefCell<Commands>>,
    entry: &CommandEntry,
    offered: bool,
) -> gtk::Button {
    let delete = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text(gettext("Delete"))
        .build();
    delete.add_css_class("flat");

    delete.connect_clicked({
        let group = group.clone();
        let row = row.clone();
        let empty = empty.clone();
        let commands = Rc::clone(commands);
        let entry = entry.clone();
        move |_| {
            if offered {
                commands
                    .borrow_mut()
                    .remove_offered_matching(&entry.name, &entry.command);
            } else {
                commands
                    .borrow_mut()
                    .remove_matching(&entry.name, &entry.command);
            }
            commands.borrow().save();
            group.remove(&row);
            empty.set_visible(if offered {
                commands.borrow().offered().is_empty()
            } else {
                commands.borrow().entries().is_empty()
            });
        }
    });

    delete
}
