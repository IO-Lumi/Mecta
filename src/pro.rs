//! Groundwork for the paid PRO tier. Nothing is locked yet.

/// Turn on once PRO keys can be issued and checked.
const CUSTOM_BACKGROUND_NEEDS_PRO: bool = false;

/// Whether the user may set their own photo as the background.
pub fn custom_background_allowed() -> bool {
    // No key check exists yet, so enabling the flag locks the feature.
    !CUSTOM_BACKGROUND_NEEDS_PRO
}
