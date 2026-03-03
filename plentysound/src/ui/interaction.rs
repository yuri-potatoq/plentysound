use ratatui::layout::Rect;
use std::collections::HashMap;

/// Ephemeral UI interaction state - rebuilt every frame during rendering
///
/// This manager handles the mapping between screen coordinates and interactive
/// UI regions, enabling mouse event handling without mixing UI geometry state
/// with application business logic.
pub struct InteractionManager {
    regions: HashMap<InteractionRegion, Rect>,
}

/// Identifies clickable regions in the UI
///
/// Each variant represents a distinct interactive area that can receive
/// mouse clicks and needs to be tracked for hit detection.
#[derive(Debug, Clone, Copy, Hash, Eq, PartialEq)]
pub enum InteractionRegion {
    Sinks,
    Volume,
    AudioFx,
    AddButton,
    Songs,
    #[cfg(feature = "transcriber")]
    WordDetectorButton,
    #[cfg(feature = "transcriber")]
    WordBindings,
}

/// Information about where inside a region a click occurred
///
/// Provides both absolute coordinates (relative to the region's top-left)
/// and normalized coordinates (0.0-1.0 range) for proportional calculations.
#[derive(Debug, Clone, Copy)]
pub struct HitInfo {
    /// X coordinate relative to the inner content area (excluding borders)
    pub inner_x: u16,
    /// Y coordinate relative to the inner content area (excluding borders)
    pub inner_y: u16,
    /// X coordinate normalized to 0.0-1.0 range based on inner width
    pub relative_x: f32,
    /// Y coordinate normalized to 0.0-1.0 range based on inner height
    pub relative_y: f32,
}

impl HitInfo {
    /// Creates HitInfo from a click position and the containing rectangle
    ///
    /// Automatically accounts for borders (assumes 1-cell border on each side)
    /// and calculates both absolute and normalized coordinates.
    pub fn from_click(rect: Rect, col: u16, row: u16) -> Self {
        // Account for border (1 cell on each side)
        let inner_x = col.saturating_sub(rect.x + 1);
        let inner_y = row.saturating_sub(rect.y + 1);

        // Calculate inner dimensions (subtract 2 for both sides)
        let inner_width = rect.width.saturating_sub(2);
        let inner_height = rect.height.saturating_sub(2);

        Self {
            inner_x,
            inner_y,
            relative_x: if inner_width > 0 {
                inner_x as f32 / inner_width as f32
            } else {
                0.0
            },
            relative_y: if inner_height > 0 {
                inner_y as f32 / inner_height as f32
            } else {
                0.0
            },
        }
    }
}

impl InteractionManager {
    /// Creates a new empty InteractionManager
    ///
    /// This should be called at the start of each frame, before rendering begins.
    pub fn new() -> Self {
        Self {
            regions: HashMap::new(),
        }
    }

    /// Registers a clickable region during the draw phase
    ///
    /// Called by the UI rendering code to record where each interactive
    /// widget was drawn, enabling later hit detection during event handling.
    pub fn register(&mut self, region: InteractionRegion, area: Rect) {
        self.regions.insert(region, area);
    }

    /// Performs hit testing to find which region contains the given coordinates
    ///
    /// Returns the region and detailed hit information if a match is found,
    /// or None if the click was outside all registered regions.
    pub fn hit_test(&self, col: u16, row: u16) -> Option<(InteractionRegion, HitInfo)> {
        for (region, rect) in &self.regions {
            if rect.contains((col, row).into()) {
                let hit_info = HitInfo::from_click(*rect, col, row);
                return Some((*region, hit_info));
            }
        }
        None
    }
}

impl Default for InteractionManager {
    fn default() -> Self {
        Self::new()
    }
}
