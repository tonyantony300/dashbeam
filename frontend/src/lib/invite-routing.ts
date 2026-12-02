/**
 * Routing for incoming invites and the parsing of invite responses. Pure: the
 * listeners in components/pairing and hooks own subscriptions, hydration waits
 * and UI; this module decides what an invite should do.
 *
 * Keep it free of runtime imports: type-only imports are fine. `auto-accept` is
 * pure and may be imported at runtime.
 */
import { shouldAutoAccept } from './auto-accept.js'
import type {
	PairedDevice,
	PairedInvitePayload,
	PairedInviteResponsePayload,
} from './pairing-api'

/** True when `endpointId` already has a paired-device record. Case-insensitive, no trimming. */
export function isKnownPairedEndpoint(
	devices: Pick<PairedDevice, 'endpoint_id'>[],
	endpointId: string
): boolean {
	const id = endpointId.toLowerCase()
	return devices.some((device) => device.endpoint_id.toLowerCase() === id)
}

/**
 * A share can be offered to `endpointId` unless that device's own invite is
 * sending or sent. Other devices' invites never block it: one share goes to
 * several recipients.
 */
export function canOfferInvite(
	statuses: Partial<Record<string, string>>,
	endpointId: string
): boolean {
	const status = statuses[endpointId]
	return status !== 'sending' && status !== 'sent'
}

/** JSON text of an object, or `null`. Event payloads arrive as text. */
export function parseJsonObject(raw: unknown): Record<string, unknown> | null {
	try {
		const value: unknown = JSON.parse(String(raw))
		return typeof value === 'object' && value !== null
			? (value as Record<string, unknown>)
			: null
	} catch {
		return null
	}
}

/** Invite event payload: JSON text of an object. Fields are not validated, as before. */
export function parseInvitePayload(raw: unknown): PairedInvitePayload | null {
	return parseJsonObject(raw) as PairedInvitePayload | null
}

/** Invite-response event payload: JSON text of an object. Fields are not validated, as before. */
export function parseInviteResponsePayload(
	raw: unknown
): PairedInviteResponsePayload | null {
	return parseJsonObject(raw) as PairedInviteResponsePayload | null
}

/** Where an invite is shown in the app. `null` surface means no in-app prompt. */
export type InviteSurface = 'auto-accept' | 'paired-dialog' | 'nearby-dialog'

/** The OS notification raised for an invite. Every invite gets one. */
export type InviteNotice =
	| 'invite-auto-accepted'
	| 'invite-paired'
	| 'invite-nearby'

export interface InviteDecision {
	surface: InviteSurface | null
	notice: InviteNotice
}

/**
 * What should happen to an invite, given the paired-device snapshot taken after
 * hydration. Trust gating is `shouldAutoAccept`; the known-device rule is
 * `isKnownPairedEndpoint`. Each listener applies only its own surface.
 *
 * A non-string `remote_endpoint_id` gets no in-app surface: the dialog listeners
 * have always thrown on it, so they showed nothing. The notification still uses
 * `String(id ?? '')`, as it always has.
 */
export function decideInvite(
	invite: Pick<PairedInvitePayload, 'remote_endpoint_id'>,
	devices: PairedDevice[]
): InviteDecision {
	const hasStringId = typeof invite.remote_endpoint_id === 'string'
	const endpointId = String(invite.remote_endpoint_id ?? '')
	if (!isKnownPairedEndpoint(devices, endpointId)) {
		return {
			surface: hasStringId ? 'nearby-dialog' : null,
			notice: 'invite-nearby',
		}
	}
	if (shouldAutoAccept(devices, endpointId)) {
		return {
			surface: hasStringId ? 'auto-accept' : null,
			notice: 'invite-auto-accepted',
		}
	}
	return {
		surface: hasStringId ? 'paired-dialog' : null,
		notice: 'invite-paired',
	}
}
