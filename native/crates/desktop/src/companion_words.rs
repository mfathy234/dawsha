//! Everything a companion says or is called, in its own voice: Pip is eager, Mishmish is calm and kind, and each
//! of the others has a manner of its own. Pure.

use crate::companion_prefs::Who;

/// One companion's words.
struct Voice {
    kind: &'static str,
    pet: &'static str,
    play: &'static str,
    wake: &'static str,
    switch: &'static str,
    customize: &'static str,
    customize_entry: &'static str,
    hide: &'static str,
    remove: &'static str,
    quiet: &'static str,
    cheered: &'static str,
    settings: &'static str,
    replay: &'static str,
    intro: [&'static str; 4],
    hello: &'static str,
    goodbye: &'static str,
    focus_done: &'static str,
    quiet_day: &'static str,
    working_word: &'static str,
    watching: &'static str,
    eager: bool,
}

/// A voice from what differs; the labels that only carry the name are made from it.
macro_rules! voice {
    ($name:literal, next: $next:literal, kind: $kind:literal, play: $play:literal, about: $about:literal,
     intro: $intro:expr, hello: $hello:literal, goodbye: $goodbye:literal, focus: $focus:literal,
     quiet_day: $quiet_day:literal, working: $working:literal, watching: $watching:literal,
     eager: $eager:literal) => {
        Voice {
            kind: $kind,
            pet: concat!("Pet ", $name),
            play: $play,
            wake: concat!("Wake ", $name, " up"),
            switch: concat!("Switch to ", $next),
            customize: concat!("Customize ", $name),
            customize_entry: concat!("Customize ", $name, "…"),
            hide: concat!("Hide ", $name),
            remove: concat!("Remove ", $name),
            quiet: concat!($name, " naps and stays quiet"),
            cheered: concat!("Sessions ", $name, " cheered today"),
            settings: concat!($name, $about),
            replay: concat!(
                $name,
                " says hello again and shows what it does. It plays once, the first time it appears."
            ),
            intro: $intro,
            hello: $hello,
            goodbye: $goodbye,
            focus_done: $focus,
            quiet_day: $quiet_day,
            working_word: $working,
            watching: $watching,
            eager: $eager,
        }
    };
}

static PIP: Voice = voice!(
    "Pip", next: "Mishmish", kind: "An eager puppy", play: "Throw a ball",
    about: ", a puppy that sits in the window. It types while sessions work, barks when one needs you and sleeps when nothing runs.",
    intro: [
        "Hi, I am Pip! I live down here and keep you company.",
        "I watch your sessions. I hop when one finishes and bark when one needs you.",
        "I notice when you type, too. Pet me, or drag me anywhere you like.",
        "Right-click me for options. To send me home, turn me off in Settings, then Companion.",
    ],
    hello: "Pip is back!", goodbye: "See you around", focus: "Focus done. Nice one",
    quiet_day: "Quiet so far. Ready when you are.", working: "Watching", watching: "I am watching.",
    eager: true
);

static MISHMISH: Voice = voice!(
    "Mishmish", next: "Nilo", kind: "A calm cat", play: "Roll the yarn",
    about: ", a cat that sits in the window. It watches while sessions work, meows when one needs you and sleeps when nothing runs.",
    intro: [
        "I am Mishmish. I will be down here, if you want me.",
        "I keep an eye on your sessions. I hop when one finishes and meow when one needs you.",
        "I notice when you type. You may pet me, or move me wherever you like.",
        "Right-click me for options. To send me off, turn me off in Settings, then Companion.",
    ],
    hello: "Mishmish is here.", goodbye: "I will be around", focus: "Focus done. Well spent",
    quiet_day: "Quiet so far. A good kind of day.", working: "Supervising", watching: "I am supervising.",
    eager: false
);

static NILO: Voice = voice!(
    "Nilo", next: "Pim", kind: "Cosy in a hoodie", play: "Toss a star",
    about: " lives in a hoodie and sits in the window. It types while sessions work, frets when one needs you and sleeps when nothing runs.",
    intro: [
        "Hey, I am Nilo. I brought my hoodie, I am staying.",
        "I watch your sessions. I hop when one finishes and fret when one needs you.",
        "I notice when you type, too. Pat my hood, or drag me anywhere.",
        "Right-click me for options. To send me home, turn me off in Settings, then Companion.",
    ],
    hello: "Nilo, reporting in!", goodbye: "Catch you later", focus: "Focus done. That was cosy",
    quiet_day: "Quiet so far. Hoodie weather.", working: "Typing along", watching: "I am typing along.",
    eager: true
);

static PIM: Voice = voice!(
    "Pim", next: "Fen", kind: "A little courier", play: "Bounce a parcel",
    about: ", a little courier that sits in the window. It types while sessions work, frets when one needs you and sleeps when nothing runs.",
    intro: [
        "Hello, I am Pim. I carry the messages around here.",
        "I watch your sessions. I hop when one finishes and fret when one needs you.",
        "I notice when you type, too. Say hi, or carry me anywhere you like.",
        "Right-click me for options. To send me off, turn me off in Settings, then Companion.",
    ],
    hello: "Special delivery: Pim!", goodbye: "Off on my round", focus: "Focus done. Delivered",
    quiet_day: "Quiet so far. The satchel is light.", working: "On the round",
    watching: "I am keeping the list.",
    eager: true
);

static FEN: Voice = voice!(
    "Fen", next: "Dot", kind: "Grows a sprout", play: "Roll an acorn",
    about: ", who grows a sprout and sits in the window. It types while sessions work, droops when one needs you and sleeps when nothing runs.",
    intro: [
        "I am Fen. I grow here quietly, beside your work.",
        "I watch your sessions. I hop when one finishes and droop when one needs you.",
        "I notice when you type. Pet me, or plant me wherever you like.",
        "Right-click me for options. To send me off, turn me off in Settings, then Companion.",
    ],
    hello: "Fen has sprouted.", goodbye: "Back to the garden", focus: "Focus done. Something grew",
    quiet_day: "Quiet so far. Good growing weather.", working: "Tending", watching: "I am tending them.",
    eager: false
);

static DOT: Voice = voice!(
    "Dot", next: "Quill", kind: "A helper bot", play: "Toss a data cube",
    about: ", a little bot that sits in the window. It thinks while sessions work, waves when one needs you and sleeps when nothing runs.",
    intro: [
        "Hi, I am Dot. I am here to keep an eye on things.",
        "I watch your sessions. I hop when one finishes and wave when one needs you.",
        "I notice when you type, too. Tap me, or drag me anywhere you like.",
        "Right-click me for options. To switch me off, open Settings, then Companion.",
    ],
    hello: "Dot is online.", goodbye: "Powering down", focus: "Focus done. Well computed",
    quiet_day: "Quiet so far. All systems calm.", working: "Thinking", watching: "I am tracking them.",
    eager: false
);

static QUILL: Voice = voice!(
    "Quill", next: "Bit", kind: "Warm and thoughtful", play: "Fly a paper plane",
    about: ", a small writer who sits in the window. It takes notes while sessions work, frets when one needs you and sleeps when nothing runs.",
    intro: [
        "Hello, I am Quill. I will take the notes.",
        "I watch your sessions. I hop when one finishes and fret when one needs you.",
        "I notice when you type. Say hello, or move me wherever suits you.",
        "Right-click me for options. To send me off, turn me off in Settings, then Companion.",
    ],
    hello: "Quill, at your side.", goodbye: "Until the next page", focus: "Focus done. Well written",
    quiet_day: "Quiet so far. A fine day to think.", working: "Taking notes",
    watching: "I am taking notes.",
    eager: false
);

static BIT: Voice = voice!(
    "Bit", next: "Nova", kind: "Quick and precise", play: "Flip a key cap",
    about: ", a little engineer who sits in the window. It types while sessions work, frets when one needs you and sleeps when nothing runs.",
    intro: [
        "Bit here. Ready when you are.",
        "I watch your sessions. I hop when one finishes and fret when one needs you.",
        "I notice when you type. Tap me, or drag me anywhere.",
        "Right-click me for options. To switch me off, open Settings, then Companion.",
    ],
    hello: "Bit is ready.", goodbye: "Logging off", focus: "Focus done. Clean run",
    quiet_day: "Quiet so far. All green.", working: "Compiling", watching: "I am on the logs.",
    eager: false
);

static NOVA: Voice = voice!(
    "Nova", next: "Pip", kind: "Light and playful", play: "Spin a planet",
    about: ", a tiny explorer who floats in the window. It types while sessions work, frets when one needs you and sleeps when nothing runs.",
    intro: [
        "Hi, I am Nova! I float around here.",
        "I watch your sessions. I hop when one finishes and fret when one needs you.",
        "I notice when you type, too. Pet me, or float me anywhere you like.",
        "Right-click me for options. To send me home, turn me off in Settings, then Companion.",
    ],
    hello: "Nova has landed. Almost.", goodbye: "Back to orbit", focus: "Focus done. Stellar",
    quiet_day: "Quiet so far. Calm skies.", working: "Orbiting", watching: "I am circling them.",
    eager: true
);

impl Who {
    pub fn name(self) -> &'static str {
        self.label()
    }

