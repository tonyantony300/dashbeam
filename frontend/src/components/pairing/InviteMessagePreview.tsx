/**
 * The start of an incoming text message, shown in the invite prompt so the
 * receiver can decide before opening it. The text comes from another device:
 * it is rendered as plain text and clamped so it cannot crowd out the buttons.
 */
export function InviteMessagePreview({ text }: { text?: string }) {
	if (!text?.trim()) return null
	return (
		<p
			dir="auto"
			className="wrap-anywhere line-clamp-4 whitespace-pre-wrap rounded-md border bg-muted/30 px-3 py-2 text-start text-sm"
		>
			{text}
		</p>
	)
}
