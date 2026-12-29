//! The pages of the bar: the names they are saved by, which ones are hidden and which stand in the bar now.
//! Sessions is never hidden. Hiding only takes a page off the bar; nothing of it is stopped or removed.

use crate::app::Layout;
use crate::ui::icons::{self, Icon};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

const HIDDEN: &str = "hiddenPages";
const OFFERED: &str = "offeredPages";

/// One page, in the order the bar lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Page {
    Home,
    Board,
    Sessions,
    Workshop,
    Orchestrator,
    Notes,
    Missions,
    Files,
    Work,
    Skills,
    Mcp,
    Http,
    Tools,
    Services,
    Slow,
}

impl Page {
    pub const ALL: [Self; 15] = [
        Self::Home,
        Self::Board,
        Self::Sessions,
        Self::Workshop,
        Self::Orchestrator,
        Self::Notes,
        Self::Missions,
        Self::Files,
        Self::Work,
        Self::Skills,
        Self::Mcp,
        Self::Http,
        Self::Tools,
        Self::Services,
        Self::Slow,
    ];

    const fn parts(self) -> (&'static str, &'static str, Layout, Icon) {
        match self {
            Self::Home => ("home", "Home", Layout::Home, icons::NAV_HOME),
            Self::Board => ("board", "Board", Layout::TeamBoard, icons::NAV_BRIEF),
            Self::Sessions => ("sessions", "Sessions", Layout::Grid, icons::TERMINAL),
            Self::Workshop => (
                "workshop",
                "Workshop",
                Layout::Workshop,
                icons::NAV_WORKSHOP,
            ),
            Self::Orchestrator => (
                "orchestrator",
                "Orchestrator",
                Layout::Orchestrator,
                icons::NAV_ORCHESTRATOR,
            ),
            Self::Notes => ("notes", "Notes", Layout::Notes, icons::NAV_NOTES),
            Self::Missions => (
                "missions",
                "Missions",
                Layout::Missions,
                icons::NAV_MISSIONS,
            ),
            Self::Files => ("files", "Files", Layout::Files, icons::FOLDER),
            Self::Work => ("work", "Work", Layout::Delivery, icons::NAV_WORK),
            Self::Skills => ("skills", "Skills", Layout::Skills, icons::NAV_SKILLS),
            Self::Mcp => ("mcp", "MCP", Layout::Mcp, icons::TOOL_MCP),
            Self::Http => ("http", "HTTP", Layout::Http, icons::NAV_HTTP),
            Self::Tools => ("tools", "Tools", Layout::Tools, icons::NAV_TOOLS),
            Self::Services => ("services", "Services", Layout::Services, icons::LAYOUT),
            Self::Slow => ("slow", "What is slow", Layout::Slow, icons::CLOCK),
        }
    }

    /// The name it is saved by.
    pub const fn id(self) -> &'static str {
        self.parts().0
    }

    pub const fn label(self) -> &'static str {
        self.parts().1
    }

    /// The layout a press opens.
    pub const fn layout(self) -> Layout {
        self.parts().2
    }

    pub const fn icon(self) -> Icon {
        self.parts().3
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.id() == id)
    }

    /// The page `layout` belongs to, when it belongs to one.
    pub fn of(layout: Layout) -> Option<Self> {
        if crate::app::sessions::is_sessions(layout) {
            return Some(Self::Sessions);
        }
        if layout == Layout::Databases {
            return Some(Self::Services);
        }
        Self::ALL.into_iter().find(|page| page.layout() == layout)
    }
}

/// Splits `shown` into the pages that stand and those folded for want of room, when `room` rows fit and `more` says
/// a More row is there anyway. Folds from the end; Home, Sessions and `open` always stand.
/// The folded ones are listed as they were taken, the end of the bar first, as the More menu expects them.
pub fn fold(shown: &[Page], open: Option<Page>, more: bool, room: usize) -> (Vec<Page>, Vec<Page>) {
    let mut stand = shown.to_vec();
    let mut folded = Vec::new();
    if stand.len() + usize::from(more) > room {
        let stays = |page: Page| matches!(page, Page::Home | Page::Sessions) || open == Some(page);
        while stand.len() + 1 > room {
            let Some(at) = stand.iter().rposition(|page| !stays(*page)) else {
                break;
            };
            folded.push(stand.remove(at));
        }
    }
    (stand, folded)
}

/// What the settings keep about the bar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PagePrefs {
    hidden: BTreeSet<Page>,
    /// The hidden pages "Keep in the bar" was already offered for.
    offered: BTreeSet<Page>,
}

impl PagePrefs {
    /// What a first run starts with: Home, Sessions, Notes, Files and Work.
    pub fn first_run() -> Self {
        let kept = [
            Page::Home,
            Page::Sessions,
            Page::Notes,
            Page::Files,
            Page::Work,
        ];
        Self {
            hidden: Page::ALL
                .into_iter()
                .filter(|page| !kept.contains(page))
                .collect(),
            offered: BTreeSet::new(),
        }
    }

    pub fn is_hidden(&self, page: Page) -> bool {
        self.hidden.contains(&page)
    }