    /// The one that comes when the companion is switched.
    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|&who| who == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }

    fn voice(self) -> &'static Voice {
        match self {
            Self::Pip => &PIP,
            Self::Mishmish => &MISHMISH,
            Self::Nilo => &NILO,
            Self::Pim => &PIM,
            Self::Fen => &FEN,
            Self::Dot => &DOT,
            Self::Quill => &QUILL,
            Self::Bit => &BIT,
            Self::Nova => &NOVA,
        }
    }

    /// Whether it cheers loudly or quietly.
    pub fn eager(self) -> bool {
        self.voice().eager
    }

    /// The line under the name where one is chosen.
    pub fn kind(self) -> &'static str {
        self.voice().kind
    }

    pub fn pet_label(self) -> &'static str {
        self.voice().pet
    }

    pub fn play_label(self) -> &'static str {
        self.voice().play
    }

    pub fn wake_label(self) -> &'static str {
        self.voice().wake
    }

    pub fn switch_label(self) -> &'static str {
        self.voice().switch
    }

    pub fn customize_label(self) -> &'static str {
        self.voice().customize
    }

    pub fn customize_entry(self) -> &'static str {
        self.voice().customize_entry
    }

    pub fn hide_label(self) -> &'static str {
        self.voice().hide
    }

    pub fn remove_label(self) -> &'static str {
        self.voice().remove
    }

    pub fn quiet_label(self) -> &'static str {
        self.voice().quiet
    }

    pub fn cheered_label(self) -> &'static str {
        self.voice().cheered
    }

    pub fn settings_line(self) -> &'static str {
        self.voice().settings
    }

    pub fn replay_line(self) -> &'static str {
        self.voice().replay
    }

    /// What it says when it introduces itself, one step at a time.
    pub fn intro(self) -> [&'static str; 4] {
        self.voice().intro
    }

    /// Said when it is switched to.
    pub fn hello(self) -> &'static str {
        self.voice().hello
    }

    pub fn goodbye(self) -> &'static str {
        self.voice().goodbye
    }

    pub fn focus_done(self) -> &'static str {
        self.voice().focus_done
    }

    pub fn quiet_day(self) -> &'static str {
        self.voice().quiet_day
    }

    pub fn working_word(self) -> &'static str {
        self.voice().working_word
    }

    /// The bubble on Home while several sessions work.
    pub fn watching_line(self, count: usize) -> String {
        format!("{count} agents are on it. {}", self.voice().watching)
    }
}
