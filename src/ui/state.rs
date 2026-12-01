// SPDX-License-Identifier: GPL-3.0-or-later

//! Widget state shared by the sidebar and the Phone tab.

use std::cell::RefCell;
use std::rc::Rc;

use crate::core::device_info::DeviceInfo;
use crate::core::live_info::LiveInfo;
use crate::core::plugins::Plugins;

/// The three stores the sidebar and the Phone tab read and write.
#[derive(Clone)]
pub struct SharedState {
    pub info: Rc<RefCell<Option<DeviceInfo>>>,
    pub live: Rc<RefCell<Option<LiveInfo>>>,
    pub plugins: Rc<RefCell<Plugins>>,
}

impl SharedState {
    pub fn new() -> Self {
        Self {
            info: Rc::new(RefCell::new(None)),
            live: Rc::new(RefCell::new(None)),
            plugins: Rc::new(RefCell::new(Plugins::load())),
        }
    }
}
