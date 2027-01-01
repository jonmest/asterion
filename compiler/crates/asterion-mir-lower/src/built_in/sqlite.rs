//! Lowers the functions of `std/database/sqlite` for a database in memory, which are all in the runtime
//! library (PRG-70).

use asterion_abi::RuntimeFunction;
use asterion_core::{Integer, SqliteOperation, Ty};
use asterion_mir::Value;

use crate::code::function::{Lowering, Valued};
use crate::problem::Lowered;

impl Lowering<'_, '_> {
    /// A function of a database in memory, with its arguments.
    pub(super) fn sqlite(
        &mut self,
        operation: SqliteOperation,
        values: &[Valued],
    ) -> Lowered<Valued> {
        // The library has types of its own for these objects.
        let object = Ty::Array(Box::new(Ty::Integer(Integer::U8)));
        let (runtime, ty) = match operation {
            SqliteOperation::Memory => (RuntimeFunction::SqliteMemory, object),
            SqliteOperation::RunQuery => (RuntimeFunction::DatabaseRunQuery, object),
            SqliteOperation::OpenRows => (RuntimeFunction::DatabaseOpenRows, object),
            SqliteOperation::NextRows => (RuntimeFunction::DatabaseNextRows, object),
            SqliteOperation::CloseRows => (RuntimeFunction::DatabaseCloseRows, Ty::Unit),
            SqliteOperation::CopyRows => (RuntimeFunction::DatabaseCopyRows, object),
            SqliteOperation::Apply => (RuntimeFunction::DatabaseApply, object),
            SqliteOperation::Begin => (RuntimeFunction::DatabaseBegin, object),
            SqliteOperation::Commit => (RuntimeFunction::DatabaseCommit, object),
            SqliteOperation::Finish => (RuntimeFunction::DatabaseFinish, Ty::Unit),
        };
        let locals = values
            .iter()
            .map(Valued::local)
            .collect::<Lowered<Vec<_>>>()?;
        // The runtime library keeps the thread for such a database, so no stop signal comes.
        self.assign("made", ty, Value::Runtime(runtime, locals))
    }
}
