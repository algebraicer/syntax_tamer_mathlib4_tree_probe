import Lean
open Lean Parser Elab

partial def sexp : Syntax → String
  | .missing => "(missing)"
  | .atom _ v => s!"(atom {v.quote})"
  | .ident _ _ n _ => s!"(ident {n})"
  | .node _ k args => "(" ++ toString k ++ (args.foldl (fun s a => s ++ " " ++ sexp a) "") ++ ")"

unsafe def dumpFile (path : String) : IO Unit := do
  let input ← IO.FS.readFile path
  let ictx := mkInputContext input path
  let (header, ps, msgs) ← parseHeader ictx
  enableInitializersExecution
  initSearchPath (← findSysroot)
  let (env, msgs) ← processHeader header {} msgs ictx (mainModule := `_kg)
  let cmdState := Command.mkState env msgs {}
  let s ← IO.processCommands ictx ps cmdState
  let mut n := 0
  for cmd in s.commands do
    IO.println s!"CMD {n} {sexp cmd}"
    n := n + 1
  for m in s.commandState.messages.toList do
    IO.println s!"LEANMSG {(← m.toString).trimAscii}"

unsafe def main (args : List String) : IO Unit := dumpFile args.head!
