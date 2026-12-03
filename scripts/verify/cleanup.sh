# shellcheck shell=bash
# What a run made itself, and how it goes: the folder it works in, and the processes it started.

# make_folder <kind>: makes `spinto-<kind>.<this script's process>.<ten random letters>` in TMPDIR and sets FOLDER.
make_folder() {
  local made
  made="$(mktemp -d "${TMPDIR:-/tmp}/spinto-$1.$$.XXXXXXXXXX")" || return 1
  FOLDER="$(cd "$made" && pwd -P)" || { rmdir "$made"; return 1; }
}

# is_own <kind> <letters> <folder>: whether this process made the folder. One that starts another script in its place
# stays the same process, and hands over the letters.
is_own() {
  [[ "$2" =~ ^[A-Za-z0-9]{10}$ && "$3" = /*"/spinto-$1.$$.$2" && -d "$3" && ! -L "$3" && -O "$3" ]]
}

# remove_folder <kind> <letters> <folder>: the only thing here that removes a folder with what's in it, and it removes
# no other folder.
remove_folder() {
  is_own "$@" || { echo "$3 isn't a folder of this run, so it stays" >&2; return 1; }
  rm -rf "$3"
}

# The processes this shell started and hasn't stopped.
PIDS=()

# stop <pid> [TERM|KILL]: stops one of them and waits for it. TERM lets a worker finish its job, and KILL doesn't. It
# prints how the process ended, which is in ENDED too, and fails when that wasn't the signal's doing: it had ended by
# itself, it ended with a status of its own, or it was still running after 60 seconds. A process that was stopped is
# never signalled again: its number may be another one's by then.
stop() {
  local pid="$1" signal="${2:-TERM}" other rest=() waited=0 code=0
  for other in ${PIDS[@]+"${PIDS[@]}"}; do [ "$other" = "$pid" ] || rest+=("$other"); done
  PIDS=(${rest[@]+"${rest[@]}"})
  if ! kill -"$signal" "$pid" 2> /dev/null; then
    wait "$pid" 2> /dev/null || code=$?
    ENDED="process $pid had ended by itself, with status $code"
    echo "$ENDED"
    return 1
  fi
  while kill -0 "$pid" 2> /dev/null && [ "$waited" -lt 300 ]; do sleep 0.2; waited=$((waited + 1)); done
  if [ "$waited" -ge 300 ]; then kill -KILL "$pid" 2> /dev/null; fi
  wait "$pid" 2> /dev/null || code=$?
  ENDED="process $pid ended with status $code, $((waited / 5)) seconds after SIG$signal"
  echo "$ENDED"
  # A worker or a server that's told to stop exits with 0, and one that had no time to listen yet dies of the signal.
  case "$signal $code" in "TERM 0" | "TERM 143" | "KILL 137") ;; *) return 1 ;; esac
}

# Stops them all, and fails when one of them didn't end the way `stop` wants it.
stop_all() {
  local pid code=0
  for pid in ${PIDS[@]+"${PIDS[@]}"}; do stop "$pid" || code=1; done
  return $code
}
