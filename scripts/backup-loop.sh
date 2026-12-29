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
#   nexo-backup check SOURCE [NAME]
#                               validate a dump without touching the database;
#                               warn if it was not made when NAME says
#   nexo-backup fetch NAME      write a stored backup to stdout (copy off host)
#   nexo-backup restore SOURCE  restore SOURCE into a fresh database and swap
#                               it in place of $PGDATABASE (scripts/restore.sh
#                               calls it with the app stopped)
#
# In the `offsite` service (scripts/offsite.Dockerfile: age and rclone), which
# sees the backup storage read-only and has no database password:
#
#   nexo-backup offsite-loop    keep encrypted copies of the stored backups in
#                               an S3-compatible bucket (the service's command)
#   nexo-backup offsite-sync    one pass now; exit 1 if any copy failed
#   nexo-backup offsite-check-fresh
#                               exit 0 while offsite-loop's last good pass or
#                               verified upload is younger than 6 x NEXO_OFFSITE_POLL; the
#                               service's healthcheck
#   nexo-backup offsite-list    copies in the bucket, newest first
#   nexo-backup offsite-fetch NAME
#                               a copy, decrypted, on stdout; the private key
#                               (age identity file) on stdin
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
# NEXO_OFFSITE_*: see docker-compose.prod.yml and the README; besides those,
# NEXO_OFFSITE_POLL (seconds between passes of offsite-loop, default 300).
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

# awk: days since 1970-01-01 of a YYYYMMDD date (`date -d` is not portable).
AWK_DAYS='
    function days_of(ymd,    y, m, d, era, yoe, doy) {
        y = substr(ymd, 1, 4) + 0; m = substr(ymd, 5, 2) + 0; d = substr(ymd, 7, 2) + 0
        if (m <= 2) { y--; m += 12 }
        era = int(y / 400); yoe = y - era * 400
        doy = int((153 * (m - 3) + 2) / 5) + d - 1
        return era * 146097 + yoe * 365 + int(yoe / 4) - int(yoe / 100) + doy - 719468
    }'

