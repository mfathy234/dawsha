//! What the person chose for the workshop: 3D or flat, how the building looks, what stands round it and the hour.

/// Whether the page shows the building or a flat page of the same rooms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Mode {
    #[default]
    Solid,
    Flat,
}

impl Mode {
    pub const ALL: [Self; 2] = [Self::Solid, Self::Flat];

    pub fn id(self) -> &'static str {
        match self {
            Self::Solid => "3d",
            Self::Flat => "flat",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Solid => "3D",
            Self::Flat => "Flat",
        }
    }

    /// Anything unreadable is the 3D view.
    pub fn from_id(id: Option<&str>) -> Self {
        let known = |one: &Self| Some(one.id()) == id;
        Self::ALL.into_iter().find(known).unwrap_or_default()
    }
}

/// How the building is made and furnished.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Decor {
    #[default]
    Today,
    Market,
    Station,
    Beach,
    Tree,
    Library,
    /// The only look with people in it.
    Office,
}

/// What stands round the building.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Scenery {
    #[default]
    None,
    City,
    Snow,
    Desert,
    Sea,
    Space,
}

/// The hour in the workshop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Light {
    /// Day in a light theme, night in a dark one.
    #[default]
    Auto,
    Day,
    Night,
}

impl Decor {
    pub const ALL: [Self; 7] = [
        Self::Today,
        Self::Market,
        Self::Station,
        Self::Beach,
        Self::Tree,
        Self::Library,
        Self::Office,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Today => "today",
            Self::Market => "market",
            Self::Station => "station",
            Self::Beach => "beach",
            Self::Tree => "tree",
            Self::Library => "library",
            Self::Office => "office",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Today => "Today's",
            Self::Market => "Night market",
            Self::Station => "Space station",
            Self::Beach => "Beach hut",
            Self::Tree => "Tree house",
            Self::Library => "Old library",
            Self::Office => "White office",
        }
    }

    /// Anything unreadable is today's look.
    pub fn from_id(id: Option<&str>) -> Self {
        let known = |one: &Self| Some(one.id()) == id;
        Self::ALL.into_iter().find(known).unwrap_or_default()
    }
}

impl Scenery {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::City,
        Self::Snow,
        Self::Desert,
        Self::Sea,
        Self::Space,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::City => "city",
            Self::Snow => "snow",
            Self::Desert => "desert",
            Self::Sea => "sea",
            Self::Space => "space",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::City => "City",
            Self::Snow => "Snowy hills",
            Self::Desert => "Desert",
            Self::Sea => "Sea",
            Self::Space => "Space",
        }
    }

    /// Anything unreadable is no scenery.
    pub fn from_id(id: Option<&str>) -> Self {
        let known = |one: &Self| Some(one.id()) == id;
        Self::ALL.into_iter().find(known).unwrap_or_default()
    }
}

impl Light {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Day, Self::Night];

    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Day => "day",
            Self::Night => "night",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "Automatic",
            Self::Day => "Day",
            Self::Night => "Night",
        }
    }

    /// Anything unreadable follows the theme.
    pub fn from_id(id: Option<&str>) -> Self {
        let known = |one: &Self| Some(one.id()) == id;
        Self::ALL.into_iter().find(known).unwrap_or_default()
    }

    /// Whether it is day, in a theme that is light or not.
    pub fn is_day(self, light_theme: bool) -> bool {
        match self {
            Self::Auto => light_theme,
            Self::Day => true,
            Self::Night => false,
        }
    }
}

/// The choices together, as the settings keep them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Choices {
    pub view: Mode,
    pub decor: Decor,
    pub scenery: Scenery,
    pub light: Light,
}
