open Effect
open Effect.Deep

type tree = Leaf | Node of tree * int * tree

let rec tree depth =
  if depth = 0 then Leaf
  else
    let part = tree (depth - 1) in
    Node (part, depth, part)

type _ Effect.t += Value : int -> unit t

let rec walk = function
  | Leaf -> ()
  | Node (left, value, right) ->
      walk left;
      perform (Value value);
      walk right

let sum_until tree limit : int =
  let sum = ref 0 in
  match walk tree with
  | () -> !sum
  | effect Value number, k ->
      sum := !sum + number;
      if !sum < limit then continue k () else !sum

let () =
  let tree = tree Rounds.size in
  let limit = 3 * (1 lsl (Rounds.size - 1)) in
  Rounds.run (fun () -> string_of_int (sum_until tree limit))
