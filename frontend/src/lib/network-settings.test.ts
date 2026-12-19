import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { DEFAULT_NOSTR_RELAYS } from './discovery-config.js'
import {
	committedNetworkPatch,
	DEFAULT_NETWORK_SETTINGS,
	migrateNetworkSettingsState,
	type NetworkSettings,
} from './network-settings.js'

function networkSettings(
	overrides: Partial<NetworkSettings> = {}
): NetworkSettings {
	return {
		...DEFAULT_NETWORK_SETTINGS,
		relayUrls: [...DEFAULT_NETWORK_SETTINGS.relayUrls],
		nostrRelays: [...DEFAULT_NETWORK_SETTINGS.nostrRelays],
		...overrides,
	}
}

describe('migrateNetworkSettingsState', () => {
	it('seeds committed and draft settings from legacy default/custom fields', () => {
		const migrated = migrateNetworkSettingsState({
			relayMode: 'custom',
			relayUrls: [' https://relay.example.com ', ''],
			relayAuthToken: 'secret',
			relayFallback: 'public',
			discoveryMode: 'custom',
			pkarrRelayUrl: ' https://dns.example.com/pkarr ',
			dnsOrigin: ' example.com ',
			nostrRelays: ['wss://nos.lol'],
		})

		const expected = networkSettings({
			relayMode: 'custom',
			relayUrls: [' https://relay.example.com ', ''],
			relayAuthToken: 'secret',
			relayFallback: 'public',
			discoveryMode: 'custom',
			pkarrRelayUrl: ' https://dns.example.com/pkarr ',
			dnsOrigin: ' example.com ',
			nostrRelays: ['wss://nos.lol'],
		})

		assert.deepEqual(migrated.committedNetworkSettings, expected)
		assert.deepEqual(migrated.networkDraft, expected)
		assert.equal(migrated.relayMode, 'custom')
		assert.deepEqual(migrated.relayUrls, expected.relayUrls)
		assert.equal(migrated.relayAuthToken, 'secret')
		assert.equal(migrated.relayFallback, 'public')
		assert.equal(migrated.discoveryMode, 'custom')
		assert.equal(migrated.pkarrRelayUrl, expected.pkarrRelayUrl)
		assert.equal(migrated.dnsOrigin, expected.dnsOrigin)
	})

	it('keeps a legacy Nostr selection in committed state but not in legacy discoveryMode', () => {
		const migrated = migrateNetworkSettingsState({
			discoveryMode: 'nostr',
			nostrRelays: [' wss://relay.example.com ', '', 'wss://nos.lol'],
		})

		assert.equal(migrated.committedNetworkSettings.discoveryMode, 'nostr')
		assert.deepEqual(migrated.committedNetworkSettings.nostrRelays, [
			' wss://relay.example.com ',
			'',
			'wss://nos.lol',
		])
		assert.deepEqual(migrated.networkDraft, migrated.committedNetworkSettings)
		assert.equal(
			migrated.discoveryMode,
			'default',
			'older builds only understand legacy discoveryMode values'
		)
	})

	it('seeds explicit public defaults for a legacy Nostr file that omitted relays', () => {
		const migrated = migrateNetworkSettingsState({
			discoveryMode: 'nostr',
		})

		assert.deepEqual(
			migrated.committedNetworkSettings.nostrRelays,
			DEFAULT_NOSTR_RELAYS
		)
	})

	it('keeps an explicit null or malformed Nostr relay list unusable instead of selecting defaults', () => {
		for (const nostrRelays of [null, {}, 'wss://nos.lol', [42]]) {
			const migrated = migrateNetworkSettingsState({
				discoveryMode: 'nostr',
				nostrRelays,
			})

			assert.deepEqual(
				migrated.committedNetworkSettings.nostrRelays,
				[],
				`unusable saved list ${JSON.stringify(nostrRelays)} must fail closed`
			)
		}
	})

	it('keeps committed settings separate from persisted drafts and legacy mirrors', () => {
		const committed = networkSettings({
			relayMode: 'disabled',
			discoveryMode: 'nostr',
			nostrRelays: ['wss://private.example.com'],
		})
		const draft = networkSettings({
			discoveryMode: 'custom',
			pkarrRelayUrl: 'https://draft.example.com/pkarr',
			nostrRelays: ['wss://draft.example.com'],
		})

		const migrated = migrateNetworkSettingsState({
			committedNetworkSettings: committed,
			networkDraft: draft,
			relayMode: 'default',
			discoveryMode: 'custom',
			pkarrRelayUrl: 'https://legacy.example.com/pkarr',
		})

		assert.deepEqual(migrated.committedNetworkSettings, committed)
		assert.deepEqual(migrated.networkDraft, draft)
		assert.equal(migrated.relayMode, 'disabled')
		assert.equal(migrated.discoveryMode, 'default')
		assert.equal(migrated.pkarrRelayUrl, committed.pkarrRelayUrl)
	})

	it('keeps unusable saved discovery modes fail-closed in committed state', () => {
		for (const discoveryMode of [null, 'bogus', 42, {}]) {
			const migrated = migrateNetworkSettingsState({
				committedNetworkSettings: {
					...networkSettings({ discoveryMode: 'nostr' }),
					discoveryMode,
					nostrRelays: ['wss://nos.lol'],
				},
			})

			assert.equal(
				migrated.committedNetworkSettings.discoveryMode,
				'disabled',
				`saved discovery mode ${JSON.stringify(discoveryMode)} must stay disabled`
			)
			assert.equal(migrated.networkDraft.discoveryMode, 'disabled')
		}
	})

	it('keeps an explicitly null legacy discovery mode fail-closed', () => {
		const migrated = migrateNetworkSettingsState({
			relayMode: 'default',
			relayUrls: [''],
			discoveryMode: null,
		})

		assert.equal(migrated.committedNetworkSettings.discoveryMode, 'disabled')
		assert.equal(migrated.networkDraft.discoveryMode, 'disabled')
		assert.equal(migrated.discoveryMode, 'disabled')
	})

	it('keeps legacy discovery defaults when the field was never written', () => {
		const migrated = migrateNetworkSettingsState({
			relayMode: 'default',
			relayUrls: [''],
		})

		assert.equal(migrated.committedNetworkSettings.discoveryMode, 'default')
		assert.equal(migrated.networkDraft.discoveryMode, 'default')
	})

	it('does not let an unconfirmed draft Nostr selection leak into the legacy mirror', () => {
		const committed = networkSettings({ discoveryMode: 'default' })
		const draft = networkSettings({
			discoveryMode: 'nostr',
			nostrRelays: ['wss://relay.example.com'],
		})

		const migrated = migrateNetworkSettingsState({
			committedNetworkSettings: committed,
			networkDraft: draft,
		})

		assert.equal(migrated.discoveryMode, 'default')
		assert.equal(migrated.committedNetworkSettings.discoveryMode, 'default')
		assert.equal(migrated.networkDraft.discoveryMode, 'nostr')
	})

	it('falls back to defaults when nothing was persisted', () => {
		const migrated = migrateNetworkSettingsState(undefined)
		assert.deepEqual(
			migrated.committedNetworkSettings,
			DEFAULT_NETWORK_SETTINGS
		)
		assert.deepEqual(migrated.networkDraft, DEFAULT_NETWORK_SETTINGS)
		assert.equal(migrated.discoveryMode, 'default')
	})
})

