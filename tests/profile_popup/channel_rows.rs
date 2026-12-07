//! Model notifications preserve the native category instance and its focus.
#[path = "../../src/ui/nav/model/channels.rs"]
mod channels_model;
use slint::{Model, ModelRc, VecModel};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Debug, PartialEq)]
struct Row {
    id: &'static str,
    collapsed: bool,
    // Component identity sentinel shared by every copy of a retained row.
    identity: Rc<()>,
}

fn row(id: &'static str) -> Row {
    Row {
        id,
        collapsed: false,
        identity: Rc::new(()),
    }
}

#[test]
fn repeated_category_toggles_keep_the_same_model_and_category_rows() {
    let original = vec![row("text"), row("general"), row("voice"), row("lobby")];
    let model = Rc::new(VecModel::from(original.clone()));
    let current: ModelRc<Row> = model.clone().into();
    let replaced = Cell::new(false);
    for _ in 0..3 {
        let mut collapsed = vec![
            original[0].clone(),
            original[2].clone(),
            original[3].clone(),
        ];
        collapsed[0].collapsed = true;
        channels_model::sync(
            current.clone(),
            collapsed.clone(),
            |r| r.id,
            |_| replaced.set(true),
        );
        assert_eq!(model.iter().collect::<Vec<_>>(), collapsed);
        assert!(Rc::ptr_eq(
            &model.row_data(0).unwrap().identity,
            &original[0].identity
        ));
        assert!(Rc::ptr_eq(
            &model.row_data(1).unwrap().identity,
            &original[2].identity
        ));
        channels_model::sync(
            current.clone(),
            original.clone(),
            |r| r.id,
            |_| replaced.set(true),
        );
        assert_eq!(model.iter().collect::<Vec<_>>(), original);
    }
    assert!(
        !replaced.get(),
        "category toggle must never replace its VecModel"
    );
}

#[test]
fn last_category_collapse_removes_its_tail_and_unchanged_sync_is_safe() {
    let original = vec![row("voice"), row("lobby"), row("music")];
    let model = Rc::new(VecModel::from(original.clone()));
    let current: ModelRc<Row> = model.clone().into();
    let mut category = original[0].clone();
    category.collapsed = true;
    for _ in 0..2 {
        channels_model::sync(
            current.clone(),
            vec![category.clone()],
            |r| r.id,
            |_| panic!("replaced model"),
        );
        assert_eq!(model.iter().collect::<Vec<_>>(), vec![category.clone()]);
    }
    channels_model::sync(current, Vec::new(), |r| r.id, |_| panic!("replaced model"));
    assert_eq!(model.row_count(), 0);
}
