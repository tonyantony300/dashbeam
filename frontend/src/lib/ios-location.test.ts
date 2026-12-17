import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { formatIosLocation } from './ios-location.js'

const APP_ID = '0F1E2D3C-4B5A-6978-8796-A5B4C3D2E1F0'
const OTHER_APP_ID = 'AAAABBBB-CCCC-DDDD-EEEE-FFFF00001111'
const GROUP_ID = 'ECD98AB7-7F94-4BB1-A131-356FFFE0076D'

const context = {
	documentsPath: `/var/mobile/Containers/Data/Application/${APP_ID}/Documents`,
	onMyDevice: 'On My iPhone',
	appName: 'DashBeam',
	iCloudDrive: 'iCloud Drive',
}

describe('formatIosLocation', () => {
	it("names the app's own Documents folder after the app", () => {
		assert.equal(
			formatIosLocation(context.documentsPath, context),
			'On My iPhone › DashBeam'
		)
		assert.equal(
			formatIosLocation(
				`/private/var/mobile/Containers/Data/Application/${APP_ID}/Documents/Alice/photos/`,
				context
			),
			'On My iPhone › DashBeam › Alice › photos'
		)
	})

	it("does not name another app's Documents folder after this app", () => {
		assert.equal(
			formatIosLocation(
				`/private/var/mobile/Containers/Data/Application/${OTHER_APP_ID}/Documents/Worlds`,
				context
			),
			'Documents › Worlds'
		)
	})

	it('does not match a sibling folder that shares the prefix', () => {
		assert.equal(
			formatIosLocation(`${context.documentsPath}Old/x`, context),
			'DocumentsOld › x'
		)
	})

	it("names the Files app's local storage", () => {
		const base = `/private/var/mobile/Containers/Shared/AppGroup/${GROUP_ID}/File Provider Storage`
		assert.equal(
			formatIosLocation(`${base}/Download`, context),
			'On My iPhone › Download'
		)
		assert.equal(formatIosLocation(base, context), 'On My iPhone')
	})

	it('drops the container prefix elsewhere', () => {
		assert.equal(
			formatIosLocation(
				`/private/var/mobile/Containers/Shared/AppGroup/${GROUP_ID}/Dropbox/Camera Uploads`,
				context
			),
			'Dropbox › Camera Uploads'
		)
	})

	it('accepts percent-encoded file URLs', () => {
		assert.equal(
			formatIosLocation(
				`file:///private/var/mobile/Containers/Shared/AppGroup/${GROUP_ID}/File%20Provider%20Storage/My%20Stuff/`,
				context
			),
			'On My iPhone › My Stuff'
		)
	})

	it('handles simulator paths', () => {
		const simDocuments = `/Users/sam/Library/Developer/CoreSimulator/Devices/${GROUP_ID}/data/Containers/Data/Application/${APP_ID}/Documents`
		assert.equal(
			formatIosLocation(`${simDocuments}/Bob`, {
				...context,
				documentsPath: simDocuments,
			}),
			'On My iPhone › DashBeam › Bob'
		)
	})

	it('names iCloud Drive folders', () => {
		assert.equal(
			formatIosLocation(
				'/private/var/mobile/Library/Mobile Documents/com~apple~CloudDocs/Downloads',
				context
			),
			'iCloud Drive › Downloads'
		)
	})

	it('shows other paths in full', () => {
		assert.equal(
			formatIosLocation('/var/mobile/Media/Inbox', context),
			'/var/mobile/Media/Inbox'
		)
		assert.equal(
			formatIosLocation(
				`/var/mobile/Containers/Shared/AppGroup/${GROUP_ID}`,
				context
			),
			`/var/mobile/Containers/Shared/AppGroup/${GROUP_ID}`
		)
	})

	it('falls back without a known Documents path', () => {
		assert.equal(
			formatIosLocation(context.documentsPath, {
				...context,
				documentsPath: null,
			}),
			'Documents'
		)
	})
})
