#!/bin/sh
# Nexo PostgreSQL backups. Runs inside the `backup` service of
# docker-compose.prod.yml (image postgres:17-alpine, mounted read-only at
# /usr/local/bin/nexo-backup); never on the host. See README ("Backups y
# restore").
#
#   nexo-backup loop            periodic backups (the service's command)
#   nexo-backup once [LABEL]    one backup now; prints its file name on stdout
#   nexo-backup list            backups in storage, newest first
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

set -eu
umask 077

DIR=/backups
INTERVAL="${NEXO_BACKUP_INTERVAL:-86400}"
KEEP="${NEXO_BACKUP_KEEP:-7}"
RETRY="${NEXO_BACKUP_RETRY:-300}"

log() { echo "nexo-backup: $*" >&2; }
die() { log "error: $*"; exit 1; }

positive_int() {
    case "$2" in
        '' | *[!0-9]* | 0*) die "$1 must be a positive integer, got '$2'" ;;
    esac
}

# Backups of a kind ("auto", "manual"; all without one), bare file names,
# newest first.
names() {
    for f in "$DIR"/nexo-"${1:+$1-}"*.dump; do
        [ -f "$f" ] && echo "${f##*/}"
    done | sort -r -t- -k3
}

# Keep the newest $KEEP backups of a kind, delete the rest. Only called after
# a successful backup, so failing backups never empty the storage.
prune() {
    pruned=0
    for old in $(names "$1" | tail -n "+$((KEEP + 1))"); do
        rm -f "$DIR/$old"
        pruned=$((pruned + 1))
    done
    echo "$pruned"
}

# One pg_dump -Fc into $DIR: written to a hidden temp file, validated with
# pg_restore --list and only then renamed, so a *.dump file is always complete.
backup() {
    kind="$1"
    label="${2:-}"
    stamp="$(date -u +%Y%m%dT%H%M%SZ)"
    name="nexo-$kind-$stamp${label:+-$label}.dump"
    tmp="$DIR/.$name.tmp"
    [ -e "$DIR/$name" ] && { log "FAILED $name: already exists (one backup per second)"; return 1; }
    start="$(date +%s)"
    if ! pg_dump -Fc -f "$tmp" 2>"$tmp.err" || ! pg_restore --list "$tmp" >/dev/null 2>>"$tmp.err"; then
        log "FAILED $name: $(tr '\n' ' ' <"$tmp.err")"
        rm -f "$tmp" "$tmp.err"
        return 1
    fi
    rm -f "$tmp.err"
    mv "$tmp" "$DIR/$name"
    size="$(wc -c <"$DIR/$name" | tr -d ' ')"
    pruned="$(prune "$kind")"
    log "ok $name ($size bytes, $(($(date +%s) - start))s, db $PGDATABASE@$PGHOST); kept newest $KEEP $kind, pruned $pruned"
    echo "$name"
}

loop() {
    positive_int NEXO_BACKUP_INTERVAL "$INTERVAL"
    positive_int NEXO_BACKUP_RETRY "$RETRY"
    log "periodic backups every ${INTERVAL}s into $DIR, keeping the newest $KEEP"
    # Temp files of a dump killed mid-way (container stopped): older than a day.
    find "$DIR" -maxdepth 1 -name '.nexo-*.dump.tmp*' -mtime +0 -exec rm -f {} \;
    while :; do
        # Schedule from the newest periodic backup, so restarts and redeploys
        # neither skip a backup nor take an extra one.
        last="$(names auto | head -n 1)"
        if [ -n "$last" ]; then
            wait=$(($(stat -c %Y "$DIR/$last") + INTERVAL - $(date +%s)))
            if [ "$wait" -gt 0 ]; then
                sleep "$wait"
                continue
            fi
        fi
        if ! backup auto >/dev/null; then
            delay="$RETRY"
            [ "$INTERVAL" -lt "$delay" ] && delay="$INTERVAL"
            log "retrying in ${delay}s"
            sleep "$delay"
        fi
    done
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
    pg_restore --list "$src" >/dev/null 2>&1 || die "${src#/backups/} is not a valid pg_dump custom-format archive"
    echo "$src"
}

describe() {
    pg_restore --list "$1" | sed -n -e 's/^;[[:space:]]*\(Archive created at .*\)/\1/p' -e 's/^;[[:space:]]*\(dbname: .*\)/\1/p'
    echo "entries: $(pg_restore --list "$1" | grep -cv '^;')"
}

restore() {
    src="$(source_file "$1")"
    target="$PGDATABASE"
    case "$target" in *'"'*) die "unsupported database name" ;; esac
    tmpdb="${target}_restore"
    keep="${target}_pre_restore_$(date -u +%Y%m%d%H%M%S)"
    admin() { PGOPTIONS="${PGOPTIONS:-} -c client_min_messages=warning" psql -X -q -v ON_ERROR_STOP=1 -d postgres "$@"; }

    log "restoring into fresh database $tmpdb"
    admin -v db="$tmpdb" <<'SQL'
DROP DATABASE IF EXISTS :"db" WITH (FORCE);
CREATE DATABASE :"db";
SQL
    if ! pg_restore --exit-on-error --single-transaction --no-owner --no-privileges -d "$tmpdb" "$src"; then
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

    # Swap: the current database is kept (renamed), not dropped.
    admin -v target="$target" -v tmpdb="$tmpdb" -v keep="$keep" <<'SQL'
SELECT count(pg_terminate_backend(pid)) AS closed_connections
  FROM pg_stat_activity
 WHERE datname IN (:'target', :'tmpdb') AND pid <> pg_backend_pid() \gset
BEGIN;
ALTER DATABASE :"target" RENAME TO :"keep";
ALTER DATABASE :"tmpdb" RENAME TO :"target";
COMMIT;
SQL
    from="$1"
    [ "$from" = - ] && from="the dump from stdin"
    log "restored $from into $target; previous database kept as $keep (drop it once the restore is confirmed)"
    echo "$keep"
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
    *) die "unknown command '$cmd' (loop | once [LABEL] | list | check SOURCE | fetch NAME | restore SOURCE)" ;;
esac
