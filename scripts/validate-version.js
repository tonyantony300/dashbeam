#!/usr/bin/env node

import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { androidVersionCode } from './android-version-code.js'
import { changelogProblems, changelogVersions } from './changelog.js'

const __filename = fileURLToPath(import.meta.url)
const __dirname = path.dirname(__filename)

const rootPackageJsonPath = path.join(__dirname, '../package.json')
const tauriConfigPath = path.join(__dirname, '../src-tauri/tauri.conf.json')
const androidConfigPath = path.join(
	__dirname,
	'../src-tauri/tauri.android.conf.json'
)
const cargoTomlPath = path.join(__dirname, '../src-tauri/Cargo.toml')
const cliCargoTomlPath = path.join(__dirname, '../engine/cli/Cargo.toml')
const engineLockPath = path.join(__dirname, '../engine/Cargo.lock')
const readmePath = path.join(__dirname, '../README.md')

const rootPackageJson = JSON.parse(fs.readFileSync(rootPackageJsonPath, 'utf8'))
const sourceVersion = rootPackageJson.version

if (!sourceVersion) {
	console.error('Error: No version found in src-tauri/package.json')
	process.exit(1)
}

const versions = {
	'package.json': JSON.parse(fs.readFileSync(rootPackageJsonPath, 'utf8'))
		.version,
	'src-tauri/tauri.conf.json': JSON.parse(
		fs.readFileSync(tauriConfigPath, 'utf8')
	).version,
	'src-tauri/Cargo.toml': (() => {
		const cargoToml = fs.readFileSync(cargoTomlPath, 'utf8')
		const match = cargoToml.match(/^version = "([\d.]+)"/m)
		return match ? match[1] : null
	})(),
	'engine/cli/Cargo.toml': (() => {
		const cargoToml = fs.readFileSync(cliCargoTomlPath, 'utf8')
		const match = cargoToml.match(/^version = "([\d.]+)"/m)
		return match ? match[1] : null
	})(),
	'engine/Cargo.lock (dashbeam-cli)': (() => {
		const lock = fs.readFileSync(engineLockPath, 'utf8')
		const match = lock.match(/name = "dashbeam-cli"\r?\nversion = "([\d.]+)"/)
		return match ? match[1] : null
	})(),
	'README.md badge': (() => {
		const readme = fs.readFileSync(readmePath, 'utf8')
		const match = readme.match(
			/\[badge-version\]:\s*https:\/\/img\.shields\.io\/badge\/version-([\d.]+)-blue/
		)
		return match ? match[1] : null
	})(),
}

let allMatch = true
const mismatches = []

for (const [file, version] of Object.entries(versions)) {
	if (version !== sourceVersion) {
		allMatch = false
		mismatches.push({ file, found: version, expected: sourceVersion })
	}
}

if (!allMatch) {
	console.error('Version mismatch detected!')
	mismatches.forEach(({ file, found, expected }) => {
		console.error(`  - ${file}: found "${found}", expected "${expected}"`)
	})
	process.exit(1)
}

const expectedCode = androidVersionCode(sourceVersion)
const actualCode = JSON.parse(fs.readFileSync(androidConfigPath, 'utf8')).bundle
	?.android?.versionCode
if (actualCode !== expectedCode) {
	console.error(
		`Android versionCode mismatch: tauri.android.conf.json has ${actualCode}, expected ${expectedCode}. Run pnpm sync-version.`
	)
	process.exit(1)
}

// The app, the update manifest and the GitHub release all take their notes
// from this entry, so a version cannot ship without one.
// Older entries are checked too: the Changelog page shows all of them.
const problems = [...new Set([sourceVersion, ...changelogVersions()])].flatMap(
	(version) => changelogProblems(version)
)
if (problems.length > 0) {
	console.error('Changelog is not ready:')
	for (const problem of problems) {
		console.error(`  - ${problem}`)
	}
	process.exit(1)
}

process.exit(0)
