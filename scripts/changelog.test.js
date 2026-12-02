import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { test } from 'node:test'
import {
	applyManifestNotes,
	changelogProblems,
	changelogVersions,
	formatChangelogFile,
	lintChangelogEntry,
	loadChangelog,
	parseChangelogFile,
	readChangelogEntry,
} from './changelog.js'

function changelogDir(files) {
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dashbeam-changelog-'))
	for (const [name, text] of Object.entries(files)) {
		fs.writeFileSync(path.join(dir, name), text)
	}
	return dir
}

test('an entry is read by version, without surrounding whitespace', () => {
	const dir = changelogDir({ '0.7.4.md': '\n## Highlights\n\n- One\n\n' })
	assert.equal(readChangelogEntry('0.7.4', dir), '## Highlights\n\n- One')
})

test('a version without a file has no entry', () => {
	const dir = changelogDir({ '0.7.3.md': '- old' })
	assert.equal(readChangelogEntry('0.7.4', dir), null)
})

test('a blank file is no entry', () => {
	const dir = changelogDir({ '0.7.4.md': ' \n\n' })
	assert.equal(readChangelogEntry('0.7.4', dir), null)
})

test('the markdown the app renders passes the lint', () => {
	const entry = [
		'## Highlights',
		'',
		'- **Send** - Send `text`, see [docs](https://example.test/d)',
		'  continued on the next line',
		'',
		'1. first',
		'',
		'A paragraph with a<b comparison.',
	].join('\n')
	assert.deepEqual(lintChangelogEntry(entry), [])
})

test('markdown the app cannot render is reported with its line', () => {
	const entry = [
		'> [!TIP]',
		'| a | b |',
		'![shot](https://example.test/a.png)',
		'<details>',
		'```',
	].join('\n')
	assert.deepEqual(
		lintChangelogEntry(entry).map((problem) => problem.line),
		[1, 2, 3, 4, 5]
	)
})

test('a missing entry is the one problem reported', () => {
	const dir = changelogDir({})
	const problems = changelogProblems('0.7.4', dir)
	assert.equal(problems.length, 1)
	assert.match(problems[0], /0\.7\.4\.md/)
})

test('a renderable entry has no problems', () => {
	const dir = changelogDir({ '0.7.4.md': '## Highlights\n\n- One\n' })
	assert.deepEqual(changelogProblems('0.7.4', dir), [])
})

test('an unrenderable line is a problem naming the file and line', () => {
	const dir = changelogDir({ '0.7.4.md': '- fine\n> quoted\n' })
	const problems = changelogProblems('0.7.4', dir)
	assert.equal(problems.length, 1)
	assert.match(problems[0], /0\.7\.4\.md:2/)
})

test('manifest notes are set from the entry for its version', () => {
	const dir = changelogDir({ '0.7.4.md': '- New\n' })
	const manifest = { version: '0.7.4', notes: '', platforms: {} }
	assert.equal(applyManifestNotes(manifest, dir), true)
	assert.equal(manifest.notes, '- New')
})

test('a manifest version with a leading v finds the same entry', () => {
	const dir = changelogDir({ '0.7.4.md': '- New\n' })
	const manifest = { version: 'v0.7.4', notes: '' }
	applyManifestNotes(manifest, dir)
	assert.equal(manifest.notes, '- New')
})

test('a manifest that already carries the entry is left unchanged', () => {
	const dir = changelogDir({ '0.7.4.md': '- New\n' })
	const manifest = { version: '0.7.4', notes: '- New' }
	assert.equal(applyManifestNotes(manifest, dir), false)
})

test('a manifest for a version without an entry is an error', () => {
	const dir = changelogDir({})
	assert.throws(
		() => applyManifestNotes({ version: '0.7.4', notes: '' }, dir),
		/0\.7\.4\.md/
	)
})

