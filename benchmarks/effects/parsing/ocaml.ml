open Effect
open Effect.Deep

type _ Effect.t += Next : char t | Dollars : int -> unit t | Stop : 'a t

let parse () =
  let count = ref 0 in
  while true do
    match perform Next with
    | '$' -> incr count
    | '\n' ->
        perform (Dollars !count);
        count := 0
    | _ -> perform Stop
  done

let input rows body : unit =
  let row = ref 0 in
  let left = ref 0 in
  match body () with
  | () -> ()
  | effect Next, k ->
      if !row > rows then perform Stop;
      if !left = 0 then begin
        incr row;
        left := !row;
        continue k '\n'
      end
      else begin
        decr left;
        continue k '$'
      end

let sum rows : int =
  let sum = ref 0 in
  match input rows parse with
  | () -> !sum
  | effect Dollars count, k -> sum := !sum + count; continue k ()
  | effect Stop, _ -> !sum

let () = Rounds.run (fun () -> string_of_int (sum Rounds.size))
