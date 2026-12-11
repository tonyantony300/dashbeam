import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { unsandboxDownloadsPath } from './sandbox-path.js'

describe('unsandboxDownloadsPath', () => {
	it('maps the sandbox container Downloads to the real one', () => {
		assert.equal(
			unsandboxDownloadsPath(
				'/Users/sam/Library/Containers/net.dashbeam.app/Data/Downloads'
			),
			'/Users/sam/Downloads'
		)
		assert.equal(
			unsandboxDownloadsPath(
				'/Users/sam/Library/Containers/net.dashbeam.app/Data/Downloads/'
			),
			'/Users/sam/Downloads'
		)
	})

	it('leaves every other path alone', () => {
		for (const path of [
			'/Users/sam/Downloads',
			'/Users/sam/Library/Containers/net.dashbeam.app/Data/Documents',
			'/Users/sam/Library/Containers/x/Data/Downloads/inbox',
			'C:\\Users\\sam\\Downloads',
			'/home/sam/Downloads',
		]) {
			assert.equal(unsandboxDownloadsPath(path), path)
		}
	})
})
