//! Reading and writing source files.

mod files;
mod problems;

pub(crate) use files::{
    Stamp, Use, all_files, arguments, cache, cores, create_folder, create_new_folder,
    current_folder, entries, exists, files_in, full_path, inside, is_file, is_folder, is_link,
    is_only_for_reading, is_source, lock, name_inside, next_to_self, read, read_inside, remove,
    remove_empty_folder, remove_folder, rename, replace, self_path, source_files, stamp, taken,
    temporary, temporary_executable, temporary_path, terminal, variable, wants_no_color, write,
    write_executable, write_inside, write_new, write_read_only,
};
