//! What a sound device looks like in a list: headphones, speakers, a screen, a microphone.

/// The kind of a sound device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    #[default]
    Speakers,
    Headphones,
    Screen,
    Microphone,
}

impl Form {
    /// The icon for [`Font::icon`](crate::gfx::Font::icon).
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Speakers => "\u{E7F5}",
            Self::Headphones => "\u{E7F6}",
            Self::Screen => "\u{E7F4}",
            Self::Microphone => "\u{E720}",
        }
    }
}
