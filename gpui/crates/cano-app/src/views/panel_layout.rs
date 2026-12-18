//! Sidebar / Changes panel widths (`utils/panelLayout.ts`): drag bounds plus the narrow-window squeeze.

pub const SIDEBAR_MIN_WIDTH: f32 = 300.0;
pub const SIDEBAR_MAX_WIDTH: f32 = 400.0;
pub const RIGHT_PANEL_MIN_WIDTH: f32 = 360.0;
pub const RIGHT_PANEL_MAX_WIDTH: f32 = 600.0;
/// The center column never gives up more than this before the side panels start shrinking.
pub const CENTER_MIN_WIDTH: f32 = 380.0;
/// `.app` padding (6px × 2) plus the two 6px splitters between the three columns.
pub const PANEL_CHROME_WIDTH: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelWidths {
    pub sidebar: f32,
    pub right: f32,
}

/// Effective widths for the window: the persisted drag positions, clamped to their bounds; when the center would drop
/// below `CENTER_MIN_WIDTH` the panels give up their slack above the floors proportionally. Below the floors both sit
/// at their minimum and the center keeps whatever is left. `viewport` is the whole window width; `PANEL_CHROME_WIDTH`
/// (padding + splitters) is subtracted before solving.
pub fn compute_panel_widths(viewport: f32, sidebar_preferred: f32, right_preferred: f32) -> PanelWidths {
    let sidebar = sidebar_preferred.round().clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
    let right = right_preferred.round().clamp(RIGHT_PANEL_MIN_WIDTH, RIGHT_PANEL_MAX_WIDTH);
    let available = viewport - PANEL_CHROME_WIDTH;
    let overflow = sidebar + right + CENTER_MIN_WIDTH - available;
    if overflow <= 0.0 {
        return PanelWidths { sidebar, right };
    }
    let sidebar_slack = sidebar - SIDEBAR_MIN_WIDTH;
    let right_slack = right - RIGHT_PANEL_MIN_WIDTH;
    let slack = sidebar_slack + right_slack;
    if slack <= 0.0 {
        return PanelWidths { sidebar, right };
    }
    if overflow >= slack {
        return PanelWidths { sidebar: SIDEBAR_MIN_WIDTH, right: RIGHT_PANEL_MIN_WIDTH };
    }
    // Ceil the first share so the pair always gives up the full overflow (no 1px residual).
    let sidebar_give = sidebar_slack.min((overflow * sidebar_slack / slack).ceil());
    let right_give = right_slack.min(overflow - sidebar_give);
    PanelWidths { sidebar: sidebar - sidebar_give, right: right - right_give }
}

/// The Changes panel width as laid out in this window, so overlays that sit left of it line up with the splitter.
pub fn right_panel_width(window: &gpui::Window, ui: &crate::state::ui::UiSettings) -> f32 {
    compute_panel_widths(window.bounds().size.width.as_f32(), ui.sidebar_width, ui.right_panel_width).right
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_preferred_widths_when_everything_fits() {
        assert_eq!(compute_panel_widths(1400.0, 360.0, 400.0), PanelWidths { sidebar: 360.0, right: 400.0 });
    }

    #[test]
    fn shrinks_both_panels_when_the_window_narrows() {
        let widths = compute_panel_widths(1150.0, 380.0, 440.0);
        assert!(widths.sidebar < 380.0 && widths.right < 440.0);
        assert!(widths.sidebar >= SIDEBAR_MIN_WIDTH && widths.right >= RIGHT_PANEL_MIN_WIDTH);
        assert!(widths.sidebar + widths.right + CENTER_MIN_WIDTH <= 1150.0);
    }

    #[test]
    fn clamps_to_the_drag_bounds() {
        assert_eq!(
            compute_panel_widths(1400.0, 100.0, 900.0),
            PanelWidths { sidebar: SIDEBAR_MIN_WIDTH, right: RIGHT_PANEL_MAX_WIDTH }
        );
    }

    #[test]
    fn falls_back_to_the_floors_when_even_they_do_not_fit() {
        assert_eq!(
            compute_panel_widths(800.0, 280.0, 360.0),
            PanelWidths { sidebar: SIDEBAR_MIN_WIDTH, right: RIGHT_PANEL_MIN_WIDTH }
        );
    }
}
