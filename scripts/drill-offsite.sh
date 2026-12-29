#!/usr/bin/env bash
# Restore drill of the off-host backups, with the real tools against a
# throwaway stack: seeded database -> periodic backup -> encrypted copy in an
# S3 bucket -> the whole stack and its volumes destroyed -> download ->
# decrypt -> scripts/restore.sh -> same data (row count and checksum of every
# table).
#
#   bash scripts/drill-offsite.sh    exit 0 if every check passes, 1 otherwise
#
# Needs Docker with compose and network access to pull the images. It uses
# docker-compose.prod.yml itself, with its own project names (nexo-p5-*-PID),
# tmpfs volumes, no published ports, keys generated for the run and the
# schema of migrations/; everything is removed on exit but the public images
# it pulled. A run killed outright (SIGKILL) cannot do that, so each run first
# removes what earlier ones left whose process (the PID in the names) is gone;
# one still running is never touched. Two things are not the real ones: the `app` service is a
# placeholder (no Nexo image is built; what is tested is the data), and the
# bucket is a local S3 server.

set -euo pipefail
umask 077

root="$(cd "$(dirname "$0")/.." && pwd)"
id="$$"
stack="nexo-p5-drill-$id"
s3="nexo-p5-s3-$id"
work="$(mktemp -d "${TMPDIR:-/tmp}/nexo-p5-drill.$id.XXXXXX")"

# Settings of the stack, all for this run only.
POSTGRES_PASSWORD="$(openssl rand -hex 16)"
NEXO_OFFSITE_SECRET_ACCESS_KEY="$(openssl rand -hex 16)"
export POSTGRES_PASSWORD NEXO_OFFSITE_SECRET_ACCESS_KEY
export POSTGRES_USER=nexo POSTGRES_DB=nexo NEXO_IMAGE=postgres NEXO_TAG=17-alpine
export NEXO_BACKUP_DIR=nexo_prod_backups NEXO_BACKUP_INTERVAL=86400 NEXO_BACKUP_KEEP=7
export NEXO_OFFSITE_ENDPOINT=http://s3:7070 NEXO_OFFSITE_BUCKET=drill NEXO_OFFSITE_PREFIX=nexo
export NEXO_OFFSITE_REGION=us-east-1 NEXO_OFFSITE_ACCESS_KEY_ID=drill
export NEXO_OFFSITE_KEEP_DAILY=2 NEXO_OFFSITE_KEEP_WEEKLY=2 NEXO_OFFSITE_RECIPIENT=
unset COMPOSE_PROFILES COMPOSE_FILE

file="$work/stack.yml"
dc() { docker compose -p "$stack" -f "$file" "$@"; }
s3dc() { docker compose -p "$s3" -f "$work/s3.yml" "$@"; }
backup_sh() { NEXO_COMPOSE_FILE="$file" COMPOSE_PROJECT_NAME="$stack" sh "$root/scripts/backup.sh" "$@"; }

