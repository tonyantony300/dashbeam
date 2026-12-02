import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
	buildDraftEntry,
	commitsFromSubjects,
	composeReleaseBody,
} from './generate-release-notes.js'

test('a draft entry groups features, fixes and improvements by area', () => {
	const commits = commitsFromSubjects([
		'feat(send): send text as a message',
		'fix(android): stop the store probe failing',
		'chore(release): bump version to 0.7.4',
		'perf(discovery): re-enumerate interfaces less often',
	])
	assert.equal(
		buildDraftEntry(commits),
		[
			'## Highlights',
			'',
			'- **Send** - Send text as a message',
			'',
			'## Bug fixes',
			'',
			'- **Android** - Stop the store probe failing',
			'',
			'## Improvements',
			'',
			'- **Discovery** - Re-enumerate interfaces less often',
			'',
		].join('\n')
	)
})

test('a draft entry has no section for a kind of change that did not happen', () => {
	const commits = commitsFromSubjects(['fix(tray): show the icon on Linux'])
	assert.equal(
		buildDraftEntry(commits),
		'## Bug fixes\n\n- **Tray** - Show the icon on Linux\n'
	)
})

test('commits with nothing user-facing draft an empty entry', () => {
	const commits = commitsFromSubjects(['chore(deps): bump vite', 'ci: cache'])
	assert.equal(buildDraftEntry(commits), '')
})

test('the release body leads with the callout and the changelog entry', () => {
	const body = composeReleaseBody({
		callout: '> [!TIP]\n> Survey',
		entry: '## Highlights\n\n- **Send** - Text messages',
		prLines: ['- feat(send): text by @a in https://example.test/pull/1'],
		contributorLines: ['## New contributors', '', '- @a', ''],
		compareLine: '**Full Changelog**: https://example.test/compare/a...b',
	})
	assert.equal(
		body,
		[
			'> [!TIP]',
			'> Survey',
			'',
			'## Highlights',
			'',
			'- **Send** - Text messages',
			'',
			"## What's changed",
			'',
			'- feat(send): text by @a in https://example.test/pull/1',
			'',
			'## New contributors',
			'',
			'- @a',
			'',
			'**Full Changelog**: https://example.test/compare/a...b',
			'',
			'---',
			'',
			'See the assets below to download and install this version.',
			'',
		].join('\n')
	)
})

test('a release body without a callout, pull requests or a previous tag is the entry and the footer', () => {
	const body = composeReleaseBody({
		callout: '',
		entry: '- **Tray** - Fixed',
		prLines: [],
		contributorLines: [],
		compareLine: '',
	})
	assert.equal(
		body,
		'- **Tray** - Fixed\n\n---\n\nSee the assets below to download and install this version.\n'
	)
})

test('a draft entry never contains an em dash, even when a commit subject does', () => {
	const commits = commitsFromSubjects([
		'fix(receive): keep partial files \u2014 resume later',
	])
	assert.equal(
		buildDraftEntry(commits),
		'## Bug fixes\n\n- **Receive** - Keep partial files - resume later\n'
	)
})
