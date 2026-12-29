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
# interruptions before/after the swap. Off-host copies, with age and rclone
# stubs and a directory as the bucket: configuration errors, upload once,
# failed upload and failed verification, retention, the loop's retry, and
# backup.sh --offsite-list/--offsite-sync/--offsite-fetch.
# The real path (encryption, S3, pg_restore, swap, healthcheck) is covered
# by scripts/drill-offsite.sh, which needs Docker.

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

# age -r RECIPIENT -o OUT IN: "encrypts" by prepending a line; fails on a
# recipient that is not "age1test" like the real one on a malformed key.
cat >"$stubs/age" <<EOF
#!/bin/sh
echo "age \$*" >>"$state/tools.log"
[ "\$1" = -r ] && [ "\$3" = -o ] || exit 2
[ "\$2" = age1test ] || { echo "age: error: malformed recipient" >&2; exit 1; }
{ echo stub-age; cat \${5:+"\$5"}; } >"\$4"
EOF

# rclone: "offsite:nexo-bucket/pre/fix/X" is \$STUB_REMOTE/X. Logs its
# arguments (never the credentials). STUB_S3_FAIL=N: the first N copies fail
# like a refused key (counted in s3.fails); STUB_S3_CORRUPT: \`check\` finds
# a difference; STUB_RIVAL: another pass puts its own good copy under the
# final name while this one is at \`check\`; STUB_DELETE_FAIL=PATTERN: deleting
# a matching object is refused; STUB_S3_DENY=PATTERN: uploads of matching
# files are always refused; STUB_S3_LATE_FAIL: the upload is stored, but rclone
# reports a failure (connection lost before the answer).
cat >"$stubs/rclone" <<EOF
#!/bin/sh
echo "rclone \$*" >>"$state/tools.log"
[ "\$RCLONE_CONFIG_OFFSITE_SECRET_ACCESS_KEY" = test-secret ] || { echo "stub: no secret" >&2; exit 1; }
path() { case "\$1" in offsite:*) echo "\$STUB_REMOTE\${1#offsite:nexo-bucket/pre/fix}" ;; *) echo "\$1" ;; esac; }
for last in "\$@"; do
    case "\$last" in
        --ignore-existing) keep=1 ;;
        -*) ;;
        *) src="\${dst:-}"; dst="\$(path "\$last")" ;;
    esac
done
case "\$1" in
    lsf) cd "\$STUB_REMOTE" && for f in *; do [ -f "\$f" ] && echo "\$f \$(wc -c <"\$f" | tr -d ' ')"; done; exit 0 ;;
    copyto)
        case "\$src" in "\$STUB_REMOTE"/*) [ -n "\${keep:-}" ] && [ -e "\$dst" ] || cp "\$src" "\$dst"; exit ;; esac
        # shellcheck disable=SC2254 # a pattern on purpose
        case "\$dst" in \${STUB_S3_DENY:-none}) echo "stub rclone: QuotaExceeded" >&2; exit 1 ;; esac
        fails="\$(cat "$state/s3.fails" 2>/dev/null || echo 0)"
        if [ "\$fails" -lt "\${STUB_S3_FAIL:-0}" ]; then
            echo "\$((fails + 1))" >"$state/s3.fails"
            echo "stub rclone: 403 Forbidden" >&2
            exit 1
        fi
        cp "\$src" "\$dst"
        [ -z "\${STUB_S3_LATE_FAIL:-}" ] || { echo "stub rclone: connection reset" >&2; exit 1; }
        ;;
    check)
        for f in "\$src"/*; do
            f="\${f##*/}"
            [ -z "\${STUB_RIVAL:-}" ] || echo "rival's good copy" >"\$dst/\${f%%.dump*}.dump.age"
            [ -z "\${STUB_S3_CORRUPT:-}" ] && cmp -s "\$src/\$f" "\$dst/\$f" || { echo "stub rclone: 1 differences found" >&2; exit 1; }
        done
        ;;
    deletefile)
        # shellcheck disable=SC2254 # a pattern on purpose
        case "\$dst" in \${STUB_DELETE_FAIL:-none}) echo "stub rclone: AccessDenied" >&2; exit 1 ;; esac
        rm "\$dst"
        ;;
    delete) case "\$*" in *'--min-age 1d'*'.part '*) find "\$dst" -name '*.part' -mtime +0 -exec rm {} + ;; *) exit 2 ;; esac ;;
    *) exit 2 ;;
esac
EOF

