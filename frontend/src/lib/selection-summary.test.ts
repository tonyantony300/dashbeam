import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
	filterAndSortPaths,
	getFileCategory,
	getPathBaseName,
	groupByCategory,
	measureInBatches,
	mergeRestoredPaths,
	pickPreviewPaths,
	takeRows,
	totalSize,
} from './selection-summary.js'

describe('getPathBaseName', () => {
	it('handles both separators and trailing slashes', () => {
		assert.equal(getPathBaseName('C:\\pics\\a.jpg'), 'a.jpg')
		assert.equal(getPathBaseName('/home/me/album/'), 'album')
	})
})

describe('getFileCategory', () => {
	it('classifies folders, RAW photos and MIME fallbacks', () => {
		assert.equal(getFileCategory('inode/directory', 'trip.zip'), 'folders')
		assert.equal(
			getFileCategory('application/octet-stream', 'P1.RW2'),
			'photos'
		)
		assert.equal(getFileCategory('video/mp2t', 'main.ts'), 'other')
		assert.equal(getFileCategory('audio/x-custom', 'take'), 'audio')
		assert.equal(getFileCategory(undefined, 'mp4'), 'other')
	})
})

describe('groupByCategory', () => {
	it('uses a fixed category order and keeps file order', () => {
		assert.deepEqual(
			groupByCategory(['a.mov', 'c.jpg', 'dir', 'b.jpg'], {
				dir: 'inode/directory',
			}),
			[
				['folders', ['dir']],
				['photos', ['c.jpg', 'b.jpg']],
				['videos', ['a.mov']],
			]
		)
		assert.equal(groupByCategory(['a.jpg', 'b.png'], {}).length, 1)
	})
})

describe('pickPreviewPaths', () => {
	const pick = (paths: string[]) => pickPreviewPaths(groupByCategory(paths, {}))

	it('shows each type before repeating one', () => {
		assert.deepEqual(pick(['a.jpg', 'b.jpg', 'c.jpg', 'd.mov']), [
			'a.jpg',
			'd.mov',
			'b.jpg',
		])
	})

	it('keeps the three most common types', () => {
		assert.deepEqual(
			pick(['a.zip', 'b.jpg', 'c.jpg', 'd.mov', 'e.mov', 'f.pdf', 'g.pdf']),
			['b.jpg', 'd.mov', 'f.pdf']
		)
	})

	it('never invents icons for a small selection', () => {
		assert.deepEqual(pick(['a.jpg']), ['a.jpg'])
		assert.deepEqual(pick([]), [])
	})
})

describe('totalSize', () => {
	it('never reports a partial total', () => {
		assert.equal(totalSize(['a', 'b'], { a: 1, b: 2 }), 3)
		assert.equal(totalSize(['a', 'b'], { a: 1 }), undefined)
		assert.equal(totalSize(['a', 'b'], { a: null }), undefined)
		assert.equal(totalSize(['a', 'b'], { a: 1, b: null }), null)
	})
})

describe('filterAndSortPaths', () => {
	const paths = ['/x/img10.jpg', '/x/img2.jpg', '/x/clip.mov']
	const sizes = { [paths[0] as string]: 5, [paths[2] as string]: 50 }

	it('filters by file name only and keeps the added order', () => {
		assert.deepEqual(filterAndSortPaths(paths, sizes, 'IMG', 'added'), [
			'/x/img10.jpg',
			'/x/img2.jpg',
		])
		assert.deepEqual(filterAndSortPaths(paths, sizes, 'x', 'added'), [])
	})

	it('sorts names numerically and unknown sizes last', () => {
		assert.deepEqual(filterAndSortPaths(paths, sizes, '', 'name'), [
			'/x/clip.mov',
			'/x/img2.jpg',
			'/x/img10.jpg',
		])
		assert.deepEqual(filterAndSortPaths(paths, sizes, '', 'size'), [
			'/x/clip.mov',
			'/x/img10.jpg',
			'/x/img2.jpg',
		])
		assert.equal(paths[0], '/x/img10.jpg')
	})
})

describe('measureInBatches', () => {
	it('skips removed paths and drops outdated results', async () => {
		const wanted = new Set(['a', 'b', 'c', 'd'])
		const measured: string[] = []
		const saved: [string, number | null][] = []
		await measureInBatches(
			['a', 'b', 'c', 'd'],
			2,
			(path) => wanted.has(path),
			async (path) => {
				measured.push(path)
				// `b` and `c` are removed while the first batch is running.
				wanted.delete('b')
				wanted.delete('c')
				return 1
			},
			(results) => saved.push(...results)
		)
		assert.deepEqual(measured, ['a', 'b', 'd'])
		assert.deepEqual(saved, [
			['a', 1],
			['d', 1],
		])
	})
})

describe('takeRows', () => {
	it('fills lists in order up to the limit', () => {
		assert.deepEqual(takeRows([['a', 'b'], [], ['c', 'd']], 3), {
			shown: [['a', 'b'], [], ['c']],
			hasMore: true,
		})
		assert.deepEqual(takeRows([['a'], ['b']], 2), {
			shown: [['a'], ['b']],
			hasMore: false,
		})
	})
})

describe('mergeRestoredPaths', () => {
	it('restores order and keeps later additions once', () => {
		assert.deepEqual(mergeRestoredPaths(['a', 'b', 'c'], ['a', 'c', 'd']), [
			'a',
			'b',
			'c',
			'd',
		])
	})
})
