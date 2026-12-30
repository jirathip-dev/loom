use super::List;

const MOST: usize = 4;

fn any_rows() -> Vec<()> {
    let count: usize = kani::any();
    kani::assume(count <= MOST);
    vec![(); count]
}

fn any_list() -> List<()> {
    let list = List {
        rows: any_rows(),
        shown: kani::any(),
        row: kani::any(),
        first: kani::any(),
        spun: kani::any(),
    };
    kani::assume(list.shown > 0 && holds(&list));
    list
}

fn holds(list: &List<()>) -> bool {
    let count = list.rows.len();
    let chosen = list.row < count || (count == 0 && list.row == 0);
    let full = list.first <= count.saturating_sub(list.shown);
    chosen
        && full
        && list.first <= list.row
        && list.row - list.first < list.shown
        && list.spun.abs() < 1.0
}

#[kani::proof]
fn a_new_list_shows_its_choice() {
    let list = List::new(kani::any());
    assert!(list.shown > 0 && holds(&list));
}

#[kani::proof]
#[kani::unwind(6)]
fn a_step_keeps_the_choice_in_sight() {
    let mut list = any_list();
    let (before, by) = (list.row, kani::any::<isize>());
    list.step(by);
    assert!(holds(&list));
    let last = list.rows.len().saturating_sub(1);
    assert!(list.row() == before.saturating_add_signed(by).min(last));
}

#[kani::proof]
#[kani::unwind(6)]
fn a_wheel_keeps_the_choice_in_sight() {
    let mut list = any_list();
    list.scroll(kani::any());
    assert!(holds(&list));
}

#[kani::proof]
#[kani::unwind(6)]
fn a_click_chooses_its_row_and_shows_it() {
    let mut list = any_list();
    let (before, row) = (list.row, kani::any::<Option<usize>>());
    let some = !list.rows.is_empty();
    assert!(list.choose(row).is_some() == some);
    assert!(holds(&list));
    let last = list.rows.len().saturating_sub(1);
    assert!(list.row() == row.unwrap_or(before).min(last));
}

#[kani::proof]
#[kani::unwind(6)]
fn new_rows_keep_the_choice_in_sight() {
    let mut list = any_list();
    list.replace(any_rows());
    assert!(holds(&list));
}

#[kani::proof]
#[kani::unwind(6)]
fn the_rows_in_sight_are_as_many_as_fit_and_hold_the_choice() {
    let list = any_list();
    let count = list.in_sight().count();
    assert!(count == list.rows.len().min(list.shown));
    assert!(count == 0 || list.in_sight().any(|(at, ())| at == list.row()));
}