# flock [-n] FD (macOS has none).
cat >"$stubs/flock" <<'EOF'
#!/bin/sh
exec perl -e 'open(my $f, "<&=", $ARGV[-1]) or exit 2; exit(flock($f, $ARGV[0] eq "-n" ? 6 : 2) ? 0 : 1)' -- "$@"
EOF

# docker: logs every call. `compose run ... check` prints a description
# (`check -` first wants an archive on stdin),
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
            if [ "\$prev" = offsite-fetch ]; then
                [ "\$(cat)" = "test identity" ] || { echo "stub age: no identity matched any of the recipients" >&2; exit 1; }
                prev=fetch
            fi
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
                offsite-list) echo "offsite list"; exit 0 ;;
                offsite-sync) exit "\${STUB_SYNC_EXIT:-0}" ;;
                check)
                    case "\$*" in *' check -'*) [ "\$(head -c 5)" = PGDMP ] || { echo "stub: not an archive" >&2; exit 1; } ;; esac
                    printf 'Archive created at 2026-01-01 00:00:00 UTC\ndbname: nexo\nentries: 1\n'
                    exit 0
                    ;;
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

# check SOURCE NAME: the dump's own creation time (2026-01-01 00:00:00 UTC in
# the stub) against the one in NAME.
for pair in 20260101T000430Z:no 20251231T235900Z:no 20260101T000600Z:yes 20260201T000000Z-x:yes; do
    backup_loop check nexo-auto-20260101T000000Z.dump "nexo-manual-${pair%:*}.dump"
    if contains "$work/err" "warning: this dump was not made when its name says"; then warned=yes; else warned=no; fi
    if [ "$status" = 0 ] && [ "$warned" = "${pair#*:}" ] && contains "$work/out" "Archive created at 2026-01-01 00:00:00 UTC" &&
        grep -q '^Name says 20[0-9-]* [0-9:]* UTC$' "$work/out"; then
        ok "check SOURCE NAME ${pair%:*}: prints both times, warning: $warned"
    else
        ko "check SOURCE NAME ${pair%:*}: prints both times" "status $status, warned $warned" "out: $(tr '\n' '|' <"$work/out")"
    fi
done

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

# --- off-host copies: configuration -----------------------------------------

remote=
# offsite ARGS...: backup-loop.sh on $store with $remote as the bucket.
offsite_exec() {
    exec env NEXO_BACKUP_STORAGE="$store" PATH="$stubs:$PATH" NEXO_OFFSITE_ENDPOINT=http://s3.test NEXO_OFFSITE_BUCKET=nexo-bucket NEXO_OFFSITE_PREFIX=/pre/fix/ \
        NEXO_OFFSITE_ACCESS_KEY_ID=test-id NEXO_OFFSITE_SECRET_ACCESS_KEY=test-secret \
        NEXO_OFFSITE_RECIPIENT="${recipient:-age1test}" NEXO_OFFSITE_KEEP_DAILY="${daily:-7}" \
        NEXO_OFFSITE_KEEP_WEEKLY="${weekly:-4}" STUB_REMOTE="$remote" TMPDIR="$work" \
        sh "$LOOP" "$@" >"$work/out" 2>"$work/err"
}
offsite() {
    (offsite_exec "$@")
    status=$?
}
new_remote() {
    new_store "offsite-$1"
    remote="$work/remote-$1"
    mkdir -p "$remote"
    reset_state
}
put() { for n in "$@"; do printf 'PGDMP %s\n' "$n" >"$store/$n"; done; }
put_remote() { for n in "$@"; do echo "old copy" >"$remote/$n"; done; }
in_remote() { ls_dir "$remote" | tr '\n' ' '; }

new_remote unset
backup_loop once
check "off-host unset: a local backup works and never calls age or rclone" \
    test "$status" = 0 -a ! -e "$state/tools.log"
backup_loop_exec() {
    backup_loop "$@"
    return "$status"
}
for cmd in offsite-loop offsite-sync offsite-check-fresh offsite-list "offsite-fetch $(listing)"; do
    # shellcheck disable=SC2086 # command and argument, intentionally split
    run_bounded 5 backup_loop_exec $cmd
    if [ "$status" = 1 ] && [ ! -e "$state/tools.log" ] &&
        contains "$work/err" "off-host copies are not configured; missing: NEXO_OFFSITE_ENDPOINT NEXO_OFFSITE_BUCKET NEXO_OFFSITE_ACCESS_KEY_ID NEXO_OFFSITE_SECRET_ACCESS_KEY"; then
        ok "off-host unset: ${cmd%% *} exits 1 naming the missing variables"
    else
        ko "off-host unset: ${cmd%% *} exits 1 naming the missing variables" "status $status" "err: $(tr '\n' '|' <"$work/err")"
    fi
