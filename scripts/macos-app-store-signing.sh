#!/usr/bin/env bash
# Signing setup for the Mac App Store build (.github/workflows/macos-app-store.yml).
# Run before `tauri build --config src-tauri/tauri.macos-appstore.conf.json`.
#
# The app is signed with the same Apple Distribution certificate as iOS (one
# certificate covers every platform); the .pkg around it needs a separate
# Mac Installer Distribution certificate.
#
# Env:
#   IOS_DISTRIBUTION_CERTIFICATE           base64 .p12 (Apple Distribution)
#   IOS_DISTRIBUTION_CERTIFICATE_PASSWORD  its export password
#   MAC_INSTALLER_CERTIFICATE              base64 .p12 (Mac Installer Distribution)
#   MAC_INSTALLER_CERTIFICATE_PASSWORD     its export password
#   MACOS_APP_STORE_PROFILE                base64 Mac App Store .provisionprofile
#   APPLE_DEVELOPMENT_TEAM                 team id
#   RUNNER_TEMP                            scratch dir for the keychain
#   GITHUB_ENV                             receives MAC_INSTALLER_IDENTITY
set -euo pipefail

: "${IOS_DISTRIBUTION_CERTIFICATE:?}" "${IOS_DISTRIBUTION_CERTIFICATE_PASSWORD:?}"
: "${MAC_INSTALLER_CERTIFICATE:?}" "${MAC_INSTALLER_CERTIFICATE_PASSWORD:?}"
: "${MACOS_APP_STORE_PROFILE:?}" "${APPLE_DEVELOPMENT_TEAM:?}" "${RUNNER_TEMP:?}" "${GITHUB_ENV:?}"

root="$(cd "$(dirname "$0")/.." && pwd)"
app_id="$(node -p "require('$root/src-tauri/tauri.macos-appstore.conf.json').identifier")"

# --- certificates -> temporary keychain --------------------------------------
keychain="$RUNNER_TEMP/macos-signing.keychain-db"
keychain_password="$(openssl rand -base64 24)"
security create-keychain -p "$keychain_password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$keychain_password" "$keychain"

import_p12() { # <base64> <password> <label>
	local file="$RUNNER_TEMP/$3.p12"
	printf '%s' "$1" | base64 --decode >"$file"
	security import "$file" -P "$2" -A -t cert -f pkcs12 -k "$keychain"
	rm -f "$file"
}
import_p12 "$IOS_DISTRIBUTION_CERTIFICATE" "$IOS_DISTRIBUTION_CERTIFICATE_PASSWORD" distribution
import_p12 "$MAC_INSTALLER_CERTIFICATE" "$MAC_INSTALLER_CERTIFICATE_PASSWORD" installer
security set-key-partition-list -S apple-tool:,apple:,codesign:,productbuild: -s -k "$keychain_password" "$keychain" >/dev/null
# shellcheck disable=SC2046 # word-split the existing keychain list on purpose
security list-keychains -d user -s "$keychain" $(security list-keychains -d user | tr -d '"')

if ! security find-identity -v -p codesigning "$keychain" | grep -q '"Apple Distribution: .*('"$APPLE_DEVELOPMENT_TEAM"')"'; then
	echo "ERROR: no 'Apple Distribution' identity for team $APPLE_DEVELOPMENT_TEAM:" >&2
	security find-identity -v -p codesigning "$keychain" >&2
	exit 1
fi
# Mac Installer Distribution certificates are named "3rd Party Mac Developer Installer: ...".
installer_identity="$(security find-identity -v "$keychain" |
	sed -n 's/.*"\(3rd Party Mac Developer Installer: .*('"$APPLE_DEVELOPMENT_TEAM"')\)".*/\1/p' | head -1)"
if [ -z "$installer_identity" ]; then
	echo "ERROR: no Mac Installer Distribution identity for team $APPLE_DEVELOPMENT_TEAM:" >&2
	security find-identity -v "$keychain" >&2
	exit 1
fi
echo "MAC_INSTALLER_IDENTITY=$installer_identity" >>"$GITHUB_ENV"
echo "installer identity: $installer_identity"

# --- provisioning profile ----------------------------------------------------
profile="$root/src-tauri/macos/embedded.provisionprofile"
plist="$RUNNER_TEMP/macos-profile.plist"
printf '%s' "$MACOS_APP_STORE_PROFILE" | base64 --decode >"$profile"
security cms -D -i "$profile" >"$plist"

app_identifier="$(/usr/libexec/PlistBuddy -c 'Print :Entitlements:com.apple.application-identifier' "$plist")"
if [ "$app_identifier" != "$APPLE_DEVELOPMENT_TEAM.$app_id" ]; then
	echo "ERROR: profile is for '$app_identifier', expected '$APPLE_DEVELOPMENT_TEAM.$app_id'" >&2
	exit 1
fi
if ! plutil -extract Platform xml1 -o - "$plist" | grep -q '<string>OSX</string>'; then
	echo "ERROR: profile is not a macOS profile" >&2
	exit 1
fi
# Development profiles list devices; Mac App Store ones do not.
if plutil -extract ProvisionedDevices raw "$plist" >/dev/null 2>&1; then
	echo "ERROR: profile is not a Mac App Store distribution profile" >&2
	exit 1
fi
echo "profile: $(plutil -extract Name raw "$plist") ($(plutil -extract UUID raw "$plist"))"
rm -f "$plist"
