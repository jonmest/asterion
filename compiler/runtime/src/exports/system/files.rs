//! What compiled code calls for the operations of `Files` (PRG-13, PRG-53).

use asterion_runtime_io::files;
use asterion_runtime_objects::pair::Pair;

pub(crate) extern "C" fn ast_files_open(path: u64, mode: u64) -> Pair {
    files::open(path, mode)
}

pub(crate) extern "C" fn ast_files_replace(path: u64, private: u64) -> Pair {
    files::replace(path, private)
}

pub(crate) extern "C" fn ast_files_read(file: u64, count: u64) -> Pair {
    files::read(file, count)
}

pub(crate) extern "C" fn ast_files_read_line(file: u64) -> Pair {
    files::read_line(file)
}

pub(crate) extern "C" fn ast_files_read_at(file: u64, position: u64, count: u64) -> Pair {
    files::read_at(file, position, count)
}

pub(crate) extern "C" fn ast_files_write(file: u64, bytes: u64) -> Pair {
    files::write(file, bytes)
}

pub(crate) extern "C" fn ast_files_write_at(file: u64, position: u64, bytes: u64) -> Pair {
    files::write_at(file, position, bytes)
}

pub(crate) extern "C" fn ast_files_seek(file: u64, position: u64) -> Pair {
    files::seek(file, position)
}

pub(crate) extern "C" fn ast_files_position(file: u64) -> Pair {
    files::position(file)
}

pub(crate) extern "C" fn ast_files_set_size(file: u64, size: u64) -> Pair {
    files::set_size(file, size)
}

pub(crate) extern "C" fn ast_files_sync(file: u64) -> Pair {
    files::sync(file)
}

pub(crate) extern "C" fn ast_files_lock(file: u64, kind: u64) -> Pair {
    files::lock(file, kind)
}

pub(crate) extern "C" fn ast_files_lock_now(file: u64, kind: u64) -> Pair {
    files::lock_now(file, kind)
}

pub(crate) extern "C" fn ast_files_unlock(file: u64) -> Pair {
    files::unlock(file)
}

pub(crate) extern "C" fn ast_files_file_info(file: u64) -> Pair {
    files::file_info(file)
}

pub(crate) extern "C" fn ast_files_keep(file: u64, is_lasting: u64) -> Pair {
    files::keep(file, is_lasting)
}

pub(crate) extern "C" fn ast_files_close(file: u64) -> Pair {
    files::close(file)
}

pub(crate) extern "C" fn ast_files_info(path: u64) -> Pair {
    files::info(path)
}

pub(crate) extern "C" fn ast_files_link_info(path: u64) -> Pair {
    files::link_info(path)
}

pub(crate) extern "C" fn ast_files_entries(path: u64) -> Pair {
    files::entries(path)
}

pub(crate) extern "C" fn ast_files_create_folder(path: u64) -> Pair {
    files::create_folder(path)
}

pub(crate) extern "C" fn ast_files_create_link(path: u64, to: u64) -> Pair {
    files::create_link(path, to)
}

pub(crate) extern "C" fn ast_files_create_hard_link(path: u64, to: u64) -> Pair {
    files::create_hard_link(path, to)
}

pub(crate) extern "C" fn ast_files_read_link(path: u64) -> Pair {
    files::read_link(path)
}

pub(crate) extern "C" fn ast_files_real_path(path: u64) -> Pair {
    files::real_path(path)
}

pub(crate) extern "C" fn ast_files_move(from: u64, to: u64) -> Pair {
    files::move_to(from, to)
}

pub(crate) extern "C" fn ast_files_copy_file(from: u64, to: u64, keep_dates: u64) -> Pair {
    files::copy_file(from, to, keep_dates)
}

pub(crate) extern "C" fn ast_files_copy_tree(
    from: u64,
    to: u64,
    links: u64,
    leave_out: u64,
) -> Pair {
    files::copy_tree(from, to, links, leave_out)
}

pub(crate) extern "C" fn ast_files_remove(path: u64) -> Pair {
    files::remove(path)
}

pub(crate) extern "C" fn ast_files_remove_all(path: u64) -> Pair {
    files::remove_all(path)
}

pub(crate) extern "C" fn ast_files_set_permissions(path: u64, permissions: u64) -> Pair {
    files::set_permissions(path, permissions)
}

pub(crate) extern "C" fn ast_files_set_owner(path: u64, user: u64, group: u64) -> Pair {
    files::set_owner(path, user, group)
}

pub(crate) extern "C" fn ast_files_change_dates(path: u64, changed: u64, read: u64) -> Pair {
    files::change_dates(path, changed, read)
}

pub(crate) extern "C" fn ast_files_create_temporary_folder() -> Pair {
    files::create_temporary_folder()
}

pub(crate) extern "C" fn ast_files_folder(which: u64) -> Pair {
    files::folder(which)
}

pub(crate) extern "C" fn ast_files_space(path: u64) -> Pair {
    files::space(path)
}

pub(crate) extern "C" fn ast_files_start_walk(path: u64, leave_out: u64, depth: u64) -> Pair {
    files::walk(path, leave_out, depth)
}

pub(crate) extern "C" fn ast_files_next_entry(walk: u64) -> Pair {
    files::next_entry(walk)
}

pub(crate) extern "C" fn ast_files_start_watch(path: u64, leave_out: u64) -> Pair {
    files::watch(path, leave_out)
}

pub(crate) extern "C" fn ast_files_next_changes(watch: u64) -> Pair {
    files::next_changes(watch)
}
