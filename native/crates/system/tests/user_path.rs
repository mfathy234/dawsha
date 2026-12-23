use dawsha_system::{set_on_path, UserPath};
use std::cell::RefCell;

struct Fake(RefCell<Result<String, String>>);

impl UserPath for Fake {
    fn read(&self) -> Result<String, String> {
        self.0.borrow().clone()
    }

    fn write(&self, value: &str) -> Result<(), String> {
        *self.0.borrow_mut() = Ok(value.to_string());
        Ok(())
    }
}

const OTHERS: &str = r"%USERPROFILE%\bin;C:\Programs\Dawsha;;C:\مشاريع\أدوات;";
const OURS: &str = r"C:\Programs\DawshaNative\bin";

#[test]
fn adding_and_removing_leaves_every_other_entry_as_it_was() {
    let path = Fake(RefCell::new(Ok(OTHERS.to_string())));
    assert_eq!(set_on_path(&path, OURS, true), Ok(true));
    assert_eq!(path.read(), Ok(format!("{OTHERS}{OURS}")));
    assert_eq!(set_on_path(&path, OURS, true), Ok(true));
    assert_eq!(set_on_path(&path, OURS, false), Ok(false));
    assert_eq!(path.read(), Ok(OTHERS.trim_end_matches(';').to_string()));
}

#[test]
fn a_path_that_cannot_be_read_is_not_written_over() {
    let path = Fake(RefCell::new(Err("unreadable".to_string())));
    assert!(set_on_path(&path, OURS, true).is_err());
    assert_eq!(path.read(), Err("unreadable".to_string()));
}
