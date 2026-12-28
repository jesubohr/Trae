//! The Windows icon contains PNGs at each display size.
const ICO: &[u8] = include_bytes!("../assets/logo.ico");

pub fn png(size: u8) -> Result<&'static [u8], &'static str> {
    let count = u16::from_le_bytes([ICO[4], ICO[5]]) as usize;
    for entry in ICO[6..].as_chunks::<16>().0.iter().take(count) {
        if entry[0] == size && entry[1] == size {
            let len = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
            let start = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            return ICO.get(start..start + len).ok_or("Invalid icon entry");
        }
    }
    Err("Missing icon size")
}
