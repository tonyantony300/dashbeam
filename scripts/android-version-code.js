// Play Store versionCode for an app version.
//
// Tauri's default is major*1000000 + minor*1000 + patch. A scrapped 0.8.0
// reached Play production as 8000, so codes are offset by 1000 to stay above
// it: 0.7.3 -> 8003, 0.8.0 -> 9000. Play rejects any code that goes down,
// so never lower the offset.
export const ANDROID_VERSION_CODE_OFFSET = 1000

export function androidVersionCode(version) {
	const match = /^(\d+)\.(\d+)\.(\d+)$/.exec(version)
	if (!match) {
		throw new Error(`Cannot derive an Android versionCode from "${version}"`)
	}
	const [major, minor, patch] = match.slice(1).map(Number)
	if (minor > 999 || patch > 999) {
		throw new Error(`Version "${version}" has a minor or patch above 999`)
	}
	return major * 1_000_000 + minor * 1000 + patch + ANDROID_VERSION_CODE_OFFSET
}

// Matches the versionCode line in src-tauri/tauri.android.conf.json.
export const VERSION_CODE_RE = /^(\t+"versionCode":\s*)\d+/m
