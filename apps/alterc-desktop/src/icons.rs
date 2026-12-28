//! Small hand-written SVG icon set (24x24 stroke icons) rendered by SvgViewer.

use freya::prelude::*;

pub const MIC: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0 0 14 0"/><path d="M12 18v3"/><path d="M8.5 21h7"/></svg>"##;
pub const SEND: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 19V5"/><path d="M6 11l6-6 6 6"/></svg>"##;
pub const STOP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><rect x="7" y="7" width="10" height="10" rx="2"/></svg>"##;
pub const PICK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="6.5"/><path d="M12 2.5v4M12 17.5v4M2.5 12h4M17.5 12h4"/><circle cx="12" cy="12" r="1.2" fill="currentColor" stroke="none"/></svg>"##;
pub const SETTINGS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h9"/><circle cx="16.5" cy="7" r="2.6"/><path d="M20 7h0"/><path d="M20 17h-9"/><circle cx="7.5" cy="17" r="2.6"/><path d="M4 17h.1"/><path d="M14 12h6"/><circle cx="14" cy="12" r="2.6" fill="none"/><path d="M4 12h0"/></svg>"##;
pub const CLOSE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>"##;
pub const CHEVRON: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"/></svg>"##;

pub fn icon(bytes: &'static [u8], size: f32, color: (u8, u8, u8)) -> SvgViewer {
    SvgViewer::new(bytes)
        .width(Size::px(size))
        .height(Size::px(size))
        .color(color)
        .stroke(color)
        .stroke_width(1.8)
        .show_loader(false)
}

/// The AlterMode rotary mark for the separate logo block (light theme: dark block).
pub const LOGO_ON_INK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="12.5" stroke="#E9F0EA" stroke-width="2.4" stroke-dasharray="58 20.5" transform="rotate(-60 16 16)"/><circle cx="16" cy="16" r="2.4" fill="#E9F0EA"/><path d="M16 16 23 9" stroke="#FF7A3D" stroke-width="2.4" stroke-linecap="round"/></svg>"##;

/// The AlterMode rotary mark on the ultramarine block (dark theme).
pub const LOGO_ON_BLUE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="12.5" stroke="#FFFFFF" stroke-width="2.4" stroke-dasharray="58 20.5" transform="rotate(-60 16 16)"/><circle cx="16" cy="16" r="2.4" fill="#FFFFFF"/><path d="M16 16 23 9" stroke="#FFB38F" stroke-width="2.4" stroke-linecap="round"/></svg>"##;
