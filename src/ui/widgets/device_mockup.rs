// SPDX-License-Identifier: GPL-3.0-or-later

//! Brand-free phone/tablet illustration for the device sidebar (DESIGN S2).
//! It is drawn with plain GTK boxes and a handful of CSS rules, so it follows
//! the light/dark theme; no image or vendor design is used. CR-16 adds an
//! animated status page on the screen while a transfer runs.

use std::sync::Once;

use adw::prelude::*;
use gettextrs::gettext;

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

/// The transfer phase shown on the mockup screen (CR-16).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferStatus {
    Idle,
    SendingFiles,
    InstallingApk,
    Working,
    Success,
    Failure,
    Finished,
}

impl TransferStatus {
    fn page(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::SendingFiles => "sending",
            Self::InstallingApk => "installing",
            Self::Working => "working",
            Self::Success => "success",
            Self::Failure => "failure",
            Self::Finished => "finished",
        }
    }

    fn is_busy(self) -> bool {
        matches!(
            self,
            Self::SendingFiles | Self::InstallingApk | Self::Working
        )
    }
}

#[derive(Clone)]
pub struct DeviceMockup {
    frame: gtk::Box,
    status: gtk::Stack,
    spinners: Vec<gtk::Spinner>,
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

        let indicator = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        indicator.add_css_class("device-home-indicator");
        indicator.set_halign(gtk::Align::Center);
        indicator.set_valign(gtk::Align::End);
        indicator.set_margin_bottom(9);
        indicator.set_size_request(34, 4);

        let status = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(250)
            .vexpand(true)
            .build();

        let idle = gtk::Box::new(gtk::Orientation::Vertical, 0);
        status.add_named(&idle, Some("idle"));

        let mut spinners = Vec::new();
        let pages: [(&str, Option<&str>, String, Option<i32>); 6] = [
            (
                "sending",
                Some("document-send-symbolic"),
                gettext("Sending files"),
                Some(18),
            ),
            (
                "installing",
                Some("application-x-executable-symbolic"),
                gettext("Installing APK"),
                Some(18),
            ),
            ("working", None, gettext("Working"), Some(30)),
            (
                "success",
                Some("object-select-symbolic"),
                gettext("Done"),
                None,
            ),
            (
                "failure",
                Some("dialog-error-symbolic"),
                gettext("Failed"),
                None,
            ),
            (
                "finished",
                Some("emblem-ok-symbolic"),
                gettext("Finished"),
                None,
            ),
        ];

        for (name, icon, text, spinner_size) in pages {
            let (page, spinner) = status_page(icon, &text, spinner_size);
            if let Some(spinner) = spinner {
                spinners.push(spinner);
            }
            status.add_named(&page, Some(name));
        }

        let screen = gtk::Box::new(gtk::Orientation::Vertical, 0);
        screen.add_css_class("device-screen");
        screen.set_vexpand(true);
        screen.append(&camera);
        screen.append(&status);
        screen.append(&indicator);

        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        frame.add_css_class("device-frame");
        frame.set_halign(gtk::Align::Center);
        frame.set_valign(gtk::Align::Start);
        frame.set_accessible_role(gtk::AccessibleRole::Img);
        frame.append(&screen);

        let mockup = Self {
            frame,
            status,
            spinners,
        };
        mockup.set_form_factor(FormFactor::Phone);
        mockup.set_transfer_status(TransferStatus::Idle);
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

    /// Switch the screen to the transfer illustration for `status` (CR-16).
    pub fn set_transfer_status(&self, status: TransferStatus) {
        self.status.set_visible_child_name(status.page());
        let busy = status.is_busy();
        for spinner in &self.spinners {
            spinner.set_spinning(busy);
        }
    }

    /// Accessible description, for example "Phone · Example Phone · USB".
    pub fn set_description(&self, description: &str) {
        self.frame
            .update_property(&[gtk::accessible::Property::Label(description)]);
    }
}

fn status_page(
    icon_name: Option<&str>,
    text: &str,
    spinner_size: Option<i32>,
) -> (gtk::Box, Option<gtk::Spinner>) {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 8);
    page.set_halign(gtk::Align::Center);
    page.set_valign(gtk::Align::Center);
    page.set_margin_start(8);
    page.set_margin_end(8);

    if let Some(icon_name) = icon_name {
        let icon = gtk::Image::from_icon_name(icon_name);
        icon.set_pixel_size(34);
        page.append(&icon);
    }

    let spinner = spinner_size.map(|size| {
        let spinner = gtk::Spinner::new();
        spinner.set_size_request(size, size);
        page.append(&spinner);
        spinner
    });

    let label = gtk::Label::builder()
        .label(text)
        .wrap(true)
        .justify(gtk::Justification::Center)
        .build();
    label.add_css_class("caption");
    label.add_css_class("dim-label");
    page.append(&label);

    (page, spinner)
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

#[cfg(test)]
mod tests {
    use super::TransferStatus;

    #[test]
    fn maps_every_status_to_a_distinct_page() {
        let statuses = [
            TransferStatus::Idle,
            TransferStatus::SendingFiles,
            TransferStatus::InstallingApk,
            TransferStatus::Working,
            TransferStatus::Success,
            TransferStatus::Failure,
            TransferStatus::Finished,
        ];
        let pages: Vec<_> = statuses.iter().map(|status| status.page()).collect();
        for page in pages.iter() {
            assert_eq!(pages.iter().filter(|other| *other == page).count(), 1);
        }
    }

    #[test]
    fn only_activity_pages_are_busy() {
        assert!(TransferStatus::SendingFiles.is_busy());
        assert!(TransferStatus::InstallingApk.is_busy());
        assert!(TransferStatus::Working.is_busy());
        assert!(!TransferStatus::Idle.is_busy());
        assert!(!TransferStatus::Success.is_busy());
        assert!(!TransferStatus::Failure.is_busy());
        assert!(!TransferStatus::Finished.is_busy());
    }
}
