#!/bin/sh
# On-demand PostgreSQL backup of the production compose stack (release step
# "backup -> deploy", README "Release y rollback"). The dump runs in a
# one-off container of the `backup` service (same image, settings and
# storage as the periodic backups) and is kept as nexo-manual-<UTC>[-LABEL].dump.
#
#   scripts/backup.sh [LABEL]               back up now; prints the file name
#   scripts/backup.sh --list                stored backups, newest first
#   scripts/backup.sh --fetch NAME [DEST]   copy a stored backup off the storage
#                                           into DEST (default ./NAME; a
#                                           directory: DEST/NAME), mode 600;
#                                           DEST '-': to stdout
#
# Off-host copies (the bucket of the NEXO_OFFSITE_* settings, README):
#   scripts/backup.sh --offsite-list        copies in the bucket, newest first
#   scripts/backup.sh --offsite-sync        upload what is missing now, instead
#                                           of waiting for the offsite service
#   scripts/backup.sh --offsite-fetch NAME KEYFILE [DEST]
#                                           download a copy and decrypt it with
#                                           the private key in KEYFILE into
#                                           DEST (as --fetch), for restore.sh;
#                                           prints when the dump was made and
#                                           warns if its name says otherwise
#
# --fetch writes to a private temp file (mode 600) next to DEST and renames it
# over DEST only once the fetch succeeded and returned data, so DEST is
# always a complete copy readable only by you, even if it existed with
# another mode; on any failure the temp file is removed and an existing DEST
# is left untouched. With DEST '-' the caller owns the permissions of
# whatever stdout is. Without DEST nothing goes to stdout; when stdout is not
# a terminal (a pipe, a redirect) a note on stderr says so.
#
# Needs the same environment as any compose command on the stack
# (POSTGRES_PASSWORD, NEXO_TAG, ...) and a running `db` service.
# NEXO_COMPOSE_FILE overrides the compose file; COMPOSE_PROJECT_NAME the
# project (default: the file's `name:`).

set -eu
umask 077

root="$(cd "$(dirname "$0")/.." && pwd)"
file="${NEXO_COMPOSE_FILE:-$root/docker-compose.prod.yml}"

dc() { docker compose -f "$file" "$@"; }
run_backup() { dc run --rm --no-deps -T backup "$@"; }

usage() {
    sed -n 's/^#   //p' "$0" >&2
    exit 2
}

# Backup names as --list prints them: letters, digits, '.', '_' and '-', not
# starting with '.' or '-' (stricter than nexo-backup, which only refuses
# paths and hidden files). Checked before any docker call and before the
# name is ever printed, so it can hold no path, option or terminal escape.
valid_name() {
    case "$1" in
        '' | .* | -* | *[!A-Za-z0-9._-]*) return 1 ;;
    esac
}

fail() { echo "backup.sh: $*" >&2; exit 1; }

tmp=      # temp file of the fetch in progress
child=    # pid of the docker client writing it
kept=     # what happened to DEST, for the error messages
cleanup() { [ -z "$tmp" ] || rm -f "$tmp"; }
on_signal() {
    trap '' TERM INT HUP
    [ -z "$child" ] || kill "$child" 2>/dev/null || true
    cleanup
    echo "backup.sh: stopped by SIG$1; $kept" >&2
    trap - EXIT
    exit "$2"
}

# fetch NAME DEST [KEYFILE]: with KEYFILE, from the bucket instead of the
# storage. KEYFILE goes to the container on stdin: it is in no argument,
# mount or file there.
fetch() {
    name="$1"
    keyfile="${3:-}"
    if ! valid_name "$name"; then
        echo "backup.sh: invalid backup name (expected a name from --list: letters, digits, '.', '_' and '-', not starting with '.' or '-')" >&2
        exit 1
    fi
    dest="${2:-./$name}"
    if [ -n "$keyfile" ]; then
        [ -r "$keyfile" ] && [ ! -d "$keyfile" ] || fail "cannot read the private key file '$keyfile'; nothing written"
        [ "$dest" != - ] || fail "--offsite-fetch writes a file, not to stdout"
        exec 3<"$keyfile"
    elif [ "$dest" = - ]; then
        if [ -t 1 ]; then
            echo "backup.sh: refusing to write a backup to a terminal; to copy it to a private file: $0 --fetch $name" >&2
            exit 2
        fi
        run_backup fetch "$name"
        return
    fi
    case "$dest" in -*) dest="./$dest" ;; esac # never an option to dirname/mv
    if [ -d "$dest" ]; then dest="${dest%/}/$name"; fi
    dir="$(dirname "$dest")"
    [ -d "$dir" ] || fail "directory '$dir' does not exist; nothing written"
    [ ! -d "$dest" ] || fail "'$dest' is a directory; nothing written"
    if [ -e "$dest" ] || [ -L "$dest" ]; then kept="$dest left untouched"; else kept="nothing written to $dest"; fi

    trap cleanup EXIT
    trap 'on_signal TERM 143' TERM
    trap 'on_signal INT 130' INT
    trap 'on_signal HUP 129' HUP
    # Same directory as DEST, so the final mv is an atomic rename(2) on one
    # filesystem; mktemp and umask 077 both make it 600, chmod in case.
    tmp="$(mktemp "$dir/.$name.fetch.XXXXXX")" || fail "cannot create a temp file in '$dir'; $kept"
    chmod 600 "$tmp"
    # In the background so a signal stops the copy at once (a trap only runs
    # once the foreground command is done).
    rc=0
    if [ -n "$keyfile" ]; then
        docker compose -f "$file" run --rm --no-deps -T offsite offsite-fetch "$name" <&3 >"$tmp" &
    else
        docker compose -f "$file" run --rm --no-deps -T backup fetch "$name" >"$tmp" &
    fi
    child=$!
    wait "$child" || rc=$?
    child=
    [ "$rc" = 0 ] || fail "fetch of $name failed (exit $rc); $kept"
    [ -s "$tmp" ] || fail "fetch of $name returned nothing; $kept"
    if [ -n "$keyfile" ]; then
        run_backup check - "$name" <"$tmp" >&2 || fail "$name decrypts but is not a usable backup; $kept"
    fi
    mv -f "$tmp" "$dest" || fail "could not rename the copy over $dest; $kept"
    tmp=
    echo "backup.sh: wrote $dest ($(wc -c <"$dest" | tr -d ' ') bytes, mode 600)" >&2
    if [ -n "$keyfile" ]; then
        echo "backup.sh: decrypted personal data: delete it once restored. Next: scripts/restore.sh $dest" >&2
    elif [ -z "$2" ] && [ ! -t 1 ]; then
        echo "backup.sh: note: nothing was written to stdout; the copy is in $dest (use '--fetch NAME -' to stream it to stdout)" >&2
    fi
}

case "${1:-}" in
    -h | --help) usage ;;
    --list) run_backup list ;;
    --fetch)
        [ $# -eq 2 ] || [ $# -eq 3 ] || usage
        fetch "$2" "${3:-}"
        ;;
    --offsite-list) dc run --rm --no-deps -T offsite offsite-list ;;
    --offsite-sync) dc run --rm --no-deps -T offsite offsite-sync ;;
    --offsite-fetch)
        [ $# -eq 3 ] || [ $# -eq 4 ] || usage
        [ -n "$3" ] || usage
        fetch "${2%.age}" "${4:-}" "$3"
        ;;
    -*) usage ;;
    *)
        [ $# -le 1 ] || usage
        name="$(run_backup once "${1:-}")"
        [ -n "$name" ] || { echo "backup.sh: backup failed" >&2; exit 1; }
        echo "$name"
        ;;
esac