test('a file header gives the release its title and date', () => {
	const file = '---\ntitle: Trusted Devices\ndate: 2026-09-01\n---\n\n- One\n'
	assert.deepEqual(parseChangelogFile(file), {
		title: 'Trusted Devices',
		date: '2026-09-01',
		notes: '- One',
		unknownKeys: [],
	})
})

test('a file without a header is all notes', () => {
	assert.deepEqual(parseChangelogFile('## Highlights\n\n- One\n'), {
		title: null,
		date: null,
		notes: '## Highlights\n\n- One',
		unknownKeys: [],
	})
})

test('a rule that never closes is content, not a header', () => {
	const parsed = parseChangelogFile('---\n\nJust a rule above.\n')
	assert.equal(parsed.notes, '---\n\nJust a rule above.')
	assert.equal(parsed.title, null)
})

test('header keys other than title and date are reported', () => {
	const parsed = parseChangelogFile('---\ntitel: Oops\n---\n- One\n')
	assert.deepEqual(parsed.unknownKeys, ['titel'])
	assert.equal(parsed.title, null)
})

test('the header never reaches the notes used for releases', () => {
	const dir = changelogDir({
		'0.7.4.md': '---\ntitle: Text\ndate: 2026-12-10\n---\n\n- New\n',
	})
	assert.equal(readChangelogEntry('0.7.4', dir), '- New')
})

test('a file is written with its header first', () => {
	assert.equal(
		formatChangelogFile({
			title: 'Text',
			date: '2026-12-10',
			notes: '- New\n',
		}),
		'---\ntitle: Text\ndate: 2026-12-10\n---\n\n- New\n'
	)
	assert.equal(
		formatChangelogFile({ title: null, date: '2026-12-10', notes: '' }),
		'---\ndate: 2026-12-10\n---\n'
	)
})

test('the changelog lists every release, newest first', () => {
	const dir = changelogDir({
		'0.9.0.md': '- nine',
		'0.10.0.md': '---\ntitle: Ten\ndate: 2026-12-10\n---\n- ten',
		'0.3.6-beta.1.md': '- beta',
		'0.3.6.md': '- stable',
		'0.3.5.md': '- older',
		'README.md': '# Changelog',
		'0.8.0.md': '  \n',
	})
	assert.deepEqual(loadChangelog(dir), [
		{ version: '0.10.0', title: 'Ten', date: '2026-12-10', notes: '- ten' },
		{ version: '0.9.0', title: null, date: null, notes: '- nine' },
		{ version: '0.3.6', title: null, date: null, notes: '- stable' },
		{ version: '0.3.6-beta.1', title: null, date: null, notes: '- beta' },
		{ version: '0.3.5', title: null, date: null, notes: '- older' },
	])
})

test('a changelog folder that does not exist is an empty changelog', () => {
	assert.deepEqual(
		loadChangelog(path.join(os.tmpdir(), 'no-such-dashbeam')),
		[]
	)
})

test('a date that is not YYYY-MM-DD is a problem', () => {
	const dir = changelogDir({ '0.7.4.md': '---\ndate: Dec 10\n---\n- New\n' })
	const problems = changelogProblems('0.7.4', dir)
	assert.equal(problems.length, 1)
	assert.match(problems[0], /date/)
})

test('a misspelt header key is a problem', () => {
	const dir = changelogDir({ '0.7.4.md': '---\ntitel: Oops\n---\n- New\n' })
	const problems = changelogProblems('0.7.4', dir)
	assert.equal(problems.length, 1)
	assert.match(problems[0], /titel/)
})

test('lint line numbers count from the top of the file, header included', () => {
	const dir = changelogDir({
		'0.7.4.md': '---\ndate: 2026-12-10\n---\n\n- fine\n> quoted\n',
	})
	assert.match(changelogProblems('0.7.4', dir)[0], /0\.7\.4\.md:6/)
})

test('only version-named files count as releases', () => {
	const dir = changelogDir({
		'0.7.4.md': '- a',
		'README.md': '#',
		'notes.txt': '',
	})
	assert.deepEqual(changelogVersions(dir), ['0.7.4'])
})