# compare_time NAME: `describe` output on stdin; prints the creation time in
# NAME and warns when the dump's own differs by more than 5 minutes. Off-host,
# a copy that decrypts is intact, but anyone who can write to the bucket could
# have put it under another name. Both times are UTC (backup() and the server
# image).
compare_time() {
    created="$(sed -n 's/^Archive created at \([0-9: -]*\) UTC$/\1/p' | tr -cd '0-9')"
    named="$(echo "$1" | sed -E 's/^nexo-[a-z]+-([0-9]{8})T([0-9]{6})Z.*/\1\2/')"
    echo "Name says $(echo "$named" | sed -E 's/(....)(..)(..)(..)(..)(..)/\1-\2-\3 \4:\5:\6/') UTC"
    # Prints the difference in seconds; nothing if a time is not readable.
    apart="$(echo "$created $named" | awk "$AWK_DAYS"'
        function secs(t) { return days_of(t) * 86400 + substr(t, 9, 2) * 3600 + substr(t, 11, 2) * 60 + substr(t, 13, 2) }
        length($1) == 14 && length($2) == 14 { s = secs($1) - secs($2); printf "%d", (s < 0 ? -s : s) }')"
    if [ -z "$apart" ] || [ "$apart" -gt 300 ]; then
        log "warning: this dump was not made when its name says (${apart:-?}s apart): it may be another backup under this name; do not restore it without knowing why"
    fi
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

# --- Off-host copies (the `offsite` service) --------------------------------

# offsite_config MODE: check the settings and hand them to rclone through its
# environment, never as arguments (`ps` shows those). MODE "upload" also
# needs the public key and the retention.
offsite_config() {
    missing=
    [ -n "${NEXO_OFFSITE_ENDPOINT:-}" ] || missing="$missing NEXO_OFFSITE_ENDPOINT"
    [ -n "${NEXO_OFFSITE_BUCKET:-}" ] || missing="$missing NEXO_OFFSITE_BUCKET"
    [ -n "${NEXO_OFFSITE_ACCESS_KEY_ID:-}" ] || missing="$missing NEXO_OFFSITE_ACCESS_KEY_ID"
    [ -n "${NEXO_OFFSITE_SECRET_ACCESS_KEY:-}" ] || missing="$missing NEXO_OFFSITE_SECRET_ACCESS_KEY"
    [ "$1" != upload ] || [ -n "${NEXO_OFFSITE_RECIPIENT:-}" ] || missing="$missing NEXO_OFFSITE_RECIPIENT"
    [ -z "$missing" ] || die "off-host copies are not configured; missing:$missing (README, \"Copias fuera del servidor\")"
    if [ "$1" = upload ]; then
        # Not echoed: it may be the private key, pasted here by mistake.
        case "$NEXO_OFFSITE_RECIPIENT" in
            age1*) ;;
            *) die "NEXO_OFFSITE_RECIPIENT must be an age public key (age1...); the private key never goes on the server" ;;
        esac
        # Its checksum is only checked by using it.
        age -r "$NEXO_OFFSITE_RECIPIENT" -o /dev/null </dev/null 2>/dev/null ||
            die "NEXO_OFFSITE_RECIPIENT is not a valid age public key (cut short or mistyped?); copy it again from the 'public key' line of the key file"
        KEEP_DAILY="${NEXO_OFFSITE_KEEP_DAILY:-7}"
        KEEP_WEEKLY="${NEXO_OFFSITE_KEEP_WEEKLY:-4}"
        POLL="${NEXO_OFFSITE_POLL:-300}"
        positive_int NEXO_OFFSITE_KEEP_DAILY "$KEEP_DAILY"
        positive_int NEXO_OFFSITE_KEEP_WEEKLY "$KEEP_WEEKLY"
        positive_int NEXO_OFFSITE_POLL "$POLL"
    fi
    prefix="${NEXO_OFFSITE_PREFIX:-nexo}"
    prefix="${prefix#/}"
    REMOTE="offsite:$NEXO_OFFSITE_BUCKET/${prefix%/}"
    export RCLONE_CONFIG=/dev/null RCLONE_CONFIG_OFFSITE_TYPE=s3 RCLONE_CONFIG_OFFSITE_PROVIDER=Other
    export RCLONE_CONFIG_OFFSITE_ENDPOINT="$NEXO_OFFSITE_ENDPOINT"
    export RCLONE_CONFIG_OFFSITE_REGION="${NEXO_OFFSITE_REGION:-us-east-1}"
    export RCLONE_CONFIG_OFFSITE_ACCESS_KEY_ID="$NEXO_OFFSITE_ACCESS_KEY_ID"
    export RCLONE_CONFIG_OFFSITE_SECRET_ACCESS_KEY="$NEXO_OFFSITE_SECRET_ACCESS_KEY"
    # Never try to create the bucket: the key may be limited to its objects.
    export RCLONE_CONFIG_OFFSITE_NO_CHECK_BUCKET=true
    # The default (10, each wait twice the last) keeps an unreachable bucket
    # out of the log for minutes; the next pass retries anyway.
    export RCLONE_LOW_LEVEL_RETRIES=3
    # Renewed by offsite-loop on progress, for its healthcheck.
    MARKER="${TMPDIR:-/tmp}/nexo-offsite-ok"
    # .part objects of failed uploads that could not be deleted either.
    LEFT="${TMPDIR:-/tmp}/nexo-offsite-left"
}

# Lists, ciphertext and tool errors; emptied first, a killed run may have left
# some. Removed on every exit, on_signal's included.
offsite_work() {
    work="${TMPDIR:-/tmp}/nexo-offsite"
    rm -rf "$work"
    mkdir "$work"
    trap 'rm -rf "$work"' EXIT
}

# offsite_failed WHAT: log a failure with what the tool said, on one line.
offsite_failed() {
    log "FAILED $1: $(tr '\n' ' ' <"$work/err")"
    return 1
}

# Our backups in the bucket, one "NAME.dump.age SIZE" per line, newest first,
# into $work/remote. Any other object is ignored, so it is never deleted; so
# is an upload that was not verified (NAME.dump.age.<random>.part).
offsite_ls() {
    interruptible rclone lsf --files-only --format ps --separator ' ' "$REMOTE" >"$work/lsf" 2>"$work/err" ||
        offsite_failed "listing the off-host copies" || return 1
    sed -n -E "/^$BACKUP_NAME\.age [0-9]+\$/p" "$work/lsf" | LC_ALL=C sort -r -t- -k3 >"$work/remote"
}
BACKUP_NAME='nexo-(auto|manual)-[0-9]{8}T[0-9]{6}Z(-[A-Za-z0-9._-]+)?\.dump'

# Retention: backup names on stdin, newest first; prints "keep NAME" or "drop
# NAME" for each. Periodic: the newest of each of the last KEEP_DAILY days and
# of the last KEEP_WEEKLY weeks (from Monday) that have one. Manual, apart:
# the newest KEEP_DAILY. The newest of each kind is therefore always kept.
retention() {
    awk -F- -v daily="$KEEP_DAILY" -v weekly="$KEEP_WEEKLY" "$AWK_DAYS"'
        function week(ymd) { return int((days_of(ymd) + 3) / 7) }
        $2 == "manual" { print (++manual <= daily ? "keep " : "drop ") $0; next }
        {
            keep = 0; day = substr($3, 1, 8); w = week(day)
            if (!(day in days) && ndays < daily) { days[day]; ndays++; keep = 1 }
            if (!(w in weeks) && nweeks < weekly) { weeks[w]; nweeks++; keep = 1 }
            print (keep ? "keep " : "drop ") $0
        }'
}

