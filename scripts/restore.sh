#!/bin/sh
# Restore a PostgreSQL backup into the production compose stack
# (README "Backups y restore"). Discards everything written after the backup.
#
#   scripts/restore.sh DUMP          show the plan and stop (changes nothing)
#   scripts/restore.sh --yes DUMP    restore
#
# DUMP is a stored backup name (scripts/backup.sh --list) or the path of a
# local pg_dump -Fc file. Steps: validate the dump; stop `app` and `backup`;
# restore into a fresh database and check it (tables, latest migration);
# swap it in place of $POSTGRES_DB, keeping the current database renamed as
# <db>_pre_restore_<UTC>; start `app` (image nexo:$NEXO_TAG) and `backup`
# again and wait until `app` is healthy (GET /healthz = 200). If the restore
# fails before the swap, the database is left untouched and the stopped
# containers are started again as they were. If it fails after the swap
# committed (e.g. the restore container lost on the way out), the database
# IS the restored one: the script says so and goes on starting `app` and
# `backup` (exit 0 once `app` is healthy). If it cannot tell whether the
# swap happened, `app` and `backup` stay stopped and it prints how to check
# and start them.
#
# Interrupted (Ctrl-C, SIGTERM, SIGHUP such as a dropped SSH session): the
# restore container is stopped and removed; before the swap, the stopped
# containers are started again on the untouched database (a leftover
# <db>_restore database may remain: the next restore drops it); after the
# swap nothing is rolled back, the script only reports the state and the
# command to start what is still stopped.
#
# Needs the same environment as any compose command on the stack
# (POSTGRES_PASSWORD, NEXO_TAG, ...) and a running `db` service. On a
# rollback, export the previous NEXO_TAG before running it: the app comes
# back with that tag. NEXO_COMPOSE_FILE overrides the compose file,
# COMPOSE_PROJECT_NAME the project, NEXO_RESTORE_WAIT the seconds to wait
# for a healthy app (default 180).

set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
file="${NEXO_COMPOSE_FILE:-$root/docker-compose.prod.yml}"
wait_s="${NEXO_RESTORE_WAIT:-180}"

dc() { docker compose -f "$file" "$@"; }
say() { echo "restore.sh: $*" >&2; }
die() { say "error: $*"; exit 1; }

# The backup service's one-off container, named $oneoff so an interruption
# can stop it: has the client tools, the libpq settings and the backup
# storage. PGOPTIONS blank lifts the read-only default that protects the
# database from the periodic backups. Always called in a subshell (`$(...)`
# or `&`): it execs, so `$!` is the compose process itself.
in_backup() {
    set -- run --rm --no-deps -T --name "$oneoff" -e PGOPTIONS= -e NEXO_RESTORE_KEEP="$kept" backup "$@"
    if [ -n "$local_dump" ]; then
        exec docker compose -f "$file" "$@" - <"$local_dump"
    else
        exec docker compose -f "$file" "$@" "$dump"
    fi
}

# Whether the swap happened, from the database itself: yes | no | unknown.
swap_state() {
    n="$(echo "SELECT count(*) FROM pg_database WHERE datname = :'k';" |
        dc exec -T db psql -X -At -U "${POSTGRES_USER:-nexo}" -d postgres -v k="$kept" 2>/dev/null)" || n=
    case "$n" in 1) echo yes ;; 0) echo no ;; *) echo unknown ;; esac
}

# Runs on every exit. phase: check (nothing changed yet) -> stopped (app and
# backup stopped, database maybe being restored) -> swapped -> finished.
phase=check
oneoff=
bg=
signal=
swap=     # swap_state, once known after a failed restore
on_exit() {
    status=$?
    set +e
    trap '' INT TERM HUP
    trap - EXIT
    [ -z "$signal" ] || say "interrupted by SIG$signal"
    if [ -n "$oneoff" ]; then
        # Stop the compose client first, so it cannot start the container
        # after this; then the container (its restore stops; a swap in
        # progress finishes first) and remove it if compose did not.
        [ -z "$bg" ] || kill "$bg" 2>/dev/null
        docker stop -t 30 "$oneoff" >/dev/null 2>&1 && say "restore container $oneoff stopped"
        [ -z "$bg" ] || wait "$bg" 2>/dev/null
        docker rm -f "$oneoff" >/dev/null 2>&1
    fi
    if [ "$phase" = stopped ]; then
        [ -n "$swap" ] || swap="$(swap_state)"
        case "$swap" in
            yes) phase=swapped ;;
            no)
                say "the database was not changed (a leftover ${db}_restore database may remain; the next restore drops it)"
                if [ -n "$running" ]; then
                    say "starting the stopped containers again: $running"
                    # shellcheck disable=SC2086 # service names, intentionally split
                    dc start $running || say "could not start them; run: docker compose -f $file start $running"
                fi
                ;;
            unknown)
                say "could not tell whether the database was swapped; $running stay stopped"
                say "a database named $kept means the dump WAS restored: docker compose -f $file exec db psql -U ${POSTGRES_USER:-nexo} -l"
                say "then start them: docker compose -f $file up -d --no-deps app backup"
                ;;
        esac
    fi
    if [ "$phase" = swapped ] && [ -n "$signal" ]; then
        say "the database WAS restored from $dump; previous database kept as $kept (nothing rolled back)"
        say "running now: $(dc ps --status running --services 2>/dev/null | tr '\n' ' ')"
        say "start what is missing and check it: docker compose -f $file up -d --no-deps app backup"
    fi
    exit "$status"
}
trap on_exit EXIT
trap 'signal=INT; exit 130' INT
trap 'signal=TERM; exit 143' TERM
trap 'signal=HUP; exit 129' HUP

