#!/bin/sh
# Nexo PostgreSQL backups. Runs inside the `backup` service of
# docker-compose.prod.yml (image postgres:17-alpine, mounted read-only at
# /usr/local/bin/nexo-backup); never on the host. See README ("Backups y
# restore").
#
#   nexo-backup loop            periodic backups (the service's command)
#   nexo-backup once [LABEL]    one backup now; prints its file name on stdout
#   nexo-backup list            backups in storage, newest first
#   nexo-backup check-fresh     exit 0 while the newest periodic backup is
#                               younger than 2 x NEXO_BACKUP_INTERVAL (or the
#                               first one is being written); the service's
#                               healthcheck
#   nexo-backup check SOURCE    validate a dump without touching the database
#   nexo-backup fetch NAME      write a stored backup to stdout (copy off host)
#   nexo-backup restore SOURCE  restore SOURCE into a fresh database and swap
#                               it in place of $PGDATABASE (scripts/restore.sh
#                               calls it with the app stopped)
#
# SOURCE is the name of a file in the backup storage, or "-" for a dump on
# stdin. Connection settings come from the libpq variables set by compose
# (PGHOST, PGUSER, PGPASSWORD, PGDATABASE); PGOPTIONS makes every session
# read-only except for `restore`, which scripts/restore.sh runs with it blank.
#
# Settings: NEXO_BACKUP_INTERVAL (seconds between periodic backups, default
# 86400), NEXO_BACKUP_KEEP (backups of each kind to keep, default 7),
# NEXO_BACKUP_RETRY (seconds before retrying a failed backup, default 300).
# NEXO_BACKUP_STORAGE (the storage path inside the container, default
# /backups) is for scripts/test-backup.sh only; compose never sets it.
#
# SIGTERM/SIGINT/SIGHUP (`docker stop`, Ctrl-C on a one-off) end the script
# at once: the running pg_dump, pg_restore or sleep is stopped and the temp
# files of an unfinished dump are removed. Only the swap in `restore` is
# never cut short (a signal takes effect once it has committed or failed).

set -eu
umask 077

DIR="${NEXO_BACKUP_STORAGE:-/backups}"
INTERVAL="${NEXO_BACKUP_INTERVAL:-86400}"
KEEP="${NEXO_BACKUP_KEEP:-7}"
RETRY="${NEXO_BACKUP_RETRY:-300}"

log() { echo "nexo-backup: $*" >&2; }
die() { log "error: $*"; exit 1; }

# As PID 1 of the container the shell only acts on signals it traps, and a
# trap only runs once the foreground command is done; so long commands run
# in the background under `interruptible`, whose `wait` a signal does cut.
child=    # pid of the command `interruptible` is waiting for
tmp=      # temp file of the dump being written
on_signal() {
    trap '' TERM INT HUP
    if [ -n "$child" ]; then
        kill "$child" 2>/dev/null || true
        wait "$child" 2>/dev/null || true
    fi
    [ -z "$tmp" ] || rm -f "$tmp" "$tmp.err"
    log "stopped by SIG$1${tmp:+; unfinished ${tmp##*/} removed}"
    exit "$2"
}
trap 'on_signal TERM 143' TERM
trap 'on_signal INT 130' INT
trap 'on_signal HUP 129' HUP

interruptible() {
    "$@" &
    child=$!
    rc=0
    wait "$child" || rc=$?
    child=
    return "$rc"
}

positive_int() {
    case "$2" in
        '' | *[!0-9]* | 0*) die "$1 must be a positive integer, got '$2'" ;;
    esac
}

# Backups of a kind ("auto", "manual"; all without one), bare file names,
# newest first. Names are nexo-<kind>-<UTC %Y%m%dT%H%M%SZ>[-<label>].dump:
# sorting on the third "-" field to the end of the line starts with the
# fixed-width UTC stamp, so byte order (LC_ALL=C) is time order, across kinds
# too; the label only orders backups taken in the same second.
names() {
    for f in "$DIR"/nexo-"${1:+$1-}"*.dump; do
        [ -f "$f" ] && echo "${f##*/}"
    done | LC_ALL=C sort -r -t- -k3
}

# Keep the newest $KEEP backups of a kind, delete the rest; prints how many
# were deleted. Only called after a successful backup, so failing backups
# never empty the storage. One name per line (labels are limited to
# [A-Za-z0-9._-] anyway, so names never hold blanks or newlines).
prune() {
    names "$1" | tail -n "+$((KEEP + 1))" | while IFS= read -r old; do
        rm -f "$DIR/$old" && echo "$old"
    done | wc -l | tr -d ' '
}

