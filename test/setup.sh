#!/usr/bin/env bash
set -euo pipefail

# ==============================================================================
# Configuration Variables
# ==============================================================================
BASE_URL="${BASE_URL:-http://localhost:8082}"
ADMIN_API_KEY="${ADMIN_API_KEY:-your_admin_api_key_here}"

# Tenant config
TENANT_NAME="${TENANT_NAME:-test tenant}"
TENANT_SLUG="${TENANT_SLUG:-t2}"
TENANT_DEFAULT_ROLE_SLUG="${TENANT_DEFAULT_ROLE_SLUG:-admin}"

# User config
USER_FULL_NAME="${USER_FULL_NAME:-t1}"
USER_USERNAME="${USER_USERNAME:-t1}"
USER_EMAIL="${USER_EMAIL:-t1@gmail.com}"
USER_PASSWORD="${USER_PASSWORD:-t1}"

# Membership config:
# - TARGET_ROLE_SLUG defaults to TENANT_DEFAULT_ROLE_SLUG ("admin")
# - MEMBERSHIP_ROLE_ID can still be set explicitly to bypass lookup if desired
TARGET_ROLE_SLUG="${TARGET_ROLE_SLUG:-$TENANT_DEFAULT_ROLE_SLUG}"
MEMBERSHIP_ROLE_ID="${MEMBERSHIP_ROLE_ID:-}"

# Destination config
DEST_NAME="${DEST_NAME:-local test destination}"
DEST_DESCRIPTION="${DEST_DESCRIPTION:-}"
DEST_KIND="${DEST_KIND:-http}"
DEST_URL="${DEST_URL:-http://host.docker.internal:3013/}"
DEST_TIMEOUT_SECONDS="${DEST_TIMEOUT_SECONDS:-30}"
DEST_RETRY_DELAY_MS="${DEST_RETRY_DELAY_MS:-200}"
DEST_MAX_ATTEMPTS="${DEST_MAX_ATTEMPTS:-2}"
DEST_HEADER_KEY="${DEST_HEADER_KEY:-x-test}"
DEST_HEADER_VAL="${DEST_HEADER_VAL:-testing}"

# Topic config
TOPIC_NAME="${TOPIC_NAME:-testing topic}"
TOPIC_DESCRIPTION="${TOPIC_DESCRIPTION:-this topic is created localy for testing}"
TOPIC_PATH="${TOPIC_PATH:-user.created}"

# ==============================================================================
# Dependency & Helper Checks
# ==============================================================================
for cmd in curl jq; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "Error: '$cmd' is required but not installed." >&2
    exit 1
  fi
done

extract_id() {
  local json="$1"
  local field_hint="${2:-id}"
  echo "$json" | jq -r "
    .${field_hint} //
    .id //
    .data.${field_hint} //
    .data.id //
    .tenant.id //
    .user.id //
    .destination.id //
    .topic.id //
    empty
  "
}

extract_token() {
  local json="$1"
  echo "$json" | jq -r "
    .access_token //
    .token //
    .jwt //
    .data.access_token //
    .data.token //
    empty
  "
}

admin_req() {
  local method="$1"
  local path="$2"
  local data="${3:-}"

  if [[ -n "$data" ]]; then
    curl -sS -f -X "$method" "${BASE_URL}${path}" \
      -H "Accept: application/json" \
      -H "Content-Type: application/json" \
      -H "X-Admin-API-Key: ${ADMIN_API_KEY}" \
      --data-raw "$data"
  else
    curl -sS -f -X "$method" "${BASE_URL}${path}" \
      -H "Accept: application/json" \
      -H "X-Admin-API-Key: ${ADMIN_API_KEY}"
  fi
}

user_req() {
  local method="$1"
  local path="$2"
  local token="$3"
  local data="${4:-}"

  if [[ -n "$data" ]]; then
    curl -sS -f -X "$method" "${BASE_URL}${path}" \
      -H "Accept: application/json" \
      -H "Authorization: Bearer ${token}" \
      -H "Content-Type: application/json" \
      --data-raw "$data"
  else
    curl -sS -f -X "$method" "${BASE_URL}${path}" \
      -H "Accept: application/json" \
      -H "Authorization: Bearer ${token}"
  fi
}

