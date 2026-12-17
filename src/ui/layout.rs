// SPDX-License-Identifier: GPL-3.0-or-later

//! Responsive window modes (CR-42).
//!
//! Two `AdwBreakpoint`s divide the window into three coherent modes:
//! - **Wide** (> 900 sp): the sidebar docks beside the content, the native view
//!   switcher stays in the content header and the Phone overview keeps two
//!   columns.
//! - **Medium** (721-900 sp): the sidebar still docks; the tabs move to an
//!   `AdwViewSwitcherBar` at the bottom with the icon above the label, and the
//!   Phone overview re-flows to one column.
//! - **Narrow** (<= 720 sp): the bottom tabs stay; the sidebar collapses into
//!   an overlay that the sidebar button opens.
//!
//! Libadwaita applies only one breakpoint at a time (the last added wins), so
//! the narrow breakpoint's callbacks set the complete narrow state and reset
//! the complete wide state on unapply; the medium breakpoint does the same.

/// Largest width (sp) using the medium layout; wider windows are wide.
pub const MEDIUM_MAX_WIDTH: f64 = 900.0;
/// Largest width (sp) using the narrow/overlay layout. The docked sidebar plus
/// the bottom tab bar need about 708 sp, so the overlay starts just above that.
pub const NARROW_MAX_WIDTH: f64 = 720.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowMode {
    Wide,
    Medium,
    Narrow,
}

impl WindowMode {
    /// Classify a logical window width; the breakpoints use the same cutoffs.
    #[cfg(test)]
    pub fn for_width(width_sp: i32) -> Self {
        if f64::from(width_sp) <= NARROW_MAX_WIDTH {
            Self::Narrow
        } else if f64::from(width_sp) <= MEDIUM_MAX_WIDTH {
            Self::Medium
        } else {
            Self::Wide
        }
    }

    /// Tabs sit in the bottom `AdwViewSwitcherBar` instead of the header.
    pub fn tabs_in_bottom_bar(self) -> bool {
        !matches!(self, Self::Wide)
    }

    /// The sidebar collapses into an overlay over the content.
    pub fn sidebar_overlay(self) -> bool {
        matches!(self, Self::Narrow)
    }

    /// The Phone overview re-flows from two columns to one.
    pub fn single_column_overview(self) -> bool {
        !matches!(self, Self::Wide)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_modes_use_the_two_breakpoints() {
        assert_eq!(WindowMode::for_width(400), WindowMode::Narrow);
        assert_eq!(WindowMode::for_width(700), WindowMode::Narrow);
        assert_eq!(WindowMode::for_width(720), WindowMode::Narrow);
        assert_eq!(WindowMode::for_width(721), WindowMode::Medium);
        assert_eq!(WindowMode::for_width(900), WindowMode::Medium);
        assert_eq!(WindowMode::for_width(901), WindowMode::Wide);
        assert_eq!(WindowMode::for_width(1280), WindowMode::Wide);
    }

    #[test]
    fn modes_change_controls_at_the_documented_breakpoints() {
        let wide = WindowMode::for_width(1000);
        assert!(!wide.tabs_in_bottom_bar());
        assert!(!wide.sidebar_overlay());
        assert!(!wide.single_column_overview());

        let medium = WindowMode::for_width(800);
        assert!(medium.tabs_in_bottom_bar());
        assert!(!medium.sidebar_overlay());
        assert!(medium.single_column_overview());

        let narrow = WindowMode::for_width(500);
        assert!(narrow.tabs_in_bottom_bar());
        assert!(narrow.sidebar_overlay());
        assert!(narrow.single_column_overview());
    }
}
