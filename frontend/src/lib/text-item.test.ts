import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
	decodeMessage,
	linkifyText,
	MAX_MESSAGE_BYTES,
	messageTextForSelection,
	textItemFileName,
	textSnippet,
} from './text-item.js'

describe('textItemFileName', () => {
	it('uses the first non-empty line', () => {
		assert.equal(
			textItemFileName('\n\n  Founder Mode  \nbody'),
			'Founder Mode.txt'
		)
	})

	it('strips path and reserved characters', () => {
		assert.equal(
			textItemFileName('https://example.com/a?b=1'),
			'https example.com a b=1.txt'
		)
		assert.equal(textItemFileName('..\\..\\evil'), 'evil.txt')
		assert.equal(textItemFileName('a\tb\u0007c'), 'a b c.txt')
	})

	it('caps on characters, not UTF-16 units', () => {
		assert.equal(textItemFileName('😀'.repeat(100)), `${'😀'.repeat(40)}.txt`)
	})

	it('falls back when nothing usable is left', () => {
		for (const text of ['', '   \n  ', '...', 'con', 'LPT1', '???']) {
			assert.equal(textItemFileName(text), 'Message.txt')
		}
	})
})

describe('textSnippet', () => {
	it('flattens whitespace and truncates', () => {
		assert.equal(textSnippet('a\n\n  b\tc'), 'a b c')
		assert.equal(textSnippet('abcdef', 3), 'abc…')
	})
})

describe('messageTextForSelection', () => {
	const items = {
		'/t/a.txt': 'hi',
		'/t/big.txt': 'x'.repeat(MAX_MESSAGE_BYTES + 1),
	}

	it('is the text when the selection is one small text item', () => {
		assert.equal(messageTextForSelection(['/t/a.txt'], items), 'hi')
	})

	it('is null for files, mixed selections and oversized text', () => {
		assert.equal(messageTextForSelection(['/home/a.txt'], items), null)
		assert.equal(
			messageTextForSelection(['/t/a.txt', '/home/b.png'], items),
			null
		)
		assert.equal(messageTextForSelection(['/t/big.txt'], items), null)
		assert.equal(messageTextForSelection([], items), null)
	})

	it('counts bytes, not characters', () => {
		const text = 'é'.repeat(MAX_MESSAGE_BYTES / 2 + 1)
		assert.equal(messageTextForSelection(['p'], { p: text }), null)
	})
})

describe('decodeMessage', () => {
	const encode = (text: string) => new TextEncoder().encode(text)

	it('decodes one small UTF-8 entry', () => {
		assert.equal(decodeMessage([{ bytes: encode('héllo 👋') }]), 'héllo 👋')
	})

	it('refuses several entries, oversized and non-UTF-8 payloads', () => {
		assert.equal(decodeMessage([]), null)
		assert.equal(
			decodeMessage([{ bytes: encode('a') }, { bytes: encode('b') }]),
			null
		)
		assert.equal(
			decodeMessage([{ bytes: new Uint8Array(MAX_MESSAGE_BYTES + 1) }]),
			null
		)
		assert.equal(decodeMessage([{ bytes: new Uint8Array([0xff, 0xfe]) }]), null)
	})
})

describe('linkifyText', () => {
	it('splits links from text and drops trailing punctuation', () => {
		assert.deepEqual(linkifyText('see https://a.io/x?y=1, ok'), [
			{ type: 'text', value: 'see ' },
			{ type: 'link', value: 'https://a.io/x?y=1' },
			{ type: 'text', value: ', ok' },
		])
	})

	it('leaves non-http schemes as text', () => {
		assert.deepEqual(linkifyText('javascript:alert(1) file:///etc'), [
			{ type: 'text', value: 'javascript:alert(1) file:///etc' },
		])
	})

	it('returns nothing for empty text', () => {
		assert.deepEqual(linkifyText(''), [])
	})
})