# One pg_dump -Fc into $DIR: written to a hidden temp file
# (.nexo-*.dump.tmp, its stderr in .tmp.err), validated with pg_restore
# --list and only then renamed, so a *.dump file is always complete.
backup() {
    kind="$1"
    label="${2:-}"
    stamp="$(date -u +%Y%m%dT%H%M%SZ)"
    name="nexo-$kind-$stamp${label:+-$label}.dump"
    tmp="$DIR/.$name.tmp"
    [ -e "$DIR/$name" ] && { log "FAILED $name: already exists (one backup per second)"; return 1; }
    start="$(date +%s)"
    if ! interruptible pg_dump -Fc -f "$tmp" 2>"$tmp.err" ||
        ! interruptible pg_restore --list "$tmp" >/dev/null 2>>"$tmp.err"; then
        log "FAILED $name: $(tr '\n' ' ' <"$tmp.err")"
        rm -f "$tmp" "$tmp.err"
        tmp=
        return 1
    fi
    rm -f "$tmp.err"
    mv "$tmp" "$DIR/$name"
    tmp=
    size="$(wc -c <"$DIR/$name" | tr -d ' ')"
    pruned="$(prune "$kind")"
    log "ok $name ($size bytes, $(($(date +%s) - start))s, db $PGDATABASE@$PGHOST); kept newest $KEEP $kind, pruned $pruned"
    echo "$name"
}

# sweep WHAT FIND-TESTS...: remove the files of $DIR matching FIND-TESTS, best
# effort. find may fail (a manual backup renames its temp file between
# readdir and stat, rm is refused...); under `set -e` that would end the loop,
# the service's PID 1, and the periodic backups with it, so a failure is only
# logged (the per-iteration sweep tries again before the next dump).
sweep() {
    what="$1"
    shift
    sweep_rc=0
    find "$DIR" -maxdepth 1 -type f \( "$@" \) -exec rm -f {} + || sweep_rc=$?
    [ "$sweep_rc" = 0 ] || log "warning: temp sweep failed ($what, find exit $sweep_rc); backups go on"
}

# Temp files of a manual backup (`once`, scripts/backup.sh) killed mid-way.
# They may belong to a backup running right now in a one-off container, so
# only those older than a day go. Called on every iteration of the loop
# (before each dump), not only at startup: a long-running service would
# otherwise keep them until its next restart. `-mtime +0` means "at least
# 24 h old": find counts the age in whole days, discarding the remainder,
# and +0 is "more than 0 whole days".
sweep_manual_tmp() {
    sweep "manual temp files" -name '.nexo-manual-*.dump.tmp' -mtime +0 -o -name '.nexo-manual-*.dump.tmp.err' -mtime +0
}

loop() {
    positive_int NEXO_BACKUP_INTERVAL "$INTERVAL"
    positive_int NEXO_BACKUP_RETRY "$RETRY"
    log "periodic backups every ${INTERVAL}s into $DIR, keeping the newest $KEEP"
    # Temp files of a periodic dump killed mid-way (SIGKILL, crash), whatever
    # their age: only this loop writes them, and it is starting.
    sweep "periodic temp files" -name '.nexo-auto-*.dump.tmp' -o -name '.nexo-auto-*.dump.tmp.err'
    while :; do
        sweep_manual_tmp
        # Schedule from the newest periodic backup, so restarts and redeploys
        # neither skip a backup nor take an extra one.
        last="$(names auto | head -n 1)"
        if [ -n "$last" ]; then
            wait=$(($(stat -c %Y "$DIR/$last") + INTERVAL - $(date +%s)))
            if [ "$wait" -gt 0 ]; then
                interruptible sleep "$wait"
                continue
            fi
        fi
        if ! backup auto >/dev/null; then
            delay="$RETRY"
            [ "$INTERVAL" -lt "$delay" ] && delay="$INTERVAL"
            log "retrying in ${delay}s"
            interruptible sleep "$delay"
        fi
    done
}

# Healthcheck of the backup service: fails when the periodic backups stopped
# succeeding (database down, disk full, wrong password...) for about two
# intervals, or when there is none yet and none being written. Prints one
# line for `docker inspect`.
check_fresh() {
    positive_int NEXO_BACKUP_INTERVAL "$INTERVAL"
    limit=$((2 * INTERVAL))
    last="$(names auto | head -n 1)"
    if [ -z "$last" ]; then
        for t in "$DIR"/.nexo-auto-*.dump.tmp; do
            [ -f "$t" ] && { echo "first periodic backup in progress"; return 0; }
        done
        echo "no periodic backup yet in $DIR"
        return 1
    fi
    age=$(($(date +%s) - $(stat -c %Y "$DIR/$last")))
    if [ "$age" -gt "$limit" ]; then
        echo "stale: newest periodic backup $last is ${age}s old (limit ${limit}s = 2 x NEXO_BACKUP_INTERVAL)"
        return 1
    fi
    echo "ok: newest periodic backup $last is ${age}s old (limit ${limit}s)"
}

