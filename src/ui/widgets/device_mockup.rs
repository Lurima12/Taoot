// SPDX-License-Identifier: GPL-3.0-or-later

//! Static, brand-free phone/tablet illustration for the device sidebar
//! (DESIGN S2). It is drawn with plain GTK boxes and a handful of CSS rules,
//! so it follows the light/dark theme; no image or vendor design is used.

use std::sync::Once;

use adw::prelude::*;

use crate::core::device_info::FormFactor;

const CSS: &str = "
.device-frame {
  background-color: @headerbar_bg_color;
  border: 1px solid alpha(@window_fg_color, 0.25);
  box-shadow: 0 2px 6px alpha(black, 0.18);
  padding: 6px;
}

.device-frame.phone {
  border-radius: 28px;
}

.device-frame.tablet {
  border-radius: 16px;
  padding: 8px;
}

.device-screen {
  background-image: linear-gradient(150deg, alpha(@accent_bg_color, 0.18), alpha(@accent_bg_color, 0.03));
  border-radius: 22px;
}

.device-frame.tablet .device-screen {
  border-radius: 9px;
}

.device-camera {
  background-color: alpha(@window_fg_color, 0.35);
  border-radius: 999px;
  min-width: 6px;
  min-height: 6px;
}

.device-home-indicator {
  background-color: alpha(@window_fg_color, 0.30);
  border-radius: 999px;
  min-width: 34px;
  min-height: 4px;
}
";

static INSTALL_CSS: Once = Once::new();

#[derive(Clone)]
pub struct DeviceMockup {
    frame: gtk::Box,
}

impl DeviceMockup {
    pub fn new() -> Self {
        install_css();

        let camera = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        camera.add_css_class("device-camera");
        camera.set_halign(gtk::Align::Center);
        camera.set_valign(gtk::Align::Start);
        camera.set_margin_top(9);
        camera.set_size_request(6, 6);

        let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        spacer.set_vexpand(true);

        let indicator = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        indicator.add_css_class("device-home-indicator");
        indicator.set_halign(gtk::Align::Center);
        indicator.set_valign(gtk::Align::End);
        indicator.set_margin_bottom(9);
        indicator.set_size_request(34, 4);

        let screen = gtk::Box::new(gtk::Orientation::Vertical, 0);
        screen.add_css_class("device-screen");
        screen.set_vexpand(true);
        screen.append(&camera);
        screen.append(&spacer);
        screen.append(&indicator);

        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        frame.add_css_class("device-frame");
        frame.set_halign(gtk::Align::Center);
        frame.set_valign(gtk::Align::Start);
        frame.set_accessible_role(gtk::AccessibleRole::Img);
        frame.append(&screen);

        let mockup = Self { frame };
        mockup.set_form_factor(FormFactor::Phone);
        mockup
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.frame
    }

    pub fn set_form_factor(&self, form_factor: FormFactor) {
        self.frame.remove_css_class("phone");
        self.frame.remove_css_class("tablet");

        match form_factor {
            FormFactor::Phone => {
                self.frame.add_css_class("phone");
                self.frame.set_size_request(132, 272);
            }
            FormFactor::Tablet => {
                self.frame.add_css_class("tablet");
                self.frame.set_size_request(180, 240);
            }
        }
    }

    /// Accessible description, for example "Phone · Example Phone · USB".
    pub fn set_description(&self, description: &str) {
        self.frame
            .update_property(&[gtk::accessible::Property::Label(description)]);
    }
}

fn install_css() {
    INSTALL_CSS.call_once(|| {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(CSS);

        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });
}
