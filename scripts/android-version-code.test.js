import assert from 'node:assert/strict'
import { test } from 'node:test'
import { androidVersionCode } from './android-version-code.js'

test('stays above the 8000 already used on Play', () => {
	assert.equal(androidVersionCode('0.7.3'), 8003)
	assert.equal(androidVersionCode('0.8.0'), 9000)
	assert.equal(androidVersionCode('1.0.0'), 1_001_000)
})

test('increases with every version bump', () => {
	const versions = ['0.7.3', '0.7.4', '0.8.0', '0.10.0', '0.999.999', '1.0.0']
	const codes = versions.map(androidVersionCode)
	for (let i = 1; i < codes.length; i++) {
		assert.ok(codes[i] > codes[i - 1], `${versions[i]} <= ${versions[i - 1]}`)
	}
})

test('rejects versions it cannot encode', () => {
	assert.throws(() => androidVersionCode('0.7'))
	assert.throws(() => androidVersionCode('0.7.3-beta.1'))
	assert.throws(() => androidVersionCode('0.1000.0'))
})
