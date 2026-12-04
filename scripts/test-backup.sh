#!/usr/bin/env bash
# Checks for scripts/backup-loop.sh, scripts/backup.sh and scripts/restore.sh
# without Docker or PostgreSQL: pg_dump, pg_restore, sleep and docker are
# stubs on PATH, and the backup storage is a temp directory
# (NEXO_BACKUP_STORAGE).
#
#   bash scripts/test-backup.sh      exit 0 if every check passes, 1 otherwise
#
# Covers backup-name and label validation, `list` ordering, retention,
# startup and per-iteration cleanup of temp files (a failing sweep does not
# stop the loop), SIGTERM during a dump and
# while sleeping, the freshness healthcheck (check-fresh), backup.sh --fetch
# (private atomic copy: new file, over an existing one, into a directory,
# failed/empty/interrupted fetch, name validation before any docker call,
# stdout with DEST '-', the note when stdout is piped without DEST), and restore.sh: plan only (exit 2),
# a failed restore before/after the swap or with the swap state unknown, and
# interruptions before/after the swap.
# The real-database path (pg_restore, swap, healthcheck) is covered by the
# drill in the README, not here.

set -u

root="$(cd "$(dirname "$0")/.." && pwd)"
LOOP="${NEXO_TEST_BACKUP_LOOP:-$root/scripts/backup-loop.sh}"
RESTORE="${NEXO_TEST_RESTORE:-$root/scripts/restore.sh}"
BACKUP="${NEXO_TEST_BACKUP:-$root/scripts/backup.sh}"

work="$(mktemp -d "${TMPDIR:-/tmp}/nexo-test-backup.XXXXXX")"
stubs="$work/stubs"
state="$work/state"
mkdir -p "$stubs" "$state"

