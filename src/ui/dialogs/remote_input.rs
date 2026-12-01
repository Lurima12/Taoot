// SPDX-License-Identifier: GPL-3.0-or-later

//! Remote input dialog (M11, CR-18).
//!
//! The switch is real: it persists the plugin choice. Turning it on does not
//! start anything until the KDE Connect link exists (CR-19), and the dialog
//! says so instead of offering a control that cannot work yet.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;

use crate::core::plugins::{Plugin, Plugins};

pub fn present(
    parent: &impl IsA<gtk::Widget>,
    plugins: Rc<RefCell<Plugins>>,
    on_changed: Rc<dyn Fn()>,
) {
    let dialog = adw::Dialog::builder()
        .title(gettext("Remote input"))
        .content_width(560)
        .content_height(560)
        .build();

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(
        &gettext("Remote input"),
        &gettext("Use the phone as a trackpad and keyboard"),
    )));

    let group = adw::PreferencesGroup::builder()
        .title(gettext("Remote input"))
        .description(gettext(
            "Open KDE Connect on the phone and choose Remote input. On Wayland the system asks for pointer and keyboard permission through the RemoteDesktop portal.",
        ))
        .build();

    let enable = adw::SwitchRow::builder()
        .title(gettext("Enable remote input"))
        .subtitle(gettext("Off by default; needs the companion link"))
        .active(plugins.borrow().is_enabled(Plugin::RemoteInput))
        .build();
    enable.connect_active_notify({
        let plugins = Rc::clone(&plugins);
        let on_changed = Rc::clone(&on_changed);
        move |row| {
            let enabled = row.is_active();
            let mut model = plugins.borrow_mut();
            if model.is_enabled(Plugin::RemoteInput) == enabled {
                return;
            }
            model.set_enabled(Plugin::RemoteInput, enabled);
            model.save();
            drop(model);
            on_changed();
        }
    });
    group.add(&enable);

    let link = adw::ActionRow::builder()
        .title(gettext("Companion link"))
        .subtitle(gettext("Not set up yet; remote input starts with it"))
        .build();
    link.add_css_class("property");
    group.add(&link);

    let page = adw::PreferencesPage::new();
    page.set_margin_top(12);
    page.set_margin_bottom(12);
    page.set_margin_start(12);
    page.set_margin_end(12);
    page.add(&group);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&page));
    dialog.set_child(Some(&toolbar));
    dialog.present(Some(parent));
}
