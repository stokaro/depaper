//! The font that DeckCraft takes when nothing else is there.
//!
//! DeckCraft builds in Ubuntu Light for this. The license of that font is not
//! one that Depaper accepts, and the font belongs to a crate for user
//! interfaces. This crate has the same name, and holds the font that Depaper
//! has anyway. The workspace sets it in the place of the other one with
//! `[patch]`.

/// Liberation Serif, under the SIL Open Font License 1.1. The name is the one
/// that DeckCraft asks for.
pub const UBUNTU_LIGHT: &[u8] =
    include_bytes!("../../processing/fonts/LiberationSerif-Regular.ttf");
