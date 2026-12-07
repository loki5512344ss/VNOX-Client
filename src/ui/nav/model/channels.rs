//! Keep sidebar row instances (and keyboard focus) while category children change.
use slint::{Model, ModelRc, VecModel};
use std::rc::Rc;

pub(crate) fn sync<T: Clone + PartialEq + 'static, K: PartialEq>(
    current: ModelRc<T>,
    rows: Vec<T>,
    key: impl Fn(&T) -> K,
    set: impl FnOnce(ModelRc<T>),
) {
    let Some(model) = current.as_any().downcast_ref::<VecModel<T>>() else {
        set(Rc::new(VecModel::from(rows)).into());
        return;
    };
    let count = rows.len();
    for (index, row) in rows.into_iter().enumerate() {
        let existing = (index..model.row_count()).find(|&candidate| {
            model
                .row_data(candidate)
                .is_some_and(|item| key(&item) == key(&row))
        });
        if let Some(existing) = existing {
            // Only remove rows preceding the desired survivor. Category rows stay alive
            // during collapse; expansion inserts children without resetting the model.
            for _ in index..existing {
                model.remove(index);
            }
            if model.row_data(index).as_ref() != Some(&row) {
                model.set_row_data(index, row);
            }
        } else {
            model.insert(index, row);
        }
    }
    while model.row_count() > count {
        model.remove(count);
    }
}
