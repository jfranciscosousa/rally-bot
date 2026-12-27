#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
postgres_image=postgres:18.7@sha256:6ffe8a1f493d046f17c6ba72238347d9b9c63bf90d1dd385ecee394942eaf8bc
fake_token=rally-smoke-not-a-token
password=rally-smoke-db-password
wrong_password=rally-smoke-wrong-password
run_id=rally-smoke-$$
pg_container=$run_id-db
fresh=rally_smoke_fresh_$$
legacy=rally_smoke_legacy_$$
binary=

fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }

if [[ $# == 2 && $1 == --binary ]]; then
    binary=$2
    [[ -x $binary && $binary == /* ]] || fail 'Use an absolute path to the release binary'
    [[ ${PGPORT:-} =~ ^[0-9]{1,5}$ ]] || fail 'Set PGPORT to a local test cluster port'
    db_host=127.0.0.1
    db_port=$PGPORT
elif [[ $# == 1 ]]; then
    image=$1
    db_host=$pg_container
    db_port=5432
else
    fail "Usage: $0 IMAGE | PGPORT=PORT $0 --binary /absolute/path/to/bot"
fi

pg_run() {
    if [[ -n $binary ]]; then
        env -i PATH="$PATH" PGPASSWORD="$password" PGSSLMODE=disable "$@" -h "$db_host" -p "$db_port" -U postgres
    else
        docker exec -i -e PGPASSWORD="$password" -e PGSSLMODE=disable "$pg_container" "$@" -h 127.0.0.1 -U postgres
    fi
}

sql() { pg_run psql -XAt -v ON_ERROR_STOP=1 "$@"; }

snapshot() {
    pg_run pg_dump --no-owner --no-privileges --restrict-key=RallySmoke --exclude-table=public.schema_migrations "$@"
}

scratch=$(mktemp -d)
cleanup() {
    if [[ -n $binary ]]; then
        for db in ${created_fresh:+"$fresh"} ${created_legacy:+"$legacy"}; do
            pg_run dropdb --if-exists "$db" || true
        done
    else
        docker rm -f "$run_id-bot" "$run_id-probe" "$pg_container" >/dev/null 2>&1 || true
        docker network rm "$run_id" >/dev/null 2>&1 || true
    fi
    rm -rf "$scratch"
}
trap cleanup EXIT

limits=(--memory=512m --memory-swap=512m --cpus=1)
bot() {
    local token=$1 url=$2
    shift 2
    local settings=()
    if [[ -n $binary ]]; then
        [[ -z $token ]] || settings+=("DISCORD_TOKEN=$token")
        [[ -z $url ]] || settings+=("DATABASE_URL=$url")
        timeout 40s env -i HEALTH_PORT="${HEALTH_PORT:-18080}" "${settings[@]}" "$binary" "$@"
    else
        [[ -z $token ]] || settings+=(-e "DISCORD_TOKEN=$token")
        [[ -z $url ]] || settings+=(-e "DATABASE_URL=$url")
        timeout 40s docker run --rm --name "$run_id-bot" --network "$run_id" "${limits[@]}" \
            "${settings[@]}" "$image" "$@"
    fi
}

expect_failure() {
    local label=$1 pattern=$2 token=$3 url=$4 status=0 output
    shift 4
    output=$(bot "$token" "$url" "$@" 2>&1) || status=$?
    if [[ $output == *postgres://* || $output == *postgresql://* || $output == *"$password"* ||
          $output == *"$wrong_password"* || $output == *"$fake_token"* ]]; then
        fail "$label: output contains a credential or a database URL"
    fi
    printf '%s: exit %s\n%s\n' "$label" "$status" "$output"
    [[ $status == 1 && $output =~ $pattern ]] || fail "$label: expected exit 1 and diagnostic matching $pattern"
}

if [[ -z $binary ]]; then
    [[ $(docker image inspect -f '{{.Os}}/{{.Architecture}}' "$image") == linux/amd64 ]] || fail 'Expected linux/amd64'
    [[ $(docker image inspect -f '{{json .Config.Entrypoint}}' "$image") == '["/bot"]' ]] || fail 'Wrong entry point'
    [[ $(docker image inspect -f '{{json .Config.Healthcheck.Test}}' "$image") == '["CMD","/bot","healthcheck"]' ]] || fail 'Wrong HEALTHCHECK'
    docker network create --internal "$run_id" >/dev/null
    docker run --rm --network "$run_id" "${limits[@]}" --entrypoint /bin/sh "$image" -ec '
        test "$(id -u):$(id -g)" = 10001:10001
        test -s /usr/share/zoneinfo/Europe/Lisbon
        test -s /etc/ssl/certs/ca-certificates.crt
    '
    # Keep one container idle so the Docker engine can run the image's configured probe.
    docker run -d --name "$run_id-probe" --network "$run_id" "${limits[@]}" \
        --entrypoint /bin/sleep "$image" 120 >/dev/null
    docker run -d --name "$pg_container" --network "$run_id" \
        -e "POSTGRES_PASSWORD=$password" "$postgres_image" >/dev/null
    for ((attempt=0; attempt<60; attempt++)); do
        if sql -d postgres -c 'SELECT 1' >/dev/null 2>&1; then break; fi
        sleep 1
    done
fi

server=$(sql -d postgres -c "SELECT current_setting('server_version_num')::int / 10000, current_setting('ssl')")
[[ $server == '18|off' ]] || fail 'Expected PostgreSQL 18 with TLS disabled'
pg_run createdb "$fresh"
created_fresh=1
pg_run createdb "$legacy"
created_legacy=1
pg_base="postgres://postgres:$password@$db_host"
fresh_url="$pg_base:$db_port/$fresh"
legacy_url="$pg_base:$db_port/$legacy"

expect_failure 'Missing token' '^Invalid configuration: DISCORD_TOKEN is required and must not be empty$' '' ''
expect_failure 'Health probe with no listener' '^Health check request failed:' '' '' healthcheck
expect_failure 'PostgreSQL down' '^Connect to Postgres and run migrations: Error\.Connection' "$fake_token" "$pg_base:1/$fresh"
expect_failure 'Wrong PostgreSQL password' 'password authentication failed' "$fake_token" \
    "postgres://postgres:$wrong_password@$db_host:$db_port/$fresh"

assert_migrations() {
    sql -d "$1" -c 'SELECT version, name, checksum FROM schema_migrations ORDER BY version' > "$scratch/actual"
    diff -u "$scratch/migrations" "$scratch/actual"
}

for file in "$root"/migrations/*.sql; do
    name=${file##*/}
    name=${name%.sql}
    version=${name%%_*}
    checksum=$(sha256sum < "$file")
    printf '%d|%s|%s\n' "$((10#$version))" "${name#*_}" "${checksum%% *}"
done > "$scratch/migrations"

# A deliberately malformed token must reach Discord token validation, not a database or bind error.
refused="^The bot stopped: DISCORD_TOKEN isn't a bot token\."
expect_failure 'Fresh database' "$refused" "$fake_token" "$fresh_url"
assert_migrations "$fresh"

sql -d "$legacy" -f - < "$root/scripts/fixtures/sqlx-migrated.sql" >/dev/null
fixture_rows=$(sql -d "$legacy" -c 'SELECT (SELECT count(*) FROM guild_settings),
    (SELECT count(DISTINCT status) FROM events), (SELECT count(DISTINCT status) FROM rsvps)')
[[ $fixture_rows == '2|3|3' ]] || fail 'The SQLx fixture must cover both guilds and every event and RSVP state'
snapshot -d "$legacy" > "$scratch/before"
snapshot -d "$fresh" --schema-only > "$scratch/schema-fresh"
snapshot -d "$legacy" --schema-only --exclude-table=public._sqlx_migrations > "$scratch/schema-legacy"
diff -u "$scratch/schema-legacy" "$scratch/schema-fresh"

for label in 'SQLx baseline' 'SQLx restart'; do
    expect_failure "$label" "$refused" "$fake_token" "$legacy_url"
    assert_migrations "$legacy"
    snapshot -d "$legacy" > "$scratch/after"
    diff -u "$scratch/before" "$scratch/after"
done

if [[ -z $binary ]]; then
    for ((attempt=0; attempt<60; attempt++)); do
        probe=$(docker inspect -f '{{range .State.Health.Log}}{{println .ExitCode .Output}}{{end}}' "$run_id-probe")
        if grep -q '^1 Health check request failed:' <<< "$probe"; then break; fi
        sleep 1
    done
    ((attempt < 60)) || fail 'Docker HEALTHCHECK did not record exit 1'
fi
printf 'PASS: startup, PostgreSQL migrations, and health probe\n'
