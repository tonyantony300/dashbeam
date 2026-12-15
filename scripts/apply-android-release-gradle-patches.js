#!/usr/bin/env node

import { spawnSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const __dirname = path.dirname(fileURLToPath(import.meta.url))
const rootDir = path.resolve(__dirname, '..')
const buildGradle = path.join(
	rootDir,
	'src-tauri/gen/android/app/build.gradle.kts'
)
const keystoreProps = path.join(
	rootDir,
	'src-tauri/gen/android/keystore.properties'
)
const patchDir = path.join(__dirname, 'patches')

function gitApply(patchFile) {
	const rel = path.relative(rootDir, patchFile)
	const r = spawnSync('git', ['apply', rel], {
		cwd: rootDir,
		stdio: 'inherit',
	})
	return r.status === 0
}

if (!fs.existsSync(buildGradle)) {
	console.error('apply-android-release-gradle-patches: missing', buildGradle)
	console.error('Run `npx tauri android build --apk` (or android init) first.')
	process.exit(1)
}

let content = fs.readFileSync(buildGradle, 'utf8')

if (!content.includes('dependenciesInfo')) {
	const p = path.join(patchDir, '01-fdroid-gradle.patch')
	if (!gitApply(p)) {
		console.error(
			'apply-android-release-gradle-patches: 01-fdroid-gradle.patch failed.',
			'Regenerate against scripts/patches/android-app-build.gradle.kts.vanilla if Tauri updated the template.'
		)
		process.exit(1)
	}
	console.log('apply-android-release-gradle-patches: applied', path.basename(p))
} else {
	console.log(
		'apply-android-release-gradle-patches: skip 01 (dependenciesInfo already present)'
	)
}

// Android 17 (API 37) blocks LAN access (mDNS, direct LAN paths) for apps targeting
// it unless they request ACCESS_LOCAL_NETWORK at runtime. Hold targetSdk at 36 until
// that flow exists, even when the Tauri template moves ahead.
const MAX_TARGET_SDK = 36
content = fs.readFileSync(buildGradle, 'utf8')
const targetSdkMatch = content.match(/targetSdk\s*=\s*(\d+)/)
if (!targetSdkMatch) {
	console.error(
		'apply-android-release-gradle-patches: no `targetSdk = N` in',
		buildGradle
	)
	process.exit(1)
}
if (Number(targetSdkMatch[1]) > MAX_TARGET_SDK) {
	content = content.replace(
		/targetSdk\s*=\s*\d+/,
		`targetSdk = ${MAX_TARGET_SDK}`
	)
	fs.writeFileSync(buildGradle, content)
	console.log(
		`apply-android-release-gradle-patches: pinned targetSdk ${targetSdkMatch[1]} -> ${MAX_TARGET_SDK}`
	)
}

content = fs.readFileSync(buildGradle, 'utf8')
if (!content.includes('androidx.dynamicanimation:dynamicanimation:1.0.0')) {
	const p = path.join(patchDir, '03-android9-dynamicanimation.patch')
	if (!gitApply(p)) {
		console.error(
			'apply-android-release-gradle-patches: 03-android9-dynamicanimation.patch failed.'
		)
		process.exit(1)
	}
	console.log('apply-android-release-gradle-patches: applied', path.basename(p))
} else {
	console.log(
		'apply-android-release-gradle-patches: skip 03 (Android 9 dynamicanimation constraint already present)'
	)
}

content = fs.readFileSync(buildGradle, 'utf8')
const needsSigningPatch =
	fs.existsSync(keystoreProps) &&
	!(content.includes('signingConfigs') && content.includes('create("release")'))

if (needsSigningPatch) {
	const p = path.join(patchDir, '02-signing-gradle.patch')
	if (!gitApply(p)) {
		console.error(
			'apply-android-release-gradle-patches: 02-signing-gradle.patch failed.'
		)
		process.exit(1)
	}
	console.log('apply-android-release-gradle-patches: applied', path.basename(p))
} else if (fs.existsSync(keystoreProps)) {
	console.log(
		'apply-android-release-gradle-patches: skip 02 (release signing already present)'
	)
}