resolve_role_id() {
  local role_slug="$1"
  local roles_json
  roles_json=$(admin_req "GET" "/iam/roles")

  echo "$roles_json" | jq -r --arg slug "$role_slug" '
    (
      if type == "array" then .
      elif (.roles | type) == "array" then .roles
      elif (.data | type) == "array" then .data
      elif (.data.roles | type) == "array" then .data.roles
      elif (.items | type) == "array" then .items
      else []
      end
    )
    | map(select((.slug // "") == $slug or ((.name // "" | ascii_downcase) == ($slug | ascii_downcase))))
    | .[0].id // .[0].role_id // empty
  '
}

# ==============================================================================
# Step 0: Verify Admin Auth & Resolve Role ID
# ==============================================================================
echo "[1/8] Checking admin auth..."
admin_req "GET" "/iam/auth/me" >/dev/null

echo "[2/8] Resolving role ID for slug '${TARGET_ROLE_SLUG}'..."
if [[ -z "$MEMBERSHIP_ROLE_ID" ]]; then
  MEMBERSHIP_ROLE_ID=$(resolve_role_id "$TARGET_ROLE_SLUG")
fi

if [[ -z "$MEMBERSHIP_ROLE_ID" ]]; then
  echo "Error: Could not resolve role_id for slug '${TARGET_ROLE_SLUG}' from /iam/roles." >&2
  exit 1
fi

# ==============================================================================
# Step 1: Create Tenant
# ==============================================================================
echo "[3/8] Creating tenant '${TENANT_NAME}' (${TENANT_SLUG})..."
tenant_payload=$(jq -nc \
  --arg name "$TENANT_NAME" \
  --arg slug "$TENANT_SLUG" \
  --arg role "$TENANT_DEFAULT_ROLE_SLUG" \
  '{name: $name, slug: $slug, default_role_slug: $role}')

tenant_resp=$(admin_req "POST" "/iam/tenants" "$tenant_payload")
TENANT_ID=$(extract_id "$tenant_resp" "tenant_id")
if [[ -z "$TENANT_ID" ]]; then
  echo "Error: Failed to extract TENANT_ID from response: $tenant_resp" >&2
  exit 1
fi

# ==============================================================================
# Step 2: Create User
# ==============================================================================
echo "[4/8] Creating user '${USER_USERNAME}'..."
user_payload=$(jq -nc \
  --arg full_name "$USER_FULL_NAME" \
  --arg username "$USER_USERNAME" \
  --arg email "$USER_EMAIL" \
  --arg password "$USER_PASSWORD" \
  '{full_name: $full_name, username: $username, email: $email, password: $password}')

user_resp=$(admin_req "POST" "/iam/users" "$user_payload")
USER_ID=$(extract_id "$user_resp" "user_id")
if [[ -z "$USER_ID" ]]; then
  echo "Error: Failed to extract USER_ID from response: $user_resp" >&2
  exit 1
fi

# ==============================================================================
# Step 3: Link User to Tenant (Membership)
# ==============================================================================
echo "[5/8] Linking user ${USER_ID} to tenant ${TENANT_ID} with role ${MEMBERSHIP_ROLE_ID}..."
membership_payload=$(jq -nc \
  --arg user_id "$USER_ID" \
  --arg role_id "$MEMBERSHIP_ROLE_ID" \
  '{user_id: $user_id, role_id: $role_id}')

membership_resp=$(admin_req "POST" "/iam/tenants/${TENANT_ID}/memberships" "$membership_payload")
MEMBERSHIP_ID=$(extract_id "$membership_resp" "membership_id" || true)

# ==============================================================================
# Step 4: Login as User to Obtain Bearer Token
# ==============================================================================
echo "[6/8] Logging in as '${USER_USERNAME}'..."
login_payload=$(jq -nc \
  --arg username "$USER_USERNAME" \
  --arg password "$USER_PASSWORD" \
  '{username: $username, password: $password}')

login_resp=$(curl -sS -f -X "POST" "${BASE_URL}/iam/auth/login" \
  -H "Accept: application/json" \
  -H "Content-Type: application/json" \
  --data-raw "$login_payload")

USER_TOKEN=$(extract_token "$login_resp")
if [[ -z "$USER_TOKEN" ]]; then
  echo "Error: Failed to extract Bearer token from login response: $login_resp" >&2
  exit 1
fi

# ==============================================================================
# Step 5: Create Destination
# ==============================================================================
echo "[7/8] Creating destination '${DEST_NAME}'..."
dest_payload=$(jq -nc \
  --arg name "$DEST_NAME" \
  --arg description "$DEST_DESCRIPTION" \
  --arg kind "$DEST_KIND" \
  --arg destination_url "$DEST_URL" \
  --argjson delivery_timeout_seconds "$DEST_TIMEOUT_SECONDS" \
  --argjson retry_delay_ms "$DEST_RETRY_DELAY_MS" \
  --argjson max_attempts "$DEST_MAX_ATTEMPTS" \
  --arg hdr_k "$DEST_HEADER_KEY" \
  --arg hdr_v "$DEST_HEADER_VAL" \
  '{
    name: $name,
    description: $description,
    kind: $kind,
    destination_url: $destination_url,
    delivery_timeout_seconds: $delivery_timeout_seconds,
    retry_delay_ms: $retry_delay_ms,
    max_attempts: $max_attempts,
    headers: { ($hdr_k): $hdr_v }
  }')

dest_resp=$(user_req "POST" "/iam/tenants/${TENANT_ID}/destinations" "$USER_TOKEN" "$dest_payload")
DESTINATION_ID=$(extract_id "$dest_resp" "destination_id")
if [[ -z "$DESTINATION_ID" ]]; then
  echo "Error: Failed to extract DESTINATION_ID from response: $dest_resp" >&2
  exit 1
fi

# ==============================================================================
# Step 6: Create Topic & Link Destination
# ==============================================================================
echo "[8/8] Creating topic '${TOPIC_NAME}' (${TOPIC_PATH}) and linking destination..."
topic_payload=$(jq -nc \
  --arg name "$TOPIC_NAME" \
  --arg description "$TOPIC_DESCRIPTION" \
  --arg path "$TOPIC_PATH" \
  '{name: $name, description: $description, path: $path}')

topic_resp=$(user_req "POST" "/iam/tenants/${TENANT_ID}/topics" "$USER_TOKEN" "$topic_payload")
TOPIC_ID=$(extract_id "$topic_resp" "topic_id")
if [[ -z "$TOPIC_ID" ]]; then
  echo "Error: Failed to extract TOPIC_ID from response: $topic_resp" >&2
  exit 1
fi

user_req "PUT" "/iam/tenants/${TENANT_ID}/topics/${TOPIC_ID}/destinations/${DESTINATION_ID}" "$USER_TOKEN" >/dev/null

# ==============================================================================
# Summary Output
# ==============================================================================
cat <<EOF

==============================================================================
Provisioning Complete
==============================================================================
Base URL        : ${BASE_URL}
Tenant ID       : ${TENANT_ID}
Tenant Name     : ${TENANT_NAME}
Tenant Slug     : ${TENANT_SLUG}
User ID         : ${USER_ID}
Username        : ${USER_USERNAME}
User Email      : ${USER_EMAIL}
Role Slug       : ${TARGET_ROLE_SLUG}
Role ID         : ${MEMBERSHIP_ROLE_ID}
Membership ID   : ${MEMBERSHIP_ID:-N/A}
Destination ID  : ${DESTINATION_ID}
Destination Name: ${DEST_NAME}
Destination URL : ${DEST_URL}
Topic ID        : ${TOPIC_ID}
Topic Name      : ${TOPIC_NAME}
Topic Path      : ${TOPIC_PATH}
Bearer Token    : ${USER_TOKEN}
==============================================================================
EOF