    /// Hides or shows `page`; Sessions stays whatever is asked.
    pub fn set_hidden(&mut self, page: Page, hidden: bool) {
        if hidden && page != Page::Sessions {
            self.hidden.insert(page);
        } else {
            self.hidden.remove(&page);
        }
    }

    /// Whether the bar holds the pages a first run starts with.
    pub fn is_as_first_run(&self) -> bool {
        self.hidden == Self::first_run().hidden
    }

    pub fn back_to_first_run(&mut self) {
        self.hidden = Self::first_run().hidden;
    }

    pub fn show_all(&mut self) {
        self.hidden.clear();
    }

    pub fn hidden(&self) -> impl Iterator<Item = Page> + '_ {
        self.hidden.iter().copied()
    }

    pub fn was_offered(&self, page: Page) -> bool {
        self.offered.contains(&page)
    }

    pub fn offer(&mut self, page: Page) {
        self.offered.insert(page);
    }

    /// The pages that stand in the bar while `open` is the page on screen.
    pub fn in_bar(&self, open: Option<Page>) -> Vec<Page> {
        Page::ALL
            .into_iter()
            .filter(|page| !self.is_hidden(*page) || open == Some(*page))
            .collect()
    }

    pub(crate) fn parse(object: &Map<String, Value>) -> Self {
        let pages = |key: &str| {
            object
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|id| id.as_str().and_then(Page::from_id))
        };
        let mut prefs = Self {
            hidden: BTreeSet::new(),
            offered: pages(OFFERED).collect(),
        };
        for page in pages(HIDDEN) {
            prefs.set_hidden(page, true);
        }
        prefs
    }

    pub(crate) fn write(&self, object: &mut Map<String, Value>) {
        let ids =
            |pages: &BTreeSet<Page>| -> Value { pages.iter().map(|page| page.id()).collect() };
        object.insert(HIDDEN.into(), ids(&self.hidden));
        object.insert(OFFERED.into(), ids(&self.offered));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings;

    #[test]
    fn folding_takes_from_the_end_and_keeps_home_sessions_and_the_open_page() {
        let all = Page::ALL;
        assert_eq!(fold(&all, None, false, all.len()), (all.to_vec(), vec![]));
        let (stand, folded) = fold(&all, Some(Page::Slow), false, 6);
        assert_eq!(
            stand,
            [
                Page::Home,
                Page::Board,
                Page::Sessions,
                Page::Workshop,
                Page::Slow
            ]
        );
        assert_eq!(folded.len(), all.len() - stand.len());
        assert_eq!(folded.last(), Some(&Page::Orchestrator));
        let (least, _) = fold(&all, Some(Page::Files), false, 0);
        assert_eq!(least, [Page::Home, Page::Sessions, Page::Files]);
    }

    #[test]
    fn a_saved_list_never_hides_sessions_and_skips_unknown_names() {
        let (read, warnings) =
            settings::parse(r#"{"hiddenPages":["http","sessions","nothing-here",7]}"#);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(read.pages.hidden().collect::<Vec<_>>(), [Page::Http]);
        let (again, _) = settings::parse(&settings::to_json(&read));
        assert_eq!(again.pages, read.pages);
    }

    #[test]
    fn saved_settings_show_all_and_a_first_run_shows_five() {
        let (existing, _) = settings::parse(r#"{"fontSize":14}"#);
        assert_eq!(existing.pages.in_bar(None), Page::ALL);
        let fresh = PagePrefs::first_run();
        assert_eq!(
            fresh.in_bar(None),
            [
                Page::Home,
                Page::Sessions,
                Page::Notes,
                Page::Files,
                Page::Work
            ]
        );
    }

    #[test]
    fn a_hidden_page_that_is_open_stands_in_its_place() {
        let fresh = PagePrefs::first_run();
        assert_eq!(
            fresh.in_bar(Page::of(Layout::Http)),
            [
                Page::Home,
                Page::Sessions,
                Page::Notes,
                Page::Files,
                Page::Work,
                Page::Http
            ]
        );
        assert_eq!(Page::of(Layout::Databases), Some(Page::Services));
        assert_eq!(Page::of(Layout::Board), Some(Page::Sessions));
    }

    #[test]
    fn the_orchestrator_stands_after_sessions_and_a_first_run_keeps_it_under_more() {
        let at = |page: Page| Page::ALL.iter().position(|p| *p == page);
        assert_eq!(at(Page::Orchestrator), at(Page::Workshop).map(|at| at + 1));
        assert_eq!(Page::from_id("orchestrator"), Some(Page::Orchestrator));
        assert_eq!(Page::of(Layout::Orchestrator), Some(Page::Orchestrator));
        assert!(PagePrefs::first_run().is_hidden(Page::Orchestrator));
        // Settings saved before the page existed do not name it, so it shows.
        let (old, _) = settings::parse(r#"{"hiddenPages":["http","slow"]}"#);
        assert!(!old.pages.is_hidden(Page::Orchestrator));
        assert!(old.pages.in_bar(None).contains(&Page::Orchestrator));
        let mut hidden = old.pages.clone();
        hidden.set_hidden(Page::Orchestrator, true);
        assert!(!hidden.in_bar(None).contains(&Page::Orchestrator));
    }
}