done

new_remote recipient
put nexo-auto-20260101T000000Z.dump
recipient=AGE-SECRET-KEY-1TESTTEST offsite offsite-sync
if [ "$status" = 1 ] && [ ! -e "$state/tools.log" ] && contains "$work/err" "NEXO_OFFSITE_RECIPIENT" &&
    ! contains "$work/err" TESTTEST; then
    ok "off-host: a private key as NEXO_OFFSITE_RECIPIENT is refused without printing it"
else
    ko "off-host: a private key as NEXO_OFFSITE_RECIPIENT is refused" "status $status" "err: $(tr '\n' '|' <"$work/err")"
fi
recipient=age1tset
for cmd in offsite-loop offsite-sync offsite-check-fresh; do
    offsite_bounded() { (offsite_exec "$@"); }
    run_bounded 5 offsite_bounded "$cmd"
    if [ "$status" = 1 ] && contains "$work/err" "NEXO_OFFSITE_RECIPIENT is not a valid age public key" &&
        ! grep -q rclone "$state/tools.log"; then
        ok "$cmd: a mistyped age1... recipient is refused at once (exit 1), before touching the bucket"
    else
        ko "$cmd: a mistyped age1... recipient is refused at once" "status $status" "err: $(tr '\n' '|' <"$work/err")"
    fi
    reset_state
done
recipient=
daily=0 offsite offsite-sync
check "off-host: NEXO_OFFSITE_KEEP_DAILY=0 is refused" contains "$work/err" "NEXO_OFFSITE_KEEP_DAILY must be a positive integer"

# --- off-host copies: upload, failures, retention ---------------------------

a1=nexo-auto-20260101T000000Z.dump
m1=nexo-manual-20260102T000000Z-before-abc1234.dump
new_remote sync
put "$a1" "$m1" nexo-notes.dump .nexo-auto-20260103T000000Z.dump.tmp
offsite offsite-sync
if [ "$status" = 0 ] && [ "$(in_remote)" = "$a1.age $m1.age " ] && [ "$(head -n 1 "$remote/$a1.age")" = stub-age ] &&
    contains "$work/err" "ok off-host copy $a1.age"; then
    ok "offsite-sync: uploads every complete backup, encrypted, as NAME.age; nothing else"
else
    ko "offsite-sync: uploads every complete backup, encrypted" "status $status" "remote: $(in_remote)" "err: $(tr '\n' '|' <"$work/err")"
fi
no_secret() { ! grep -qF -e test-secret -e test-id "$state/tools.log" "$work/err" "$work/out"; }
check "offsite-sync: credentials on no command line and in no output" no_secret
check "offsite-sync: leaves no temp files behind" test ! -e "$work/nexo-offsite"
reset_state
offsite offsite-sync
only_listed() { [ "$status" = 0 ] && [ -s "$state/tools.log" ] && ! grep -qvE '^rclone lsf |^age .* -o /dev/null$' "$state/tools.log"; }
check "offsite-sync: nothing new -> exit 0, uploads and deletes nothing" only_listed

# sync_fails DESC: $1 as STUB_* setting; nothing local or remote is lost.
sync_fails() {
    new_remote "fail-${1%%=*}"
    put "$a1" nexo-auto-20260105T000000Z.dump
    put_remote nexo-auto-20250101T000000Z.dump.age nexo-auto-20250102T000000Z.dump.age
    export "${1?}"
    daily=1 weekly=1 offsite offsite-sync
    unset "${1%%=*}"
    if [ "$status" = 1 ] && [ "$(in_remote)" = "nexo-auto-20250101T000000Z.dump.age nexo-auto-20250102T000000Z.dump.age " ] &&
        [ "$(listing | wc -l | tr -d ' ')" = 2 ] && contains "$work/err" "FAILED off-host copy nexo-auto-20260105T000000Z.dump.age: $3"; then
        ok "offsite-sync, $2: exit 1, logs FAILED, local backups intact, prunes nothing"
    else
        ko "offsite-sync, $2: exit 1, local intact, prunes nothing" "status $status" "remote: $(in_remote)" \
            "store: $(listing | tr '\n' ' ')" "err: $(tr '\n' '|' <"$work/err")"
    fi
}
sync_fails STUB_S3_FAIL=1 "upload refused" "stub rclone: 403 Forbidden"
sync_fails STUB_S3_CORRUPT=1 "copy differs from what was sent (removed again)" "stub rclone: 1 differences found"

