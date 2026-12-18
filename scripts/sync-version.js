#!/usr/bin/env node

import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { androidVersionCode, VERSION_CODE_RE } from './android-version-code.js'

const __filename = fileURLToPath(import.meta.url)
const __dirname = path.dirname(__filename)

const rootPackageJsonPath = path.join(__dirname, '../package.json')
const tauriConfigPath = path.join(__dirname, '../src-tauri/tauri.conf.json')
const androidConfigPath = path.join(
	__dirname,
	'../src-tauri/tauri.android.conf.json'
)
const cargoTomlPath = path.join(__dirname, '../src-tauri/Cargo.toml')
// The headless CLI (`dashbeam --version`) ships with the same version.
const cliCargoTomlPath = path.join(__dirname, '../engine/cli/Cargo.toml')
const engineLockPath = path.join(__dirname, '../engine/Cargo.lock')
const readmePath = path.join(__dirname, '../README.md')
const translatedReadmeDir = path.join(__dirname, '../docs/readme')

const rootPackageJson = JSON.parse(fs.readFileSync(rootPackageJsonPath, 'utf8'))
const version = rootPackageJson.version

if (!version) {
	console.error('Error: No version found in package.json')
	process.exit(1)
}

// Replace in place rather than re-serialise, so a bump stays a one-line diff.
const tauriConfig = fs.readFileSync(tauriConfigPath, 'utf8')
const tauriVersionRe = /^(\t"version":\s*")[^"]+(")/m
if (!tauriVersionRe.test(tauriConfig)) {
	console.error('Error: No top-level "version" in tauri.conf.json')
	process.exit(1)
}
fs.writeFileSync(
	tauriConfigPath,
	tauriConfig.replace(tauriVersionRe, `$1${version}$2`)
)

const androidConfig = fs.readFileSync(androidConfigPath, 'utf8')
if (!VERSION_CODE_RE.test(androidConfig)) {
	console.error('Error: No "versionCode" in tauri.android.conf.json')
	process.exit(1)
}
fs.writeFileSync(
	androidConfigPath,
	androidConfig.replace(VERSION_CODE_RE, `$1${androidVersionCode(version)}`)
)

let cargoToml = fs.readFileSync(cargoTomlPath, 'utf8')
cargoToml = cargoToml.replace(/^version = "[\d.]+"/m, `version = "${version}"`)
fs.writeFileSync(cargoTomlPath, cargoToml)

let cliCargoToml = fs.readFileSync(cliCargoTomlPath, 'utf8')
cliCargoToml = cliCargoToml.replace(
	/^version = "[\d.]+"/m,
	`version = "${version}"`
)
fs.writeFileSync(cliCargoTomlPath, cliCargoToml)

// Keep the lockfile entry in step, so `--locked` builds accept the bump.
const cliLockEntry = /(name = "dashbeam-cli"\r?\nversion = ")[^"]+(")/
let engineLock = fs.readFileSync(engineLockPath, 'utf8')
if (!cliLockEntry.test(engineLock)) {
	console.error('engine/Cargo.lock has no dashbeam-cli entry')
	process.exit(1)
}
engineLock = engineLock.replace(cliLockEntry, `$1${version}$2`)
fs.writeFileSync(engineLockPath, engineLock)

// Root README plus the translations in docs/readme/.
const readmePaths = [
	readmePath,
	...fs
		.readdirSync(translatedReadmeDir)
		.filter((name) => name.endsWith('.md'))
		.map((name) => path.join(translatedReadmeDir, name)),
]

for (const file of readmePaths) {
	let readme = fs.readFileSync(file, 'utf8')
	readme = readme.replace(/\/download\/v[\d.]+/g, `/download/v${version}`)
	// Release artifacts are named from tauri productName ("DashBeam").
	readme = readme.replace(/DashBeam_[\d.]+_/g, `DashBeam_${version}_`)
	readme = readme.replace(/DashBeam-v[\d.]+-/g, `DashBeam-v${version}-`)
	readme = readme.replace(/DashBeam-[\d.]+-1\./g, `DashBeam-${version}-1.`)
	readme = readme.replace(/dashbeam-cli_[\d.]+_/g, `dashbeam-cli_${version}_`)
	readme = readme.replace(
		/\[badge-version\]:\s*https:\/\/img\.shields\.io\/badge\/version-[\d.]+-blue/g,
		`[badge-version]: https://img.shields.io/badge/version-${version}-blue`
	)
	fs.writeFileSync(file, readme)
}
