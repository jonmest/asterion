//! The functions of the runtime library for the operations of the effects of the system.

/// Calls the macro `$then` with a list of functions and, after them, those of the effects of the
/// system. Only `with_runtime_functions` calls it, and says what the lines mean.
#[doc(hidden)]
#[macro_export]
macro_rules! with_effect_functions {
    ($then:ident $($others:tt)*) => {
        $then! {
            $($others)*
            // Files and the network (PRG-13, PRG-17). An operation that can fail gives back a
            // `Result`. One that waits gives back the stop signal of a task that was cancelled
            // meanwhile (EFF-36).
            /// `Files.open_file(path, mode)`.
            fn ast_files_open(path, mode) -> Pair = FilesOpen;
            /// `Files.replace_file(path, private)`.
            fn ast_files_replace(path, private) -> Pair = FilesReplace;
            /// `Files.read_part(file, count)`.
            fn ast_files_read(file, count) -> Pair = FilesRead;
            /// `Files.next_line(file)`.
            fn ast_files_read_line(file) -> Pair = FilesReadLine;
            /// `Files.read_part_at(file, position, count)`.
            fn ast_files_read_at(file, position, count) -> Pair = FilesReadAt;
            /// `Files.write_part(file, bytes)`.
            fn ast_files_write(file, bytes) -> Pair = FilesWrite;
            /// `Files.write_part_at(file, position, bytes)`.
            fn ast_files_write_at(file, position, bytes) -> Pair = FilesWriteAt;
            /// `Files.go_to(file, position)`.
            fn ast_files_seek(file, position) -> Pair = FilesSeek;
            /// `Files.place_in(file)`.
            fn ast_files_position(file) -> Pair = FilesPosition;
            /// `Files.resize(file, size)`.
            fn ast_files_set_size(file, size) -> Pair = FilesSetSize;
            /// `Files.sync_file(file)`.
            fn ast_files_sync(file) -> Pair = FilesSync;
            /// `Files.lock_file(file, kind)`.
            fn ast_files_lock(file, kind) -> Pair = FilesLock;
            /// `Files.lock_file_now(file, kind)`.
            fn ast_files_lock_now(file, kind) -> Pair = FilesLockNow;
            /// `Files.unlock_file(file)`.
            fn ast_files_unlock(file) -> Pair = FilesUnlock;
            /// `Files.file_info(file)`.
            fn ast_files_file_info(file) -> Pair = FilesFileInfo;
            /// `Files.keep_file(file, is_lasting)`.
            fn ast_files_keep(file, is_lasting) -> Pair = FilesKeep;
            /// `Files.close_file(file)`.
            fn ast_files_close(file) -> Pair = FilesClose;
            /// `Files.info(path)`.
            fn ast_files_info(path) -> Pair = FilesInfo;
            /// `Files.link_info(path)`.
            fn ast_files_link_info(path) -> Pair = FilesLinkInfo;
            /// `Files.entries(path)`.
            fn ast_files_entries(path) -> Pair = FilesEntries;
            /// `Files.create_folder(path)`.
            fn ast_files_create_folder(path) -> Pair = FilesCreateFolder;
            /// `Files.create_link(path, to)`.
            fn ast_files_create_link(path, to) -> Pair = FilesCreateLink;
            /// `Files.create_hard_link(path, to)`.
            fn ast_files_create_hard_link(path, to) -> Pair = FilesCreateHardLink;
            /// `Files.read_link(path)`.
            fn ast_files_read_link(path) -> Pair = FilesReadLink;
            /// `Files.real_path(path)`.
            fn ast_files_real_path(path) -> Pair = FilesRealPath;
            /// `Files.move(from, to)`.
            fn ast_files_move(from, to) -> Pair = FilesMove;
            /// `Files.copy_file(from, to, keep_dates)`.
            fn ast_files_copy_file(from, to, keep_dates) -> Pair = FilesCopyFile;
            /// `Files.copy_tree(from, to, links, leave_out)`.
            fn ast_files_copy_tree(from, to, links, leave_out) -> Pair = FilesCopyTree;
            /// `Files.remove(path)`.
            fn ast_files_remove(path) -> Pair = FilesRemove;
            /// `Files.remove_all(path)`.
            fn ast_files_remove_all(path) -> Pair = FilesRemoveAll;
            /// `Files.set_permissions(path, permissions)`.
            fn ast_files_set_permissions(path, permissions) -> Pair = FilesSetPermissions;
            /// `Files.set_owner(path, user, group)`.
            fn ast_files_set_owner(path, user, group) -> Pair = FilesSetOwner;
            /// `Files.change_dates(path, changed, read)`.
            fn ast_files_change_dates(path, changed, read) -> Pair = FilesChangeDates;
            /// `Files.create_temporary_folder()`.
            fn ast_files_create_temporary_folder() -> Pair = FilesCreateTemporaryFolder;
            /// `Files.folder(place)`.
            fn ast_files_folder(place) -> Pair = FilesFolder;
            /// `Files.space(path)`.
            fn ast_files_space(path) -> Pair = FilesSpace;
            /// `Files.start_walk(path, leave_out, depth)`.
            fn ast_files_start_walk(path, leave_out, depth) -> Pair = FilesStartWalk;
            /// `Files.next_entry(walk)`.
            fn ast_files_next_entry(walk) -> Pair = FilesNextEntry;
            /// `Files.start_watch(path, leave_out)`.
            fn ast_files_start_watch(path, leave_out) -> Pair = FilesStartWatch;
            /// `Files.next_changes(watch)`.
            fn ast_files_next_changes(watch) -> Pair = FilesNextChanges;
            /// `Processes.run_to_end(command)` (PRG-60).
            fn ast_processes_run(command) -> Pair = ProcessesRun;
            /// `Processes.start(command)`.
            fn ast_processes_start(command) -> Pair = ProcessesStart;
            /// `Processes.read_part(process, errors, count)`.
            fn ast_processes_read(process, errors, count) -> Pair = ProcessesRead;
            /// `Processes.send_signal(process, signal)`.
            fn ast_processes_signal(process, signal) -> Pair = ProcessesSignal;
            /// `Processes.write_part(process, bytes)`.
            fn ast_processes_write(process, bytes) -> Pair = ProcessesWrite;
            /// `Processes.end_input(process)`.
            fn ast_processes_end_input(process) -> Pair = ProcessesEndInput;
            /// `Processes.wait_for_end(process)`.
            fn ast_processes_wait(process) -> Pair = ProcessesWait;
            /// `Processes.stop(process)`.
            fn ast_processes_stop(process) -> Pair = ProcessesStop;
            /// `Tcp.listen(address, notices)`.
            fn ast_net_listen(address, notices) -> Pair = NetListen;
            /// `Tcp.accept_next(listener)`.
            fn ast_net_accept(listener) -> Pair = NetAccept;
            /// `Tcp.open_plain(address, millis)`.
            fn ast_net_connect(address, millis) -> Pair = NetConnect;
            /// `Tcp.open_tls(address, millis)`.
            fn ast_net_connect_tls(address, millis) -> Pair = NetConnectTls;
            /// `Tcp.read_some(open, count)`.
            fn ast_net_read(connection, count) -> Pair = NetRead;
            /// `Tcp.write_all(open, bytes)`.
            fn ast_net_write(connection, bytes) -> Pair = NetWrite;
            /// `Tcp.close_open(open)`.
            fn ast_net_close(connection) -> Pair = NetClose;
            /// `Tcp.stop(listener)`.
            fn ast_net_stop(listener) -> Pair = NetStop;
            // The web (PRG-18, PRG-19): servers, answers and bodies in parts, and the client.
            /// `HttpServer.listen_at(address, settings)`.
            fn ast_http_listen(address, settings) -> Pair = HttpListen;
            /// `HttpServer.next_request(server)`.
            fn ast_http_next(server) -> Pair = HttpNext;
            /// `HttpServer.send_answer(arrival, response)`.
            fn ast_http_answer(arrival, response) -> Pair = HttpAnswer;
            /// `HttpServer.stop_server(server)`.
            fn ast_http_stop(server) -> Pair = HttpStop;
            /// `HttpServer.discard_request(arrival, count)`.
            fn ast_http_drain(arrival, count) -> Pair = HttpDrain;
            /// `HttpStream.begin(arrival, status, headers)`.
            fn ast_http_begin(arrival, status, headers) -> Pair = HttpBegin;
            /// `HttpStream.send_part(out, bytes)` and `Http.upload(upload, bytes)`.
            fn ast_http_write(out, bytes) -> Pair = HttpWrite;
            /// `HttpStream.finish(out)`.
            fn ast_http_finish(out) -> Pair = HttpFinish;
            /// `HttpStream.leave(out)` and `Http.drop_call(upload)`.
            fn ast_http_leave(out) -> Pair = HttpLeave;
            /// `Http.ask(call)`.
            fn ast_http_ask(call) -> Pair = HttpAsk;
            /// `Http.begin_call(call)`.
            fn ast_http_begin_call(call) -> Pair = HttpBeginCall;
            /// `Http.reply(upload)`.
            fn ast_http_reply(upload) -> Pair = HttpReply;
            /// `Http.download(incoming, count)`, `HttpStream.next_part(arrival, count)`, or
            /// `HttpServer.read_request(arrival, count)`: all of them start with their number.
            fn ast_http_read(incoming, count) -> Pair = HttpRead;
            /// `Http.drop_answer(incoming)`.
            fn ast_http_close(incoming) -> Pair = HttpClose;
            // The clients of databases (PRG-28, PRG-70).
            /// `Postgres.open(url, connections, wait, within)` (PRG-224).
            fn ast_postgres_open(url, connections, wait, within) -> Pair = PostgresOpen;
            /// `Postgres.unchecked(pool)` (PRG-128).
            fn ast_postgres_unchecked(pool) -> Pair = PostgresUnchecked;
            /// `Postgres.create_test_database(migrations)`.
            fn ast_postgres_create_test_database(migrations) -> Pair = PostgresCreateTestDatabase;
            /// `Postgres.open_test_database(name)`.
            fn ast_postgres_open_test_database(name) -> Pair = PostgresOpenTestDatabase;
            /// `Postgres.remove_test_database(name)`.
            fn ast_postgres_remove_test_database(name) -> Pair = PostgresRemoveTestDatabase;
            /// `Postgres.start_listening(url, channel)`.
            fn ast_postgres_start_listening(url, channel) -> Pair = PostgresStartListening;
            /// `Postgres.next_notification(listening)`.
            fn ast_postgres_next_notification(listening) -> Pair = PostgresNextNotification;
            /// `Postgres.stop_listening(listening)`.
            fn ast_postgres_stop_listening(listening) -> Pair = PostgresStopListening;
            /// `Sqlite.open(path, readers, wait, within)` (PRG-70).
            fn ast_sqlite_open(path, readers, wait, within) -> Pair = SqliteOpen;
            /// A new database of `SQLite` in memory, without an operation of the program.
            fn ast_sqlite_memory() -> Word = SqliteMemory;
            /// `run_query(pool, within, query)` of both databases.
            fn ast_database_run_query(pool, within, query) -> Pair = DatabaseRunQuery;
            /// `open_rows(pool, within, query)` of both databases.
            fn ast_database_open_rows(pool, within, query) -> Pair = DatabaseOpenRows;
            /// `next_rows(rows)` of both databases.
            fn ast_database_next_rows(rows) -> Pair = DatabaseNextRows;
            /// `close_rows(rows)` of both databases.
            fn ast_database_close_rows(rows) -> Pair = DatabaseCloseRows;
            /// `copy_rows(pool, within, table, columns, rows)` of both databases.
            fn ast_database_copy_rows(pool, within, table, columns, rows) -> Pair = DatabaseCopyRows;
            /// `apply(pool, migrations, within)` of both databases.
            fn ast_database_apply(pool, migrations, within) -> Pair = DatabaseApply;
            /// `begin(pool, within, isolation, read_only)` of both databases.
            fn ast_database_begin(pool, within, isolation, read_only) -> Pair = DatabaseBegin;
            /// `commit(transaction)` of both databases.
            fn ast_database_commit(transaction) -> Pair = DatabaseCommit;
            /// `finish(transaction)` of both databases.
            fn ast_database_finish(transaction) -> Pair = DatabaseFinish;
            /// `close(pool)` of both databases.
            fn ast_database_close(pool) -> Pair = DatabaseClose;
            // Calls of gRPC (PRG-75).
            /// `Grpc.listen(address, settings)`.
            fn ast_grpc_listen(address, settings) -> Pair = GrpcListen;
            /// `Grpc.next(server)`.
            fn ast_grpc_next(server) -> Pair = GrpcNext;
            /// `Grpc.stop(server)`.
            fn ast_grpc_stop_server(server) -> Pair = GrpcStopServer;
            /// `Grpc.open(outgoing)`.
            fn ast_grpc_open(outgoing) -> Pair = GrpcOpen;
            /// `Grpc.ended(link, status)`.
            fn ast_grpc_ended(link, status) -> Pair = GrpcEnded;
            /// `grpc_receive(link)`: the next message, or the end.
            fn ast_grpc_receive(link) -> Pair = GrpcReceive;
            /// `grpc_send(link, bytes, is_small)`: whether the other side takes more.
            fn ast_grpc_send(link, bytes, is_small) -> Pair = GrpcSend;
            /// `grpc_start(link, headers)`: sends the first headers of an answer.
            fn ast_grpc_start(link, headers) -> Pair = GrpcStart;
            /// `grpc_end(link, code, message, trailers)`: ends an answer.
            fn ast_grpc_end(link, code, message, trailers) -> Pair = GrpcEnd;
            /// `grpc_trail(link, headers)`: adds headers to the end of an answer.
            fn ast_grpc_trail(link, headers) -> Nothing = GrpcTrail;
            /// `grpc_done(link)`: ends the messages of a request.
            fn ast_grpc_done(link) -> Pair = GrpcDone;
            /// `grpc_head(link)`: the first headers of an answer.
            fn ast_grpc_head(link) -> Pair = GrpcHead;
            /// `grpc_call_handler(link, method, handler)` with the handlers of the call: calls the
            /// closure, and gives back whether it ended without a panic, which ends only this call
            /// (PRG-100), or the stop signal of the closure.
            fn ast_grpc_call_handler(link, method, handler, handlers) -> Pair = GrpcCallHandler;
            /// `grpc_panic(link)`: the first panic of a call that nobody took yet, as an `Option`.
            fn ast_grpc_panic(link) -> Word = GrpcPanic;
            /// `grpc_stop(link)`: ends the use of a call.
            fn ast_grpc_stop(link) -> Nothing = GrpcStop;
            // The client of Kafka (PRG-31).
            /// `KafkaClient.open(servers, login, certificates, within, notices)`.
            fn ast_kafka_open(servers, login, certificates, within, notices) -> Pair = KafkaOpen;
            /// `KafkaClient.keep(client, messages)`.
            fn ast_kafka_keep(client, messages) -> Pair = KafkaKeep;
            /// `KafkaClient.join(client, membership)`.
            fn ast_kafka_join(client, membership) -> Pair = KafkaJoin;
            /// `KafkaClient.next(member)`.
            fn ast_kafka_next(member) -> Pair = KafkaNext;
            /// `KafkaClient.next_batch(member, most, wait)`.
            fn ast_kafka_next_batch(member, most, wait) -> Pair = KafkaNextBatch;
            /// `KafkaClient.done(member, place)`.
            fn ast_kafka_done(member, place) -> Pair = KafkaDone;
            /// `KafkaClient.again(member, messages, wait)`.
            fn ast_kafka_again(member, messages, wait) -> Pair = KafkaAgain;
            /// `KafkaClient.age(member, place)`.
            fn ast_kafka_age(member, place) -> Pair = KafkaAge;
            /// `KafkaClient.leave(member)`.
            fn ast_kafka_leave(member) -> Pair = KafkaLeave;
            /// `KafkaClient.open_reader(client, topic, from, is_endless)`.
            fn ast_kafka_open_reader(client, topic, from, is_endless) -> Pair = KafkaOpenReader;
            /// `KafkaClient.next_read(reader)`.
            fn ast_kafka_next_read(reader) -> Pair = KafkaNextRead;
            /// `KafkaClient.close_reader(reader)`.
            fn ast_kafka_close_reader(reader) -> Pair = KafkaCloseReader;
            /// `KafkaClient.trouble(client)`.
            fn ast_kafka_trouble(client) -> Pair = KafkaTrouble;
            /// `KafkaClient.lag(client)`.
            fn ast_kafka_lag(client) -> Pair = KafkaLag;
            /// `KafkaClient.changes(client)`.
            fn ast_kafka_changes(client) -> Pair = KafkaChanges;
            /// `KafkaClient.close(client)`.
            fn ast_kafka_close(client) -> Pair = KafkaClose;
            // What servers and clients have to say to the log of the program (PRG-299).
            /// The number of a new place for it.
            fn ast_notices_begin() -> Word = NoticesBegin;
            /// Puts one there. It never waits.
            fn ast_notices_say(notices, notice) -> Nothing = NoticesSay;
            /// Waits for the next one, and gives an `Option` of it.
            fn ast_notices_next(notices) -> Pair = NoticesNext;
            /// The same without waiting.
            fn ast_notices_next_now(notices) -> Word = NoticesNextNow;
            /// Says that no more will come.
            fn ast_notices_end(notices) -> Nothing = NoticesEnd;
            /// Forgets the place.
            fn ast_notices_forget(notices) -> Nothing = NoticesForget;
        }
    };
}