# 2026-03-18 is a Wednesday; weeks start on Monday.
new_remote retention
put nexo-auto-20260318T120000Z.dump nexo-auto-20260318T000000Z.dump
put_remote nexo-auto-20260317T000000Z.dump.age nexo-auto-20260316T000000Z.dump.age nexo-auto-20260315T000000Z.dump.age \
    nexo-auto-20260314T000000Z.dump.age nexo-auto-20260309T000000Z.dump.age nexo-auto-20260308T000000Z.dump.age \
    nexo-auto-20260301T000000Z.dump.age nexo-manual-20260103T000000Z.dump.age nexo-manual-20260102T000000Z-x.dump.age \
    nexo-manual-20260101T000000Z.dump.age notes.txt nexo-auto-x.dump.age
daily=2 weekly=3 offsite offsite-sync
expected="nexo-auto-20260308T000000Z.dump.age nexo-auto-20260315T000000Z.dump.age nexo-auto-20260317T000000Z.dump.age \
nexo-auto-20260318T120000Z.dump.age nexo-auto-x.dump.age nexo-manual-20260102T000000Z-x.dump.age nexo-manual-20260103T000000Z.dump.age notes.txt "
if [ "$status" = 0 ] && [ "$(in_remote)" = "$expected" ]; then
    ok "offsite-sync: keeps the newest of each of N days and M weeks, the newest N manual, and files that are not ours"
else
    ko "offsite-sync: retention" "status $status" "remote:   $(in_remote)" "expected: $expected" "err: $(tr '\n' '|' <"$work/err")"
fi
new_remote newyear
put nexo-auto-20260101T000000Z.dump nexo-auto-20251229T000000Z.dump nexo-auto-20251228T000000Z.dump
daily=1 weekly=2 offsite offsite-sync
check "offsite-sync: a week across the new year is one week" \
    test "$(in_remote)" = "nexo-auto-20251228T000000Z.dump.age nexo-auto-20260101T000000Z.dump.age "

new_remote pruneretry
put nexo-auto-20260105T000000Z.dump
put_remote nexo-auto-20250101T000000Z.dump.age nexo-auto-20250102T000000Z.dump.age
STUB_DELETE_FAIL='*.age' daily=1 weekly=1 offsite offsite-sync
if [ "$status" = 1 ] && [ -f "$remote/nexo-auto-20260105T000000Z.dump.age" ] && contains "$work/err" "FAILED pruning"; then
    ok "offsite-sync: a refused deletion while pruning -> exit 1, logged, the new copy stays"
else
    ko "offsite-sync: a refused deletion while pruning" "status $status" "remote: $(in_remote)" "err: $(tr '\n' '|' <"$work/err")"
fi
reset_state
daily=1 weekly=1 offsite offsite-sync
pruned_later() {
    [ "$status" = 0 ] && [ "$(in_remote)" = "nexo-auto-20260105T000000Z.dump.age " ] && ! grep -q copyto "$state/tools.log"
}
check "offsite-sync: the next pass prunes them, with nothing to upload" pruned_later

# another pass (the service and backup.sh --offsite-sync) stores its copy of
# the same backup while this one is uploading: age's output differs each time.
rival_kept() {
    [ "$(in_remote)" = "$a1.age " ] && [ "$(cat "$remote/$a1.age")" = "rival's good copy" ] && [ "$status" = "$1" ]
}
new_remote rival
put "$a1"
STUB_RIVAL=1 offsite offsite-sync
check "offsite-sync: another pass stored the same backup meanwhile -> its copy stays, no .part left, exit 0" rival_kept 0
new_remote rival-corrupt
put "$a1"
STUB_RIVAL=1 STUB_S3_CORRUPT=1 offsite offsite-sync
check "offsite-sync: this pass's upload is bad -> only its own .part is deleted, exit 1" rival_kept 1

new_remote lock
put "$a1"
(
    exec 8<"$store"
    PATH="$stubs:$PATH" flock 8
    : >"$state/locked"
    wait_for 10 test -e "$state/release"
) &
holder=$!
wait_for 5 test -e "$state/locked"
offsite_exec offsite-sync &
pid=$!
if wait_for 5 contains "$work/err" "waiting for another off-host pass" && [ -z "$(in_remote)" ]; then
    ok "offsite-sync: waits while another pass holds the lock on the backup storage"