say() { echo "== $*"; }
passed=0
ok() { passed=$((passed + 1)); echo "ok   $*"; : >"$work/out"; }
fail() {
    echo "FAIL $*"
    if [ -s "$work/out" ]; then sed 's/^/     /' "$work/out"; fi
    exit 1
}
# shellcheck disable=SC2329 # called by the trap
cleanup() {
    status=$?
    set +e
    say "cleanup"
    [ ! -f "$file" ] || dc --profile offsite down -v --rmi local --remove-orphans >"$work/down.log" 2>&1 || cat "$work/down.log"
    [ ! -f "$work/s3.yml" ] || s3dc down -v --remove-orphans >"$work/down.log" 2>&1 || cat "$work/down.log"
    rm -rf "$work"
    [ "$status" = 0 ] && echo "$passed passed, 0 failed" || echo "drill failed after $passed passed (exit $status)"
    exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP

# What runs of this script left behind, by its exact names: one PID per line.
leftover_pids() {
    {
        docker ps -a --format '{{.Label "com.docker.compose.project"}}'
        docker volume ls --format '{{.Label "com.docker.compose.project"}}'
        docker network ls --format '{{.Label "com.docker.compose.project"}}'
        docker images --format '{{.Repository}}' | sed -n 's/-offsite$//p'
        for d in "${TMPDIR:-/tmp}"/nexo-p5-drill.*.*; do
            if [ -O "$d" ]; then echo "${d##*/}" | sed -E 's/^nexo-p5-drill\.([0-9]+)\..*/nexo-p5-drill-\1/'; fi
        done
    } | sed -n -E 's/^nexo-p5-(drill|s3)-([0-9]+)$/\2/p' | sort -u
}
# remove_all COMMAND...: run COMMAND on each line of stdin.
remove_all() {
    while read -r item; do "$@" "$item" >/dev/null || echo "     could not remove $item"; done
}
for pid in $(leftover_pids); do
    # A PID in use, even by something else, counts as a live run.
    if [ "$pid" = "$id" ] || ps -p "$pid" >/dev/null 2>&1; then continue; fi
    say "removing what the dead run $pid left"
    for project in "nexo-p5-drill-$pid" "nexo-p5-s3-$pid"; do
        # -v: the postgres image declares a volume, which gets no name.
        docker ps -aq --filter "label=com.docker.compose.project=$project" | remove_all docker rm -f -v
    done
    for project in "nexo-p5-drill-$pid" "nexo-p5-s3-$pid"; do
        docker volume ls -q --filter "label=com.docker.compose.project=$project" | remove_all docker volume rm
        docker network ls -q --filter "label=com.docker.compose.project=$project" | remove_all docker network rm
    done
    # By name: the same image may carry the name of a live run too.
    docker images --format '{{.Repository}}:{{.Tag}}' "nexo-p5-drill-$pid-offsite" | remove_all docker rmi
    for d in "${TMPDIR:-/tmp}/nexo-p5-drill.$pid".*; do
        if [ -O "$d" ]; then rm -rf "$d"; fi
    done
done

# --- the stack and the bucket ------------------------------------------------

# The production file plus: tmpfs volumes, the placeholder app (restore.sh
# waits for it to be healthy and runs `/app/nexo healthcheck`), and the
# bucket's network as the only one: a one-off container on two networks now
# and then could not resolve names of the second. Merged into one file, which is what the scripts take.
cat >"$work/override.yml" <<EOF
services:
  app:
    build: !reset null
    ports: !reset []
    entrypoint: ["/bin/sh", "-c", "mkdir -p /app && echo '#!/bin/true' >/app/nexo && chmod +x /app/nexo && exec sleep 2147483647"]
    healthcheck: {interval: 1s}
networks:
  default: {name: $s3, external: true}
volumes:
  nexo_prod_pgdata: {driver_opts: {type: tmpfs, device: tmpfs}}
  nexo_prod_backups: {driver_opts: {type: tmpfs, device: tmpfs}}
EOF
merge_config() {
    docker compose -p "$stack" -f "$root/docker-compose.prod.yml" -f "$work/override.yml" --profile offsite config >"$file"
}

# Versity S3 Gateway: open source, and not rclone, so both ends of the upload
# are different programs. A bucket is a directory, an object a file.
cat >"$work/s3.yml" <<EOF
services:
  s3:
    image: versity/versitygw:v1.12.0
    entrypoint: ["/bin/sh", "-c", "mkdir -p /data/drill && exec versitygw --port :7070 posix /data"]
    environment: {ROOT_ACCESS_KEY: drill, ROOT_SECRET_KEY: $NEXO_OFFSITE_SECRET_ACCESS_KEY}
    tmpfs: [/data]
networks:
  default: {name: $s3}
EOF
bucket() { s3dc exec -T s3 sh -c "cd /data/drill && $1"; }
bucket_ls() { bucket 'mkdir -p nexo && ls nexo' | tr '\n' ' '; }
local_ls() { backup_sh --list | cut -d' ' -f1 | tr '\n' ' '; }
psql_db() { dc exec -T db psql -X -q -At -v ON_ERROR_STOP=1 -U nexo -d nexo; }

# TABLE|ROWS|CHECKSUM of every table of the database.
fingerprint() {
    psql_db <<'SQL'
SELECT format('SELECT %L, count(*), md5(coalesce(string_agg(t::text, E''\n'' ORDER BY t::text), '''')) FROM %I t', tablename, tablename)
  FROM pg_tables WHERE schemaname = 'public' ORDER BY tablename \gexec
SQL
}

# wait_until SECONDS WHAT COMMAND...
wait_until() {
    limit=$((SECONDS + $1))
    what="$2"
    shift 2
    until "$@"; do
        [ "$SECONDS" -lt "$limit" ] || fail "timed out waiting for $what"
        sleep 1
    done
}

say "stack $stack, bucket $s3, keys"
s3dc up -d --quiet-pull
merge_config
dc build -q offsite
# As the operator would, outside the server; here with the image just built.
for key in operator stranger; do
    dc run --rm --no-deps -T --entrypoint age-keygen offsite >"$work/$key.txt" 2>/dev/null
done
NEXO_OFFSITE_RECIPIENT="$(sed -n 's/^# public key: //p' "$work/operator.txt")"
merge_config

say "database: the schema of migrations/ and 2000 people"
dc up -d --wait --quiet-pull db
cat "$root"/migrations/*.sql | psql_db >"$work/out" 2>&1 || fail "migrations"
{
    echo 'CREATE TABLE _sqlx_migrations (version bigint PRIMARY KEY);'
    for m in "$root"/migrations/*.sql; do
        m="${m##*/}"
        echo "INSERT INTO _sqlx_migrations VALUES (${m%%_*}::bigint);"
    done
    cat <<'SQL'
CREATE TABLE drill_people AS
  SELECT n AS id, 'Persona Ñandú ' || n AS name, md5(random()::text) AS secret, now() - n * interval '1 hour' AS since
    FROM generate_series(1, 2000) n;
SQL
} | psql_db >"$work/out" 2>&1 || fail "seed"
fingerprint >"$work/before"
grep -q '^drill_people|2000|' "$work/before" || fail "seed: no 2000 people"
echo "     $(wc -l <"$work/before" | tr -d ' ') tables, $(awk -F'|' '{ n += $2 } END { print n }' "$work/before") rows, fingerprint $(openssl md5 <"$work/before" | sed 's/.* //')"

say "local backup"
dc up -d backup
has_backup() { [ -n "$(local_ls)" ]; }
wait_until 30 "the first periodic backup" has_backup
name="$(local_ls | tr -d ' ')"
ok "periodic backup taken: $name"

say "upload refused (wrong credentials)"
if dc run --rm --no-deps -T -e NEXO_OFFSITE_SECRET_ACCESS_KEY=wrong offsite offsite-sync >"$work/out" 2>&1; then
    fail "a refused upload exits 0"
fi
grep -q 'nexo-backup: FAILED' "$work/out" || fail "a refused upload is not logged as FAILED"
if [ "$(local_ls)" != "$name " ] || [ -n "$(bucket_ls)" ]; then fail "a refused upload changed something"; fi
ok "exit 1, local backup intact, bucket empty; log: $(grep -m1 FAILED "$work/out" | cut -c1-150)"

say "encrypted copy, by the offsite service (keeping 2 daily, 2 weekly)"
# Older copies: two days of one week, three of the next; and a foreign file.
# shellcheck disable=SC2016 # $d is for the shell in the container
bucket 'cd nexo && for d in 20200107 20200108 20200113 20200114 20200115; do echo old >nexo-auto-${d}T000000Z.dump.age; done; echo mine >notes.txt
    echo cut >nexo-auto-20200115T000000Z.dump.age.0123456789abcdef.part; touch -t 202001160000 *.part'
dc up -d offsite
pruned() { dc logs offsite 2>&1 | grep -q 'off-host: uploaded 1, pruned 4'; }
wait_until 60 "the offsite service to upload and prune" pruned
[ "$(bucket_ls)" = "nexo-auto-20200115T000000Z.dump.age $name.age notes.txt " ] || fail "bucket after pruning: $(bucket_ls)"
ok "uploaded $name.age; pruned 4 old copies, removed an old unfinished upload, kept the newest old one and a foreign file"
dc exec -T offsite sh /usr/local/bin/nexo-backup offsite-check-fresh >"$work/out" 2>&1 || fail "the offsite healthcheck fails after a good pass"
ok "offsite healthcheck: $(cat "$work/out")"
[ "$(bucket "head -c 21 nexo/$name.age")" = age-encryption.org/v1 ] || fail "the object is not an age file"
if bucket "grep -c -a -e PGDMP -e drill_people nexo/$name.age" >"$work/out"; then fail "the object holds readable data"; fi
ok "the object is an age file with nothing readable from the dump"
dc logs offsite backup >"$work/logs" 2>&1
if grep -qF -e "$NEXO_OFFSITE_SECRET_ACCESS_KEY" -e "$POSTGRES_PASSWORD" "$work/logs"; then fail "a secret is in the logs"; fi
ok "no secret in the logs"

say "four overlapping passes over a new backup"
dc stop offsite >"$work/out" 2>&1
manual="$(backup_sh drill 2>"$work/out")" || fail "manual backup"
# The even ones with a storage of their own (no shared lock), like another server:
# there the .part names are the only protection.
cd "$work"
mkdir overlap
dc exec -T backup cat "/backups/$manual" >"overlap/$manual"
pids=
for n in 1 2 3 4; do
    if [ $((n % 2)) = 1 ]; then
        backup_sh --offsite-sync >"overlap/$n.log" 2>&1 &
    else
        # shellcheck disable=SC2016 # $1 is for the shell in the container
        dc run --rm --no-deps -T --entrypoint sh offsite -c \
            'mkdir /tmp/own && cat >"/tmp/own/$1" && NEXO_BACKUP_STORAGE=/tmp/own exec sh /usr/local/bin/nexo-backup offsite-sync' \
            sh "$manual" <"overlap/$manual" >"overlap/$n.log" 2>&1 &
    fi
    pids="$pids $!"
done
for pid in $pids; do wait "$pid" || { cat overlap/*.log >"$work/out"; fail "an overlapping pass failed"; }; done
[ "$(bucket_ls)" = "nexo-auto-20200115T000000Z.dump.age $name.age $manual.age notes.txt " ] || fail "bucket after overlapping passes: $(bucket_ls)"
uploads="$(cat overlap/*.log | grep -c "ok off-host copy $manual.age")"
waited="$(cat overlap/*.log | grep -c 'waiting for another off-host pass' || true)"
backup_sh --offsite-fetch "$manual" operator.txt overlap/fetched.dump >"$work/out" 2>&1 || fail "fetching $manual"
cmp "overlap/$manual" overlap/fetched.dump || fail "the copy of $manual is not the backup"
ok "4 passes at once ($uploads uploaded it, $waited waited for the lock): one good copy of $manual, no .part left"

say "the server is lost: containers, database and local backups destroyed"
dc --profile offsite down -v >"$work/out" 2>&1 || fail "down -v"
[ -z "$(docker volume ls -q --filter "label=com.docker.compose.project=$stack")" ] || fail "volumes left"
dc up -d --wait db
[ -z "$(fingerprint)" ] || fail "the new database is not empty"
ok "new, empty database; no local backup"

say "restore from the bucket"
mkdir copy
backup_sh --offsite-list >"$work/out"
[ "$(head -n 2 "$work/out" | cut -d' ' -f1 | tr '\n' ' ')" = "$manual.age $name.age " ] || fail "--offsite-list does not start with the two backups"
ok "--offsite-list: $(sed -n 2p "$work/out")"
if backup_sh --offsite-fetch "$name.age" stranger.txt copy/ >"$work/out" 2>&1; then fail "another private key decrypts it"; fi
grep -q '^age: error: no identity matched' "$work/out" || fail "another private key: refused for another reason"
ok "another private key is refused: $(grep -m1 '^age: error' "$work/out")"
bucket "cd nexo && head -c 3000 $name.age >nexo-auto-20200101T000000Z.dump.age"
if backup_sh --offsite-fetch nexo-auto-20200101T000000Z.dump operator.txt copy/ >"$work/out" 2>&1; then fail "a truncated copy is accepted"; fi
grep -q '^age: error: failed to decrypt' "$work/out" || fail "a truncated copy: refused for another reason"
[ -z "$(ls -A copy)" ] || fail "a failed fetch left a file"
ok "a truncated copy is refused: $(grep -m1 '^age: error' "$work/out"); failed fetches leave no file"
bucket "cd nexo && cp $name.age nexo-auto-20300101T000000Z.dump.age"
backup_sh --offsite-fetch nexo-auto-20300101T000000Z.dump operator.txt renamed.dump >"$work/out" 2>&1 || fail "--offsite-fetch"
grep -q 'warning: this dump was not made when its name says' "$work/out" || fail "no warning for a copy under another name"
ok "a copy put under another name is flagged: $(grep -E '^(Archive created|Name says)' "$work/out" | tr '\n' ' ')"
backup_sh --offsite-fetch "$name.age" operator.txt copy/ >"$work/out" 2>&1 || fail "--offsite-fetch"
if grep -q 'warning:' "$work/out"; then fail "a warning for a good copy"; fi
[ -n "$(find "copy/$name" -perm 600)" ] || fail "the decrypted copy is not mode 600"
ok "downloaded, decrypted and validated: $(wc -c <"copy/$name" | tr -d ' ') bytes, mode 600"
NEXO_COMPOSE_FILE="$file" COMPOSE_PROJECT_NAME="$stack" sh "$root/scripts/restore.sh" --yes "copy/$name" >"$work/out" 2>&1 ||
    fail "restore.sh"
grep -E 'verified|done:' "$work/out" | sed 's/^/     /'
fingerprint >"$work/after"
diff "$work/before" "$work/after" >"$work/out" || fail "the restored data differs"
ok "same rows and checksum in all $(wc -l <"$work/after" | tr -d ' ') tables, fingerprint $(openssl md5 <"$work/after" | sed 's/.* //')"
