//! Everything a companion says or is called, in its own voice: Pip is eager, Mishmish is calm and kind. Pure.

use crate::companion_prefs::Who;

impl Who {
    pub fn name(self) -> &'static str {
        self.label()
    }

    pub fn other(self) -> Self {
        match self {
            Self::Pip => Self::Mishmish,
            Self::Mishmish => Self::Pip,
        }
    }

    fn pick(self, pip: &'static str, mishmish: &'static str) -> &'static str {
        match self {
            Self::Pip => pip,
            Self::Mishmish => mishmish,
        }
    }

    /// The line under the name where the two are chosen between.
    pub fn kind(self) -> &'static str {
        self.pick("An eager puppy", "A calm cat")
    }

    pub fn pet_label(self) -> &'static str {
        self.pick("Pet Pip", "Pet Mishmish")
    }

    pub fn play_label(self) -> &'static str {
        self.pick("Throw a ball", "Roll the yarn")
    }

    pub fn wake_label(self) -> &'static str {
        self.pick("Wake Pip up", "Wake Mishmish up")
    }

    pub fn switch_label(self) -> &'static str {
        self.pick("Switch to Mishmish", "Switch to Pip")
    }

    pub fn customize_label(self) -> &'static str {
        self.pick("Customize Pip", "Customize Mishmish")
    }

    pub fn customize_entry(self) -> &'static str {
        self.pick("Customize Pip…", "Customize Mishmish…")
    }

    pub fn hide_label(self) -> &'static str {
        self.pick("Hide Pip", "Hide Mishmish")
    }

    pub fn remove_label(self) -> &'static str {
        self.pick("Remove Pip", "Remove Mishmish")
    }

    pub fn quiet_label(self) -> &'static str {
        self.pick("Pip naps and stays quiet", "Mishmish naps and stays quiet")
    }

    pub fn cheered_label(self) -> &'static str {
        self.pick(
            "Sessions Pip cheered today",
            "Sessions Mishmish cheered today",
        )
    }

    pub fn settings_line(self) -> &'static str {
        self.pick(
            "Pip, a puppy that sits in the window. It types while sessions work, barks when one needs you and sleeps when nothing runs.",
            "Mishmish, a cat that sits in the window. It watches while sessions work, meows when one needs you and sleeps when nothing runs.",
        )
    }

    pub fn replay_line(self) -> &'static str {
        self.pick(
            "Pip says hello again and shows what it does. It plays once, the first time it appears.",
            "Mishmish says hello again and shows what it does. It plays once, the first time it appears.",
        )
    }

    /// What it says when it introduces itself, one step at a time.
    pub fn intro(self) -> [&'static str; 4] {
        match self {
            Self::Pip => [
                "Hi, I am Pip! I live down here and keep you company.",
                "I watch your sessions. I hop when one finishes and bark when one needs you.",
                "I notice when you type, too. Pet me, or drag me anywhere you like.",
                "Right-click me for options. To send me home, turn me off in Settings, then Companion.",
            ],
            Self::Mishmish => [
                "I am Mishmish. I will be down here, if you want me.",
                "I keep an eye on your sessions. I hop when one finishes and meow when one needs you.",
                "I notice when you type. You may pet me, or move me wherever you like.",
                "Right-click me for options. To send me off, turn me off in Settings, then Companion.",
            ],
        }
    }

    /// Said when it is switched to.
    pub fn hello(self) -> &'static str {
        self.pick("Pip is back!", "Mishmish is here.")
    }

    pub fn goodbye(self) -> &'static str {
        self.pick("See you around", "I will be around")
    }

    pub fn focus_done(self) -> &'static str {
        self.pick("Focus done. Nice one", "Focus done. Well spent")
    }

    pub fn quiet_day(self) -> &'static str {
        self.pick(
            "Quiet so far. Ready when you are.",
            "Quiet so far. A good kind of day.",
        )
    }

    pub fn working_word(self) -> &'static str {
        self.pick("Watching", "Supervising")
    }

    /// The bubble on Home while several sessions work.
    pub fn watching_line(self, count: usize) -> String {
        match self {
            Self::Pip => format!("{count} agents are on it. I am watching."),
            Self::Mishmish => format!("{count} agents are on it. I am supervising."),
        }
    }
}
