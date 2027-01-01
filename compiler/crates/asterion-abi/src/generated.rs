//! The types of the library that the runtime makes and reads. Generated from `stdlib/src/` by `cargo xtask codegen`. Do
//! not edit it.

/// What the effects of the system take and give, and each type in it, with its parts in their order. The runtime counts
/// the fields and the variants, so with a line here also the code in `compiler/runtime` changes that has them.
pub(crate) const SHAPES: &str = "async/channel Channel fn ( ) -> T
async/lock Lock { }
async/publisher Publisher fn ( ) -> T
async/scope Scope fn ( ) -> Unit does E
async/scope Task fn ( ) -> T
async/waiting Async { fn sleep ( duration : Duration ) -> Unit }
core/cell Cell { value : T }
core/compare Ordering | Less | Equal | Greater
core/list List | Empty | Link ( T , List [ T ] )
core/map Entries { keys : Array [ K ] , values : Array [ V ] }
core/map Map { root : Entries [ K , V ] , count : usize , }
core/option Option | Some ( T ) | None
core/output Console { fn write ( text : String ) -> Unit fn write_bytes ( bytes : Array [ u8 ] ) -> Unit fn write_error ( text : String ) -> Unit fn read_line ( ) -> Option [ String ] fn read_bytes ( count : usize ) -> Array [ u8 ] fn read_secret ( ) -> Option [ String ] fn terminal ( part : ConsolePart ) -> Option [ Terminal ] }
core/output ConsolePart Input | Output | Errors
core/output Terminal { columns : usize , has_colors : Bool , }
core/result Result | Ok ( T ) | Err ( E )
core/secret Secret { hidden : T }
core/set Set Map [ T , Unit ]
core/sorted_map Node | Leaf ( Array [ K ] , Array [ V ] ) | Branch ( Array [ K ] , Array [ Node [ K , V ] ] )
core/sorted_map SortedMap { root : Node [ K , V ] , count : usize }
core/sorted_set SortedSet SortedMap [ T , Unit ]
crypto/digest Held { number : i32 }
database/answer Rows { columns : Array [ Column ] , rows : Array [ Array [ ColumnValue ] ] , count : usize , waited : Duration , }
database/ask Isolation | Standard | RepeatableRead | Serializable
database/cell Column { name : String , kind : String }
database/error Constraint | Unique | ForeignKey | Check | NotNull | Exclusion
database/error DatabaseError | NotConnected ( String ) | ConnectionLost ( String ) | TimedOut ( String ) | Conflict ( String ) | Violated { constraint : Constraint , name : String , table : String , message : String , } | Rejected { code : String , message : String } | BadValue ( String ) | BadInput ( String ) | BadColumn { column : String , problem : String } | NoRow | ManyRows | TooLarge { most_bytes : usize } | BadMigration { name : String , problem : String }
database/handles Held { number : i32 }
database/handles OpenRows { number : i64 , held : Held }
database/handles Transaction { number : i64 , held : Held , waited : Duration }
database/migration Migration { name : String , sql : String , runs : MigrationRun }
database/migration MigrationRun | InTransaction | OneByOne
database/postgres Held { number : i32 }
database/postgres Notifications { number : i64 , held : Held }
database/postgres Postgres { fn open ( url : String , connections : usize , wait : Duration , within : Duration , ) -> PostgresPool does Fail [ DatabaseError ] fn unchecked ( pool : local PostgresPool ) -> Option [ String ] fn run_query ( pool : local PostgresPool , transaction : Option [ Transaction ] , query : Query , ) -> Rows does Fail [ DatabaseError ] fn open_rows ( pool : local PostgresPool , transaction : Option [ Transaction ] , query : Query , ) -> OpenRows does Fail [ DatabaseError ] fn next_rows ( rows : OpenRows ) -> Option [ Rows ] does Fail [ DatabaseError ] fn close_rows ( rows : OpenRows ) -> Unit fn copy_rows ( pool : local PostgresPool , transaction : Option [ Transaction ] , table : String , columns : Array [ String ] , rows : Array [ Array [ ColumnValue ] ] , ) -> Unit does Fail [ DatabaseError ] fn apply ( pool : local PostgresPool , migrations : Array [ Migration ] , within : Duration , ) -> Unit does Fail [ DatabaseError ] fn begin ( pool : local PostgresPool , transaction : Option [ Transaction ] , isolation : Isolation , read_only : Bool , ) -> Transaction does Fail [ DatabaseError ] fn commit ( transaction : Transaction ) -> Unit does Fail [ DatabaseError ] fn finish ( transaction : Transaction ) -> Unit fn close ( pool : PostgresPool ) -> Unit fn start_listening ( url : String , channel : String ) -> Notifications does Fail [ DatabaseError ] fn next_notification ( listening : Notifications ) -> Option [ String ] fn stop_listening ( listening : Notifications ) -> Unit fn create_test_database ( migrations : Array [ Migration ] ) -> String does Fail [ DatabaseError ] fn open_test_database ( name : String ) -> PostgresPool does Fail [ DatabaseError ] fn remove_test_database ( name : String ) -> Unit does Fail [ DatabaseError ] }
database/postgres PostgresPool { number : i64 , held : Held }
database/query Query { text : Array [ String ] , parts : Array [ SqlPart ] }
database/query SqlPart | Single ( ColumnValue ) | Piece ( Query ) | Wrong ( String ) | NoRows | NoItems
database/sqlite Held { number : i32 }
database/sqlite Sqlite { fn open ( path : String , readers : usize , wait : Duration , within : Duration , ) -> SqlitePool does Fail [ DatabaseError ] fn run_query ( pool : local SqlitePool , transaction : Option [ Transaction ] , query : Query , ) -> Rows does Fail [ DatabaseError ] fn open_rows ( pool : local SqlitePool , transaction : Option [ Transaction ] , query : Query , ) -> OpenRows does Fail [ DatabaseError ] fn next_rows ( rows : OpenRows ) -> Option [ Rows ] does Fail [ DatabaseError ] fn close_rows ( rows : OpenRows ) -> Unit fn copy_rows ( pool : local SqlitePool , transaction : Option [ Transaction ] , table : String , columns : Array [ String ] , rows : Array [ Array [ ColumnValue ] ] , ) -> Unit does Fail [ DatabaseError ] fn apply ( pool : local SqlitePool , migrations : Array [ Migration ] , within : Duration , ) -> Unit does Fail [ DatabaseError ] fn begin ( pool : local SqlitePool , transaction : Option [ Transaction ] , isolation : Isolation , read_only : Bool , ) -> Transaction does Fail [ DatabaseError ] fn commit ( transaction : Transaction ) -> Unit does Fail [ DatabaseError ] fn finish ( transaction : Transaction ) -> Unit fn close ( pool : SqlitePool ) -> Unit }
database/sqlite SqlitePool { number : i64 , held : Held }
database/value ColumnValue | Null | Bool ( Bool ) | Integer ( i64 ) | Float ( f64 ) | Decimal ( String ) | Text ( String ) | Bytes ( Array [ u8 ] ) | List ( Array [ ColumnValue ] ) | Timestamp ( Time ) | Date ( Date ) | TimeOfDay ( TimeOfDay ) | LocalDateTime ( LocalDateTime ) | Uuid ( Uuid ) | JsonText ( String ) | Duration ( Duration ) | Unread | TooLargeInteger ( u64 )
debug DebugParts | Null | Boolean ( Bool ) | Number ( String ) | Text ( String ) | List ( Array [ DebugParts ] ) | Object ( Array [ ( String , DebugParts ) ] )
encoding/compress Held { number : i32 }
encoding/error DecodeError { mistakes : Array [ Mistake ] }
encoding/error Mistake { path : Array [ String ] , line : Option [ usize ] , column : Option [ usize ] , problem : String , by_check : Bool , in_name : Bool , }
encoding/number Number | Whole ( f64 ) | Binary ( f64 ) | Written ( String )
encoding/proto/well_known/messages Any { type_url : String , value : Array [ u8 ] , unknown : proto . Unknown , }
encoding/value Value | Null | Boolean ( Bool ) | Number ( Number ) | Text ( String ) | Bytes ( Array [ u8 ] ) | Moment ( String ) | List ( Array [ Value ] ) | Object ( Array [ ( String , Value ) ] )
foreign IO { }
net/grpc/inner/link Came | Part { bytes : Array [ u8 ] , is_small : Bool } | End { code : u32 , message : String , trailers : Array [ Header ] , repeatable : Bool , }
net/grpc/inner/link Held { number : i32 }
net/grpc/inner/link Link { number : i32 , held : Held }
net/grpc/network Arrived { link : Link , method : String , headers : Array [ Header ] , limit : Option [ i64 ] , address : String , name : Option [ String ] , is_small : Bool , }
net/grpc/network Grpc { fn listen ( address : String , settings : Settings ) -> Server does Fail [ Status ] fn next ( server : local Server ) -> Arrived does Fail [ Status ] fn stop ( server : Server ) -> Unit fn open ( call : Outgoing ) -> Link does Fail [ Status ] fn ended ( link : Link , status : Option [ Status ] ) -> Unit }
net/grpc/network Held { number : i32 }
net/grpc/network Outgoing { url : String , certificate : Option [ Tls ] , method : String , headers : Array [ Header ] , limit : Option [ i64 ] , most_bytes : usize , roots : Option [ String ] , }
net/grpc/network Server { number : i32 , address : String , held : Held }
net/grpc/network Settings { most : usize , most_calls : usize , most_bytes : usize , tls : Option [ Tls ] , clients : ClientCertificates , ends_within : u64 , notices : Notices , }
net/grpc/status Code | Cancelled | Unknown | InvalidArgument | DeadlineExceeded | NotFound | AlreadyExists | PermissionDenied | ResourceExhausted | FailedPrecondition | Aborted | OutOfRange | Unimplemented | Internal | Unavailable | DataLoss | Unauthenticated
net/grpc/status Status { code : Code , message : String , details : Array [ Any ] , trailers : Array [ Header ] , repeatable : Bool , cause : Option [ String ] , }
net/http/arrival Added { headers : Array [ Header ] }
net/http/arrival Arrival { number : i32 , address : String , certificate : Option [ String ] , most_bytes : Option [ usize ] , added : Cell [ Added ] , held : Held , begun : Option [ Cell [ Begun ] ] , }
net/http/arrival Begun { bytes : Array [ u8 ] }
net/http/arrival Held { number : i32 }
net/http/arrival HttpStream { fn next_part ( arrival : local Arrival , count : usize ) -> Array [ u8 ] does Fail [ HttpError ] fn begin ( arrival : Arrival , status : u16 , headers : Array [ Header ] ) -> HttpOpen does Fail [ HttpError ] fn send_part ( out : local HttpOpen , bytes : Array [ u8 ] ) -> Unit does Fail [ HttpError ] fn finish ( out : local HttpOpen ) -> Unit does Fail [ HttpError ] fn leave ( out : HttpOpen ) -> Unit }
net/http/headers Header { name : String , value : String }
net/http/headers Method | Get | Head | Post | Put | Patch | Delete | Options
net/http/inner/panics Panic { message : String , calls : Array [ String ] }
net/http/open Held { number : i32 }
net/http/open HttpOpen { number : i32 , status : u16 , headers : Array [ Header ] , address : String , held : Held , }
net/http/request Request { method : Method , url : String , headers : Array [ Header ] , body : Array [ u8 ] , params : Array [ ( String , String ) ] , route : Option [ String ] , arrival : Option [ Arrival ] , only_head : Bool , }
net/http/response HttpError { url : String , problem : HttpProblem , repeatable : Bool , }
net/http/response HttpProblem | NotConnected ( String ) | ConnectionLost ( String ) | TimedOut | Status ( Response ) | BadUrl | TooLarge { most_bytes : usize } | NotText | Unreadable ( DecodeError ) | NotAllowed | InUse | Other ( String ) | Failed ( String ) | Away { reason : String , retry_after : Option [ Duration ] }
net/http/response Response { status : u16 , headers : Array [ Header ] , body : Array [ u8 ] , url : String , cause : Option [ String ] , named : Option [ String ] , }
net/http/sending Http { fn ask ( call : HttpCall ) -> HttpOpen does Fail [ HttpError ] fn begin_call ( call : HttpCall ) -> HttpOpen does Fail [ HttpError ] fn upload ( upload : local HttpOpen , bytes : Array [ u8 ] ) -> Unit does Fail [ HttpError ] fn reply ( upload : local HttpOpen ) -> HttpOpen does Fail [ HttpError ] fn drop_call ( upload : HttpOpen ) -> Unit fn download ( incoming : local HttpOpen , count : usize ) -> Array [ u8 ] does Fail [ HttpError ] fn drop_answer ( incoming : HttpOpen ) -> Unit }
net/http/sending HttpCall { method : Method , url : String , headers : Array [ Header ] , body : Array [ u8 ] , within : u64 , is_whole : Bool , follows_redirects : Bool , certificate : Option [ Tls ] , roots : Option [ String ] , proxy : Option [ String ] , }
net/http/sending Tls { certificate : String , key : String }
net/http/serving ClientCertificates | NotAsked | Optional ( String ) | Required ( String )
net/http/serving Handled | Waits | Begun | Left
net/http/serving HttpServer { fn listen_at ( address : String , settings : HttpSettings ) -> HttpOpen does Fail [ HttpError ] fn next_request ( server : local HttpOpen ) -> Request does Fail [ HttpError ] fn read_request ( arrival : local Arrival , count : usize ) -> Array [ u8 ] does Fail [ HttpError ] fn discard_request ( arrival : local Arrival , count : usize ) -> usize does Fail [ HttpError ] fn send_answer ( arrival : local Arrival , response : Response ) -> Unit does Fail [ HttpError ] fn stop_server ( server : HttpOpen ) -> Unit }
net/http/serving HttpSettings { most : usize , idle : u64 , ends_within : u64 , tls : Option [ Tls ] , clients : ClientCertificates , notices : Notices , }
net/inner/tcp_error TcpError { address : String , problem : TcpProblem }
net/inner/tcp_error TcpProblem | BadAddress | InUse | Refused | NotAllowed | TimedOut | Closed | TooLong | NotText | Other ( String )
net/kafka/connect KafkaClient { fn open ( servers : String , login : Login , roots : Option [ String ] , within : Duration , notices : Notices , ) -> KafkaConnection does Fail [ KafkaError ] fn keep ( connection : KafkaConnection , messages : Array [ Message ] ) -> Unit does Fail [ KafkaError ] fn join ( connection : KafkaConnection , membership : KafkaMembership , ) -> KafkaMember does Fail [ KafkaError ] fn next ( member : KafkaMember ) -> Option [ ( Received , usize ) ] does Fail [ KafkaError ] fn next_batch ( member : KafkaMember , most : usize , wait : Duration , ) -> Option [ ( Array [ Received ] , usize ) ] does Fail [ KafkaError ] fn done ( member : KafkaMember , place : KafkaPlace ) -> Duration fn again ( member : KafkaMember , messages : Array [ Received ] , wait : Duration ) -> Unit fn age ( member : KafkaMember , place : KafkaPlace ) -> Option [ Duration ] fn leave ( member : KafkaMember ) -> Unit fn open_reader ( connection : KafkaConnection , topic : String , from : KafkaStart , is_endless : Bool , ) -> KafkaReader does Fail [ KafkaError ] fn next_read ( reader : KafkaReader ) -> Option [ Followed ] does Fail [ KafkaError ] fn close_reader ( reader : KafkaReader ) -> Unit fn trouble ( connection : KafkaConnection ) -> Array [ String ] fn lag ( connection : KafkaConnection ) -> Array [ ( String , String , i32 , i64 ) ] fn changes ( connection : KafkaConnection ) -> Array [ ( String , i64 ) ] fn close ( connection : KafkaConnection ) -> Unit }
net/kafka/connect KafkaConnection { number : i64 }
net/kafka/connect Login | Nobody | Plain { user : String , password : Secret [ String ] } | Scram256 { user : String , password : Secret [ String ] } | Scram512 { user : String , password : Secret [ String ] } | Certificate { chain : String , key : Secret [ String ] }
net/kafka/error KafkaError | NotConnected ( String ) | TimedOut ( String ) | NoTopic ( String ) | TooLarge { topic : String , bytes : usize } | Damaged { place : KafkaPlace , problem : String } | Rejected { code : String , message : String }
net/kafka/message KafkaHeader { name : String , value : Array [ u8 ] }
net/kafka/message Message { topic : String , key : Option [ Array [ u8 ] ] , value : Option [ Array [ u8 ] ] , headers : Array [ KafkaHeader ] , }
net/kafka/operations Followed | Came ( Received ) | CaughtUp
net/kafka/operations KafkaMember { number : i64 , group : String }
net/kafka/operations KafkaMembership { group : String , topics : Array [ String ] , start : KafkaStart , within : Duration , set_aside : Option [ String ] , }
net/kafka/operations KafkaReader { number : i64 }
net/kafka/operations KafkaStart | Oldest | Newest | Since ( Time )
net/kafka/received KafkaPlace { topic : String , partition : i32 , offset : i64 , }
net/kafka/received Received { place : KafkaPlace , time : Time , key : Option [ Array [ u8 ] ] , value : Option [ Array [ u8 ] ] , headers : Array [ KafkaHeader ] , }
net/tcp Held { number : i32 }
net/tcp Listener { number : i32 , address : String , held : Held }
net/tcp Tcp { fn listen ( address : String , notices : Option [ Notices ] ) -> Listener does Fail [ TcpError ] fn accept_next ( listener : local Listener ) -> TcpOpen does Fail [ TcpError ] fn open_plain ( address : String , millis : u64 ) -> TcpOpen does Fail [ TcpError ] fn open_tls ( address : String , millis : u64 ) -> TcpOpen does Fail [ TcpError ] fn read_some ( open : local TcpOpen , count : usize ) -> Array [ u8 ] does Fail [ TcpError ] fn write_all ( open : local TcpOpen , bytes : Array [ u8 ] ) -> Unit does Fail [ TcpError ] fn close_open ( open : TcpOpen ) -> Unit fn stop ( listener : Listener ) -> Unit }
net/tcp TcpOpen { number : i32 , peer : String , held : Held }
observe/inner/notices Notice { level : LogLevel , about : String , message : String , fields : Array [ ( String , DebugParts ) ] , }
observe/inspect DatabaseUsage { address : String , connections : usize , busy : usize , waiting : usize , most : usize , }
observe/inspect Inspect { fn tasks ( ) -> String fn cpu_profile ( time : Duration ) -> Array [ u8 ] does Fail [ InspectError ] fn memory_profile ( ) -> Array [ u8 ] fn usage ( ) -> Usage }
observe/inspect InspectError | Busy | NoTimer
observe/inspect Usage { memory : u64 , tasks : usize , threads : usize , busy : usize , files : usize , connections : usize , databases : Array [ DatabaseUsage ] , }
observe/log LogLevel | Debug | Info | Warning | Error
observe/log Notices { number : i64 }
system/env Env { fn arguments ( ) -> Array [ String ] fn variable ( name : String ) -> String does Fail [ EnvError ] fn variables ( ) -> Array [ ( String , String ) ] }
system/env EnvError | Missing ( String )
system/files/effect FileWalk { number : i32 , held : Held }
system/files/effect FileWatch { number : i32 , held : Held }
system/files/effect Files { fn open_file ( path : String , mode : FileMode ) -> OpenFile does Fail [ FileError ] fn replace_file ( path : String , private : Bool ) -> OpenFile does Fail [ FileError ] fn read_part ( file : local OpenFile , count : usize ) -> Array [ u8 ] does Fail [ FileError ] fn next_line ( file : local OpenFile ) -> Option [ String ] does Fail [ FileError ] fn read_part_at ( file : local OpenFile , position : u64 , count : usize , ) -> Array [ u8 ] does Fail [ FileError ] fn write_part ( file : local OpenFile , bytes : Array [ u8 ] ) -> Unit does Fail [ FileError ] fn write_part_at ( file : local OpenFile , position : u64 , bytes : Array [ u8 ] , ) -> Unit does Fail [ FileError ] fn go_to ( file : local OpenFile , position : u64 ) -> Unit does Fail [ FileError ] fn place_in ( file : local OpenFile ) -> u64 does Fail [ FileError ] fn resize ( file : local OpenFile , size : u64 ) -> Unit does Fail [ FileError ] fn sync_file ( file : local OpenFile ) -> Unit does Fail [ FileError ] fn lock_file ( file : local OpenFile , kind : LockKind ) -> Unit does Fail [ FileError ] fn lock_file_now ( file : local OpenFile , kind : LockKind ) -> Bool does Fail [ FileError ] fn unlock_file ( file : local OpenFile ) -> Unit does Fail [ FileError ] fn file_info ( file : local OpenFile ) -> FileInfo does Fail [ FileError ] fn keep_file ( file : local OpenFile , is_lasting : Bool ) -> Unit does Fail [ FileError ] fn close_file ( file : OpenFile ) -> Unit fn info ( path : String ) -> FileInfo does Fail [ FileError ] fn link_info ( path : String ) -> FileInfo does Fail [ FileError ] fn entries ( path : String ) -> Array [ FileEntry ] does Fail [ FileError ] fn create_folder ( path : String ) -> Unit does Fail [ FileError ] fn create_link ( path : String , to : String ) -> Unit does Fail [ FileError ] fn create_hard_link ( path : String , to : String ) -> Unit does Fail [ FileError ] fn read_link ( path : String ) -> String does Fail [ FileError ] fn real_path ( path : String ) -> String does Fail [ FileError ] fn move ( from : String , to : String ) -> Unit does Fail [ FileError ] fn copy_file ( from : String , to : String , keep_dates : Bool ) -> Unit does Fail [ FileError ] fn copy_tree ( from : String , to : String , links : LinkRule , leave_out : Array [ String ] , ) -> Unit does Fail [ FileError ] fn remove ( path : String ) -> Unit does Fail [ FileError ] fn remove_all ( path : String ) -> Unit does Fail [ FileError ] fn set_permissions ( path : String , permissions : u32 ) -> Unit does Fail [ FileError ] fn set_owner ( path : String , user : u32 , group : u32 ) -> Unit does Fail [ FileError ] fn change_dates ( path : String , changed : Option [ Time ] , read : Option [ Time ] , ) -> Unit does Fail [ FileError ] fn create_temporary_folder ( ) -> String does Fail [ FileError ] fn folder ( place : UserFolder ) -> String does Fail [ FileError ] fn space ( path : String ) -> DiskSpace does Fail [ FileError ] fn start_walk ( folder : String , leave_out : Array [ String ] , depth : Option [ usize ] , ) -> FileWalk does Fail [ FileError ] fn next_entry ( walk : local FileWalk ) -> Option [ Result [ FileEntry , FileError ] ] fn start_watch ( path : String , leave_out : Array [ String ] ) -> FileWatch does Fail [ FileError ] fn next_changes ( watch : local FileWatch ) -> Option [ Array [ FileChange ] ] does Fail [ FileError ] }
system/files/effect Held { number : i32 }
system/files/effect OpenFile { number : i32 , held : Held }
system/files/kinds ChangeKind Created | Changed | Removed
system/files/kinds DiskSpace { free : u64 , whole : u64 , }
system/files/kinds FileChange { path : String , kind : ChangeKind }
system/files/kinds FileEntry { path : String , kind : FileKind }
system/files/kinds FileError { path : String , tried : String , problem : FileProblem , }
system/files/kinds FileInfo { kind : FileKind , size : u64 , changed : Time , read : Time , created : Option [ Time ] , permissions : u32 , user : u32 , group : u32 , links : u64 , id : String , }
system/files/kinds FileKind | PlainFile | Folder | Link | Pipe | Socket | Device
system/files/kinds FileMode | Read | Write | Append | CreateNew | ReadWrite | Private ( FileMode )
system/files/kinds FileProblem | NotFound | NoFolder | NotAllowed | WrongMode | IsFolder | NotFolder | Exists | NotEmpty | NotText | NoSpace | Other ( String )
system/files/kinds LinkRule | Kept | Followed | LeftOut
system/files/kinds LockKind | Shared | Alone
system/files/kinds UserFolder | Current | Home | Settings | Data | Caches | Temporary
system/processes/command Command { program : String , arguments : Array [ String ] , folder : Option [ String ] , variables : Array [ ( String , String ) ] , only_these_variables : Bool , input : ProcessInput , output : Destination , errors : Destination , most_bytes : usize , within : Option [ Duration ] , before : Array [ Command ] , }
system/processes/command Destination | Kept | Shown | Dropped
system/processes/command ProcessInput | Empty | Bytes ( Array [ u8 ] ) | Terminal
system/processes/problem Exit | Code ( i32 ) | Signal ( i32 )
system/processes/problem Finished { exit : Exit , output : Array [ u8 ] , errors : Array [ u8 ] }
system/processes/problem ProcessError { program : String , problem : ProcessProblem }
system/processes/problem ProcessProblem | NotFound | NotAllowed | NoFolder ( String ) | Failed { exit : Exit , errors : String } | TooMuchOutput ( usize ) | TimedOut ( Duration ) | InputEnded | NotText | Other ( String )
system/processes/running Held { number : i32 }
system/processes/running Process { number : i32 , held : Held }
system/processes/running ProcessSignal | Terminate | Interrupt | HangUp | User1 | User2 | Kill
system/processes/running Processes { fn run_to_end ( command : Command ) -> Array [ Finished ] does Fail [ ProcessError ] fn start ( command : Command ) -> Process does Fail [ ProcessError ] fn read_part ( process : Process , errors : Bool , count : usize ) -> Array [ u8 ] does Fail [ ProcessError ] fn write_part ( process : Process , bytes : Array [ u8 ] ) -> Unit does Fail [ ProcessError ] fn close_input ( process : Process ) -> Unit fn wait_for_end ( process : Process ) -> Array [ Exit ] does Fail [ ProcessError ] fn send_signal ( process : Process , signal : ProcessSignal ) -> Unit fn stop ( process : Process ) -> Unit }
system/random Random { fn bytes ( count : usize ) -> Array [ u8 ] }
system/uuid Uuid { high : u64 , low : u64 }
time/clock Clock { fn now ( ) -> Time fn elapsed ( ) -> Duration fn zone ( ) -> Zone does Fail [ TimeError ] }
time/date Date i64
time/duration Duration i64
time/error TimeError { text : String , form : String , problem : TimeProblem , }
time/error TimeProblem | NotRead | OutOfRange
time/local LocalDateTime { date : Date , time : TimeOfDay }
time/time Time i64
time/time_of_day TimeOfDay i64
time/zone Zone String
";
