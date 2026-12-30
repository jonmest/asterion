open Effect
open Effect.Deep

type triple = { a : int; b : int; c : int }
type _ Effect.t += Skip : 'a t | Found : triple -> unit t

let check triple sum =
  if triple.a + triple.b + triple.c <> sum then perform Skip;
  perform (Found triple)

let search size sum =
  for a = 1 to size do
    for b = 1 to a - 1 do
      for c = 1 to b - 1 do
        match check { a; b; c } sum with
        | () -> ()
        | effect Skip, _ -> ()
      done
    done
  done

let total size sum : int =
  let total = ref 0 in
  match search size sum with
  | () -> !total
  | effect Found { a; b; c }, k ->
      total := (!total + (53 * a) + (2809 * b) + (148877 * c)) mod 1000000007;
      continue k ()

let () = Rounds.run (fun () -> string_of_int (total Rounds.size Rounds.size))
