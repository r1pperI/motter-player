//! The icons, drawn for this program on a field of 24 by 24. A width of 0 fills the shape.

use zeno::{Cap, Format, Join, Mask, Stroke, Transform};

macro_rules! icons {
    ($($name:ident: $([$width:expr, $path:expr]),+;)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon { $($name),+ }

        impl Icon {
            pub const ALL: &'static [Icon] = &[$(Icon::$name),+];

            fn parts(self) -> &'static [(f32, &'static str)] {
                match self { $(Icon::$name => &[$(($width, $path)),+]),+ }
            }
        }
    };
}

const LINE: f32 = 1.7;
const HEART: &str = "M12 20.4L10.7 19.2C5.9 14.9 3 12.3 3 9C3 6.4 5 4.4 7.6 4.4C9.3 4.4 11 5.3 12 6.7C13 5.3 14.7 4.4 16.4 4.4C19 4.4 21 6.4 21 9C21 12.3 18.1 14.9 13.3 19.2Z";
const SPEAKER: &str = "M3 9.5V14.5H6.6L11.5 18.8V5.2L6.6 9.5Z";
const PERSON: &str = "M12 4A4 4 0 1 0 12 12A4 4 0 1 0 12 4ZM4.5 20C4.5 16 7.8 13.8 12 13.8C16.2 13.8 19.5 16 19.5 20Z";