else
    ko "offsite-sync: waits while another pass holds the lock" "remote: $(in_remote)" "err: $(tr '\n' '|' <"$work/err")"
fi
: >"$state/release"
wait "$holder" "$pid"
status=$?
uploaded_after() { [ "$status" = 0 ] && [ "$(in_remote)" = "$a1.age " ]; }
check "offsite-sync: goes on once the lock is free" uploaded_after

new_remote unverified
put "$a1"
STUB_S3_CORRUPT=1 STUB_DELETE_FAIL='*' offsite offsite-sync
case "$(in_remote)" in "$a1.age."*".part ") named=part ;; *) named="$(in_remote)" ;; esac
offsite offsite-list
if [ "$named" = part ] && [ ! -s "$work/out" ]; then
    ok "offsite-sync: verification and its cleanup both fail -> the object never has the final name, not listed"
else
    ko "offsite-sync: verification and its cleanup both fail" "remote: $named" "list: $(cat "$work/out")"
fi
touch -t 202601010000 "$remote"/*
: >"$remote/$a1.age.0123456789abcdef.part"
offsite offsite-sync
left="$(in_remote)"
check "offsite-sync: the next pass uploads it again, and removes .part objects older than a day only" \
    test "$status:$left" = "0:$a1.age $a1.age.0123456789abcdef.part "

new_remote sweepfirst
put "$a1"
put_remote nexo-auto-20251201T000000Z.dump.age.0123456789abcdef.part
touch -t 202601010000 "$remote"/*
STUB_S3_DENY='*' offsite offsite-sync
check "offsite-sync: old .part objects are removed before uploading, even if the upload then fails (bucket full)" \
    test "$status:$(in_remote)" = "1:"
new_remote latefail
put "$a1"
STUB_S3_LATE_FAIL=1 offsite offsite-sync
check "offsite-sync: an upload that fails after being stored -> its own .part is deleted, exit 1" \
    test "$status:$(in_remote)" = "1:"

# Neither the upload nor its cleanup work: no new object on every retry.
new_remote bounded
put "$a1"
for _ in 1 2 3; do STUB_S3_CORRUPT=1 STUB_DELETE_FAIL='*' offsite offsite-sync; done
if [ "$status" = 1 ] && [ "$(ls_dir "$remote" | wc -l | tr -d ' ')" = 1 ] &&
    contains "$work/err" "FAILED removing the unfinished upload of an earlier try, not adding another: $a1.age."; then
    ok "offsite-sync: failing uploads that cannot be removed -> one .part per backup, not one per retry"
else
    ko "offsite-sync: failing uploads that cannot be removed -> one .part" "status $status" "remote: $(in_remote)" "err: $(tr '\n' '|' <"$work/err")"
fi
put nexo-auto-20260105T000000Z.dump
STUB_DELETE_FAIL='*' offsite offsite-sync
check "offsite-sync: that does not hold back a newer backup" test -f "$remote/nexo-auto-20260105T000000Z.dump.age"
offsite offsite-sync
check "offsite-sync: once deletions work, it is removed and the backup uploaded" \
    test "$status:$(ls_dir "$remote" | grep -c "^$a1")" = 0:1

# The service's healthcheck, from the mark the loop leaves on a good pass or
# a verified upload.
marker="$work/nexo-offsite-ok"
offsite offsite-check-fresh
no_pass() { [ "$status" = 1 ] && contains "$work/out" "no good pass yet" && [ ! -e "$marker" ]; }
check "offsite-check-fresh: no pass of the loop has succeeded -> exit 1 (one-off passes do not count)" no_pass

new_remote loop
put "$a1"
STUB_S3_FAIL=1 NEXO_OFFSITE_POLL=1 offsite_exec offsite-loop &
pid=$!
if wait_for 8 test -f "$remote/$a1.age"; then
    ok "offsite-loop: a failed upload is retried on the next cycle"
else
    ko "offsite-loop: a failed upload is retried on the next cycle" "err: $(tr '\n' '|' <"$work/err")"
fi
check "offsite-loop: the failure is logged" contains "$work/err" "FAILED off-host copy $a1.age: stub rclone: 403 Forbidden"
wait_for 5 test -e "$marker"
offsite offsite-check-fresh
fresh_kept() { [ "$status" = 0 ] && contains "$work/out" "ok: last good pass" && [ -d "$work/nexo-offsite" ]; }
check "offsite-check-fresh: a pass just succeeded -> exit 0, and the running loop keeps its work files" fresh_kept
kill -TERM "$pid" 2>/dev/null
gone() { ! alive "$1"; }
if wait_for 3 gone "$pid"; then ok "offsite-loop: SIGTERM ends it"; else ko "offsite-loop: SIGTERM ends it"; kill -KILL "$pid"; fi
touch -t 202601010000 "$marker"
offsite offsite-check-fresh
is_stale() { [ "$status" = 1 ] && contains "$work/out" "stale: last good pass" && contains "$work/out" "limit 1800s"; }
check "offsite-check-fresh: last good pass older than 6 x 300 s -> exit 1" is_stale

# Catching up: the newest is stored, an older one keeps failing, so no pass
# ever completes. The upload counts as progress; the failing passes do not.
new_remote progress
put "$a1" nexo-auto-20260105T000000Z.dump
STUB_S3_DENY="*$a1*" NEXO_OFFSITE_POLL=1 offsite_exec offsite-loop &
pid=$!
wait_for 8 contains "$work/err" "FAILED off-host copy $a1.age"
offsite_age() { find "$marker" -mtime -1 | grep -q .; }
check "offsite-loop: a verified upload renews the mark although the pass does not complete" offsite_age
touch -t 202601010000 "$marker"
tries() { [ "$(grep -c "FAILED off-host copy $a1.age" "$work/err")" -ge "$1" ]; }
wait_for 8 tries 3
old_mark() { tries 3 && ! offsite_age; }
check "offsite-loop: passes with no verified upload that do not complete leave the mark old" old_mark
kill -TERM "$pid" 2>/dev/null
wait "$pid"

# --- backup.sh --offsite-* ---------------------------------------------------

reset_state
fetch_dir offsite
key="$work/test key.txt"
echo "test identity" >"$key"
backup_sh "$d" --offsite-list
ran_offsite_list() {
    contains "$work/out" "offsite list" && contains "$state/docker.log" "run --rm --no-deps -T offsite offsite-list"
}
check "backup.sh --offsite-list: runs offsite-list in the offsite service" ran_offsite_list
stub_env=STUB_SYNC_EXIT=1
backup_sh "$d" --offsite-sync
check "backup.sh --offsite-sync: exits with the sync's status" test "$status" = 1
stub_env=

reset_state
backup_sh "$d" --offsite-fetch "$fname.age" "$key"
if [ "$status" = 0 ] && [ "$(ls_dir "$d")" = "$fname" ] && cmp -s "$d/$fname" "$fetch_store/$fname" && mode_is 600 "$d/$fname" &&
    contains "$state/docker.log" "-T backup check - $fname" && ! contains "$state/docker.log" "test key" &&
    contains "$work/err" "scripts/restore.sh"; then
    ok "backup.sh --offsite-fetch NAME.age KEYFILE: decrypted copy in ./NAME, mode 600, validated, key only on stdin"
else
    ko "backup.sh --offsite-fetch NAME.age KEYFILE: decrypted copy in ./NAME" "status $status" "docker: $(dlog_f)" \
        "dir: $(ls_long "$d")" "err: $(tr '\n' '|' <"$work/err")"
fi

# offsite_fetch_fails DESC NAME KEYFILE: exit 1 and nothing written.
offsite_fetch_fails() {
    reset_state
    fetch_dir offsite-fail
    backup_sh "$d" --offsite-fetch "$2" "$3"
    if [ "$status" = 1 ] && [ -z "$(ls_dir "$d")" ]; then
        ok "backup.sh --offsite-fetch, $1: exit 1, nothing written"
    else
        ko "backup.sh --offsite-fetch, $1: exit 1, nothing written" "status $status" "dir: $(ls_long "$d")" "err: $(tr '\n' '|' <"$work/err")"
    fi
}
echo "another identity" >"$work/wrong.txt"
offsite_fetch_fails "wrong private key" "$fname" "$work/wrong.txt"
offsite_fetch_fails "no such key file" "$fname" "$work/missing.txt"
check "backup.sh --offsite-fetch, no such key file: said before any docker call" test ! -e "$state/docker.log"
offsite_fetch_fails "invalid name" ../x "$key"
echo "decrypts but is no dump" >"$fetch_store/nexo-auto-20260107T000000Z.dump"
offsite_fetch_fails "not a PostgreSQL dump" nexo-auto-20260107T000000Z.dump "$key"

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
