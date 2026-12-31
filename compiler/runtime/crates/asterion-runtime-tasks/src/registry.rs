//! Tasks and scopes by their numbers.

mod numbered;
mod table;

pub(crate) use numbered::{
    add_scope, add_task, all_tasks, next, remove_scope, remove_task, scope, task, tasks_of,
};
pub(crate) use table::Table;
