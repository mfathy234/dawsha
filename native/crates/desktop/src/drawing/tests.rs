use super::block::{self, Block};
use super::canvas::{Sheet, State};
use super::editor::{Editor, EditorMsg, Tool};
use super::history::{self, Full, History, Items};
use super::lifecycle;
use super::model::{Ink, Item, Mark, Pt, Shape, Weight, ITEMS_MAX, POINTS_MAX};
use super::store::{self, Fault, Saved, VERSION};
use super::svg::{self, Colors};
use crate::home_todos::HomeTodo;
use iced::widget::canvas::Program;
use iced::{mouse, Color, Event, Point, Rectangle, Size};
use std::path::PathBuf;
use std::sync::Arc;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("dawsha-drawing-{}", store::new_id()));
        std::fs::create_dir_all(&path).expect("temp folder");
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn mark(shape: Shape) -> Mark {
    Mark {
        c: Ink::Ink,
        w: Weight::Thin,
        shape,
    }
}

fn line(a: Pt, b: Pt) -> Item {
    Item::new(mark(Shape::Line { a, b }))
}

fn saved(note: &str) -> Saved {
    Saved {
        version: VERSION,
        note: note.to_string(),
        name: "Counter".to_string(),
        items: vec![mark(Shape::Stroke {
            p: vec![[1.0, 2.0]],
        })],
    }
}

#[test]
fn an_id_of_another_shape_never_becomes_a_path() {
    let folder = Folder::new();
    assert!(store::valid_id(&store::new_id()));
    for bad in [
        "",
        "../x",
        "..\\..\\abcdefghijklmnop",
        "ABCDEFGHIJ0123456789",
        "abcdefghij012345678/",
    ] {
        assert_eq!(store::load(&folder.0, bad), Err(Fault::Refused), "{bad}");
        assert_eq!(
            store::save(&folder.0, bad, &saved("n")),
            Err(Fault::Refused)
        );
        assert_eq!(store::remove(&folder.0, bad), Err(Fault::Refused));
    }
    let id = store::new_id();
    std::fs::create_dir_all(folder.0.join(format!("{id}.json"))).expect("a folder in the way");
    assert_eq!(store::load(&folder.0, &id), Err(Fault::Refused));
}

#[test]
fn a_file_is_read_back_and_a_bad_one_is_refused_and_kept() {
    let folder = Folder::new();
    let id = store::new_id();
    assert_eq!(store::load(&folder.0, &id), Err(Fault::Missing));
    store::save(&folder.0, &id, &saved("n")).expect("saved");
    assert_eq!(store::load(&folder.0, &id), Ok(saved("n")));
    let file = folder.0.join(format!("{id}.json"));

    std::fs::write(&file, "{").expect("write");
    assert_eq!(store::load(&folder.0, &id), Err(Fault::Broken));
    std::fs::write(&file, vec![b' '; store::FILE_MAX as usize + 1]).expect("write");
    assert_eq!(store::load(&folder.0, &id), Err(Fault::Broken));

    let newer = r#"{"version":9,"shapes":[]}"#;
    std::fs::write(&file, newer).expect("write");
    assert_eq!(store::load(&folder.0, &id), Err(Fault::Newer));
    assert_eq!(store::save(&folder.0, &id, &saved("n")), Err(Fault::Newer));
    assert_eq!(std::fs::read_to_string(&file).expect("read"), newer);
    assert_eq!(std::fs::read_dir(&folder.0).expect("folder").count(), 1);
}

#[test]
fn a_block_survives_any_name() {
    let block = Block {
        id: store::new_id(),
        name: "```\n```drawing مرحبا\r\nid: x".to_string(),
        words: vec!["``` till".to_string(), "باب".to_string()],
    };
    let body = block::put("Before\n```text\nkept\n```", "", &block);
    let found = block::find(&body);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].block.id, block.id);
    assert_eq!(found[0].block.words, block.words);
    assert!(!found[0].block.name.contains('\n'));
    assert_eq!(block::render(&found[0].block), block::render(&block));

    let next = Block {
        id: store::new_id(),
        ..block.clone()
    };
    let replaced = block::put(&format!("{body}\nafter"), &block.id, &next);
    assert_eq!(block::find(&replaced)[0].block.id, next.id);
    assert!(replaced.starts_with("Before\n") && replaced.ends_with("\nafter"));
    assert!(block::find(&format!("````\n{}\n````", block::render(&block))).is_empty());
}

