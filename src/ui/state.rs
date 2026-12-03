// SPDX-License-Identifier: GPL-3.0-or-later

//! Widget state shared by the sidebar and the Phone tab.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::core::device_info::DeviceInfo;
use crate::core::kdeconnect::link::Link;
use crate::core::live_info::LiveInfo;
use crate::core::plugins::Plugins;

/// The stores the sidebar and the Phone tab read and write. The link handle
/// lets the sidebar ring the phone without owning the event receiver.
#[derive(Clone)]
pub struct SharedState {
    pub info: Rc<RefCell<Option<DeviceInfo>>>,
    pub live: Rc<RefCell<Option<LiveInfo>>>,
    pub plugins: Rc<RefCell<Plugins>>,
    pub link: Rc<RefCell<Option<Rc<Link>>>>,
    pub link_connected: Rc<Cell<bool>>,
}

impl SharedState {
    pub fn new() -> Self {
        Self {
            info: Rc::new(RefCell::new(None)),
            live: Rc::new(RefCell::new(None)),
            plugins: Rc::new(RefCell::new(Plugins::load())),
            link: Rc::new(RefCell::new(None)),
            link_connected: Rc::new(Cell::new(false)),
        }
    }
}
