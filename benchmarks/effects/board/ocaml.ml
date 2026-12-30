open Effect

type _ Effect.t += Give_up : 'a t

let rec check row queens away =
  match queens with
  | [] -> ()
  | queen :: others ->
      if row = queen || row = queen + away || row = queen - away then perform Give_up;
      check row others (away + 1)

let rec ways size columns queens =
  if columns = 0 then 1
  else begin
    let sum = ref 0 in
    for row = 0 to size - 1 do
      sum := !sum + tried size columns queens row
    done;
    !sum
  end

and tried size columns queens row : int =
  match
    check row queens 1;
    ways size (columns - 1) (row :: queens)
  with
  | ways -> ways
  | effect Give_up, _ -> 0

let () = Rounds.run (fun () -> string_of_int (ways Rounds.size Rounds.size []))