#[test]
fn undo_and_redo_share_what_did_not_change() {
    let start = History::new(Items::new());
    let one =
        start.commit(history::added(start.now(), line([0.0, 0.0], [10.0, 0.0])).expect("fits"));
    let two = one.commit(history::added(one.now(), line([0.0, 5.0], [10.0, 5.0])).expect("fits"));
    assert!(Arc::ptr_eq(&one.now()[0], &two.now()[0]));
    let back = two.undone();
    assert!(Arc::ptr_eq(back.now(), one.now()));
    assert!(back.can_redo());
    assert!(Arc::ptr_eq(back.redone().now(), two.now()));
    assert!(!back.commit(Items::new()).can_redo());
}

#[test]
fn the_caps_refuse_an_addition_and_keep_what_is_there() {
    let one = Arc::new(line([0.0, 0.0], [1.0, 1.0]));
    let full: Items = std::iter::repeat_n(one, ITEMS_MAX).collect();
    assert_eq!(
        history::added(&full, line([0.0, 0.0], [1.0, 1.0])),
        Err(Full::Items)
    );
    let stroke = Arc::new(Item::new(mark(Shape::Stroke {
        p: vec![[0.0, 0.0]; 4_000],
    })));
    let full: Items = std::iter::repeat_n(stroke, POINTS_MAX / 4_000).collect();
    let mut editor = Editor::new("Counter", full);
    let held = editor.items().len();
    editor.update(EditorMsg::Add(mark(Shape::Stroke {
        p: vec![[0.0, 0.0]],
    })));
    assert_eq!(editor.items().len(), held);
    assert!(editor.said.is_some() && !editor.changed());
}

#[test]
fn a_press_takes_the_line_and_the_eraser_the_whole_item() {
    let stroke = Item::new(mark(Shape::Stroke {
        p: vec![[0.0, 0.0], [50.0, 0.0], [50.0, 50.0]],
    }));
    let frame = Item::new(mark(Shape::Box {
        a: [100.0, 100.0],
        b: [200.0, 160.0],
    }));
    assert!(stroke.hit([50.0, 25.0], 3.0) && !stroke.hit([20.0, 25.0], 3.0));
    assert!(frame.hit([150.0, 100.0], 3.0) && !frame.hit([150.0, 130.0], 3.0));
    let mut editor = Editor::new("", vec![Arc::new(stroke), Arc::new(frame)]);
    let gone = vec![editor.items()[0].clone()];
    editor.update(EditorMsg::Erase { gone, first: true });
    assert_eq!(editor.items().len(), 1);
    editor.update(EditorMsg::Undo);
    assert_eq!(editor.items().len(), 2);
    assert!(!editor.changed());
}

#[test]
fn a_stroke_sends_nothing_until_it_is_let_go() {
    let mut editor = Editor::new("", vec![Arc::new(line([0.0, 0.0], [100.0, 100.0]))]);
    editor.tool = Tool::Pen;
    let sheet = Sheet {
        editor: &editor,
        colors: Colors {
            ink: Color::WHITE,
            red: Color::WHITE,
            blue: Color::WHITE,
            amber: Color::WHITE,
        },
        marked: Color::BLACK,
        send: Box::new(|message| message),
    };
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 500.0));
    let mut state = State::default();
    let send = |state: &mut State, event: mouse::Event, at: Point| {
        sheet
            .update(
                state,
                &Event::Mouse(event),
                bounds,
                mouse::Cursor::Available(at),
            )
            .and_then(|action| action.into_inner().0)
    };
    let press = mouse::Event::ButtonPressed(mouse::Button::Left);
    assert!(send(&mut state, press, Point::new(10.0, 10.0)).is_none());
    for step in 1..50 {
        let at = Point::new(10.0 + step as f32 * 20.0, 10.0);
        let moved = mouse::Event::CursorMoved { position: at };
        assert!(send(&mut state, moved, at).is_none());
    }
    let release = mouse::Event::ButtonReleased(mouse::Button::Left);
    let outside = Point::new(900.0, 900.0);
    let Some(EditorMsg::Add(added)) = send(&mut state, release, outside) else {
        panic!("the release adds the stroke");
    };
    assert!(added.valid() && added.points() > 30);
    assert_eq!(editor.repaints(), 0);
}

