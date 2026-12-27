#!/usr/bin/env bash
# Deploys one published image digest to the Coolify application and waits for the rollout.
# The log must never contain the token or an API response body. Known refusal messages are safe to print.
set -euo pipefail

: "${COOLIFY_API_TOKEN:?Add the COOLIFY_API_TOKEN secret to the production environment}"
: "${IMAGE_DIGEST:?}" "${GITHUB_SHA:?}" "${GITHUB_REPOSITORY:?}" "${GH_TOKEN:?}"

api=https://coolify.fell-mirach.ts.net/api/v1
app=qxpzntsv80xm6k36j0c6ovvz
image=ghcr.io/jfranciscosousa/rally-bot
health=https://rally.jfranciscosousa.com/health
poll_seconds=${POLL_SECONDS:-10}

die() {
  echo "::error::$*" >&2
  exit 1
}

[[ $IMAGE_DIGEST =~ ^sha256:[0-9a-f]{64}$ ]] || die "The image digest is missing or malformed."
tag="sha256-${IMAGE_DIGEST#sha256:}"

response=$(mktemp)
trap 'rm -f "$response"' EXIT

# Writes the body to $response. Fails on any status other than 2xx. Does not retry or follow redirects.
request() {
  local method=$1 path=$2 status
  shift 2
  status=$(curl --ipv4 --silent --show-error --connect-timeout 10 --max-time 60 \
    --request "$method" --output "$response" --write-out '%{http_code}' \
    --header @<(printf 'Authorization: Bearer %s\n' "$COOLIFY_API_TOKEN") \
    --header 'Accept: application/json' --header 'Content-Type: application/json' \
    "$@" "$api$path") || return 1
  [[ $status == 2?? ]] || {
    echo "Coolify returned HTTP $status for $method $path" >&2
    reason=$(jq --raw-output '.message // empty' "$response" 2>/dev/null) || reason=
    case $reason in
      "You are not allowed to access the API." | "API is disabled." | "Missing required permissions: "* | "This API token "*)
        echo "Reason: $reason" >&2
        ;;
    esac
    return 1
  }
}

# Succeeds only if the jq filter is true for the last response.
check() {
  jq --exit-status --arg app "$app" --arg image "$image" --arg tag "$tag" "$1" "$response" >/dev/null 2>&1
}

# shellcheck disable=SC2016 # These are jq variables.
is_app='.uuid == $app and .build_pack == "dockerimage" and .docker_registry_image_name == $image'

head=$(gh api "repos/$GITHUB_REPOSITORY/git/ref/heads/master" --jq .object.sha) ||
  die "Cannot read the master branch."
if [[ $head != "$GITHUB_SHA" ]]; then
  echo "::notice::Not deployed. $GITHUB_SHA is no longer the head of master."
  exit 0
fi

request GET "/applications/$app" || die "Cannot read the application."
check "$is_app" || die "The application is not the expected Docker Image application. Nothing changed."

request PATCH "/applications/$app" --data "$(jq -n --arg tag "$tag" '{
  docker_registry_image_tag: $tag,
  health_check_enabled: true,
  health_check_type: "cmd",
  health_check_command: "/bot healthcheck"
}')" || die "Cannot update the application."

request GET "/applications/$app" || die "Cannot read the application after the update."
check "$is_app and .docker_registry_image_tag == \$tag" || die "The image pin did not persist."
check '(.health_check_enabled == true or .health_check_enabled == 1) and .health_check_type == "cmd"' ||
  die "The health check settings did not persist."
# Coolify returns the command only to tokens with read:sensitive, which also exposes the app secrets.
if check 'has("health_check_command")'; then
  check '.health_check_command == "/bot healthcheck"' || die "The health check command did not persist."
else
  echo "::notice::Coolify hides health_check_command from this token. The PATCH was accepted."
fi

request POST /deploy --data "$(jq -n --arg uuid "$app" '{uuid: $uuid}')" ||
  die "The deploy request failed. It can still be queued: check Coolify before you run this job again."
# Coolify returns the UUID of an older deployment when one is already queued. That one can use an old pin.
deployment=$(jq --raw-output --arg app "$app" '
  .deployments
  | select(length == 1)
  | .[0]
  | select(.resource_uuid == $app and (.message | endswith("deployment queued.")))
  | .deployment_uuid // empty
' "$response" 2>/dev/null) || deployment=
[[ $deployment =~ ^[A-Za-z0-9_-]+$ ]] ||
  die "Coolify did not queue a new deployment. Check Coolify before you run this job again."
echo "Deployment $deployment queued for $GITHUB_SHA ($IMAGE_DIGEST)."

deadline=$((SECONDS + ${ROLLOUT_TIMEOUT_SECONDS:-900}))
while :; do
  state=unknown
  if request GET "/deployments/$deployment"; then
    state=$(jq --raw-output '.status' "$response" 2>/dev/null) || state=unknown
  fi
  case $state in
    finished) break ;;
    failed) die "Deployment $deployment failed." ;;
    cancelled-by-user) die "Deployment $deployment was cancelled." ;;
    skipped) die "Deployment $deployment was skipped." ;;
  esac
  ((SECONDS < deadline)) || die "Deployment $deployment did not finish in time. It can still be running."
  sleep "$poll_seconds"
done

request GET "/applications/$app" || die "Cannot read the application after the rollout."
check "$is_app and .docker_registry_image_tag == \$tag" || die "The image pin changed during the rollout."

for attempt in {1..12}; do
  status=$(curl --silent --output /dev/null --max-time 10 --write-out '%{http_code}' "$health") || status=000
  [[ $status == 200 ]] && break
  ((attempt < 12)) || die "Health check returned HTTP $status after deployment $deployment."
  sleep "$poll_seconds"
done

summary="Deployed commit $GITHUB_SHA, digest $IMAGE_DIGEST, deployment $deployment."
echo "$summary"
echo "$summary" >>"${GITHUB_STEP_SUMMARY:-/dev/null}"