cleanup() {
    for f in "$state"/*.pid; do
        [ -f "$f" ] || continue
        while read -r p; do kill "$p" 2>/dev/null; done <"$f"
    done
    rm -rf "$work"
}
trap cleanup EXIT

passed=0
failed=0
ok() { passed=$((passed + 1)); echo "ok   $1"; }
ko() {
    failed=$((failed + 1))
    echo "FAIL $1"
    shift
    for line in "$@"; do echo "     $line"; done
}
# check DESCRIPTION COMMAND...: passes when COMMAND succeeds.
check() {
    desc="$1"
    shift
    if "$@"; then ok "$desc"; else ko "$desc" "stderr: $(tr '\n' '|' <"$work/err" 2>/dev/null)"; fi
}
contains() { grep -qF -- "$2" "$1"; }
alive() { kill -0 "$1" 2>/dev/null; }
# wait_for SECONDS COMMAND...: poll until COMMAND succeeds.
wait_for() {
    n=$(($1 * 10))
    shift
    while [ "$n" -gt 0 ]; do
        "$@" && return 0
        sleep 0.1
        n=$((n - 1))
    done
    return 1
}
any_pid_alive() {
    [ -f "$1" ] || return 1
    while read -r p; do alive "$p" && return 0; done <"$1"
    return 1
}
# run_bounded SECONDS COMMAND...: COMMAND in the background, killed (KILL)
# after SECONDS; $status is its exit status, or "timeout". Keeps a broken
# script from hanging the suite.
run_bounded() {
    rb_secs=$1
    shift
    "$@" &
    rb_pid=$!
    if wait_for "$rb_secs" eval '! alive '"$rb_pid"; then
        wait "$rb_pid"
        status=$?
    else
        kill -KILL "$rb_pid" 2>/dev/null
        wait "$rb_pid" 2>/dev/null
        status=timeout
    fi
}

# --- stubs -----------------------------------------------------------------

real_sleep="$(command -v sleep)"

# pg_dump: writes a fake archive to -f FILE. STUB_DUMP_FAIL fails like a
# refused connection; STUB_DUMP_SLEEP leaves a partial file and hangs.
cat >"$stubs/pg_dump" <<EOF
#!/bin/sh
echo "\$\$" >>"$state/pg_dump.pid"
out=
while [ \$# -gt 0 ]; do
    case "\$1" in -f) out="\$2"; shift ;; esac
    shift
done
if [ -n "\${STUB_DUMP_FAIL:-}" ]; then
    echo "stub pg_dump: connection refused" >&2
    exit 1
fi
if [ -n "\${STUB_DUMP_SLEEP:-}" ]; then
    printf 'PGDMP partial' >"\$out"
    exec "$real_sleep" "\$STUB_DUMP_SLEEP"
fi
printf 'PGDMP stub archive\n' >"\$out"
EOF

# pg_restore --list FILE: valid when FILE starts with PGDMP.
cat >"$stubs/pg_restore" <<'EOF'
#!/bin/sh
[ "$1" = --list ] || exit 1
[ "$(head -c 5 "$2" 2>/dev/null)" = PGDMP ] || { echo "stub pg_restore: not an archive" >&2; exit 1; }
printf '; Archive created at 2026-01-01 00:00:00 UTC\n; dbname: nexo\n1; 0 0 TABLE public employees nexo\n'
EOF

# sleep: records its pid, so the checks can tell whether it outlived the
# script that started it.
cat >"$stubs/sleep" <<EOF
#!/bin/sh
echo "\$\$" >>"$state/sleep.pid"
exec "$real_sleep" "\$@"
EOF

# stat -c %Y on BSD/macOS too.
real_stat="$(command -v stat)"
cat >"$stubs/stat" <<EOF
#!/bin/sh
if [ "\$1" = -c ] && [ "\$2" = %Y ]; then
    "$real_stat" -c %Y "\$3" 2>/dev/null || "$real_stat" -f %m "\$3"
else
    exec "$real_stat" "\$@"
fi
EOF

# docker: logs every call. `compose run ... check` prints a description,
# `compose run ... fetch NAME` prints \$STUB_FETCH_STORE/NAME or fails like
# nexo-backup when there is none (STUB_FETCH_PARTIAL: prints part of an
# archive, then fails; STUB_FETCH_EMPTY: prints nothing, exit 0;
# STUB_FETCH_SLEEP: prints part, waits that long, then the rest),
# `compose run ... restore` hangs (STUB_RESTORE_FAIL: fails at once),
# `stop NAME` ends the hanging one-off, `compose exec db psql` answers the
# "was the swap done" query with STUB_SWAPPED (1 or 0; "fail": the query
# fails), `compose ps -q app` prints a container id whose health `inspect`
# reports as STUB_HEALTH (default healthy).
cat >"$stubs/docker" <<EOF
#!/bin/sh
echo "\$*" >>"$state/docker.log"
if [ "\$1" != compose ]; then
    case "\$1" in
        stop) [ -f "$state/oneoff.pid" ] && kill "\$(cat "$state/oneoff.pid")" 2>/dev/null; exit 0 ;;
        rm) exit 0 ;;
        inspect) echo "\${STUB_HEALTH:-healthy}"; exit 0 ;;
    esac
    exit 1
fi
shift
[ "\$1" = -f ] && shift 2
case "\$1" in
    config | stop | start | up) exit 0 ;;
    ps)
        [ "\$2" = -q ] && { echo stub-app-cid; exit 0; }
        printf 'db\napp\nbackup\n'
        ;;
    exec)
        case "\$*" in
            *' db psql '*)
                cat >/dev/null
                [ "\${STUB_SWAPPED:-0}" = fail ] && exit 1
                echo "\${STUB_SWAPPED:-0}"
                ;;
        esac
        exit 0
        ;;
    run)
        prev=
        for a in "\$@"; do
            if [ "\$prev" = fetch ]; then
                echo "\$\$" >>"$state/fetch.pid"
                [ -n "\${STUB_FETCH_EMPTY:-}" ] && exit 0
                if [ -n "\${STUB_FETCH_PARTIAL:-}" ]; then
                    printf 'PGDMP partial'
                    echo "stub: connection lost" >&2
                    exit 1
                fi
                [ -f "\$STUB_FETCH_STORE/\$a" ] || { echo "nexo-backup: error: no backup named '\$a'" >&2; exit 1; }
                if [ -n "\${STUB_FETCH_SLEEP:-}" ]; then
                    printf 'PGDMP partial'
                    "$real_sleep" "\$STUB_FETCH_SLEEP"
                    printf ' rest\n'
                    exit 0
                fi
                exec cat "\$STUB_FETCH_STORE/\$a"
            fi
            prev="\$a"
            case "\$a" in
                check) printf 'Archive created at 2026-01-01 00:00:00 UTC\ndbname: nexo\nentries: 1\n'; exit 0 ;;
                restore)
                    [ -n "\${STUB_RESTORE_FAIL:-}" ] && { echo "stub: pg_restore failed" >&2; exit 1; }
                    echo "\$\$" >"$state/oneoff.pid"
                    exec "$real_sleep" 30
                    ;;
            esac
        done
        exit 1
        ;;
    *) exit 1 ;;
esac
EOF
chmod +x "$stubs"/*

reset_state() { rm -f "$state"/*; }
dlog_f() { tr '\n' '|' <"$state/docker.log" 2>/dev/null; }
new_store() {
    store="$work/store-$1"
    mkdir -p "$store"
}
# backup_loop ARGS...: runs backup-loop.sh on $store; stdout/stderr/status
# in $work/out, $work/err, $status.
backup_loop() {
    NEXO_BACKUP_STORAGE="$store" PATH="$stubs:$PATH" sh "$LOOP" "$@" >"$work/out" 2>"$work/err"
    status=$?
}
export PGHOST=db PGDATABASE=nexo
listing() { (cd "$store" && LC_ALL=C ls -A); }

# --- backup names, list ordering ---------------------------------------------

new_store list
for f in nexo-auto-20260101T000000Z.dump nexo-auto-20260103T000000Z.dump \
    nexo-manual-20260102T120000Z-before-abc1234.dump nexo-manual-20260104T000000Z.dump \
    nexo-manual-20260103T000000Z-z.dump .nexo-auto-20260105T000000Z.dump.tmp \
    notes.txt nexo-auto-20260106T000000Z.dump.bak; do
    printf 'PGDMP %s\n' "$f" >"$store/$f"
done
echo "not an archive" >"$store/notes.txt"
backup_loop list
expected='nexo-manual-20260104T000000Z.dump
nexo-auto-20260103T000000Z.dump
nexo-manual-20260103T000000Z-z.dump
nexo-manual-20260102T120000Z-before-abc1234.dump
nexo-auto-20260101T000000Z.dump'
got="$(cut -d' ' -f1 "$work/out")"
if [ "$status" = 0 ] && [ "$got" = "$expected" ]; then
    ok "list: newest first across kinds (labels after the stamp), temp and foreign files hidden"
else
    ko "list: newest first across kinds" "status $status" "got: $(echo "$got" | tr '\n' ' ')"
fi
check "list: shows sizes" contains "$work/out" "nexo-auto-20260101T000000Z.dump 38 bytes"

# --- source name validation (fetch / check) ---------------------------------

for bad in ../etc/passwd .nexo-auto-20260105T000000Z.dump.tmp a/b /etc/passwd ''; do
    backup_loop fetch "$bad"
    # '' is the usage error of ${1:?}: exit 1 in bash/dash, 2 in busybox ash.
    if [ "$status" != 0 ] && [ ! -s "$work/out" ] && { [ -z "$bad" ] || { [ "$status" = 1 ] && contains "$work/err" "invalid backup name"; }; }; then
        ok "fetch rejects '$bad' (exit 1, no output)"
    else
        ko "fetch rejects '$bad'" "status $status, out $(wc -c <"$work/out") bytes" "err: $(cat "$work/err")"
    fi
done
backup_loop check ../../etc/passwd
check "check rejects a path traversal" test "$status" = 1
backup_loop fetch nexo-auto-20991231T000000Z.dump
check "fetch: unknown name -> exit 1, 'no backup named'" contains "$work/err" "no backup named 'nexo-auto-20991231T000000Z.dump'"
backup_loop fetch notes.txt
check "fetch: a file that is not an archive -> exit 1" test "$status" = 1
check "fetch: error names the file, not the storage path" contains "$work/err" "notes.txt is not a valid pg_dump custom-format archive"
backup_loop fetch nexo-auto-20260101T000000Z.dump
check "fetch: valid name -> the file on stdout" cmp -s "$work/out" "$store/nexo-auto-20260101T000000Z.dump"

# --- labels -----------------------------------------------------------------

new_store labels
reset_state
# shellcheck disable=SC2016 # literal '$' on purpose
for bad in a/b ../x 'a b' 'x$y' 'a;b' 'x*'; do
    backup_loop once "$bad"
    if [ "$status" = 1 ] && [ ! -s "$work/out" ] && contains "$work/err" "label may only contain" &&
        [ -z "$(listing)" ] && [ ! -f "$state/pg_dump.pid" ]; then
        ok "once rejects label '$bad' (exit 1, nothing written, no dump)"
    else
        ko "once rejects label '$bad'" "status $status" "storage: $(listing | tr '\n' ' ')" "err: $(cat "$work/err")"
    fi
done
backup_loop once before-abc1234
name="$(cat "$work/out")"
case "$name" in
    nexo-manual-[0-9]*T[0-9]*Z-before-abc1234.dump) ok "once LABEL: prints nexo-manual-<UTC>-LABEL.dump" ;;
    *) ko "once LABEL: prints nexo-manual-<UTC>-LABEL.dump" "status $status, got '$name'" ;;
esac
check "once LABEL: the only file in storage (no temp left)" test "$(listing)" = "$name"
check "once LABEL: file mode 600" test -n "$(find "$store/$name" -perm 600)"

# --- retention --------------------------------------------------------------

new_store prune
for s in 20260101 20260102 20260103; do
    printf 'PGDMP\n' >"$store/nexo-manual-${s}T000000Z.dump"
    printf 'PGDMP\n' >"$store/nexo-auto-${s}T000000Z.dump"
done
NEXO_BACKUP_KEEP=2 STUB_DUMP_FAIL=1 backup_loop once
if [ "$status" = 1 ] && contains "$work/err" "FAILED" && [ "$(listing | wc -l | tr -d ' ')" = 6 ]; then
    ok "failed backup: exit 1, logs FAILED, prunes nothing, leaves no temp"
else
    ko "failed backup: exit 1, prunes nothing" "status $status" "storage: $(listing | tr '\n' ' ')"
fi
NEXO_BACKUP_KEEP=2 backup_loop once
new="$(cat "$work/out")"
expected="$(printf '%s\n' nexo-auto-20260101T000000Z.dump nexo-auto-20260102T000000Z.dump \
    nexo-auto-20260103T000000Z.dump nexo-manual-20260103T000000Z.dump "$new" | LC_ALL=C sort)"
if [ "$status" = 0 ] && [ "$(listing)" = "$expected" ] && contains "$work/err" "kept newest 2 manual, pruned 2"; then
    ok "retention: keeps the newest KEEP of the backup's kind only"
else
    ko "retention: keeps the newest KEEP of the backup's kind only" "status $status" "storage: $(listing | tr '\n' ' ')" "err: $(cat "$work/err")"
fi

# --- SIGTERM during a dump --------------------------------------------------

new_store term-dump
reset_state
NEXO_BACKUP_STORAGE="$store" PATH="$stubs:$PATH" STUB_DUMP_SLEEP=30 sh "$LOOP" once >"$work/out" 2>"$work/err" &
pid=$!
if wait_for 5 test -f "$state/pg_dump.pid"; then
    sleep 0.3
    kill -TERM "$pid"
    if wait_for 3 eval '! alive '"$pid"; then
        wait "$pid"
        status=$?
        ok "SIGTERM during a dump: exits within 3 s (status $status)"
    else
        ko "SIGTERM during a dump: exits within 3 s"
        kill -KILL "$pid" 2>/dev/null
    fi
    check "SIGTERM during a dump: no temp or .err file left" test -z "$(listing)"
    if any_pid_alive "$state/pg_dump.pid"; then ko "SIGTERM during a dump: pg_dump stopped too"; else ok "SIGTERM during a dump: pg_dump stopped too"; fi
else
    ko "SIGTERM during a dump: pg_dump never started" "err: $(cat "$work/err")"
    kill -KILL "$pid" 2>/dev/null
fi

# --- loop: startup cleanup, scheduling, SIGTERM while sleeping ---------------

new_store loop
reset_state
for s in 20260101 20260102 20260103; do
    printf 'PGDMP\n' >"$store/nexo-auto-${s}T000000Z.dump"
    touch -t 202601010000 "$store/nexo-auto-${s}T000000Z.dump"
done
# Fresh temp files of a periodic dump killed mid-way; a fresh manual one (a
# `backup.sh` that may be running right now) and an old manual one; plus
# hidden files that are not ours.
: >"$store/.nexo-auto-20991231T000000Z.dump.tmp"
: >"$store/.nexo-auto-20991231T000000Z.dump.tmp.err"
: >"$store/.nexo-manual-20991231T000000Z-x.dump.tmp"
: >"$store/.nexo-manual-20991231T000000Z-x.dump.tmp.err"
: >"$store/.nexo-manual-20260101T000000Z-old.dump.tmp"
: >"$store/.nexo-manual-20260101T000000Z-old.dump.tmp.err"
touch -t 202601010000 "$store/.nexo-manual-20260101T000000Z-old.dump.tmp" \
    "$store/.nexo-manual-20260101T000000Z-old.dump.tmp.err"
: >"$store/.keep-me"
: >"$store/.nexo-notes.tmp"
echo "not ours" >"$store/notes.txt"
touch -t 202601010000 "$store/.nexo-notes.tmp" "$store/notes.txt"
NEXO_BACKUP_STORAGE="$store" PATH="$stubs:$PATH" NEXO_BACKUP_KEEP=2 NEXO_BACKUP_INTERVAL=3600 \
    sh "$LOOP" loop >"$work/out" 2>"$work/err" &
pid=$!
if wait_for 5 test -f "$state/sleep.pid"; then
    autos="$(listing | grep -c '^nexo-auto-')"
    check "loop: first backup taken at once (last one is older than the interval), auto pruned to 2" test "$autos" = 2
    hidden="$(listing | grep '^\.' | tr '\n' ' ')"
    check "loop: startup removes periodic temp files whatever their age, manual ones only when older than a day, keeps other hidden files" \
        test "$hidden" = ".keep-me .nexo-manual-20991231T000000Z-x.dump.tmp .nexo-manual-20991231T000000Z-x.dump.tmp.err .nexo-notes.tmp "
    check "loop: startup cleanup leaves unrelated files (notes.txt)" test "$(cat "$store/notes.txt")" = "not ours"
    start="$(date +%s)"
    kill -TERM "$pid"
    if wait_for 3 eval '! alive '"$pid"; then
        ok "loop: SIGTERM while sleeping exits within 3 s ($(($(date +%s) - start)) s)"
    else
        ko "loop: SIGTERM while sleeping exits within 3 s"
        kill -KILL "$pid" 2>/dev/null
    fi
    if any_pid_alive "$state/sleep.pid"; then ko "loop: its sleep does not outlive it"; else ok "loop: its sleep does not outlive it"; fi
else
    ko "loop: never reached its sleep" "err: $(cat "$work/err")"
    kill -KILL "$pid" 2>/dev/null
fi

# --- loop: manual temp files swept before every dump, not only at startup ---

# A `backup.sh` killed in the meantime leaves its temp files; the loop must
# not need a restart to remove them once they are a day old.
new_store sweep
reset_state
NEXO_BACKUP_STORAGE="$store" PATH="$stubs:$PATH" NEXO_BACKUP_INTERVAL=1 NEXO_BACKUP_RETRY=1 \
    sh "$LOOP" loop >"$work/out" 2>"$work/err" &
pid=$!
if wait_for 5 test -f "$state/sleep.pid"; then
    for f in .nexo-manual-20260101T000000Z-killed.dump.tmp .nexo-manual-20260101T000000Z-killed.dump.tmp.err \
        .nexo-manual-20991231T000000Z-running.dump.tmp .old-not-ours.tmp notes.txt; do
        echo x >"$store/$f"
    done
    touch -t 202601010000 "$store/.nexo-manual-20260101T000000Z-killed.dump.tmp" \
        "$store/.nexo-manual-20260101T000000Z-killed.dump.tmp.err" "$store/.old-not-ours.tmp" "$store/notes.txt"
    dumps="$(wc -l <"$state/pg_dump.pid" | tr -d ' ')"
    swept() {
        [ ! -e "$store/.nexo-manual-20260101T000000Z-killed.dump.tmp" ] &&
            [ ! -e "$store/.nexo-manual-20260101T000000Z-killed.dump.tmp.err" ] &&
            [ "$(wc -l <"$state/pg_dump.pid" | tr -d ' ')" -gt "$dumps" ]
    }
    check "loop: before a later dump, removes manual temp files older than a day (no restart)" wait_for 6 swept
    check "loop: the sweep keeps a fresh manual temp file (backup.sh may be running)" \
        test -f "$store/.nexo-manual-20991231T000000Z-running.dump.tmp"
    check "loop: the sweep keeps files that are not ours" test -f "$store/.old-not-ours.tmp" -a -f "$store/notes.txt"
    kill -TERM "$pid"
    wait_for 3 eval '! alive '"$pid" || kill -KILL "$pid" 2>/dev/null
else
    ko "loop (sweep): never reached its sleep" "err: $(cat "$work/err")"
    kill -KILL "$pid" 2>/dev/null
fi

# --- loop: a failing temp sweep does not stop the periodic backups ---------

# find can fail (a manual backup renames its temp file between readdir and
# stat, rm is refused...); the loop is PID 1 of the backup service, so it must
# log it and go on.
new_store sweepfail
reset_state
findfail="$work/findfail"
mkdir -p "$findfail"
printf '#!/bin/sh\necho "stub find: vanished" >&2\nexit 1\n' >"$findfail/find"
chmod +x "$findfail/find"
NEXO_BACKUP_STORAGE="$store" PATH="$findfail:$stubs:$PATH" NEXO_BACKUP_INTERVAL=1 NEXO_BACKUP_RETRY=1 \
    sh "$LOOP" loop >"$work/out" 2>"$work/err" &
pid=$!
two_dumps() { [ -f "$state/pg_dump.pid" ] && [ "$(wc -l <"$state/pg_dump.pid" | tr -d ' ')" -ge 2 ]; }
if wait_for 8 two_dumps && alive "$pid"; then
    ok "loop: find failing on every sweep -> still alive, a later iteration still dumps"
else
    ko "loop: find failing on every sweep -> still alive, a later iteration still dumps" \
        "dumps: $(cat "$state/pg_dump.pid" 2>/dev/null | wc -l)" "store: $(listing | tr '\n' ' ')" "err: $(tr '\n' '|' <"$work/err")"
fi
check "loop: a failed sweep logs 'nexo-backup: warning: temp sweep failed'" \
    contains "$work/err" "nexo-backup: warning: temp sweep failed"
check "loop: the dumps taken despite the failed sweep are stored" test -n "$(listing | grep '^nexo-auto-')"
kill -TERM "$pid" 2>/dev/null
wait_for 3 eval '! alive '"$pid" || kill -KILL "$pid" 2>/dev/null

# --- backup.sh --fetch NAME [DEST] ------------------------------------------

fname=nexo-manual-20260101T000000Z-before-abc1234.dump
fetch_store="$work/fetch-store"
mkdir -p "$fetch_store"
printf 'PGDMP fetched archive\n' >"$fetch_store/$fname"
invalid_msg="backup.sh: invalid backup name (expected a name from --list: letters, digits, '.', '_' and '-', not starting with '.' or '-')"
# backup_sh DIR ARGS...: runs scripts/backup.sh with DIR as working directory,
# killed after 10 s (status "timeout"); $stub_env (one VAR=value, or empty)
# goes to the docker stub.
stub_env=
backup_sh_exec() {
    cd "$1" && shift && exec env ${stub_env:+"$stub_env"} NEXO_COMPOSE_FILE="$root/docker-compose.prod.yml" \
        PATH="$stubs:$PATH" STUB_FETCH_STORE="$fetch_store" sh "$BACKUP" "$@" </dev/null >"$work/out" 2>"$work/err"
}
backup_sh() { run_bounded 10 backup_sh_exec "$@"; }
ls_dir() { (cd "$1" && LC_ALL=C ls -A); }
# shellcheck disable=SC2012 # for failure messages only
ls_long() { ls -lAR "$1" | tr '\n' '|'; }
mode_is() { [ -n "$(find "$2" -prune -perm "$1")" ]; }
fetch_dir() {
    d="$work/fetch-$1"
    mkdir -p "$d"
}

reset_state
fetch_dir new
backup_sh "$d" --fetch "$fname"
if [ "$status" = 0 ] && [ "$(ls_dir "$d")" = "$fname" ] && cmp -s "$d/$fname" "$fetch_store/$fname" &&
    mode_is 600 "$d/$fname" && [ ! -s "$work/out" ] &&
    contains "$state/docker.log" "run --rm --no-deps -T backup fetch $fname"; then
    ok "backup.sh --fetch NAME: writes ./NAME, mode 600, same bytes, no temp left, nothing on stdout"
else
    ko "backup.sh --fetch NAME: writes ./NAME, mode 600, same bytes" "status $status" "dir: $(ls_long "$d")" \
        "err: $(tr '\n' '|' <"$work/err")"
fi
check "backup.sh --fetch NAME: says where it wrote" contains "$work/err" "wrote ./$fname"

# --fetch NAME with stdout piped: the copy still goes to ./NAME (exit 0), and
# stderr says so, so a pipe user knows why the stream is empty.
fetch_note="backup.sh: note: nothing was written to stdout; the copy is in ./$fname (use '--fetch NAME -' to stream it to stdout)"
backup_sh_pipe_exec() {
    cd "$1" && shift
    env NEXO_COMPOSE_FILE="$root/docker-compose.prod.yml" PATH="$stubs:$PATH" STUB_FETCH_STORE="$fetch_store" \
        sh "$BACKUP" "$@" </dev/null 2>"$work/err" | cat >"$work/out"
    return "${PIPESTATUS[0]}"
}
reset_state
fetch_dir pipe
run_bounded 10 backup_sh_pipe_exec "$d" --fetch "$fname"
if [ "$status" = 0 ] && [ "$(ls_dir "$d")" = "$fname" ] && cmp -s "$d/$fname" "$fetch_store/$fname" &&
    [ ! -s "$work/out" ] && contains "$work/err" "$fetch_note"; then
    ok "backup.sh --fetch NAME | cat: exit 0, still writes ./NAME, notes on stderr that '-' streams"
else
    ko "backup.sh --fetch NAME | cat: exit 0, writes ./NAME, note on stderr" "status $status" "dir: $(ls_long "$d")" \
        "err: $(tr '\n' '|' <"$work/err")"
fi

reset_state
fetch_dir existing
echo "old copy" >"$d/copy.dump"
chmod 644 "$d/copy.dump"
backup_sh "$d" --fetch "$fname" copy.dump
if [ "$status" = 0 ] && [ "$(ls_dir "$d")" = copy.dump ] && cmp -s "$d/copy.dump" "$fetch_store/$fname" &&
    mode_is 600 "$d/copy.dump"; then
    ok "backup.sh --fetch NAME DEST over an existing 644 file: replaced, ends 600, no temp left"
else
    ko "backup.sh --fetch NAME DEST over an existing 644 file: replaced, ends 600" "status $status" \
        "dir: $(ls_long "$d")" "err: $(tr '\n' '|' <"$work/err")"
fi
    no_note() { ! contains "$work/err" "note:"; }
check "backup.sh --fetch NAME DEST (stdout not a terminal): no stdout note, DEST was asked for" no_note

reset_state
fetch_dir into
mkdir -p "$d/offsite"
backup_sh "$d" --fetch "$fname" offsite
if [ "$status" = 0 ] && [ "$(ls_dir "$d/offsite")" = "$fname" ] && cmp -s "$d/offsite/$fname" "$fetch_store/$fname" &&
    mode_is 600 "$d/offsite/$fname"; then
    ok "backup.sh --fetch NAME DIR: writes DIR/NAME, mode 600"
else
    ko "backup.sh --fetch NAME DIR: writes DIR/NAME" "status $status" "dir: $(ls_long "$d")" \
        "err: $(tr '\n' '|' <"$work/err")"
fi

# fetch_fails DESC NAME: the fetch fails; an existing DEST (644, old content)
# is left exactly as it was, a new DEST is not created, no temp file.
fetch_fails() {
    reset_state
    fetch_dir "fail-$(echo "$1" | tr -c 'a-z\n' '-')"
    echo "old copy" >"$d/copy.dump"
    chmod 644 "$d/copy.dump"
    backup_sh "$d" --fetch "$2" copy.dump
    if [ "$status" != 0 ] && [ "$(ls_dir "$d")" = copy.dump ] && [ "$(cat "$d/copy.dump")" = "old copy" ] &&
        mode_is 644 "$d/copy.dump" && contains "$work/err" "copy.dump left untouched"; then
        ok "backup.sh --fetch, $1: exit $status, existing DEST unchanged, no temp left"
    else
        ko "backup.sh --fetch, $1: exit ≠0, existing DEST unchanged, no temp left" "status $status" \
            "dir: $(ls_long "$d")" "err: $(tr '\n' '|' <"$work/err")"
    fi
    backup_sh "$d" --fetch "$2" new.dump
    if [ "$status" != 0 ] && [ "$(ls_dir "$d")" = copy.dump ]; then
        ok "backup.sh --fetch, $1: no file created for a new DEST (not even an empty one)"
    else
        ko "backup.sh --fetch, $1: no file created for a new DEST" "status $status" "dir: $(ls_long "$d")"
    fi
}
fetch_fails "unknown name" nexo-auto-20991231T000000Z.dump
stub_env=STUB_FETCH_PARTIAL=1
fetch_fails "fails after partial output" "$fname"
stub_env=STUB_FETCH_EMPTY=1
fetch_fails "empty result with exit 0" "$fname"
stub_env=

reset_state
fetch_dir term
echo "old copy" >"$d/copy.dump"
(cd "$d" && exec env NEXO_COMPOSE_FILE="$root/docker-compose.prod.yml" PATH="$stubs:$PATH" STUB_FETCH_STORE="$fetch_store" \
    STUB_FETCH_SLEEP=2 sh "$BACKUP" --fetch "$fname" copy.dump </dev/null >"$work/out" 2>"$work/err") &
pid=$!
if wait_for 5 test -f "$state/docker.log"; then
    sleep 0.3
    kill -TERM "$pid"
    if wait_for 5 eval '! alive '"$pid"; then
        wait "$pid"
        status=$?
    else
        status=timeout
        kill -KILL "$pid" 2>/dev/null
    fi
    if [ "$status" = 143 ] && [ "$(ls_dir "$d")" = copy.dump ] && [ "$(cat "$d/copy.dump")" = "old copy" ]; then
        ok "backup.sh --fetch, SIGTERM mid-fetch: exit 143, existing DEST unchanged, no temp left"
    else
        ko "backup.sh --fetch, SIGTERM mid-fetch: exit 143, DEST unchanged, no temp" "status $status" \
            "dir: $(ls_long "$d")" "err: $(tr '\n' '|' <"$work/err")"
    fi
else
    ko "backup.sh --fetch, SIGTERM mid-fetch: fetch never started" "err: $(cat "$work/err")"
    kill -KILL "$pid" 2>/dev/null
fi

# Invalid names are rejected before any docker call, nothing is written and
# the name is not echoed (it may hold terminal escapes).
# shellcheck disable=SC2016 # literal '$(id)' on purpose
for bad in ../x .nexo-auto-20260101T000000Z.dump.tmp a/b /etc/passwd -x '' 'a b' 'x$(id)' \
    "$(printf 'a\nb')" "$(printf 'a\033[2Jb')"; do
    reset_state
    fetch_dir invalid
    backup_sh "$d" --fetch "$bad"
    shown="$(printf %s "$bad" | tr -c '[:print:]' '?')"
    if [ "$status" = 1 ] && [ ! -e "$state/docker.log" ] && [ -z "$(ls_dir "$d")" ] && [ ! -s "$work/out" ] &&
        [ "$(cat "$work/err")" = "$invalid_msg" ]; then
        ok "backup.sh --fetch rejects '$shown' before any docker call, without echoing it"
    else
        ko "backup.sh --fetch rejects '$shown' before any docker call" "status $status" \
            "docker: $(dlog_f)" "dir: $(ls_dir "$d" | tr '\n' ' ')" "err: $(tr '\n' '|' <"$work/err")"
    fi
done

reset_state
fetch_dir stdout
backup_sh "$d" --fetch "$fname" -
if [ "$status" = 0 ] && cmp -s "$work/out" "$fetch_store/$fname" && [ -z "$(ls_dir "$d")" ]; then
    ok "backup.sh --fetch NAME -: streams the backup to stdout, writes no file"
else
    ko "backup.sh --fetch NAME -: streams to stdout" "status $status" "dir: $(ls_dir "$d" | tr '\n' ' ')" \
        "err: $(tr '\n' '|' <"$work/err")"
fi

reset_state
fetch_dir dash
backup_sh "$d" --fetch "$fname" -copy.dump
if [ "$status" = 0 ] && [ "$(ls_dir "$d")" = -copy.dump ] && cmp -s "$d/-copy.dump" "$fetch_store/$fname" &&
    mode_is 600 "$d/-copy.dump"; then
    ok "backup.sh --fetch NAME -DEST: a DEST starting with '-' is a file name, not an option"
else
    ko "backup.sh --fetch NAME -DEST: written as a file" "status $status" "dir: $(ls_long "$d")" \
        "err: $(tr '\n' '|' <"$work/err")"
fi

reset_state
fetch_dir nodir
backup_sh "$d" --fetch "$fname" missing/copy.dump
if [ "$status" = 1 ] && [ -z "$(ls_dir "$d")" ] && [ ! -e "$state/docker.log" ] &&
    contains "$work/err" "directory 'missing' does not exist; nothing written"; then
    ok "backup.sh --fetch NAME DEST in a missing directory: exit 1 before any docker call, nothing created"
else
    ko "backup.sh --fetch NAME DEST in a missing directory: exit 1, nothing created" "status $status" \
        "dir: $(ls_long "$d")" "err: $(tr '\n' '|' <"$work/err")"
fi

reset_state
fetch_dir usage
backup_sh "$d" --fetch
s1=$status
backup_sh "$d" --fetch "$fname" a b
if [ "$s1" = 2 ] && [ "$status" = 2 ] && [ ! -e "$state/docker.log" ] && [ -z "$(ls_dir "$d")" ]; then
    ok "backup.sh --fetch with no NAME or extra arguments: usage, exit 2, no docker call"
else
    ko "backup.sh --fetch usage errors: exit 2" "status $s1 / $status" "docker: $(dlog_f)"
fi

# --- check-fresh (the backup service's healthcheck) -------------------------

new_store fresh
fresh() { NEXO_BACKUP_INTERVAL=3600 backup_loop check-fresh; }
fresh
if [ "$status" = 1 ] && contains "$work/out" "no periodic backup yet"; then
    ok "check-fresh: no backup and none in progress -> exit 1"
else
    ko "check-fresh: no backup and none in progress -> exit 1" "status $status" "out: $(cat "$work/out")"
fi
: >"$store/.nexo-auto-20260101T000000Z.dump.tmp"
fresh
check "check-fresh: first backup in progress -> exit 0" test "$status" = 0
rm -f "$store/.nexo-auto-20260101T000000Z.dump.tmp"
printf 'PGDMP\n' >"$store/nexo-manual-20260101T000000Z.dump"
fresh
check "check-fresh: a manual backup does not count" test "$status" = 1
printf 'PGDMP\n' >"$store/nexo-auto-20260101T000000Z.dump"
fresh
if [ "$status" = 0 ] && contains "$work/out" "nexo-auto-20260101T000000Z.dump"; then
    ok "check-fresh: newest periodic backup just written -> exit 0, names it"
else
    ko "check-fresh: newest periodic backup just written -> exit 0" "status $status" "out: $(cat "$work/out")"
fi
touch -t 202601010000 "$store/nexo-auto-20260101T000000Z.dump"
fresh
if [ "$status" = 1 ] && contains "$work/out" "stale"; then
    ok "check-fresh: newest periodic backup older than 2x the interval -> exit 1"
else
    ko "check-fresh: newest periodic backup older than 2x the interval -> exit 1" "status $status" "out: $(cat "$work/out")"
fi
NEXO_BACKUP_INTERVAL=0 backup_loop check-fresh
check "check-fresh: invalid interval -> exit 1" test "$status" = 1

# --- restore.sh -------------------------------------------------------------

cd "$work" || exit 1
dump=nexo-auto-20260101T000000Z.dump
restore_sh() {
    NEXO_COMPOSE_FILE="$root/docker-compose.prod.yml" PATH="$stubs:$PATH" NEXO_RESTORE_WAIT=5 \
        sh "$RESTORE" "$@" </dev/null >"$work/out" 2>"$work/err"
    status=$?
}
dlog() { cat "$state/docker.log" 2>/dev/null; }

reset_state
restore_sh "$dump"
if [ "$status" = 2 ] && [ ! -s "$work/out" ] && contains "$work/err" "restore.sh: plan" &&
    contains "$work/err" "nothing done; re-run with --yes" && ! dlog | grep -qE 'compose -f [^ ]+ (stop|start|up|exec)|^stop'; then
    ok "restore.sh DUMP: shows the plan, exit 2, changes nothing"
else
    ko "restore.sh DUMP: shows the plan, exit 2, changes nothing" "status $status" "docker: $(dlog | tr '\n' '|')"
fi

reset_state
STUB_RESTORE_FAIL=1 restore_sh --yes "$dump"
if [ "$status" = 1 ] && dlog | grep -q 'compose -f [^ ]* start app backup' && contains "$work/err" "the database was not changed"; then
    ok "restore.sh --yes, restore fails: exit 1, starts app and backup again"
else
    ko "restore.sh --yes, restore fails: exit 1, starts app and backup again" "status $status" "docker: $(dlog | tr '\n' '|')"
fi

# The restore one-off fails after its swap committed (e.g. the compose client
# lost): the database is the restored one, so starting is the recovery.
reset_state
STUB_RESTORE_FAIL=1 STUB_SWAPPED=1 restore_sh --yes "$dump"
if [ "$status" = 0 ] && dlog | grep -q 'compose -f [^ ]* up -d --no-deps app backup' &&
    ! dlog | grep -q 'compose -f [^ ]* start' && contains "$work/err" "the database WAS restored from $dump" &&
    grep -q 'previous database kept as nexo_pre_restore_[0-9]*' "$work/err" && contains "$work/err" "done: app healthy" &&
    ! contains "$work/err" "error: restore failed"; then
    ok "restore.sh --yes, fails after the swap: reports the database WAS restored, starts app and backup, exit 0 once healthy"
else
    ko "restore.sh --yes, fails after the swap: reports restored, starts app and backup, exit 0" "status $status" \
        "docker: $(dlog | tr '\n' '|')" "err: $(tr '\n' '|' <"$work/err")"
fi

reset_state
STUB_RESTORE_FAIL=1 STUB_SWAPPED=1 STUB_HEALTH=unhealthy restore_sh --yes "$dump"
if [ "$status" = 1 ] && dlog | grep -q 'compose -f [^ ]* up -d --no-deps app backup' &&
    contains "$work/err" "the database WAS restored from $dump" && contains "$work/err" "app is 'unhealthy' after the restore"; then
    ok "restore.sh --yes, fails after the swap and app unhealthy: exit 1, says so"
else
    ko "restore.sh --yes, fails after the swap and app unhealthy: exit 1" "status $status" \
        "docker: $(dlog | tr '\n' '|')" "err: $(tr '\n' '|' <"$work/err")"
fi

# Swap state unknown (the db query fails): nothing is started, instructions.
reset_state
STUB_RESTORE_FAIL=1 STUB_SWAPPED=fail restore_sh --yes "$dump"
if [ "$status" = 1 ] && ! dlog | grep -qE 'compose -f [^ ]+ (start|up)' &&
    grep -q 'could not tell whether the database was swapped; app backup *stay stopped' "$work/err" &&
    contains "$work/err" "a database named nexo_pre_restore_" &&
    contains "$work/err" "then start them: docker compose -f $root/docker-compose.prod.yml up -d --no-deps app backup"; then
    ok "restore.sh --yes, fails with the swap state unknown: app and backup stay stopped, instructions, exit 1"
else
    ko "restore.sh --yes, fails with the swap state unknown: stay stopped, instructions" "status $status" \
        "docker: $(dlog | tr '\n' '|')" "err: $(tr '\n' '|' <"$work/err")"
fi

# interrupt SIGNAL SWAPPED: SIGNAL to restore.sh while its restore one-off runs.
interrupt() {
    reset_state
    NEXO_COMPOSE_FILE="$root/docker-compose.prod.yml" PATH="$stubs:$PATH" STUB_SWAPPED="$2" \
        sh "$RESTORE" --yes "$dump" >"$work/out" 2>"$work/err" &
    pid=$!
    if ! wait_for 5 test -f "$state/oneoff.pid"; then
        ko "restore.sh $1: restore one-off never started" "err: $(cat "$work/err")"
        kill -KILL "$pid" 2>/dev/null
        return
    fi
    kill "-$1" "$pid"
    if wait_for 5 eval '! alive '"$pid"; then
        wait "$pid"
        status=$?
    else
        status=timeout
        kill -KILL "$pid" 2>/dev/null
    fi
    if alive "$(cat "$state/oneoff.pid")"; then oneoff=running; else oneoff=stopped; fi
}

interrupt TERM 0
if [ "$status" = 143 ] && [ "$oneoff" = stopped ] && dlog | grep -q 'compose -f [^ ]* start app backup' &&
    contains "$work/err" "the database was not changed"; then
    ok "restore.sh SIGTERM before the swap: one-off stopped, app and backup started again, exit 143"
else
    ko "restore.sh SIGTERM before the swap: one-off stopped, app and backup started again" "status $status, one-off $oneoff" \
        "docker: $(dlog | tr '\n' '|')" "err: $(tr '\n' '|' <"$work/err")"
fi
oneoff_name="$(dlog | grep ' run .* restore ' | sed -n 's/.*--name \([^ ]*\) .*/\1/p')"
if [ -n "$oneoff_name" ] && dlog | grep -qx "stop -t [0-9]* $oneoff_name"; then
    ok "restore.sh SIGTERM: the one-off runs under a known name ($oneoff_name) that is stopped"
else
    ko "restore.sh SIGTERM: the one-off runs under a known name that is stopped" "docker: $(dlog | tr '\n' '|')"
fi

interrupt HUP 1
if [ "$status" = 129 ] && [ "$oneoff" = stopped ] && ! dlog | grep -q 'compose -f [^ ]* start' &&
    contains "$work/err" "the database WAS restored"; then
    ok "restore.sh SIGHUP after the swap: rolls nothing back, reports the restored state, exit 129"
else
    ko "restore.sh SIGHUP after the swap: rolls nothing back, reports" "status $status, one-off $oneoff" \
        "docker: $(dlog | tr '\n' '|')" "err: $(tr '\n' '|' <"$work/err")"
fi

echo "$passed passed, $failed failed"
[ "$failed" = 0 ]
