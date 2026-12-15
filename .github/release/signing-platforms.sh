#!/usr/bin/env bash
# Discover missing configuration in the protected environment, never in a build.
# Only absence is optional. Permission errors and broken signing are fatal.
# shellcheck source=.github/release/lib.sh
. "$(dirname "$0")/lib.sh"

err=$(mktemp)
trap 'rm -f "$err"' EXIT
has_secret() {
  local length
  if length=$(aws secretsmanager get-secret-value --region us-east-1 --secret-id "$1" \
      --query "length(SecretString || '')" --output text 2>"$err"); then
    [[ "$length" =~ ^[0-9]+$ ]] || die "Invalid configuration response for $1."
    [[ "$length" != 0 ]]
  elif grep -q '(ResourceNotFoundException)' "$err"; then
    return 1
  else
    die "Could not check $1; refusing to treat an AWS failure as missing configuration."
  fi
}

missing=()
report() {
  local platform=$1
  if (( ${#missing[@]} )); then
    echo "$platform=false" >> "$GITHUB_OUTPUT"
    echo "Omitted **$platform**: missing ${missing[*]}." >> "$GITHUB_STEP_SUMMARY"
    incomplete=true
  else
    echo "$platform=true" >> "$GITHUB_OUTPUT"
    echo "Included **$platform**." >> "$GITHUB_STEP_SUMMARY"
  fi
}

incomplete=false
if [[ -z "$CRYPT_RELEASE_ROLE_ARN" ]]; then missing+=(CRYPT_RELEASE_ROLE_ARN)
elif ! has_secret crypt/release/RELEASE_SIGNING_KEY; then missing+=(RELEASE_SIGNING_KEY)
fi
# Linux is signed by the digest map. All downloads on both feeds need this key.
common=("${missing[@]}")
report linux
for name in APPLE_NOTARY_KEY_ID APPLE_NOTARY_ISSUER_ID; do
  [[ -n "${!name:-}" ]] || missing+=("$name")
done
if [[ -n "$CRYPT_RELEASE_ROLE_ARN" ]]; then
  for name in shared/APPLE_SIGNING_CERTIFICATE shared/APPLE_NOTARY_KEY; do
    has_secret "$name" || missing+=("$name")
  done
fi
report macos
missing=("${common[@]}")
for name in AZURE_CLIENT_ID AZURE_TENANT_ID AZURE_SUBSCRIPTION_ID AZURE_TRUSTED_SIGNING_ENDPOINT \
    AZURE_TRUSTED_SIGNING_ACCOUNT_NAME AZURE_TRUSTED_SIGNING_CERTIFICATE_PROFILE; do
  [[ -n "${!name:-}" ]] || missing+=("$name")
done
report windows
[[ "$CHANNEL" != stable || "$incomplete" == false ]] || die "Stable requires all three signed platforms."
