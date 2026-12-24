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
            /// `Files.open(path, mode)`.
            fn ast_files_open(path, mode) -> Pair = FilesOpen;
            /// `Files.read(file, count)`.
            fn ast_files_read(file, count) -> Pair = FilesRead;
            /// `Files.read_line(file)`.
            fn ast_files_read_line(file) -> Pair = FilesReadLine;
            /// `Files.read_at(file, position, count)`.
            fn ast_files_read_at(file, position, count) -> Pair = FilesReadAt;
            /// `Files.write(file, bytes)`.
            fn ast_files_write(file, bytes) -> Pair = FilesWrite;
            /// `Files.write_at(file, position, bytes)`.
            fn ast_files_write_at(file, position, bytes) -> Pair = FilesWriteAt;
            /// `Files.seek(file, position)`.
            fn ast_files_seek(file, position) -> Pair = FilesSeek;
            /// `Files.position(file)`.
            fn ast_files_position(file) -> Pair = FilesPosition;
            /// `Files.set_size(file, size)`.
            fn ast_files_set_size(file, size) -> Pair = FilesSetSize;
            /// `Files.sync(file)`.
            fn ast_files_sync(file) -> Pair = FilesSync;
            /// `Files.lock(file, kind)`.
            fn ast_files_lock(file, kind) -> Pair = FilesLock;
            /// `Files.lock_now(file, kind)`.
            fn ast_files_lock_now(file, kind) -> Pair = FilesLockNow;
            /// `Files.unlock(file)`.
            fn ast_files_unlock(file) -> Pair = FilesUnlock;
            /// `Files.file_info(file)`.
            fn ast_files_file_info(file) -> Pair = FilesFileInfo;
            /// `Files.keep(file)`.
            fn ast_files_keep(file) -> Pair = FilesKeep;
            /// `Files.close(file)`.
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
            /// `Processes.run(command)` (PRG-60).
            fn ast_processes_run(command) -> Pair = ProcessesRun;
            /// `Processes.start(command)`.
            fn ast_processes_start(command) -> Pair = ProcessesStart;
            /// `Processes.read(process, from, count)`.
            fn ast_processes_read(process, from, count) -> Pair = ProcessesRead;
            /// `Processes.read_line(process, from)`.
            fn ast_processes_read_line(process, from) -> Pair = ProcessesReadLine;
            /// `Processes.write(process, bytes)`.
            fn ast_processes_write(process, bytes) -> Pair = ProcessesWrite;
            /// `Processes.end_input(process)`.
            fn ast_processes_end_input(process) -> Pair = ProcessesEndInput;
            /// `Processes.wait(process)`.
            fn ast_processes_wait(process) -> Pair = ProcessesWait;
            /// `Processes.stop(process)`.
            fn ast_processes_stop(process) -> Pair = ProcessesStop;
            /// `Net.listen(address)`.
            fn ast_net_listen(address) -> Pair = NetListen;
            /// `Net.accept(listener)`.
            fn ast_net_accept(listener) -> Pair = NetAccept;
            /// `Net.connect(address)`.
            fn ast_net_connect(address) -> Pair = NetConnect;
            /// `Net.connect_tls(address)`.
            fn ast_net_connect_tls(address) -> Pair = NetConnectTls;
            /// `Net.read(connection, count)`.
            fn ast_net_read(connection, count) -> Pair = NetRead;
            /// `Net.write(connection, bytes)`.
            fn ast_net_write(connection, bytes) -> Pair = NetWrite;
            /// `Net.close(connection)`.
            fn ast_net_close(connection) -> Pair = NetClose;
            /// `Net.stop(listener)`.
            fn ast_net_stop(listener) -> Pair = NetStop;
            // The web (PRG-18, PRG-19): servers, answers and bodies in parts, and the client.
            /// `HttpServer.listen(address)`.
            fn ast_http_listen(address) -> Pair = HttpListen;
            /// `HttpServer.next(server)`.
            fn ast_http_next(server) -> Pair = HttpNext;
            /// `HttpServer.answer(asked, response)`.
            fn ast_http_answer(asked, response) -> Pair = HttpAnswer;
            /// `HttpServer.stop(server)`.
            fn ast_http_stop(server) -> Pair = HttpStop;
            /// `HttpParts.answer(asked, status, headers)`.
            fn ast_http_parts_answer(asked, status, headers) -> Pair = HttpPartsAnswer;
            /// `HttpParts.send(request)`.
            fn ast_http_parts_send(request) -> Pair = HttpPartsSend;
            /// `HttpParts.write(writer, bytes)`.
            fn ast_http_parts_write(writer, bytes) -> Pair = HttpPartsWrite;
            /// `HttpParts.end(writer)`.
            fn ast_http_parts_end(writer) -> Pair = HttpPartsEnd;
            /// `HttpParts.reply(writer)`.
            fn ast_http_parts_reply(writer) -> Pair = HttpPartsReply;
            /// `HttpParts.stop(writer)`.
            fn ast_http_parts_stop(writer) -> Pair = HttpPartsStop;
            /// `Http.open(request)`.
            fn ast_http_open(request) -> Pair = HttpOpen;
            /// `Http.read(stream, count)`, `HttpParts.read(stream, count)`, or
            /// `HttpServer.read(asked, count)`: a stream and an `Asked` both start with their number.
            fn ast_http_read(stream, count) -> Pair = HttpRead;
            /// `Http.close(stream)`.
            fn ast_http_close(stream) -> Pair = HttpClose;
            /// `HttpsClient.open(request, keys)`.
            fn ast_https_open(request, keys) -> Pair = HttpsOpen;
            /// `HttpSetup.listen(address, settings)`.
            fn ast_http_setup_listen(address, settings) -> Pair = HttpSetupListen;
            // The clients of databases (PRG-28, PRG-70).
            /// `Postgres.open(url, connections, wait, within)` (PRG-224).
            fn ast_postgres_open(url, connections, wait, within) -> Pair = PostgresOpen;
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
            /// `grpc_stop(link)`: ends the use of a call.
            fn ast_grpc_stop(link) -> Nothing = GrpcStop;
            // The client of Kafka (PRG-31).
            /// `KafkaClient.open(servers, login, certificates, within)`.
            fn ast_kafka_open(servers, login, certificates, within) -> Pair = KafkaOpen;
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
            /// `KafkaClient.say(client, notice)`.
            fn ast_kafka_say(client, notice) -> Pair = KafkaSay;
            /// `KafkaClient.take_notices(client, is_taken)`.
            fn ast_kafka_take_notices(client, is_taken) -> Pair = KafkaTakeNotices;
            /// `KafkaClient.next_notice(client)`.
            fn ast_kafka_next_notice(client) -> Pair = KafkaNextNotice;
            /// `KafkaClient.trouble(client)`.
            fn ast_kafka_trouble(client) -> Pair = KafkaTrouble;
            /// `KafkaClient.lag(client)`.
            fn ast_kafka_lag(client) -> Pair = KafkaLag;
            /// `KafkaClient.changes(client)`.
            fn ast_kafka_changes(client) -> Pair = KafkaChanges;
            /// `KafkaClient.close(client)`.
            fn ast_kafka_close(client) -> Pair = KafkaClose;
        }
    };
}