#[test]
fn every_word_in_the_picture_is_escaped() {
    let words = mark(Shape::Words {
        at: [0.0, 0.0],
        s: "<script>&\"'</script> مرحبا".to_string(),
    });
    let black = Color::BLACK;
    let colors = Colors {
        ink: black,
        red: black,
        blue: black,
        amber: black,
    };
    let picture = svg::document(&vec![Arc::new(Item::new(words))], &colors);
    assert!(!picture.contains("<script>"));
    assert!(picture.contains("&lt;script&gt;&amp;&quot;&apos;"));
    assert!(picture.contains("مرحبا"));
}

#[test]
fn a_deleted_note_takes_only_what_is_its_own_and_held_by_nobody() {
    let folder = Folder::new();
    let (mine, shared, borrowed) = (store::new_id(), store::new_id(), store::new_id());
    for (id, owner) in [(&mine, "a"), (&shared, "a"), (&borrowed, "b")] {
        store::save(&folder.0, id, &saved(owner)).expect("saved");
    }
    let body = |ids: &[&String]| {
        ids.iter().fold(String::new(), |body, id| {
            let block = Block {
                id: (*id).clone(),
                name: "n".to_string(),
                words: Vec::new(),
            };
            block::put(&body, "", &block)
        })
    };
    let note = |id: &str, text: String| HomeTodo {
        id: id.to_string(),
        body: text,
        note: true,
        ..HomeTodo::default()
    };
    let agent = HomeTodo {
        author: Some("Claude".to_string()),
        ..note("a", body(&[&mine, &shared, &borrowed]))
    };
    let before = [agent.clone(), note("b", body(&[&shared]))];
    let gone = lifecycle::gone(&before, &before[1..]);
    lifecycle::release(&folder.0, &gone, &before[1..]).expect("released");
    assert_eq!(store::load(&folder.0, &mine), Err(Fault::Missing));
    assert!(store::load(&folder.0, &shared).is_ok());
    assert!(store::load(&folder.0, &borrowed).is_ok());
    assert!(!lifecycle::may_open(&agent, "b"));
    assert!(lifecycle::must_copy(&before, "a", &shared, "a"));
    assert!(!lifecycle::must_copy(&before, "a", &mine, "a"));
}

#[test]
fn an_agents_note_cannot_show_or_delete_another_notes_drawing() {
    let folder = Folder::new();
    let id = store::new_id();
    store::save(&folder.0, &id, &saved("b")).expect("saved");
    let block = block::render(&Block {
        id: id.clone(),
        name: "n".to_string(),
        words: Vec::new(),
    });
    let colors = Colors {
        ink: Color::BLACK,
        red: Color::BLACK,
        blue: Color::BLACK,
        amber: Color::BLACK,
    };
    assert_eq!(
        lifecycle::document(&folder.0, &id, Some("a"), &colors),
        Err(Fault::NotOwned)
    );
    assert!(lifecycle::document(&folder.0, &id, Some("b"), &colors).is_ok());
    let typed_out = lifecycle::dropped(&block, "words", "a", true);
    lifecycle::release(&folder.0, &typed_out, &[]).expect("released");
    assert!(store::load(&folder.0, &id).is_ok());

    let own = lifecycle::dropped(&block, "words", "b", false);
    let holder = HomeTodo {
        id: "c".to_string(),
        body: block.clone(),
        note: true,
        ..HomeTodo::default()
    };
    lifecycle::release(&folder.0, &own, &[holder]).expect("released");
    assert!(store::load(&folder.0, &id).is_ok());
    lifecycle::release(&folder.0, &own, &[]).expect("released");
    assert_eq!(store::load(&folder.0, &id), Err(Fault::Missing));
}

#[cfg(windows)]
#[test]
fn a_junction_for_the_drawings_folder_is_refused() {
    let home = Folder::new();
    let real = home.0.join("elsewhere");
    let link = home.0.join("drawings");
    std::fs::create_dir(&real).expect("folder");
    let id = store::new_id();
    store::save(&real, &id, &saved("n")).expect("saved");
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([&link, &real])
        .output()
        .expect("mklink");
    assert!(made.status.success(), "{made:?}");
    assert_eq!(store::load(&link, &id), Err(Fault::Refused));
    assert_eq!(store::save(&link, &id, &saved("m")), Err(Fault::Refused));
    assert_eq!(store::remove(&link, &id), Err(Fault::Refused));
    std::fs::remove_dir(&link).expect("unlink");
    assert_eq!(store::load(&real, &id), Ok(saved("n")));
}
