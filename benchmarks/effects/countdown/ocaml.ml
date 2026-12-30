open Effect
open Effect.Deep

type _ Effect.t += Get : int t | Set : int -> unit t

let count_down () =
  let steps = ref 0 in
  while perform Get > 0 do
    let value = perform Get in
    perform (Set (value - 1 - (value mod 3)));
    incr steps
  done;
  !steps

let counted_from (start : int) : int =
  let state = ref start in
  match count_down () with
  | steps -> steps
  | effect Get, k -> continue k !state
  | effect Set value, k -> state := value; continue k ()

let () = Rounds.run (fun () -> string_of_int (counted_from Rounds.size))
