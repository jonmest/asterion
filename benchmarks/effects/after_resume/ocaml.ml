open Effect
open Effect.Deep

type _ Effect.t += Step : int -> unit t

let steps count last =
  for number = count - 1 downto 0 do
    perform (Step number)
  done;
  last

let result count last : int =
  match steps count last with
  | last -> last
  | effect Step number, k ->
      let later = continue k () in
      ((number * 503) + (later * 37)) mod 1009

let () =
  Rounds.run (fun () ->
      let last = ref 42 in
      for _ = 1 to Rounds.size do
        last := result 1000 !last
      done;
      string_of_int !last)
