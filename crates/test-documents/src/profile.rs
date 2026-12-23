//! A color profile of an invented device.

/// The colors of a screen, with the places of red and green exchanged. A
/// program that ignores the profile shows wrong colors. Gray stays the same.
pub(crate) fn red_and_green_exchanged() -> Vec<u8> {
    // The colors of sRGB as XYZ values for the white of ICC profiles.
    const RED: [f64; 3] = [0.4360, 0.2225, 0.0139];
    const GREEN: [f64; 3] = [0.3851, 0.7169, 0.0971];
    const BLUE: [f64; 3] = [0.1431, 0.0606, 0.7141];
    let curve = curve(2.2);
    let tags: [(&[u8; 4], Vec<u8>); 9] = [
        (
            b"desc",
            description("Depaper test, red and green exchanged"),
        ),
        (b"cprt", text("No copyright, use freely")),
        (b"wtpt", color(WHITE)),
        (b"rXYZ", color(GREEN)),
        (b"gXYZ", color(RED)),
        (b"bXYZ", color(BLUE)),
        (b"rTRC", curve.clone()),
        (b"gTRC", curve.clone()),
        (b"bTRC", curve),
    ];
    let mut list = number(tags.len() as u32).to_vec();
    let mut values = Vec::new();
    let start = HEADER + 4 + 12 * tags.len();
    for (name, value) in tags {
        list.extend(name);
        list.extend(number((start + values.len()) as u32));
        list.extend(number(value.len() as u32));
        values.extend(value);
        values.resize(values.len().next_multiple_of(4), 0);
    }
    let mut profile = header(start + values.len());
    profile.extend(list);
    profile.extend(values);
    profile
}

/// The length of the header in bytes.
const HEADER: usize = 128;
/// The white of daylight with 5000 K, which all profiles use.
const WHITE: [f64; 3] = [0.9642, 1.0, 0.8249];

fn header(size: usize) -> Vec<u8> {
    let mut header = number(size as u32).to_vec();
    header.extend([0; 4]);
    header.extend(number(0x0210_0000)); // version 2.1
    header.extend(b"mntrRGB XYZ ");
    for part in [2025_u16, 1, 2, 0, 0, 0] {
        header.extend(part.to_be_bytes()); // the date
    }
    header.extend(b"acsp");
    header.extend([0; 28]);
    header.extend(WHITE.into_iter().flat_map(fixed));
    header.resize(HEADER, 0);
    header
}

fn number(value: u32) -> [u8; 4] {
    value.to_be_bytes()
}

/// A number with 16 bits after the point.
fn fixed(value: f64) -> [u8; 4] {
    number((value * 65536.0).round() as u32)
}

fn color(value: [f64; 3]) -> Vec<u8> {
    let mut data = b"XYZ \0\0\0\0".to_vec();
    data.extend(value.into_iter().flat_map(fixed));
    data
}

fn curve(gamma: f64) -> Vec<u8> {
    let mut data = b"curv\0\0\0\0".to_vec();
    data.extend(number(1));
    data.extend(((gamma * 256.0).round() as u16).to_be_bytes());
    data
}

fn text(value: &str) -> Vec<u8> {
    let mut data = b"text\0\0\0\0".to_vec();
    data.extend(value.as_bytes());
    data.push(0);
    data
}

fn description(value: &str) -> Vec<u8> {
    let mut data = b"desc\0\0\0\0".to_vec();
    data.extend(number(value.len() as u32 + 1));
    data.extend(value.as_bytes());
    data.push(0);
    // The same text for other systems is empty.
    data.extend([0; 78]);
    data
}
