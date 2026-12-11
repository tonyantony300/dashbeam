#!/usr/bin/env bash
# App Store signing for the iOS CI build (.github/workflows/ios.yml). Run after
# `tauri ios init`, before `tauri ios build`.
#
# Tauri's own CI signing (IOS_CERTIFICATE / APPLE_API_KEY) only signs the app
# target, which would leave the share extension unsigned or without its app
# group. This signs both targets manually with one Apple Distribution
# certificate and an App Store profile each, for the release configuration
# only, so local debug builds are untouched.
#
# Env:
#   IOS_DISTRIBUTION_CERTIFICATE           base64 .p12 (Apple Distribution)
#   IOS_DISTRIBUTION_CERTIFICATE_PASSWORD  its export password
#   IOS_APP_PROFILE                        base64 App Store .mobileprovision for the app
#   IOS_SHARE_EXTENSION_PROFILE            same, for the share extension
#   APPLE_DEVELOPMENT_TEAM                 team id
#   RUNNER_TEMP                            scratch dir for the keychain
set -euo pipefail

: "${IOS_DISTRIBUTION_CERTIFICATE:?}" "${IOS_DISTRIBUTION_CERTIFICATE_PASSWORD:?}"
: "${IOS_APP_PROFILE:?}" "${IOS_SHARE_EXTENSION_PROFILE:?}"
: "${APPLE_DEVELOPMENT_TEAM:?}" "${RUNNER_TEMP:?}"

root="$(cd "$(dirname "$0")/.." && pwd)"
apple_dir="$root/src-tauri/gen/apple"
# iOS uses its own bundle id (tauri.ios.conf.json); com.dashbeam.desktop was
# taken on the App Store side.
app_id="$(node -p "require('$root/src-tauri/tauri.ios.conf.json').identifier || require('$root/src-tauri/tauri.conf.json').identifier")"
extension_id="$app_id.ShareExtension"

# --- certificate -> temporary keychain ---------------------------------------
keychain="$RUNNER_TEMP/ios-signing.keychain-db"
keychain_password="$(openssl rand -base64 24)"
cert="$RUNNER_TEMP/ios-distribution.p12"
printf '%s' "$IOS_DISTRIBUTION_CERTIFICATE" | base64 --decode >"$cert"

security create-keychain -p "$keychain_password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$keychain_password" "$keychain"
security import "$cert" -P "$IOS_DISTRIBUTION_CERTIFICATE_PASSWORD" -A -t cert -f pkcs12 -k "$keychain"
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$keychain_password" "$keychain" >/dev/null
# shellcheck disable=SC2046 # word-split the existing keychain list on purpose
security list-keychains -d user -s "$keychain" $(security list-keychains -d user | tr -d '"')
rm -f "$cert"

if ! security find-identity -v -p codesigning "$keychain" | grep -q '"Apple Distribution: .*('"$APPLE_DEVELOPMENT_TEAM"')"'; then
	echo "ERROR: the .p12 holds no 'Apple Distribution' identity for team $APPLE_DEVELOPMENT_TEAM:" >&2
	security find-identity -v -p codesigning "$keychain" >&2
	exit 1
fi

# --- provisioning profiles ---------------------------------------------------
# Prints the installed profile's UUID after checking it is an App Store
# profile for the expected bundle id.
install_profile() {
	local base64="$1" bundle_id="$2" label="$3"
	local file="$RUNNER_TEMP/$label.mobileprovision" plist="$RUNNER_TEMP/$label.plist"
	printf '%s' "$base64" | base64 --decode >"$file"
	security cms -D -i "$file" >"$plist"

	local uuid app_identifier
	uuid="$(plutil -extract UUID raw "$plist")"
	app_identifier="$(plutil -extract Entitlements.application-identifier raw "$plist")"
	if [ "$app_identifier" != "$APPLE_DEVELOPMENT_TEAM.$bundle_id" ]; then
		echo "ERROR: $label profile is for '$app_identifier', expected '$APPLE_DEVELOPMENT_TEAM.$bundle_id'" >&2
		exit 1
	fi
	# Development and ad hoc profiles list devices; App Store ones do not.
	if plutil -extract ProvisionedDevices raw "$plist" >/dev/null 2>&1; then
		echo "ERROR: $label profile is not an App Store distribution profile" >&2
		exit 1
	fi

	# Xcode 16+ reads UserData; older Xcode reads MobileDevice.
	local dir
	for dir in "$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles" \
		"$HOME/Library/MobileDevice/Provisioning Profiles"; do
		mkdir -p "$dir"
		cp "$file" "$dir/$uuid.mobileprovision"
	done
	rm -f "$file" "$plist"
	echo "$uuid"
}

app_profile="$(install_profile "$IOS_APP_PROFILE" "$app_id" app)"
extension_profile="$(install_profile "$IOS_SHARE_EXTENSION_PROFILE" "$extension_id" share-extension)"
echo "app profile:             $app_profile"
echo "share extension profile: $extension_profile"

# --- Xcode project + export options -----------------------------------------
project="$(find "$apple_dir" -maxdepth 1 -name '*.xcodeproj' | head -1)"
[ -n "$project" ] || {
	echo "ERROR: no Xcode project in $apple_dir; run 'tauri ios init' first" >&2
	exit 1
}
ruby "$root/scripts/ios-ci-signing.rb" "$project" "$APPLE_DEVELOPMENT_TEAM" "$app_profile" "$extension_profile"

# tauri ios build merges its own keys (method, signingStyle, teamID) over this
# file; it leaves the per-bundle profiles alone when it is not signing itself.
export_options="$apple_dir/ExportOptions.plist"
cat >"$export_options" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>method</key>
	<string>app-store-connect</string>
	<key>signingStyle</key>
	<string>manual</string>
	<key>signingCertificate</key>
	<string>Apple Distribution</string>
	<key>teamID</key>
	<string>$APPLE_DEVELOPMENT_TEAM</string>
	<key>manageAppVersionAndBuildNumber</key>
	<false/>
	<key>provisioningProfiles</key>
	<dict>
		<key>$app_id</key>
		<string>$app_profile</string>
		<key>$extension_id</key>
		<string>$extension_profile</string>
	</dict>
</dict>
</plist>
EOF
plutil -lint "$export_options"
