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
# fails, the database is left untouched and the stopped containers are
# started again as they were.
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

# The backup service's one-off container: has the client tools, the libpq
# settings and the backup storage. PGOPTIONS blank lifts the read-only
# default that protects the database from the periodic backups.
in_backup() {
    if [ -n "$local_dump" ]; then
        dc run --rm --no-deps -T -e PGOPTIONS= backup "$@" - <"$local_dump"
    else
        dc run --rm --no-deps -T -e PGOPTIONS= backup "$@" "$dump"
    fi
}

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

say "checking $dump"
info="$(in_backup check)" || die "'$dump' is not a usable backup; nothing was changed"

project="${COMPOSE_PROJECT_NAME:-$(sed -n 's/^name:[[:space:]]*//p' "$file")}"
cat >&2 <<EOF
restore.sh: plan
  compose:   $file (project $project)
  dump:      $dump ($( [ -n "$local_dump" ] && echo "local file" || echo "backup storage"))
$(echo "$info" | sed 's/^/             /')
  database:  ${POSTGRES_DB:-nexo} (replaced; the current one is kept as ${POSTGRES_DB:-nexo}_pre_restore_<UTC>)
  1. stop:   ${running:-nothing running besides db}
  2. restore into a fresh database, verify it, swap it in
  3. start:  app (image ${NEXO_IMAGE:-nexo}:${NEXO_TAG:-?}) and backup; wait up to ${wait_s}s for app healthy
  Everything written after the backup is lost.
EOF
if [ -z "$yes" ]; then
    say "nothing done; re-run with --yes to restore"
    exit 2
fi

if [ -n "$running" ]; then
    say "stopping: $running"
    # shellcheck disable=SC2086 # service names, intentionally split
    dc stop $running
fi

if ! kept="$(in_backup restore)"; then
    if [ -n "$running" ]; then
        say "restore failed; starting the stopped containers again on the untouched database"
        # shellcheck disable=SC2086
        dc start $running || true
    fi
    die "restore failed; the database was not changed"
fi

say "starting app and backup"
dc up -d --no-deps app backup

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

say "done: app healthy (/healthz 200) on the restored database"
say "previous database kept as $kept; once the restore is confirmed, drop it:"
say "  docker compose -f $file exec db dropdb -U ${POSTGRES_USER:-nexo} $kept"
