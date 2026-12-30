open Effect
open Effect.Deep

type _ Effect.t += Value : int -> unit t

let emit_all count =
  for number = 0 to count - 1 do
    perform (Value number)
  done

let sum count : int =
  let sum = ref 0 in
  match emit_all count with
  | () -> !sum
  | effect Value number, k -> sum := ((!sum * 31) + number) mod 1000003; continue k ()

let () = Rounds.run (fun () -> string_of_int (sum Rounds.size))
