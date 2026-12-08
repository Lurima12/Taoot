// SPDX-License-Identifier: GPL-3.0-or-later

//! KDE Connect companion link (CR-19).
//!
//! Taoot speaks the KDE Connect protocol itself; the GSConnect extension is
//! not required. The protocol facts here come from the KDE Connect desktop
//! source (`core/deviceinfo.h`, `core/networkpacket.cpp`,
//! `core/backends/lan/lanlinkprovider.cpp`) and were confirmed against the
//! phone's KDE Connect app (identity packet on UDP 1716, protocol 8).
//!
//! The module has no GTK imports. It is split into small pieces so each one
//! can be tested: [`identity`] (packets and device identity), [`store`]
//! (device ID/name persistence), [`discovery`] (UDP announce/listen plus the
//! direct unicast fallback), [`transport`] (TLS with pinned certificates),
//! [`trust`] (paired devices), [`plugins`] (packet types and parsers),
//! [`runcommand`] (the phone may run an offered command here) and [`link`]
//! (the manager the UI talks to).

pub mod cert;
pub mod discovery;
pub mod identity;
pub mod link;
pub mod mpris;
pub mod plugins;
pub mod runcommand;
pub mod share;
pub mod store;
pub mod transport;
pub mod trust;
