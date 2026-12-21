//! Shared server-rack icon decoding (window + tray).

const ICON_PNG: &[u8] = include_bytes!("../../server/assets/server-icon-128.png");

/// Decode the embedded PNG into raw RGBA pixels.
///
/// # Errors
///
/// Returns a message if the embedded asset cannot be decoded.
pub fn rgba() -> Result<(Vec<u8>, u32, u32), String> {
    let image = image::load_from_memory(ICON_PNG)
        .map_err(|error| format!("server icon could not be decoded: {error}"))?
        .to_rgba8();
    let (width, height) = image.dimensions();
    Ok((image.into_raw(), width, height))
}
