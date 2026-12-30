(* What `rounds.ast` says, for OCaml. *)

(* How large the work is. *)
let size = int_of_string Sys.argv.(1)

(* Does the work until the time is over. *)
let run work =
  let most = float_of_string Sys.argv.(2) /. 1000. in
  let least = if most = 0. then 1 else 3 in
  let start = Unix.gettimeofday () in
  let rec go finished =
    if finished < least || Unix.gettimeofday () -. start < most then begin
      let before = Unix.gettimeofday () in
      let result = work () in
      let time = Unix.gettimeofday () -. before in
      Printf.printf "%.0f %s\n%!" (time *. 1e6) result;
      go (finished + 1)
    end
  in
  go 0
