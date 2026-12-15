import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { canSyncNetworkSettings } from './relay-change-sync.js'

describe('canSyncNetworkSettings', () => {
	it('defers an unconfirmed switch to custom discovery while still in settings', () => {
		// Sending the custom config before the dialog confirms it used to mean
		// a null pkarr URL, which the backend rejects. The dialog applies it
		// on leave instead.
		assert.equal(
			canSyncNetworkSettings({
				inSettings: true,
				relayWarning: false,
				discoveryWarning: true,
			}),
			false
		)
	})

	it('defers an unconfirmed switch to custom discovery on leave too', () => {
		assert.equal(
			canSyncNetworkSettings({
				inSettings: false,
				relayWarning: false,
				discoveryWarning: true,
			}),
			false
		)
	})

	it('syncs edits on an already-confirmed custom mode while in settings', () => {
		// Custom-to-custom and relay-only edits show no dialog, so the debounced
		// sync is their only way to the node. It carries the valid URL.
		assert.equal(
			canSyncNetworkSettings({
				inSettings: true,
				relayWarning: false,
				discoveryWarning: false,
			}),
			true
		)
	})

	it('lets the dialog decide when leaving with a pending relay warning', () => {
		assert.equal(
			canSyncNetworkSettings({
				inSettings: false,
				relayWarning: true,
				discoveryWarning: false,
			}),
			false
		)
		// While still in settings, relay edits apply as they settle.
		assert.equal(
			canSyncNetworkSettings({
				inSettings: true,
				relayWarning: true,
				discoveryWarning: false,
			}),
			true
		)
	})

	it('syncs the exit flush when nothing is waiting on the dialog', () => {
		assert.equal(
			canSyncNetworkSettings({
				inSettings: false,
				relayWarning: false,
				discoveryWarning: false,
			}),
			true
		)
	})
})