describe('committedNetworkPatch', () => {
	it('writes the committed snapshot and an old-build-compatible legacy mirror', () => {
		const committed = networkSettings({
			relayMode: 'custom',
			relayUrls: ['https://relay.example.com'],
			discoveryMode: 'nostr',
			nostrRelays: ['wss://relay.example.com'],
		})

		const patch = committedNetworkPatch(committed)

		assert.deepEqual(patch.committedNetworkSettings, committed)
		assert.equal(patch.relayMode, 'custom')
		assert.deepEqual(patch.relayUrls, ['https://relay.example.com'])
		assert.equal(
			patch.discoveryMode,
			'default',
			'rolled-back builds must see a discovery mode they understand'
		)
		assert.deepEqual(patch.nostrRelays, ['wss://relay.example.com'])
	})

	it('keeps custom discovery in the legacy mirror when custom is committed', () => {
		const committed = networkSettings({
			discoveryMode: 'custom',
			pkarrRelayUrl: 'https://dns.example.com/pkarr',
			dnsOrigin: 'example.com',
		})

		const patch = committedNetworkPatch(committed)

		assert.equal(patch.discoveryMode, 'custom')
		assert.equal(patch.pkarrRelayUrl, committed.pkarrRelayUrl)
		assert.equal(patch.dnsOrigin, committed.dnsOrigin)
	})
})