# Resolve SOURCE to a readable file path; "-" is copied from stdin first.
source_file() {
    case "$1" in
        -)
            src="/tmp/nexo-restore.dump"
            cat >"$src"
            [ -s "$src" ] || die "empty dump on stdin"
            ;;
        .* | */* | '') die "invalid backup name '$1' (expected a file name from 'list')" ;;
        *)
            src="$DIR/$1"
            [ -f "$src" ] || die "no backup named '$1' in $DIR (see 'list')"
            ;;
    esac
    pg_restore --list "$src" >/dev/null 2>&1 || die "${src#"$DIR"/} is not a valid pg_dump custom-format archive"
    echo "$src"
}

describe() {
    pg_restore --list "$1" | sed -n -e 's/^;[[:space:]]*\(Archive created at .*\)/\1/p' -e 's/^;[[:space:]]*\(dbname: .*\)/\1/p'
    echo "entries: $(pg_restore --list "$1" | grep -cv '^;')"
}

# NEXO_RESTORE_KEEP: the name the current database gets (scripts/restore.sh
# chooses it, so after an interruption it can tell whether the swap happened).
restore() {
    src="$(source_file "$1")"
    target="$PGDATABASE"
    case "$target" in *'"'*) die "unsupported database name" ;; esac
    tmpdb="${target}_restore"
    old_db="${NEXO_RESTORE_KEEP:-${target}_pre_restore_$(date -u +%Y%m%d%H%M%S)}"
    admin() { PGOPTIONS="${PGOPTIONS:-} -c client_min_messages=warning" psql -X -q -v ON_ERROR_STOP=1 -d postgres "$@"; }

    exists="$(admin -At -v db="$old_db" <<'SQL'
SELECT count(*) FROM pg_database WHERE datname = :'db';
SQL
)"
    [ "$exists" = 0 ] || die "a database named $old_db already exists; $target was not touched"

    # A leftover $tmpdb (an earlier restore interrupted) is dropped here.
    log "restoring into fresh database $tmpdb"
    admin -v db="$tmpdb" <<'SQL'
DROP DATABASE IF EXISTS :"db" WITH (FORCE);
CREATE DATABASE :"db";
SQL
    if ! interruptible pg_restore --exit-on-error --single-transaction --no-owner --no-privileges -d "$tmpdb" "$src"; then
        admin -v db="$tmpdb" <<'SQL'
DROP DATABASE IF EXISTS :"db" WITH (FORCE);
SQL
        die "pg_restore failed; $target was not touched"
    fi

    tables="$(psql -X -At -d "$tmpdb" -c "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'public'")"
    migration="$(psql -X -At -d "$tmpdb" -c "SELECT coalesce(max(version)::text, 'none') FROM _sqlx_migrations" 2>/dev/null || echo none)"
    case "$tables" in '' | 0 | *[!0-9]*) tables=0 ;; esac
    if [ "$tables" = 0 ] || [ "$migration" = none ]; then
        admin -v db="$tmpdb" <<'SQL'
DROP DATABASE IF EXISTS :"db" WITH (FORCE);
SQL
        die "restored database looks empty ($tables tables, migration $migration); $target was not touched"
    fi
    log "verified $tmpdb: $tables tables, latest migration $migration"

    # Swap: the current database is kept (renamed), not dropped. Run in the
    # foreground on purpose: a signal waits until it has committed or failed.
    admin -v target="$target" -v tmpdb="$tmpdb" -v old_db="$old_db" <<'SQL'
SELECT count(pg_terminate_backend(pid)) AS closed_connections
  FROM pg_stat_activity
 WHERE datname IN (:'target', :'tmpdb') AND pid <> pg_backend_pid() \gset
BEGIN;
ALTER DATABASE :"target" RENAME TO :"old_db";
ALTER DATABASE :"tmpdb" RENAME TO :"target";
COMMIT;
SQL
    from="$1"
    [ "$from" = - ] && from="the dump from stdin"
    log "restored $from into $target; previous database kept as $old_db (drop it once the restore is confirmed)"
    echo "$old_db"
}

mkdir -p "$DIR"
positive_int NEXO_BACKUP_KEEP "$KEEP"
cmd="${1:-loop}"
[ $# -gt 0 ] && shift
case "$cmd" in
    loop) loop ;;
    once)
        label="${1:-}"
        case "$label" in
            *[!A-Za-z0-9._-]*) die "label may only contain letters, digits, '.', '_' and '-'" ;;
        esac
        backup manual "$label"
        ;;
    check-fresh) check_fresh ;;
    list)
        names | while read -r f; do
            echo "$f $(wc -c <"$DIR/$f" | tr -d ' ') bytes"
        done
        ;;
    check)
        src="$(source_file "${1:?usage: check SOURCE}")"
        describe "$src"
        ;;
    fetch)
        src="$(source_file "${1:?usage: fetch NAME}")"
        cat "$src"
        ;;
    restore) restore "${1:?usage: restore SOURCE}" ;;
    *) die "unknown command '$cmd' (loop | once [LABEL] | list | check-fresh | check SOURCE | fetch NAME | restore SOURCE)" ;;
esac
