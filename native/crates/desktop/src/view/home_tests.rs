//! The board at every width: the Board's cards on twelve, six and one column.

use crate::home_layout::{columns_for, place, HomeLayout};

#[test]
fn the_board_drops_columns_as_it_narrows() {
    assert_eq!(columns_for(1000.0), 12);
    assert_eq!(columns_for(704.0), 6);
    assert_eq!(columns_for(512.0), 1);
}

#[test]
fn no_two_cards_share_a_cell_and_none_leaves_the_grid() {
    for columns in [12, 6, 1] {
        let placed = place(&HomeLayout::default(), columns);
        assert_eq!(placed.len(), 8);
        for (index, (id, a)) in placed.iter().enumerate() {
            assert!(a.col + a.span <= columns, "{id} leaves {columns} columns");
            for (other, b) in &placed[index + 1..] {
                let apart = a.col + a.span <= b.col
                    || b.col + b.span <= a.col
                    || a.row + a.rows <= b.row
                    || b.row + b.rows <= a.row;
                assert!(apart, "{id} and {other} overlap on {columns}");
            }
        }
    }
}
