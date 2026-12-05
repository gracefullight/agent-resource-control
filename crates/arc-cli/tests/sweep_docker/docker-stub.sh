#!/bin/sh
# Offline docker stub for the Lane B tests (SRS 12.15). It never contacts an
# engine: it serves the fixture state in ../docker-state next to its own
# directory (one JSON file per container, image and volume), removes a
# fixture file for rm/rmi/volume rm, and appends every call to calls.log.
state="${0%/*}/../docker-state"

# A test's own `arcctl exec -- docker build|run` is served here and logged to
# exec.log, never to calls.log, which holds only the daemon's calls. `build
# -t TAG` moves the image named by retag/TAG.id to the state retag/TAG.json,
# whose @NOW@ becomes the engine's last tag time (a retag of an old image).
# `ps` (a read-only exec, closeout contract seam) is only logged.
#
# `run` (SWP-025): a `--cidfile PATH` (which ARC adds to a captured local
# run) is taken out of the logged argv; its path is appended to cidfiles.log
# and, as Docker does, the run fails if the file exists and otherwise writes
# the container id there. When run/container.id is staged, the run creates
# that container from run/container.json and its volumes from run/volumes/,
# plus every run/extra/ container (another process creating one meanwhile);
# @NOW@ becomes the run's time (us) and @NOWS@ its whole second, as a volume's
# CreatedAt has.
now_us() {
  /usr/bin/perl -MTime::HiRes=gettimeofday -MPOSIX=strftime -e \
    '($s,$u)=gettimeofday; printf("%s.%06dZ", strftime("%Y-%m-%dT%H:%M:%S", gmtime($s)), $u)'
}
stage() {
  for file in "$state/run/$1"/*.json; do
    [ -e "$file" ] || continue
    /usr/bin/sed "s/@NOW@/$now/g; s/@NOWS@/$nows/g" "$file" > "$state/$2/${file##*/}"
  done
}
case "$1" in
run)
  shift
  logged='run'
  image=''
  cidfile=''
  prev=''
  for arg in "$@"; do
    if [ "$prev" = --cidfile ]; then
      cidfile=$arg
      prev=''
      continue
    fi
    case "$arg" in
    --cidfile)
      prev=--cidfile
      continue
      ;;
    --cidfile=*)
      cidfile=${arg#--cidfile=}
      continue
      ;;
    esac
    logged="$logged $arg"
    # The first non-option argument is the image (fixtures use flag-only
    # options): the engine's event history of the container this run created.
    case "$arg" in
    -*) ;;
    *) [ -z "$image" ] && image=$arg ;;
    esac
  done
  printf '%s\n' "$logged" >> "$state/exec.log"
  if [ -n "$cidfile" ]; then
    printf '%s\n' "$cidfile" >> "$state/cidfiles.log"
    if [ -e "$cidfile" ]; then
      printf 'docker: Container ID file found, make sure the other container is not running or delete %s.\n' "$cidfile" >&2
      exit 125
    fi
  fi
  /usr/bin/perl -MTime::HiRes=time -e 'printf("%.6f %s\n", time, $ARGV[0])' "$image" \
    >> "$state/events.log"
  id=ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff
  if [ -f "$state/run/container.id" ]; then
    id=$(/bin/cat "$state/run/container.id")
    now=$(now_us)
    nows="${now%%.*}Z"
    /usr/bin/sed "s/@NOW@/$now/g; s/@NOWS@/$nows/g" "$state/run/container.json" \
      > "$state/containers/$id.json"
    stage volumes volumes
    stage extra containers
    /bin/rm -rf "$state/run"
  fi
  [ -n "$cidfile" ] && printf '%s' "$id" > "$cidfile"
  exit 0
  ;;
build | ps)
  printf '%s\n' "$*" >> "$state/exec.log"
  tag=''
  prev=''
  for arg in "$@"; do
    [ "$prev" = -t ] && tag=$arg
    prev=$arg
  done
  if [ "$1" = build ] && [ -n "$tag" ] && [ -f "$state/retag/$tag.id" ]; then
    id=$(/bin/cat "$state/retag/$tag.id")
    now=$(now_us)
    /usr/bin/sed "s/@NOW@/$now/" "$state/retag/$tag.json" > "$state/images/$id.json"
  fi
  exit 0
  ;;
esac

printf '%s\n' "$*" >> "$state/calls.log"

fail() {
  printf '%s\n' "$1" >&2
  exit 1
}

unexpected() {
  printf '%s\n' "$*" >> "$state/unexpected.log"
  fail "unexpected: $*"
}

list() {
  for file in "$state/$1"/*.json; do
    [ -e "$file" ] || continue
    name=${file##*/}
    printf '%s\n' "${name%.json}"
  done
}

inspect() {
  dir=$1
  shift
  out='['
  sep=''
  missing=0
  for name in "$@"; do
    file="$state/$dir/$name.json"
    if [ -f "$file" ]; then
      out="$out$sep$(/bin/cat "$file")"
      sep=','
    else
      printf 'Error: No such object: %s\n' "$name" >&2
      missing=1
    fi
  done
  printf '%s]\n' "$out"
  exit $missing
}

remove() {
  file="$state/$1/$2.json"
  [ -f "$file" ] || fail "Error: No such object: $2"
  if [ -f "$state/kill-on-remove" ]; then
    # Crash the caller after it entered DELETING, before anything is removed.
    kill -9 "$PPID"
    exit 1
  fi
  /bin/rm -f "$file"
  printf '%s\n' "$2"
}

case "$1" in
context)
  [ "$2" = inspect ] || unexpected "$@"
  /bin/cat "$state/context.json"
  ;;
version)
  [ -f "$state/version.err" ] && fail "$(/bin/cat "$state/version.err")"
  /bin/cat "$state/version.json"
  ;;
system)
  [ "$2" = df ] || unexpected "$@"
  [ -f "$state/df.err" ] && fail "$(/bin/cat "$state/df.err")"
  if [ "$3" = --verbose ]; then
    /bin/cat "$state/df-verbose.json"
  else
    printf '%s\n' '{"Type":"Images","TotalCount":"0","Active":"0","Size":"0B","Reclaimable":"0B"}'
  fi
  ;;
container)
  case "$2" in
  ls) list containers ;;
  inspect)
    shift 2
    [ "$1" = --size ] && shift
    inspect containers "$@"
    ;;
  *) unexpected "$@" ;;
  esac
  ;;
image)
  case "$2" in
  ls) list images ;;
  inspect)
    shift 2
    inspect images "$@"
    ;;
  *) unexpected "$@" ;;
  esac
  ;;
volume)
  case "$2" in
  ls) list volumes ;;
  inspect)
    shift 2
    inspect volumes "$@"
    ;;
  rm) remove volumes "$3" ;;
  *) unexpected "$@" ;;
  esac
  ;;
rm) remove containers "$2" ;;
rmi) remove images "$2" ;;
events)
  # events --since S --until U --filter type=container --filter event=create
  # --format {{.Actor.Attributes.image}}: the created images inside [S, U].
  [ "$2" = --since ] && [ "$4" = --until ] || unexpected "$@"
  [ -f "$state/events.log" ] || exit 0
  /usr/bin/awk -v s="$3" -v u="$5" '$1 + 0 >= s + 0 && $1 + 0 <= u + 0 { print $2 }' \
    "$state/events.log"
  ;;
builder)
  [ "$2" = prune ] || unexpected "$@"
  /bin/cat "$state/prune.txt"
  ;;
*) unexpected "$@" ;;
esac
