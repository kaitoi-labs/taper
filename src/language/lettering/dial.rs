//! Narrow instrument numerals on a 12 × 20 grid. Coordinates use
//! base 36 (a = 10, k = 20). A space separates a closed counter.
pub(super) fn figure(c: char) -> Option<&'static str> {
    Some(match c {
        '0' => "4080b2c5cfbi8k4k1i0f0512 5233252f3h5i7i9hafa59372",
        '1' => "10b0b2727k5k1g2e5h5212",
        '2' => "00c0c23236bdcfcgbi8k4k1i0f2f3h5i7i9hagae1806",
        '3' => "4080b2c5c8ba9bbhbi8k1k1i8i9h9f7c4c4a8aa8a593725233250512",
        '4' => "709095c5c7979k7k0575 377f77",
        '5' => "4080b2c5c9bc9d3d3ibibk1k1b8ba9a593725233250512",
        '6' => "4080b2c5c9bb8d5d2b2f3h5i7i9hafcfbi8k4k1i0f0512 523325293a5b7b9aa8a59372",
        '7' => "30506acick0k0f2f2i9i4b",
        '8' => "4080b2c4c7ba9bcecgbi8k4k1i0g0e3b1a070412 52332427395a7a99a7a49372 5c3d2e2g3h5i7i9hagae9d7c",
        '9' => "4080b2c5cfbi8k4k1i0f0b194777a9a593725233250512 593a2c2f3h5i7i9hafab9a79",
        '°' => "4c8caeag8i4i2g2e 4e4g8g8e",
        ':' => "53557573|5d7d7f5f",
        '.' => "50707252",
        '-' => "29a9ab2b",
        _ => return None,
    })
}
