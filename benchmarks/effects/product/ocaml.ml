open Effect

type _ Effect.t += Now : int -> 'a t

(* With a 0 in the list, the result is `otherwise`. *)
let rec product numbers otherwise =
  match numbers with
  | [] -> 1
  | 0 :: _ -> perform (Now otherwise)
  | first :: rest -> first * product rest otherwise mod 1000003

let whole numbers otherwise : int =
  match product numbers otherwise with
  | result -> result
  | effect Now result, _ -> result

let () =
  let numbers = List.init 1001 (fun at -> 1000 - at) in
  Rounds.run (fun () ->
      let last = ref 0 in
      for round = 0 to Rounds.size - 1 do
        last := ((whole numbers !last * 31) + round) mod 1009
      done;
      string_of_int !last)