icons! {
    Play: [0., "M7.5 5.2V18.8C7.5 19.6 8.4 20 9 19.6L19.6 12.8C20.2 12.4 20.2 11.6 19.6 11.2L9 4.4C8.4 4 7.5 4.4 7.5 5.2Z"];
    Pause: [0., "M6.5 5H10V19H6.5ZM14 5H17.5V19H14Z"];
    Next: [0., "M5.5 5.6V18.4L15.5 12ZM16.2 5.2H18.4V18.8H16.2Z"];
    Previous: [0., "M18.5 5.6V18.4L8.5 12ZM5.6 5.2H7.8V18.8H5.6Z"];
    PlayNext: [0., "M3.5 6V18L12 12ZM12 6V18L20.5 12Z"];
    Shuffle: [LINE, "M2.5 6.5H6C8 6.5 9.2 7.6 10.2 9.2L13.8 14.8C14.8 16.4 16 17.5 18 17.5H21M2.5 17.5H6C8 17.5 9.2 16.4 10.2 14.8M13.8 9.2C14.8 7.6 16 6.5 18 6.5H21M18.3 3.6L21.2 6.5L18.3 9.4M18.3 14.6L21.2 17.5L18.3 20.4"];
    Repeat: [LINE, "M17 2.8L20 5.8L17 8.8M3.5 11V9.3A3.5 3.5 0 0 1 7 5.8H20M7 21.2L4 18.2L7 15.2M20.5 13V14.7A3.5 3.5 0 0 1 17 18.2H4"];
    RepeatOne: [LINE, "M17 2.8L20 5.8L17 8.8M3.5 11V9.3A3.5 3.5 0 0 1 7 5.8H20M7 21.2L4 18.2L7 15.2M20.5 13V14.7A3.5 3.5 0 0 1 17 18.2H4"], [LINE, "M10.8 10.4L12.4 9.4V14.8"];
    Heart: [0., HEART];
    HeartLine: [LINE, HEART];
    Search: [LINE, "M10.5 4A6.5 6.5 0 1 0 10.5 17A6.5 6.5 0 1 0 10.5 4ZM15.3 15.3L20 20"];
    Library: [LINE, "M4.5 4V20M9 4V20M13.5 5.4L19.5 4V20H13.5Z"];
    Folder: [LINE, "M3 7.2A2 2 0 0 1 5 5.2H8.8L11 7.6H19A2 2 0 0 1 21 9.6V17A2 2 0 0 1 19 19H5A2 2 0 0 1 3 17Z"];
    Sort: [LINE, "M4 7H20M4 12H15M4 17H10"];
    Plus: [LINE, "M12 4.5V19.5M4.5 12H19.5"];
    Minus: [LINE, "M5 12H19"];
    Close: [LINE, "M5.5 5.5L18.5 18.5M18.5 5.5L5.5 18.5"];
    Check: [2., "M4.5 12.5L9.8 17.8L19.5 7"];
    Left: [LINE, "M15 4.5L7.5 12L15 19.5"];
    Right: [LINE, "M9 4.5L16.5 12L9 19.5"];
    Down: [LINE, "M4.5 8.5L12 16L19.5 8.5"];
    Up: [LINE, "M4.5 15.5L12 8L19.5 15.5"];
    UpDown: [LINE, "M8 9.5L12 5.5L16 9.5M8 14.5L12 18.5L16 14.5"];
    ToBottom: [LINE, "M12 4V15M7 10.5L12 15.5L17 10.5M5 20H19"];
    ToTop: [LINE, "M12 20V9M7 13.5L12 8.5L17 13.5M5 4H19"];
    Maximize: [1.6, "M5.5 5.5H18.5V18.5H5.5Z"];
    Restore: [1.6, "M5 8.5H15.5V19H5ZM8.5 8.5V5H19V15.5H15.5"];
    More: [0., "M5 10.3A1.7 1.7 0 1 0 5 13.7A1.7 1.7 0 1 0 5 10.3ZM12 10.3A1.7 1.7 0 1 0 12 13.7A1.7 1.7 0 1 0 12 10.3ZM19 10.3A1.7 1.7 0 1 0 19 13.7A1.7 1.7 0 1 0 19 10.3Z"];
    Volume: [0., SPEAKER], [LINE, "M14.5 9A4.2 4.2 0 0 1 14.5 15M17 6.3A8 8 0 0 1 17 17.7"];
    VolumeLow: [0., SPEAKER], [LINE, "M14.5 9A4.2 4.2 0 0 1 14.5 15"];
    VolumeOff: [0., SPEAKER], [LINE, "M15 9.5L20 14.5M20 9.5L15 14.5"];
    Microphone: [LINE, "M15.8 3.2A5 5 0 1 0 20.8 8.2A5 5 0 0 0 15.8 3.2ZM11.4 6.2L4 16.2L3.4 20.6L7.8 20L17.8 12.6"];
    Queue: [LINE, "M3 6H20M3 11H14M3 16H11"], [LINE, "M18.5 17.5V10.5H21"], [0., "M16.4 15.2A2.3 2.3 0 1 0 16.4 19.8A2.3 2.3 0 1 0 16.4 15.2Z"];
    AddToQueue: [LINE, "M3.5 6H20M3.5 11.5H14M3.5 17H11"], [0., "M15.5 13.5V20.5L21 17Z"];
    Devices: [LINE, "M10.5 17H4.5A1.5 1.5 0 0 1 3 15.5V6A1.5 1.5 0 0 1 4.5 4.5H18A1.5 1.5 0 0 1 19.5 6V7M7 20.5H10.5M15 9.5H20A1 1 0 0 1 21 10.5V19.5A1 1 0 0 1 20 20.5H15A1 1 0 0 1 14 19.5V10.5A1 1 0 0 1 15 9.5"];
    Details: [LINE, "M6 4H18A2 2 0 0 1 20 6V18A2 2 0 0 1 18 20H6A2 2 0 0 1 4 18V6A2 2 0 0 1 6 4Z"], [0., "M10 8.4V15.6L15.8 12Z"];
    Expand: [LINE, "M14 4H20V10M20 4L13.5 10.5M10 20H4V14M4 20L10.5 13.5"];
    Shrink: [LINE, "M20 10H14V4M14 10L20.5 3.5M4 14H10V20M10 14L3.5 20.5"];
    Note: [LINE, "M9 17.5V6L19 4V15.5"], [0., "M6.2 14.7A2.9 2.9 0 1 0 6.2 20.5A2.9 2.9 0 1 0 6.2 14.7ZM16.2 12.7A2.9 2.9 0 1 0 16.2 18.5A2.9 2.9 0 1 0 16.2 12.7Z"];
    Person: [0., PERSON];
    PersonAdd: [LINE, "M10 4.5A3.6 3.6 0 1 0 10 11.7A3.6 3.6 0 1 0 10 4.5ZM3.5 19.5C3.5 16.3 6.3 14.5 10 14.5C13.7 14.5 16.5 16.3 16.5 19.5M19 8V14M16 11H22"];
    Clock: [LINE, "M12 3.5A8.5 8.5 0 1 0 12 20.5A8.5 8.5 0 1 0 12 3.5ZM12 7.5V12L15 14"];
    Gear: [LINE, "M12 8.8A3.2 3.2 0 1 0 12 15.2A3.2 3.2 0 1 0 12 8.8ZM10.3 3.5H13.7L14.3 6.1L16.6 7.4L19.1 6.6L20.8 9.6L18.9 11.4V12.6L20.8 14.4L19.1 17.4L16.6 16.6L14.3 17.9L13.7 20.5H10.3L9.7 17.9L7.4 16.6L4.9 17.4L3.2 14.4L5.1 12.6V11.4L3.2 9.6L4.9 6.6L7.4 7.4L9.7 6.1Z"];
    Layers: [LINE, "M12 3.5L21 8.3L12 13.1L3 8.3ZM3.5 12.3L12 16.8L20.5 12.3M3.5 16L12 20.5L20.5 16"];
    Info: [LINE, "M12 3.5A8.5 8.5 0 1 0 12 20.5A8.5 8.5 0 1 0 12 3.5ZM12 11V16.2"], [0., "M12 6.9A1.1 1.1 0 1 0 12 9.1A1.1 1.1 0 1 0 12 6.9Z"];
    Warning: [LINE, "M12 4L21 19.5H3ZM12 10V14"], [0., "M12 15.6A1 1 0 1 0 12 17.6A1 1 0 1 0 12 15.6Z"];
    Download: [LINE, "M12 4V15M7 10.5L12 15.5L17 10.5M4.5 16.5V20H19.5V16.5"];
    Trash: [LINE, "M4 6.5H20M9 6.5V4H15V6.5M6 6.5L7 20H17L18 6.5M10 10.5V16M14 10.5V16"];
    Share: [LINE, "M12 15V3.5M8 7L12 3.2L16 7M7.5 10.5H5V20.5H19V10.5H16.5"];
    Pin: [LINE, "M8.5 3.5H15.5M9.5 3.5V10L7 14H17L14.5 10V3.5M12 14V21"];
    Wave: [LINE, "M3 10V14M7.5 7V17M12 3.5V20.5M16.5 7V17M21 10V14"];
    Globe: [LINE, "M12 3.5A8.5 8.5 0 1 0 12 20.5A8.5 8.5 0 1 0 12 3.5ZM3.5 12H20.5M12 3.5C7.5 8.5 7.5 15.5 12 20.5C16.5 15.5 16.5 8.5 12 3.5Z"];
    Key: [LINE, "M8 11A4.5 4.5 0 1 0 8 20A4.5 4.5 0 1 0 8 11ZM11.2 12.3L20 3.5M16.5 7L19.5 10M14 9.5L16 11.5"];
    Grid: [LINE, "M4 4H10V10H4ZM14 4H20V10H14ZM4 14H10V20H4ZM14 14H20V20H14Z"];
    List: [LINE, "M8.5 6H20.5M8.5 12H20.5M8.5 18H20.5"], [0., "M4 4.8A1.2 1.2 0 1 0 4 7.2A1.2 1.2 0 1 0 4 4.8ZM4 10.8A1.2 1.2 0 1 0 4 13.2A1.2 1.2 0 1 0 4 10.8ZM4 16.8A1.2 1.2 0 1 0 4 19.2A1.2 1.2 0 1 0 4 16.8Z"];
    Edit: [LINE, "M4 20L5 15.5L16 4.5L19.5 8L8.5 19ZM13.5 7L17 10.5"];
    Link: [LINE, "M10 14A4 4 0 0 1 10 8.4L13 5.4A4 4 0 0 1 18.6 11L17 12.6M14 10A4 4 0 0 1 14 15.6L11 18.6A4 4 0 0 1 5.4 13L7 11.4"];
    Copy: [LINE, "M9 9H20V20H9ZM15 9V4H4V15H9"];
    Refresh: [LINE, "M20 12A8 8 0 1 1 17.5 6.2L20 8.5M20 3.8V8.5H15.3"];
    Outside: [LINE, "M10 5H5V19H19V14M13.5 4H20V10.5M20 4L11 13"];
    Phone: [LINE, "M8 3H16A1.5 1.5 0 0 1 17.5 4.5V19.5A1.5 1.5 0 0 1 16 21H8A1.5 1.5 0 0 1 6.5 19.5V4.5A1.5 1.5 0 0 1 8 3ZM10.8 18H13.2"];
    Handle: [LINE, "M5 9H19M5 15H19"];
    Podcast: [LINE, "M8.6 15.4A5 5 0 1 1 15.4 15.4M6.2 18A8.6 8.6 0 1 1 17.8 18M12 14V20.5"], [0., "M12 9.8A2.1 2.1 0 1 0 12 14A2.1 2.1 0 1 0 12 9.8Z"];
    SignOut: [LINE, "M10 4H4.5V20H10M9.5 12H20.5M16.5 8L20.5 12L16.5 16"];
    Window: [LINE, "M3.5 5H20.5V19H3.5ZM12.5 12.5H17.5V16H12.5Z"];
}

/// The visible part of each pixel of an icon this many pixels large.
pub(crate) fn draw(icon: Icon, size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size) as usize];
    let scale = size as f32 / 24.;
    for (width, path) in icon.parts() {
        let mut one = vec![0u8; out.len()];
        let mut mask = Mask::new(*path);
        mask.size(size, size).format(Format::Alpha).transform(Some(Transform::scale(scale, scale)));
        // Small icons keep lines that can be seen.
        let mut stroke = Stroke::new(width.max(1.15 / scale));
        stroke.cap(Cap::Round).join(Join::Round);
        if *width > 0. {
            mask.style(stroke);
        }
        mask.render_into(&mut one, None);
        out.iter_mut().zip(one).for_each(|(o, n)| *o = (*o).max(n));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_there_and_inside_its_field() {
        for icon in Icon::ALL {
            let pixels = draw(*icon, 48);
            let seen = pixels.iter().filter(|p| **p > 127).count();
            assert!((60..1500).contains(&seen), "{icon:?}: {seen}");
            let edge = (0..48).flat_map(|i| [i, 47 * 48 + i, i * 48, i * 48 + 47]).filter(|i| pixels[*i] > 200).count();
            assert_eq!(edge, 0, "{icon:?} touches the edge");
        }
    }
}
