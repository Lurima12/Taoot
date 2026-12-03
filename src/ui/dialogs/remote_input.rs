// SPDX-License-Identifier: GPL-3.0-or-later

//! Remote input dialog (M11, CR-18).
//!
//! Remote input is not implemented yet. The switch stays disabled and the
//! dialog says so instead of offering a control that cannot work.

use adw::prelude::*;
use gettextrs::gettext;

pub fn present(parent: &impl IsA<gtk::Widget>) {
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
        .subtitle(gettext("Not available yet"))
        .active(false)
        .sensitive(false)
        .build();
    group.add(&enable);

    let link = adw::ActionRow::builder()
        .title(gettext("Companion link"))
        .subtitle(gettext(
            "Remote input is planned; the phone controls this computer later",
        ))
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
