/** Recipients the current share has not yet been offered to, in recipient order. */
export function recipientsToInvite(state: {
	ticket: string | null
	recipients: string[] | null
	results: Record<string, boolean>
	invites: Record<string, string>
}): string[] {
	const { ticket, recipients, results, invites } = state
	if (!ticket || !recipients) return []
	return recipients.filter((id) => invites[id] !== ticket && !(id in results))
}
