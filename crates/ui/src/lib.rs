//! Air's design system: themes (tokens) and the small set of GPUI widgets the
//! app composes. Nothing here knows about League or LCU.

pub mod components;
pub mod icons;
pub mod theme;

pub use icons::Icon;
pub use theme::{Theme, ThemeId, with_alpha};