usage() {
    sed -n 's/^#   //p' "$0" >&2
    exit 2
}

yes=
case "${1:-}" in
    --yes) yes=1; shift ;;
    -h | --help) usage ;;
esac
[ $# -eq 1 ] || usage
dump="$1"
case "$dump" in -*) usage ;; esac

local_dump=
if [ -f "$dump" ]; then
    local_dump="$dump"
elif [ -e "$dump" ]; then
    die "'$dump' is not a regular file"
fi

dc config --quiet || die "compose configuration is invalid (missing environment?)"
dc ps --status running --services | grep -qx db || die "the db service is not running"
running="$(dc ps --status running --services | grep -xE 'app|backup' | tr '\n' ' ')"

project="${COMPOSE_PROJECT_NAME:-$(sed -n 's/^name:[[:space:]]*//p' "$file")}"
db="${POSTGRES_DB:-nexo}"
kept="${db}_pre_restore_$(date -u +%Y%m%d%H%M%S)"

say "checking $dump"
oneoff="${project:-nexo}-restore-check-$$"
info="$(in_backup check)" || die "'$dump' is not a usable backup; nothing was changed"
oneoff=

cat >&2 <<EOF
restore.sh: plan
  compose:   $file (project $project)
  dump:      $dump ($( [ -n "$local_dump" ] && echo "local file" || echo "backup storage"))
$(echo "$info" | sed 's/^/             /')
  database:  $db (replaced; the current one is kept as $kept)
  1. stop:   ${running:-nothing running besides db}
  2. restore into a fresh database, verify it, swap it in
  3. start:  app (image ${NEXO_IMAGE:-nexo}:${NEXO_TAG:-?}) and backup; wait up to ${wait_s}s for app healthy
  Everything written after the backup is lost.
EOF
if [ -z "$yes" ]; then
    say "nothing done; re-run with --yes to restore"
    exit 2
fi

phase=stopped
if [ -n "$running" ]; then
    say "stopping: $running"
    # shellcheck disable=SC2086 # service names, intentionally split
    dc stop $running
fi

# In the background so a signal is handled at once (a trap waits for the
# foreground command); on_exit stops the container.
oneoff="${project:-nexo}-restore-$$"
say "restoring in container $oneoff (interrupting before the swap restarts: ${running:-nothing})"
in_backup restore >/dev/null &
bg=$!
rc=0
wait "$bg" || rc=$?
bg=
oneoff=
# A failure is checked against the database (swap_state). Swap done: the
# restore is, so carry on starting app and backup. Otherwise on_exit starts
# the stopped containers again (no) or leaves them stopped (unknown).
if [ "$rc" -ne 0 ]; then
    swap="$(swap_state)"
    [ "$swap" = yes ] || die "restore failed (exit $rc)"
    say "the restore container failed (exit $rc) after the swap had committed: the database WAS restored from $dump; previous database kept as $kept"
fi
phase=swapped

say "starting app and backup (image ${NEXO_IMAGE:-nexo}:${NEXO_TAG:-?})"
dc up -d --no-deps app backup ||
    die "could not start app and backup on the restored database (previous database kept as $kept); run: docker compose -f $file up -d --no-deps app backup"

cid="$(dc ps -q app)"
[ -n "$cid" ] || die "no app container after 'up'"
deadline=$(($(date +%s) + wait_s))
while :; do
    status="$(docker inspect -f '{{if .State.Health}}{{.State.Health.Status}}{{else}}none{{end}}' "$cid")"
    [ "$status" = healthy ] && break
    if [ "$status" = unhealthy ] || [ "$(date +%s)" -ge "$deadline" ]; then
        die "app is '$status' after the restore (dump restored, previous database kept as $kept); check 'docker compose logs app'"
    fi
    sleep 2
done
dc exec -T app /app/nexo healthcheck >/dev/null || die "app healthy but /healthz check failed"

phase=finished
say "done: app healthy (/healthz 200) on the restored database"
say "previous database kept as $kept; once the restore is confirmed, drop it:"
say "  docker compose -f $file exec db dropdb -U ${POSTGRES_USER:-nexo} $kept"