# Encrypt and upload one stored backup. The dump is encrypted to a file
# first, so an interrupted encryption never reaches the bucket. It is uploaded
# under a name of its own, compared there with what was sent (size, and
# checksum where the provider gives one), and only then copied, inside the
# bucket, to its final name, unless one is there already. So an object with a
# final name was always verified, and no pass ever deletes or replaces it:
# only its own .part. Each of these steps is atomic in S3 (an object appears
# complete or not at all).
offsite_upload() {
    start="$(date +%s)"
    # An earlier try of this backup left its .part behind: that goes first, or
    # every retry would add another. Known to be ours, so whatever its age.
    if [ -f "$LEFT" ]; then
        while read -r left; do
            case "$left" in "$1.age."*) ;; *) continue ;; esac
            grep -qF "$left " "$work/lsf" || continue
            interruptible rclone deletefile "$REMOTE/$left" 2>"$work/err" ||
                offsite_failed "removing the unfinished upload of an earlier try, not adding another: $left" || return 1
        done <"$LEFT"
    fi
    rm -rf "$work/up"
    mkdir "$work/up" || return 1
    random="$(od -An -N8 -tx1 /dev/urandom | tr -d ' \n')"
    part="$1.age.$random.part"
    interruptible age -r "$NEXO_OFFSITE_RECIPIENT" -o "$work/up/$part" "$DIR/$1" 2>"$work/err" ||
        offsite_failed "off-host copy $1.age" || return 1
    # --ignore-checksum: that check, after the second copy, deletes the final
    # object if another pass has just stored its own (encrypted anew, so
    # different).
    up_rc=0
    { interruptible rclone copyto "$work/up/$part" "$REMOTE/$part" &&
        interruptible rclone check --one-way "$work/up" "$REMOTE" &&
        interruptible rclone copyto --ignore-existing --ignore-checksum "$REMOTE/$part" "$REMOTE/$1.age"; } \
        >/dev/null 2>"$work/err" || { up_rc=1; offsite_failed "off-host copy $1.age" || true; }
    # Always, even if the upload failed: it may have been stored all the same.
    # If it was not, there is nothing to delete, and nothing to report.
    if ! interruptible rclone deletefile "$REMOTE/$part" 2>/dev/null; then
        if [ "$up_rc" = 0 ]; then log "warning: could not remove the temporary $part"; else echo "$part" >>"$LEFT"; fi
    fi
    [ "$up_rc" = 0 ] || return 1
    [ -z "$in_loop" ] || : >"$MARKER"
    log "ok off-host copy $1.age ($(wc -c <"$work/up/$part" | tr -d ' ') bytes, $(($(date +%s) - start))s, $REMOTE)"
    rm -rf "$work/up"
}

# Unfinished uploads of a pass that was killed or could not remove them; only
# those older than a day, a younger one may be in use by another server.
offsite_sweep() {
    grep -qE "^$BACKUP_NAME\.age\.[0-9a-f]+\.part " "$work/lsf" || return 0
    interruptible rclone delete --max-depth 1 --min-age 1d --include '/nexo-*.dump.age.*.part' "$REMOTE" 2>"$work/err" ||
        offsite_failed "removing old unfinished uploads" || return 1
    offsite_ls
}

# Remove old unfinished uploads (first: they may be what fills the bucket);
# upload the stored backups that retention keeps and the bucket lacks, newest
# first; only once all are there, delete the copies retention drops. The
# bucket itself is the record of what is done, so whatever failed is simply
# retried by the next call. Local backups are only read.
offsite_sync() {
    offsite_ls || return 1
    # A failure here does not hold back the uploads, only the final result.
    sweep_failed=
    offsite_sweep || sweep_failed=1
    sed 's/\.age .*//' "$work/remote" >"$work/have"
    { names "" | grep -E "^$BACKUP_NAME\$" || true; cat "$work/have"; } |
        LC_ALL=C sort -u | LC_ALL=C sort -r -t- -k3 | retention >"$work/plan" || return 1
    uploaded=0
    while read -r verdict name; do
        [ "$verdict" = keep ] || continue
        if grep -qxF "$name" "$work/have"; then continue; fi
        offsite_upload "$name" || return 1
        uploaded=$((uploaded + 1))
    done <"$work/plan"
    [ "$uploaded" = 0 ] || offsite_ls || return 1
    sed 's/\.age .*//' "$work/remote" | retention >"$work/plan" || return 1
    pruned=0
    while read -r verdict name; do
        [ "$verdict" = drop ] || continue
        interruptible rclone deletefile "$REMOTE/$name.age" 2>"$work/err" ||
            offsite_failed "pruning the off-host copy $name.age" || return 1
        pruned=$((pruned + 1))
    done <"$work/plan"
    [ "$uploaded$pruned" = 00 ] || log "off-host: uploaded $uploaded, pruned $pruned (keeping $KEEP_DAILY daily, $KEEP_WEEKLY weekly, $KEEP_DAILY manual)"
    [ -z "$sweep_failed" ]
}

