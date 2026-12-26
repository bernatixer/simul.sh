use crate::Simul;
use gpui::{AnyElement, RenderImage, div, img, prelude::*, px};
use image::RgbaImage;
use std::collections::HashMap;
use std::ffi::{CString, c_char};
use std::sync::Arc;

unsafe extern "C" {
    fn mac_icon(name: *const c_char, symbol: bool, tint: u32, bytes: *mut u8, width: u32) -> bool;
}

type Bitmap = Arc<RenderImage>;

pub struct Assets {
    agents: HashMap<(&'static str, u32), Bitmap>,
    symbols: HashMap<(&'static str, u32), Bitmap>,
}

fn load(name: &str, symbol: bool, tint: u32, width: u32) -> Option<Bitmap> {
    let name = CString::new(name).ok()?;
    let mut buffer = RgbaImage::new(width, width);
    // SAFETY: mac_icon writes a width-square BGRA image into this buffer.
    if !unsafe { mac_icon(name.as_ptr(), symbol, tint, buffer.as_mut_ptr(), width) } {
        return None;
    }
    for pixel in buffer.pixels_mut() {
        let a = u32::from(pixel[3]);
        if a != 0 && a != 255 {
            for c in &mut pixel.0[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Some(Arc::new(RenderImage::new([image::Frame::new(buffer)])))
}

impl Assets {
    pub fn new(accent: u32) -> Self {
        let mut agents = HashMap::new();
        for (agent, asset) in [
            ("claude", "claude-ai-logo"),
            ("codex", "openai-com-logo-dark"),
            ("opencode", "opencode-ai-logo"),
            ("shell", "terminal"),
        ] {
            for size in [12, 16, 20, 32] {
                if let Some(bitmap) = load(asset, agent == "shell", accent, size * 2) {
                    agents.insert((agent, size), bitmap);
                }
            }
        }
        let mut symbols = HashMap::new();
        for name in [
            "sidebar.left",
            "gearshape",
            "arrow.up.circle.fill",
            "plus",
            "folder",
            "chevron.right",
            "chevron.down",
            "chevron.up",
            "archivebox",
            "character.cursor.ibeam",
            "doc.on.doc",
            "tray.and.arrow.up",
            "moon.zzz",
            "sun.max",
            "trash",
            "checkmark",
            "lock",
            "bubble.left",
            "exclamationmark.circle",
            "terminal",
            "exclamationmark.triangle",
        ] {
            let tint = match name {
                "arrow.up.circle.fill" => accent,
                "lock" | "bubble.left" => 0xffd392,
                "exclamationmark.circle" => 0xeda8a0,
                "terminal" => 0xc0ccda,
                "trash" => 0xff453a,
                "archivebox" | "exclamationmark.triangle" => 0xff9f0a,
                "checkmark" => 0xffffff,
                _ => 0xaaaeb5,
            };
            for color in [0xaaaeb5, tint] {
                if symbols.contains_key(&(name, color)) {
                    continue;
                }
                if let Some(bitmap) =
                    load(name, true, color, if name == "terminal" { 80 } else { 28 })
                {
                    symbols.insert((name, color), bitmap);
                }
            }
        }
        Self { agents, symbols }
    }
}

fn display(bitmap: Option<&Bitmap>, size: f32) -> AnyElement {
    match bitmap {
        Some(bitmap) => img(bitmap.clone()).size(px(size)).into_any_element(),
        None => div().size(px(size)).into_any_element(),
    }
}

impl Simul {
    pub(crate) fn icon(&self, agent: &str, size: f32) -> AnyElement {
        let images = &self.assets.agents;
        display(
            images
                .get(&(agent, size as u32))
                .or_else(|| images.get(&(agent, 32)))
                .or_else(|| images.get(&("shell", 32))),
            size,
        )
    }

    pub(crate) fn symbol(&self, name: &str, size: f32, color: u32) -> AnyElement {
        let symbols = &self.assets.symbols;
        display(
            symbols
                .get(&(name, color))
                .or_else(|| symbols.get(&(name, 0xaaaeb5))),
            size,
        )
    }
}
