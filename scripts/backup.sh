#!/bin/sh
# On-demand PostgreSQL backup of the production compose stack (release step
# "backup -> deploy", README "Release y rollback"). The dump runs in a
# one-off container of the `backup` service (same image, settings and
# storage as the periodic backups) and is kept as nexo-manual-<UTC>[-LABEL].dump.
#
#   scripts/backup.sh [LABEL]         back up now; prints the file name
#   scripts/backup.sh --list          stored backups, newest first
#   scripts/backup.sh --fetch NAME    write a stored backup to stdout
#                                     ((umask 077; rm -f NAME && scripts/backup.sh --fetch NAME > NAME))
#
# The rm -f matters: umask only applies to files being created, so an
# existing NAME would keep its old (maybe readable) mode.
#
# Needs the same environment as any compose command on the stack
# (POSTGRES_PASSWORD, NEXO_TAG, ...) and a running `db` service.
# NEXO_COMPOSE_FILE overrides the compose file; COMPOSE_PROJECT_NAME the
# project (default: the file's `name:`).

set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
file="${NEXO_COMPOSE_FILE:-$root/docker-compose.prod.yml}"

dc() { docker compose -f "$file" "$@"; }
run_backup() { dc run --rm --no-deps -T backup "$@"; }

usage() {
    sed -n 's/^#   //p' "$0" >&2
    exit 2
}

case "${1:-}" in
    -h | --help) usage ;;
    --list) run_backup list ;;
    --fetch)
        [ $# -eq 2 ] || usage
        if [ -t 1 ]; then
            echo "backup.sh: redirect stdout to a private file: (umask 077; rm -f $2 && $0 --fetch $2 > $2)" >&2
            exit 2
        fi
        run_backup fetch "$2"
        ;;
    -*) usage ;;
    *)
        [ $# -le 1 ] || usage
        name="$(run_backup once "${1:-}")"
        [ -n "$name" ] || { echo "backup.sh: backup failed" >&2; exit 1; }
        echo "$name"
        ;;
esac