# One pass at a time on this host: the service and `backup.sh --offsite-sync`
# run in different containers, so the lock is on what they share, the backup
# storage (its directory, which is mounted read-only). The kernel drops it
# when its holder ends, however it ends: there is no stale lock. It only
# avoids double work; offsite_upload is safe without it.
offsite_pass() {
    exec 9<"$DIR"
    if ! flock -n 9; then
        log "waiting for another off-host pass to finish"
        interruptible flock 9 || log "warning: could not lock $DIR; going on without the lock"
    fi
    pass_rc=0
    offsite_sync || pass_rc=1
    exec 9<&-
    return "$pass_rc"
}

in_loop= # set in offsite-loop: only its progress counts for the healthcheck
offsite_loop() {
    in_loop=1
    log "off-host copies to $REMOTE at $NEXO_OFFSITE_ENDPOINT, looking for new backups every ${POLL}s"
    while :; do
        if offsite_pass; then
            : >"$MARKER"
        else
            log "off-host copies are behind; retrying in ${POLL}s (local backups go on)"
        fi
        interruptible sleep "$POLL"
    done
}

# Healthcheck of the offsite service: fails when, for 6 x NEXO_OFFSITE_POLL
# (30 minutes), the loop has neither completed a pass nor stored a verified
# copy: key revoked, bucket full or unreachable, or one single upload taking
# longer than that. A long pass that keeps storing copies is healthy. With invalid settings
# offsite_config has already failed. Prints one line for `docker inspect`.
offsite_check_fresh() {
    limit=$((6 * POLL))
    [ -f "$MARKER" ] || { echo "no good pass yet, nor a verified upload; see the FAILED lines in the log"; return 1; }
    age=$(($(date +%s) - $(stat -c %Y "$MARKER")))
    if [ "$age" -gt "$limit" ]; then
        echo "stale: last good pass or verified upload ${age}s ago (limit ${limit}s = 6 x NEXO_OFFSITE_POLL); see the FAILED lines in the log"
        return 1
    fi
    echo "ok: last good pass or verified upload ${age}s ago (limit ${limit}s)"
}

# offsite_fetch NAME: the decrypted dump on stdout; the private key comes on
# stdin and is never written here. age authenticates the whole file: a wrong
# key, or a copy cut short or altered, is an error.
offsite_fetch() {
    echo "$1" | grep -qE "^$BACKUP_NAME\$" || die "invalid backup name (expected a name from 'offsite-list')"
    interruptible rclone copyto "$REMOTE/$1.age" "$work/in.age" 2>"$work/err" ||
        offsite_failed "downloading $1.age" || exit 1
    [ -f "$work/in.age" ] || die "no off-host copy named $1.age (see 'offsite-list')"
    age -d -i - "$work/in.age" || die "could not decrypt $1.age"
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
        src="$(source_file "${1:?usage: check SOURCE [NAME]}")"
        info="$(describe "$src")"
        echo "$info"
        [ -z "${2:-}" ] || echo "$info" | compare_time "$2"
        ;;
    fetch)
        src="$(source_file "${1:?usage: fetch NAME}")"
        cat "$src"
        ;;
    restore) restore "${1:?usage: restore SOURCE}" ;;
    offsite-loop) offsite_config upload; offsite_work; offsite_loop ;;
    offsite-sync) offsite_config upload; offsite_work; offsite_pass ;;
    offsite-check-fresh) offsite_config upload; offsite_check_fresh ;;
    offsite-list) offsite_config read; offsite_work; offsite_ls; sed 's/$/ bytes/' "$work/remote" ;;
    offsite-fetch) offsite_config read; offsite_work; offsite_fetch "${1:?usage: offsite-fetch NAME}" ;;
    *) die "unknown command '$cmd' (loop | once [LABEL] | list | check-fresh | check SOURCE | fetch NAME | restore SOURCE | offsite-loop | offsite-sync | offsite-check-fresh | offsite-list | offsite-fetch NAME)" ;;
esac
