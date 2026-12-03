// SPDX-License-Identifier: GPL-3.0-or-later

//! Commands dialog (M11, CR-18).
//!
//! The user manages a list of named commands and runs one on the connected
//! phone through adb. Entries are phone shell lines, for example
//! `input keyevent 26`; the command is split into arguments and never passed
//! through a local shell. Destructive lines ask first, and the output streams
//! into the dialog.
//!
//! The add form is a page inside this dialog rather than a second dialog:
//! libadwaita hosts one dialog per window, so a nested dialog would replace
//! this one.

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
) {
    let dialog = adw::Dialog::builder()
        .title(gettext("Commands"))
        .content_width(620)
        .content_height(720)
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
            "Each command runs as a shell line on the phone over adb. Destructive lines ask first.",
        ))
        .build();

    let empty = adw::ActionRow::builder()
        .title(gettext("No commands yet"))
        .subtitle(gettext("Add one with the + button."))
        .build();
    group.add(&empty);

    // Output of the last run. It stays hidden until a command starts so the
    // list keeps its size until it is useful.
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
    page.add(&group);
    page.add(&output_group);
    stack.add_titled(&page, Some("list"), &gettext("Commands"));

    let name = adw::EntryRow::builder().title(gettext("Name")).build();
    let line = adw::EntryRow::builder().title(gettext("Command")).build();

    let fields = adw::PreferencesGroup::builder()
        .title(gettext("New command"))
        .description(gettext(
            "A phone shell line, for example input keyevent 26 or cmd flashlight toggle.",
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

    // The command runs on the phone, so a missing device is a normal answer
    // from this closure rather than a disabled button.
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

    let run_entry: Rc<dyn Fn(CommandEntry)> = Rc::new({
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
        append_row(
            &group,
            entry.clone(),
            &commands,
            &empty,
            Rc::clone(&run_entry),
        );
    }

    confirm.connect_clicked({
        let stack = stack.clone();
        let commands = Rc::clone(&commands);
        let group = group.clone();
        let empty = empty.clone();
        let name = name.clone();
        let line = line.clone();
        let run_entry = Rc::clone(&run_entry);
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
            append_row(&group, entry, &commands, &empty, Rc::clone(&run_entry));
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

fn append_row(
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
